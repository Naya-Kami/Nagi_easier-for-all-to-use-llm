#pragma once

#include "adapters.h"
#include "compute.h"
#include "llama_options.h"

#include <ggml-cpu.h>
#include <algorithm>
#include <cstring>
#include <functional>

namespace nagi_chat {
using Emit = std::function<void(const char*, int)>;
using Progress = std::function<void(int, int)>;
using Report = std::function<void(const NagiDevice&)>;

// Remove saved reasoning blocks from past assistant turns so follow-up turns
// never waste context tokens re-reading earlier chain-of-thought.
inline std::string stripThought(const std::string& text) {
    auto trimLeading = [](const std::string& s, size_t pos) {
        while (pos < s.size() && (s[pos] == ' ' || s[pos] == '\n' || s[pos] == '\r' || s[pos] == '\t'))
            ++pos;
        return s.substr(pos);
    };
    const size_t start = text.find_first_not_of(" \n\r\t");
    if (start == std::string::npos) return text;
    if (text.compare(start, 7, "<think>") == 0) {
        const size_t end = text.find("</think>", start + 7);
        if (end != std::string::npos) {
            auto rest = trimLeading(text, end + 8);
            return rest.empty() ? text : rest;
        }
        // An interrupted thought has no visible answer to keep in history.
        return {};
    }
    if (text.compare(start, 17, "<|channel>thought") == 0) {
        const size_t end = text.find("<channel|>", start + 17);
        if (end != std::string::npos) {
            auto rest = trimLeading(text, end + 10);
            return rest.empty() ? text : rest;
        }
        return {};
    }
    return text;
}

inline int tokenize(llama_model* model, const std::vector<std::string>& turns, int budget,
                    int limit, std::vector<llama_token>& tokens, bool thinking = false) {
    if (limit < 256 || turns.empty()) return 1;
    const auto* vocab = llama_model_get_vocab(model);
    const char* tmpl = llama_model_chat_template(model, nullptr);
    char arch[128] = {};
    llama_model_meta_val_str(model, "general.architecture", arch, sizeof(arch));
    const bool qwen3 = std::strncmp(arch, "qwen3", 5) == 0;
    const bool gemma4 = std::strcmp(arch, "gemma4") == 0;
    const bool canThink = qwen3 || gemma4;
    const int thoughtExtra = (thinking && canThink) ? nagiThoughtBudget(budget) : 0;
    const int reserve = budget + thoughtExtra;
    const char* system =
        "あなたはNagiというアシスタントです。原則として自然で簡潔な日本語で答えてください。分からないこ"
        "とは分からないと伝えてください。";
    const int maxBytes = std::min(65536, std::max(16384, limit * 8));
    std::vector<char> buf(maxBytes + 1);
    std::vector<llama_chat_message> chat;
    std::vector<std::string> cleaned(turns.size());
    for (size_t i = 0; i < turns.size(); ++i) {
        cleaned[i] = (i % 2) ? stripThought(turns[i]) : turns[i];
    }
    std::string prompt;
    // The context is bounded. Tokenize directly into one reusable buffer,
    // trimming only whole historical pairs if the prompt does not fit.
    tokens.resize(limit);
    for (size_t first = 0; first < cleaned.size(); first += 2) {
        const bool hasHistory = first + 2 < cleaned.size();
        prompt.clear();
        if (gemma4) {
            // Gemma 4 IT uses different turn boundaries from Gemma 1–3.
            // The tokenizer adds BOS. Toggle the optional thought channel.
            for (size_t i = first; i < cleaned.size(); ++i) {
                prompt += i % 2 ? "<|turn>model\n" : "<|turn>user\n";
                prompt += cleaned[i];
                prompt += "<turn|>\n";
            }
            prompt += thinking ? "<|turn>model\n<|channel>thought\n"
                               : "<|turn>model\n<|channel>thought\n<channel|>";
        } else {
            chat.clear();
            if (qwen3) chat.push_back({"system", system});
            for (size_t i = first; i < cleaned.size(); ++i)
                chat.push_back({i % 2 ? "assistant" : "user", cleaned[i].c_str()});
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
        if (qwen3) {
            const std::string openTag = "<think>\n";
            const bool endsOpen = prompt.size() >= openTag.size() &&
                                  prompt.compare(prompt.size() - openTag.size(), openTag.size(), openTag) == 0;
            if (thinking) {
                if (!endsOpen) prompt += openTag;
            } else {
                prompt += endsOpen ? "\n</think>\n\n" : "<think>\n\n</think>\n\n";
            }
        }
        if (prompt.size() > static_cast<size_t>(maxBytes)) {
            if (hasHistory) continue;
            return 2;
        }
        const int count = llama_tokenize(vocab, prompt.data(), prompt.size(), tokens.data(),
                                         limit, true, true);
        if (!count) return 1;
        // Keep room for the requested reply and, when thinking is on, the
        // thought cap. History is trimmed first; a latest turn that cannot
        // fit that reserve is rejected instead of truncating later.
        if (count < 0 || count + reserve > limit) {
            if (hasHistory) continue;
            return 2;
        }
        tokens.resize(count);
        return 0;
    }
    return 2;
}

class Session {
    std::string cachedFile_;
    NagiAdapters cachedAdapters_;
    std::string cachedCompute_;
    bool cachedDistributed_ = false;
    bool cachedBoost_ = false;
    bool cachedThinking_ = false;
    NagiDevice cachedDevice_{};
    int cachedLayers_ = 0;
    bool cachedRepack_ = false;
    int cachedLimit_ = 2048;
    uint32_t cachedBatch_ = 32;
    std::vector<llama_token> cachedTokens_;
    size_t cachedPromptLen_ = 0;
    std::vector<llama_adapter_lora*> loadedLoras_;
    std::vector<float> loraScales_;

    std::unique_ptr<llama_model, decltype(&llama_model_free)> model_{nullptr, llama_model_free};
    // The pool must outlive the context borrowing it.
    std::unique_ptr<ggml_threadpool, decltype(&ggml_threadpool_free)> pool_{nullptr, ggml_threadpool_free};
    std::unique_ptr<llama_context, decltype(&llama_free)> ctx_{nullptr, llama_free};

    static std::string currentCompute() {
        const char* mode = std::getenv("NAGI_COMPUTE");
        return mode ? std::string(mode) : std::string("auto");
    }

    static bool adaptersEqual(const NagiAdapters& a, const NagiAdapters& b) {
        if (a.size() != b.size()) return false;
        for (size_t i = 0; i < a.size(); ++i) {
            if (a[i].first != b[i].first || a[i].second != b[i].second) return false;
        }
        return true;
    }

    void attachPool(const llama_context_params& cp) {
        pool_.reset();
        // Without an attached pool ggml creates and joins workers for each graph.
        // Let them sleep during sampling and streaming, then reuse them next token.
        if (!cachedDevice_.devices[0] || cachedLayers_ > 0) {
            const int threads = nagiPoolThreads(cp.n_threads, nagiAddressSpaceMiB());
            if (threads != cp.n_threads) llama_set_n_threads(ctx_.get(), threads, threads);
            auto params = ggml_threadpool_params_default(threads);
            params.poll = 0;
            pool_.reset(ggml_threadpool_new(&params));
            if (pool_) llama_attach_threadpool(ctx_.get(), pool_.get(), nullptr);
        }
    }

public:
    void reset() {
        ctx_.reset();
        pool_.reset();
        loadedLoras_.clear();
        loraScales_.clear();
        model_.reset();
        cachedTokens_.clear();
        cachedPromptLen_ = 0;
        cachedFile_.clear();
        cachedAdapters_.clear();
        cachedThinking_ = false;
    }

    int generate(const std::string& file, const std::vector<std::string>& turns, int budget,
                 const Emit& emit, const Progress& progress = {}, const NagiAdapters& adapters = {},
                 const Report& report = {}, bool thinking = false, bool resident = false) {
        llama_log_set([](ggml_log_level, const char*, void*) {}, nullptr);
        llama_backend_init();
        const std::string computeMode = currentCompute();
        const bool distributed = nagiDistributed();
        const bool boost = nagiPerformanceThreads() != 0;

        std::vector<llama_token> tokens;
        size_t startPos = 0;
        bool reusedContext = false;

        const bool sameModel = model_ && cachedFile_ == file &&
                               adaptersEqual(cachedAdapters_, adapters) &&
                               cachedCompute_ == computeMode &&
                               cachedDistributed_ == distributed &&
                               cachedBoost_ == boost &&
                               cachedThinking_ == thinking;

        if (sameModel && ctx_) {
            char arch[128] = {};
            llama_model_meta_val_str(model_.get(), "general.architecture", arch, sizeof(arch));
            const bool canThink = std::strncmp(arch, "qwen3", 5) == 0 || std::strcmp(arch, "gemma4") == 0;
            const int thoughtExtra = (thinking && canThink) ? nagiThoughtBudget(budget) : 0;
            const int effectiveBudget = budget + thoughtExtra;
            const int code = tokenize(model_.get(), turns, budget, cachedLimit_, tokens, thinking);
            if (code) return code;
            if (tokens.size() + static_cast<size_t>(effectiveBudget) <= llama_n_ctx(ctx_.get())) {
                size_t common = 0;
                // Compare against the previous prompt only. Generated tokens
                // stay in KV until this prefix trim, and must not extend the match.
                const size_t maxCommon = std::min(cachedPromptLen_,
                                                  tokens.empty() ? size_t{0} : tokens.size() - 1);
                while (common < maxCommon && cachedTokens_[common] == tokens[common]) ++common;
                auto* mem = llama_get_memory(ctx_.get());
                if (common > 0 && llama_memory_seq_rm(mem, 0, static_cast<llama_pos>(common), -1)) {
                    startPos = common;
                } else {
                    llama_memory_clear(mem, true);
                    startPos = 0;
                }
                reusedContext = true;
            }
        }

        if (!reusedContext) {
            auto availRam = nagiLiveAvailableMiB();
            const auto ram = nagiAvailableMiB();
            const auto effectiveRam = nagiMinimum(ram, availRam);
            const auto modelMiB = nagiFileMiB(file);
            uint64_t loraMiB = 0;
            for (const auto& a : adapters) loraMiB += nagiFileMiB(a.first);

            if (sameModel) {
                // Model weights are already resident; only recreate the context
                // to fit the expanded conversation without reloading from disk.
                ctx_.reset();
                pool_.reset();
                cachedTokens_.clear();
                cachedPromptLen_ = 0;
                auto cp = llama_context_default_params();
                if (cachedLayers_ > 0) {
                    cp.op_offload = false;
                    cp.offload_kqv = false;
                }
                char arch[128] = {};
                llama_model_meta_val_str(model_.get(), "general.architecture", arch, sizeof(arch));
                const bool canThink = std::strncmp(arch, "qwen3", 5) == 0 || std::strcmp(arch, "gemma4") == 0;
                const int thoughtExtra = (thinking && canThink) ? nagiThoughtBudget(budget) : 0;
                const int effectiveBudget = budget + thoughtExtra;
                const int code = tokenize(model_.get(), turns, budget, cachedLimit_, tokens, thinking);
                if (code) return code;
                cp.n_ctx = cachedLimit_;
                auto room = effectiveRam;
                if (cachedDevice_.devices[0]) {
                    room = nagiMinimum(room, nagiGpuMiB(cachedDevice_.devices[0]));
                }
                const bool nonRecurrent = !llama_model_is_recurrent(model_.get());
                const bool lastCpuAttempt = !cachedDevice_.devices[0] && !cachedRepack_ && nonRecurrent;
                const bool largeBatch = boost && effectiveRam && (!cachedDevice_.devices[0] || cachedLayers_ < 0);
                const unsigned allocBudget = (resident && room && *room >= 1024)
                    ? std::max<unsigned>(effectiveBudget, std::min<unsigned>(cachedLimit_, 1024))
                    : static_cast<unsigned>(effectiveBudget);
                ctx_.reset(nagiCreateContext(model_.get(), cp, tokens.size(), allocBudget, room,
                                             largeBatch, lastCpuAttempt, nonRecurrent));
                if (ctx_) {
                    cachedBatch_ = cp.n_batch;
                    if (!loadedLoras_.empty() &&
                        llama_set_adapters_lora(ctx_.get(), loadedLoras_.data(), loadedLoras_.size(), loraScales_.data()) != 0) {
                        reset();
                        return 5;
                    }
                    attachPool(cp);
                    reusedContext = true;
                }
            }

            if (!reusedContext) {
                reset();
                auto device = nagiSelectDevice(nagiGraphMode());
                const auto gpuFree = nagiDeviceMiB(device, effectiveRam);
                const bool integratedGpu = device.devices[0] && std::strcmp(device.kind, "integrated") == 0;
                auto plan = device.devices[0]
                    ? nagiGpuPlan(file, modelMiB, loraMiB, gpuFree, integratedGpu)
                    : NagiGpuPlan{};
                int layers = plan.layers;
                if (!layers) device = {};
                uint64_t hostWeightMiB = nagiChatHostWeightMiB(file, modelMiB, loraMiB, device, plan, effectiveRam);
                auto hostRoom = nagiRemaining(effectiveRam, hostWeightMiB);
                // A full GPU upload has no CPU blocks to repack. Only reserve room for
                // another set of weights if physical RAM can comfortably hold it.
                bool repack = !distributed && layers >= 0 && nagiCanRepack(boost, budget, modelMiB, hostRoom);

                auto cp = llama_context_default_params();
                // With partial placement, moving individual operations or the KV cache
                // onto the GPU fragments prefill and can push VRAM into WDDM shared RAM.
                if (layers > 0) {
                    cp.op_offload = false;
                    cp.offload_kqv = false;
                }
                if (report) report(device);
                int limit = 2048;
                for (;;) {
                    auto mp = llama_model_default_params();
                    mp.devices = device.devices;
                    mp.n_gpu_layers = layers;
#ifdef __APPLE__
                    mp.load_mode = LLAMA_LOAD_MODE_MMAP;
#else
                    // Full GPU offload streams via Direct I/O (auto-falling back to buffered reads)
                    // so gigabytes of uploaded weights do not duplicate in OS file pagecache.
                    mp.load_mode = (layers < 0) ? LLAMA_LOAD_MODE_DIRECT_IO : LLAMA_LOAD_MODE_MMAP;
#endif
                    mp.use_extra_bufts = repack;
                    // Keep CPU-resident weights directly in clean read-only mmap instead of
                    // copying them into writable GPU host-pinned anonymous RAM buffers.
                    mp.no_host = distributed || (layers > 0) || (hostRoom && *hostRoom < 1024);
                    // Only affects tensors the architecture marks for on-demand reads.
                    if (hostRoom && *hostRoom < 1024) mp.lazy_mode = LLAMA_LAZY_MODE_ON;
                    model_.reset(llama_model_load_from_file(file.c_str(), mp));
                    if (model_) {
                        auto room = mp.use_extra_bufts ? nagiRemaining(hostRoom, modelMiB) : hostRoom;
                        bool largeBatch = boost && effectiveRam;
                        if (device.devices[0]) {
                            auto after = nagiGpuMiB(device.devices[0]);
                            room = nagiMinimum(room, nagiGpuRoom(gpuFree, after, modelMiB, loraMiB, layers));
                            if (!after || !gpuFree || layers > 0) largeBatch = false;
                        }
                        limit = nagiChatContextLimit(llama_model_n_ctx_train(model_.get()), room);
                        char arch[128] = {};
                        llama_model_meta_val_str(model_.get(), "general.architecture", arch, sizeof(arch));
                        const bool canThink = std::strncmp(arch, "qwen3", 5) == 0 || std::strcmp(arch, "gemma4") == 0;
                        const int thoughtExtra = (thinking && canThink) ? nagiThoughtBudget(budget) : 0;
                        const int effectiveBudget = budget + thoughtExtra;
                        int code = tokenize(model_.get(), turns, budget, limit, tokens, thinking);
                        if (code) {
                            reset();
                            return code;
                        }
                        cp.n_ctx = limit;
                        const bool nonRecurrent = !llama_model_is_recurrent(model_.get());
                        const bool lastCpuAttempt = !device.devices[0] && !repack && nonRecurrent;
                        const unsigned allocBudget = (resident && room && *room >= 1024)
                            ? std::max<unsigned>(effectiveBudget, std::min<unsigned>(limit, 1024))
                            : static_cast<unsigned>(effectiveBudget);
                        ctx_.reset(nagiCreateContext(model_.get(), cp, tokens.size(), allocBudget, room,
                                                     largeBatch, lastCpuAttempt, nonRecurrent));
                        if (ctx_) break;
                    }
                    // Retry initialization once with file-backed CPU weights. Never replay a partial reply.
                    if (!device.devices[0] && !repack) {
                        const bool loadedModel = model_ != nullptr;
                        reset();
                        return loadedModel ? 3 : 1;
                    }
                    model_.reset();
                    availRam = nagiLiveAvailableMiB();
                    hostWeightMiB = modelMiB + loraMiB;
                    hostRoom = nagiRemaining(nagiMinimum(ram, availRam), hostWeightMiB);
                    const bool changedDevice = device.devices[0] != nullptr;
                    device = {};
                    layers = 0;
                    repack = false;
                    cp = llama_context_default_params();
                    if (changedDevice && report) report(device);
                }
                // A failed attachment must never silently fall through to an unadapted reply.
                loadedLoras_.clear();
                loraScales_.clear();
                for (const auto& a : adapters) {
                    auto* lora = llama_adapter_lora_init(model_.get(), a.first.c_str());
                    if (!lora) {
                        reset();
                        return 5;
                    }
                    loadedLoras_.push_back(lora);
                    loraScales_.push_back(a.second);
                }
                if (!loadedLoras_.empty() &&
                    llama_set_adapters_lora(ctx_.get(), loadedLoras_.data(), loadedLoras_.size(), loraScales_.data()) != 0) {
                    reset();
                    return 5;
                }
                cachedFile_ = file;
                cachedAdapters_ = adapters;
                cachedCompute_ = computeMode;
                cachedDistributed_ = distributed;
                cachedBoost_ = boost;
                cachedThinking_ = thinking;
                cachedDevice_ = device;
                cachedLayers_ = layers;
                cachedRepack_ = repack;
                cachedLimit_ = limit;
                cachedBatch_ = cp.n_batch;
                attachPool(cp);
            }
        }

        const auto* vocab = llama_model_get_vocab(model_.get());
        char arch[128] = {};
        llama_model_meta_val_str(model_.get(), "general.architecture", arch, sizeof(arch));
        const bool isQwen3 = std::strncmp(arch, "qwen3", 5) == 0;
        const bool isGemma4 = std::strcmp(arch, "gemma4") == 0;
        const bool activeThinking = thinking && (isQwen3 || isGemma4);
        const int thoughtCap = activeThinking ? nagiThoughtBudget(budget) : 0;
        const std::string closeTag = isGemma4 ? "<channel|>" : "</think>";
        const std::string forceCloseSeq = isGemma4 ? "<channel|>" : "\n</think>\n";

        // Reuse the same batch for prefill and generation; intermediate chunks
        // only populate the cache and never need a vocabulary projection.
        std::unique_ptr<llama_batch_ext, decltype(&llama_batch_ext_free)> batch(
            llama_batch_ext_init(ctx_.get()), llama_batch_ext_free);
        if (!batch) {
            cachedTokens_.clear();
            cachedPromptLen_ = 0;
            return 3;
        }
        auto decode = [&](const llama_token* data, int n, llama_pos pos, bool output) -> int {
            llama_batch_ext_clear(batch.get());
            for (int i = 0; i < n; ++i, ++pos) {
                int idx = llama_batch_ext_add_token(batch.get(), 0, data[i]);
                if (idx < 0 || !llama_batch_ext_set_pos(batch.get(), idx, &pos)) return -1;
            }
            if (output && !llama_batch_ext_set_output_logits(batch.get(), n - 1, true)) return -1;
            return llama_process(ctx_.get(), LLAMA_PROCESS_TYPE_DECODE, batch.get());
        };
        if (progress) progress(static_cast<int>(startPos), static_cast<int>(tokens.size()));
        size_t chunk = std::max<size_t>(1, cachedBatch_);
        for (size_t i = startPos; i < tokens.size();) {
            const auto n = std::min(chunk, tokens.size() - i);
            const int status = decode(tokens.data() + i, static_cast<int>(n), static_cast<llama_pos>(i),
                                      i + n == tokens.size());
            // llama_process restores the original KV state on "no slot".
            // Other failures can leave partial state and cannot safely be replayed.
            if (status == 1 && n > 1) {
                chunk = n / 2;
                continue;
            }
            if (status != 0) {
                cachedTokens_.clear();
                cachedPromptLen_ = 0;
                return 3;
            }
            i += n;
            if (progress) progress(static_cast<int>(i), static_cast<int>(tokens.size()));
        }
        cachedTokens_ = tokens;
        cachedPromptLen_ = tokens.size();

        std::unique_ptr<llama_sampler, decltype(&llama_sampler_free)> sampler(
            llama_sampler_chain_init(llama_sampler_chain_default_params()), llama_sampler_free);
        llama_sampler_chain_add(
            sampler.get(), llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 64, 1.08f, 0, 0));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_k(40));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_p(activeThinking ? 0.95f : 0.90f, 1));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_min_p(0.05f, 1));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_temp(activeThinking ? 0.60f : 0.50f));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_dist(LLAMA_DEFAULT_SEED));

        std::vector<char> piece(512);
        std::vector<char> specialBuf(512);
        auto pieceText = [&](llama_token tok, bool special, std::vector<char>& buf) -> std::string {
            int n = llama_token_to_piece(vocab, tok, buf.data(), static_cast<int>(buf.size()), 0, special);
            if (n < 0) {
                buf.resize(static_cast<size_t>(-n));
                n = llama_token_to_piece(vocab, tok, buf.data(), static_cast<int>(buf.size()), 0, special);
            }
            return n > 0 ? std::string(buf.data(), static_cast<size_t>(n)) : std::string();
        };

        const size_t ctxCap = llama_n_ctx(ctx_.get());
        size_t pos = tokens.size();
        bool inThought = activeThinking;
        bool openedThought = false;
        int thoughtTokens = 0;
        int answerTokens = 0;
        std::string thoughtTail;

        auto openThoughtIfNeeded = [&]() {
            if (!openedThought) {
                if (isGemma4) {
                    static constexpr const char kOpen[] = "<|channel>thought\n";
                    emit(kOpen, static_cast<int>(sizeof(kOpen) - 1));
                } else {
                    static constexpr const char kOpen[] = "<think>\n";
                    emit(kOpen, static_cast<int>(sizeof(kOpen) - 1));
                }
                openedThought = true;
            }
        };
        auto closeThoughtEmit = [&]() {
            if (openedThought) {
                if (isGemma4) {
                    static constexpr const char kClose[] = "<channel|>\n";
                    emit(kClose, static_cast<int>(sizeof(kClose) - 1));
                } else {
                    static constexpr const char kClose[] = "\n</think>\n\n";
                    emit(kClose, static_cast<int>(sizeof(kClose) - 1));
                }
                openedThought = false;
            }
        };

        while (answerTokens < budget && pos < ctxCap) {
            auto token = llama_sampler_sample(sampler.get(), ctx_.get(), -1);
            if (llama_vocab_is_eog(vocab, token)) {
                if (inThought) closeThoughtEmit();
                return 0;
            }

            if (inThought) {
                const std::string sp = pieceText(token, true, specialBuf);
                const std::string visible = pieceText(token, false, piece);
                thoughtTail += sp;
                const size_t closeAt = thoughtTail.find(closeTag);
                if (closeAt != std::string::npos) {
                    inThought = false;
                    closeThoughtEmit();
                    const std::string after = thoughtTail.substr(closeAt + closeTag.size());
                    if (!after.empty()) emit(after.data(), static_cast<int>(after.size()));
                    thoughtTail.clear();
                    if (pos + 1 < ctxCap && answerTokens < budget) {
                        if (decode(&token, 1, static_cast<llama_pos>(pos), true) != 0) {
                            cachedTokens_.clear();
                            cachedPromptLen_ = 0;
                            return 3;
                        }
                    }
                    ++pos;
                    continue;
                }
                if (thoughtTail.size() > closeTag.size() * 2) {
                    thoughtTail.erase(0, thoughtTail.size() - closeTag.size() * 2);
                }
                if (!visible.empty()) {
                    openThoughtIfNeeded();
                    emit(visible.data(), static_cast<int>(visible.size()));
                }
                ++thoughtTokens;
                if (pos + 1 >= ctxCap) {
                    closeThoughtEmit();
                    return 4;
                }
                if (decode(&token, 1, static_cast<llama_pos>(pos), true) != 0) {
                    cachedTokens_.clear();
                    cachedPromptLen_ = 0;
                    return 3;
                }
                ++pos;

                // Enforce the thinking cap so small models never exhaust their
                // budget inside chain-of-thought without producing an answer.
                if (thoughtTokens >= thoughtCap) {
                    inThought = false;
                    closeThoughtEmit();
                    std::vector<llama_token> closeToks(16);
                    int cn = llama_tokenize(vocab, forceCloseSeq.data(), static_cast<int>(forceCloseSeq.size()),
                                            closeToks.data(), static_cast<int>(closeToks.size()), false, true);
                    if (cn > 0) {
                        closeToks.resize(static_cast<size_t>(cn));
                        for (size_t ci = 0; ci < closeToks.size() && pos < ctxCap; ++ci) {
                            const bool wantLogits = (ci + 1 == closeToks.size());
                            if (decode(&closeToks[ci], 1, static_cast<llama_pos>(pos), wantLogits) != 0) {
                                cachedTokens_.clear();
                                cachedPromptLen_ = 0;
                                return 3;
                            }
                            ++pos;
                        }
                    }
                }
                continue;
            }

            const std::string visible = pieceText(token, false, piece);
            if (!visible.empty()) emit(visible.data(), static_cast<int>(visible.size()));
            ++answerTokens;
            if (answerTokens < budget && pos + 1 < ctxCap) {
                if (decode(&token, 1, static_cast<llama_pos>(pos), true) != 0) {
                    cachedTokens_.clear();
                    cachedPromptLen_ = 0;
                    return 3;
                }
            }
            ++pos;
        }
        if (inThought) closeThoughtEmit();
        return 4;
    }
};

inline int generate(const std::string& file, const std::vector<std::string>& turns, int budget,
                    const Emit& emit, const Progress& progress = {}, const NagiAdapters& adapters = {},
                    const Report& report = {}, bool thinking = false) {
    Session session;
    return session.generate(file, turns, budget, emit, progress, adapters, report, thinking, false);
}
} // namespace nagi_chat
