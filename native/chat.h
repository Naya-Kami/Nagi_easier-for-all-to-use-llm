#pragma once

#include "adapters.h"
#include "compute.h"
#include "llama_options.h"

#include <ggml-cpu.h>
#include <functional>

namespace nagi_chat {
using Emit = std::function<void(const char*, int)>;
using Progress = std::function<void(int, int)>;
using Report = std::function<void(const NagiDevice&)>;

inline int tokenize(llama_model* model, const std::vector<std::string>& turns, int budget,
                    int limit, std::vector<llama_token>& tokens) {
    if (limit < 256 || turns.empty()) return 1;
    const auto* vocab = llama_model_get_vocab(model);
    const char* tmpl = llama_model_chat_template(model, nullptr);
    char arch[128] = {};
    llama_model_meta_val_str(model, "general.architecture", arch, sizeof(arch));
    const bool qwen3 = std::strncmp(arch, "qwen3", 5) == 0;
    const char* system =
        "あなたはNagiというアシスタントです。原則として自然で簡潔な日本語で答えてください。分からないこ"
        "とは分からないと伝えてください。";
    constexpr int maxBytes = 16384;
    std::vector<char> buf(maxBytes + 1);
    std::vector<llama_chat_message> chat;
    std::string prompt;
    // The context is bounded. Tokenize directly into one reusable buffer,
    // trimming only whole historical pairs if the prompt does not fit.
    tokens.resize(limit);
    for (size_t first = 0; first < turns.size(); first += 2) {
        const bool hasHistory = first + 2 < turns.size();
        prompt.clear();
        if (std::strcmp(arch, "gemma4") == 0) {
            // Gemma 4 IT uses different turn boundaries from Gemma 1–3.
            // The tokenizer adds BOS. Disable the optional thought channel.
            for (size_t i = first; i < turns.size(); ++i) {
                prompt += i % 2 ? "<|turn>model\n" : "<|turn>user\n";
                prompt += turns[i];
                prompt += "<turn|>\n";
            }
            prompt += "<|turn>model\n<|channel>thought\n<channel|>";
        } else {
            chat.clear();
            if (qwen3) chat.push_back({"system", system});
            for (size_t i = first; i < turns.size(); ++i)
                chat.push_back({i % 2 ? "assistant" : "user", turns[i].c_str()});
            auto format = [&](const char* t) {
                return llama_chat_apply_template(t, chat.data(), chat.size(), true, buf.data(), buf.size());
            };
            int len = format(tmpl);
            if (len < 0) len = format("chatml");
            if (len < 0) return 1;
            if (len > maxBytes) {
                if (hasHistory) continue;
                return 2;
            }
            prompt.assign(buf.data(), len);
        }
        if (qwen3) prompt += "<think>\n\n</think>\n\n";
        if (prompt.size() > maxBytes) {
            if (hasHistory) continue;
            return 2;
        }
        const int count = llama_tokenize(vocab, prompt.data(), prompt.size(), tokens.data(),
                                         limit, true, true);
        if (!count) return 1;
        if (hasHistory && (count < 0 || count + std::min(budget, 512) > limit)) continue;
        if (count < 0 || count + 64 > limit) return 2;
        tokens.resize(count);
        return 0;
    }
    return 2;
}

inline int generate(const std::string& file, const std::vector<std::string>& turns, int budget,
                    const Emit& emit, const Progress& progress = {}, const NagiAdapters& adapters = {},
                    const Report& report = {}) {
    llama_log_set([](ggml_log_level, const char*, void*) {}, nullptr);
    llama_backend_init();
    const auto initial = nagiSampleMemory();
    NagiMemoryGuard guard;
    guard.init(initial);
    auto safeRam = nagiNoSwapRamMiB(initial);
    const auto ram = nagiAvailableMiB();
    const auto effectiveRam = nagiMinimum(ram, safeRam);
    const auto modelMiB = nagiFileMiB(file);
    uint64_t loraMiB = 0;
    for (const auto& a : adapters) loraMiB += nagiFileMiB(a.first);
    const bool boost = nagiPerformanceThreads() != 0;
    auto device = nagiSelectDevice(nagiComputeMode());
    const auto gpuFree = nagiDeviceMiB(device, effectiveRam);
    auto plan = device.devices[0] ? nagiGpuPlan(file, modelMiB, loraMiB, gpuFree) : NagiGpuPlan{};
    int layers = plan.layers;
    if (!layers) device = {};
    uint64_t hostWeightMiB = nagiChatHostWeightMiB(file, modelMiB, loraMiB, device, plan, safeRam);
    if (!nagiChatFitsPhysicalRam(hostWeightMiB, safeRam)) return 6;
    auto hostRoom = nagiRemaining(effectiveRam, hostWeightMiB);
    // A full GPU upload has no CPU blocks to repack. Only reserve room for
    // another set of weights if physical RAM can comfortably hold it without swap.
    bool repack = layers >= 0 &&
                  nagiCanRepack(boost, budget, modelMiB,
                                nagiMinimum(hostRoom, nagiRemaining(safeRam, hostWeightMiB)));

    std::unique_ptr<llama_model, decltype(&llama_model_free)> model(nullptr, llama_model_free);
    // The pool must outlive the context borrowing it.
    std::unique_ptr<ggml_threadpool, decltype(&ggml_threadpool_free)> pool(nullptr, ggml_threadpool_free);
    std::unique_ptr<llama_context, decltype(&llama_free)> ctx(nullptr, llama_free);
    std::vector<llama_token> tokens;
    auto cp = llama_context_default_params();
    auto loadProgress = [](float, void* data) -> bool {
        return !static_cast<NagiMemoryGuard*>(data)->poll(100);
    };
    auto decodeAbort = [](void* data) -> bool {
        return static_cast<NagiMemoryGuard*>(data)->poll(100);
    };
    cp.abort_callback = decodeAbort;
    cp.abort_callback_data = &guard;
    // With partial placement, moving individual operations from CPU layers
    // back to the GPU fragments prefill and stages the weights there again.
    if (layers > 0) cp.op_offload = false;
    if (report) report(device);
    for (;;) {
        auto mp = llama_model_default_params();
        mp.devices = device.devices;
        mp.n_gpu_layers = layers;
        mp.load_mode = LLAMA_LOAD_MODE_MMAP;
        mp.use_extra_bufts = repack;
        mp.progress_callback = loadProgress;
        mp.progress_callback_user_data = &guard;
        // Only affects tensors the architecture marks for on-demand reads.
        if (hostRoom && *hostRoom < 1024) mp.lazy_mode = LLAMA_LAZY_MODE_ON;
        model.reset(llama_model_load_from_file(file.c_str(), mp));
        if (guard.aborted() || guard.poll(0)) return 6;
        if (model) {
            const int limit = std::min(2048, llama_model_n_ctx_train(model.get()));
            int code = tokenize(model.get(), turns, budget, limit, tokens);
            if (code) return code;
            cp.n_ctx = limit;
            auto room = mp.use_extra_bufts ? nagiRemaining(hostRoom, modelMiB) : hostRoom;
            bool largeBatch = boost && effectiveRam;
            if (device.devices[0]) {
                auto after = nagiGpuMiB(device.devices[0]);
                room = nagiMinimum(room, nagiGpuRoom(gpuFree, after, modelMiB, loraMiB, layers));
                if (!after || !gpuFree || layers > 0) largeBatch = false;
            }
            const bool lastCpuAttempt = !device.devices[0] && !repack && !llama_model_is_recurrent(model.get());
            ctx.reset(nagiCreateContext(model.get(), cp, tokens.size(), budget, room, largeBatch,
                                        lastCpuAttempt, lastCpuAttempt));
            if (guard.aborted() || guard.poll(0)) return 6;
            if (ctx) break;
        }
        // Retry initialization once with file-backed CPU weights only if host
        // physical RAM can hold the model without spilling into OS swap.
        // Release this attempt before trying again, never replay a reply.
        if (!device.devices[0] && !repack) return guard.aborted() ? 6 : (model ? 3 : 1);
        model.reset();
        safeRam = nagiNoSwapRamMiB();
        hostWeightMiB = modelMiB + loraMiB;
        if (!nagiChatFitsPhysicalRam(hostWeightMiB, safeRam)) return 6;
        hostRoom = nagiRemaining(nagiMinimum(ram, safeRam), hostWeightMiB);
        const bool changedDevice = device.devices[0] != nullptr;
        device = {};
        layers = 0;
        repack = false;
        cp = llama_context_default_params();
        cp.abort_callback = decodeAbort;
        cp.abort_callback_data = &guard;
        if (changedDevice && report) report(device);
    }
    const auto* vocab = llama_model_get_vocab(model.get());
    // A failed attachment must never silently fall through to an unadapted reply.
    std::vector<llama_adapter_lora*> loaded;
    std::vector<float> scales;
    for (const auto& a : adapters) {
        auto* lora = llama_adapter_lora_init(model.get(), a.first.c_str());
        if (guard.aborted() || guard.poll(0)) return 6;
        if (!lora) return 5;
        loaded.push_back(lora);
        scales.push_back(a.second);
    }
    if (!loaded.empty() &&
        llama_set_adapters_lora(ctx.get(), loaded.data(), loaded.size(), scales.data()) != 0)
        return 5;

    // Without an attached pool ggml creates and joins workers for each graph.
    // Let them sleep during sampling and streaming, then reuse them next token.
    if (!device.devices[0] || layers > 0) {
        const int threads = nagiPoolThreads(cp.n_threads, nagiAddressSpaceMiB());
        if (threads != cp.n_threads) llama_set_n_threads(ctx.get(), threads, threads);
        auto params = ggml_threadpool_params_default(threads);
        params.poll = 0;
        pool.reset(ggml_threadpool_new(&params));
        if (pool) llama_attach_threadpool(ctx.get(), pool.get(), nullptr);
    }

    // Reuse the same batch for prefill and generation; intermediate chunks
    // only populate the cache and never need a vocabulary projection.
    std::unique_ptr<llama_batch_ext, decltype(&llama_batch_ext_free)> batch(
        llama_batch_ext_init(ctx.get()), llama_batch_ext_free);
    if (!batch) return guard.aborted() ? 6 : 3;
    auto decode = [&](const llama_token* data, int n, llama_pos pos, bool output) {
        llama_batch_ext_clear(batch.get());
        for (int i = 0; i < n; ++i, ++pos) {
            int idx = llama_batch_ext_add_token(batch.get(), 0, data[i]);
            if (idx < 0 || !llama_batch_ext_set_pos(batch.get(), idx, &pos)) return false;
        }
        if (output && !llama_batch_ext_set_output_logits(batch.get(), n - 1, true)) return false;
        return llama_process(ctx.get(), LLAMA_PROCESS_TYPE_DECODE, batch.get()) == 0;
    };
    if (progress) progress(0, tokens.size());
    for (size_t i = 0; i < tokens.size(); i += cp.n_batch) {
        if (guard.poll(100)) return 6;
        const auto n = std::min<size_t>(cp.n_batch, tokens.size() - i);
        if (!decode(tokens.data() + i, n, i, i + n == tokens.size()))
            return guard.aborted() || guard.poll(0) ? 6 : 3;
        if (progress) progress(i + n, tokens.size());
    }
    std::unique_ptr<llama_sampler, decltype(&llama_sampler_free)> sampler(
        llama_sampler_chain_init(llama_sampler_chain_default_params()), llama_sampler_free);
    llama_sampler_chain_add(
        sampler.get(), llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 64, 1.08f, 0, 0));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_k(20));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_p(0.8f, 1));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_temp(0.35f));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_dist(LLAMA_DEFAULT_SEED));
    std::vector<char> piece(512);
    const int remaining = std::min<int>(budget, cp.n_ctx - tokens.size());
    for (int i = 0; i < remaining; ++i) {
        if (guard.poll(100)) return 6;
        auto token = llama_sampler_sample(sampler.get(), ctx.get(), -1);
        if (llama_vocab_is_eog(vocab, token)) return 0;
        int n = llama_token_to_piece(vocab, token, piece.data(), piece.size(), 0, false);
        if (n < 0) {
            piece.resize(-n);
            n = llama_token_to_piece(vocab, token, piece.data(), piece.size(), 0, false);
        }
        if (n > 0) emit(piece.data(), n);
        if (i + 1 < remaining && !decode(&token, 1, tokens.size() + i, true))
            return guard.aborted() || guard.poll(0) ? 6 : 3;
    }
    return 4;
}
} // namespace nagi_chat
