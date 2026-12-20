#include "compute.h"
#include <llama.h>
#include "adapters.h"

#include <algorithm>
#include <cstring>
#include <functional>
#include <memory>
#include <string>
#include <thread>
#include <vector>
using namespace std;

static int generate(const string& file, const vector<string>& turns, int budget,
                    function<void(const char*, int)> emit, function<void(int, int)> progress = {},
                    const NagiAdapters& adapters = {}, NagiDevice device = {}) {
    llama_log_set([](ggml_log_level, const char*, void*) {}, nullptr);
    llama_backend_init();
    auto mp = llama_model_default_params();
    mp.devices = device.devices;
    mp.n_gpu_layers = device.devices[0] ? -1 : 0;
    mp.load_mode = LLAMA_LOAD_MODE_MMAP;
    unique_ptr<llama_model, decltype(&llama_model_free)> model(
        llama_model_load_from_file(file.c_str(), mp), llama_model_free);
    if (!model) return 1;
    auto* vocab = llama_model_get_vocab(model.get());
    auto cp = llama_context_default_params();
    cp.n_ctx = min(2048, llama_model_n_ctx_train(model.get()));
    cp.n_batch = 128;
    cp.n_ubatch = 128;
    cp.n_threads = cp.n_threads_batch = max(1u, min(4u, thread::hardware_concurrency()));
    if (cp.n_ctx < 256 || turns.empty()) return 1;
    const char* tmpl = llama_model_chat_template(model.get(), nullptr);
    string arch(128, 0);
    llama_model_meta_val_str(model.get(), "general.architecture", &arch[0], arch.size());
    bool qwen3 = strncmp(arch.c_str(), "qwen3", 5) == 0;
    const char* system =
        "あなたはNagiというアシスタントです。原則として自然で簡潔な日本語で答えてください。分からないこ"
        "とは分からないと伝えてください。";
    vector<llama_token> tokens;
    // Trim whole past turns, never split a user message or a chat template.
    for (size_t first = 0; first < turns.size(); first += 2) {
        vector<llama_chat_message> chat;
        if (qwen3) chat.push_back({"system", system});
        for (size_t i = first; i < turns.size(); ++i)
            chat.push_back({i % 2 ? "assistant" : "user", turns[i].c_str()});
        vector<char> buf(4096);
        auto format = [&](const char* t) {
            int n =
                llama_chat_apply_template(t, chat.data(), chat.size(), true, buf.data(), buf.size());
            if (n >= (int)buf.size()) {
                buf.resize(n + 1);
                n = llama_chat_apply_template(t, chat.data(), chat.size(), true, buf.data(),
                                              buf.size());
            }
            return n;
        };
        string prompt;
        if (strcmp(arch.c_str(), "gemma4") == 0) {
            // Gemma 4 IT uses different turn boundaries from Gemma 1–3.
            // The tokenizer adds BOS. Disable the optional thought channel.
            for (size_t i = first; i < turns.size(); ++i) {
                prompt += i % 2 ? "<|turn>model\n" : "<|turn>user\n";
                prompt += turns[i] + "<turn|>\n";
            }
            prompt += "<|turn>model\n<|channel>thought\n<channel|>";
        } else {
            int len = format(tmpl);
            if (len < 0) len = format("chatml");
            if (len < 0) return 1;
            prompt.assign(buf.data(), len);
        }
        if (qwen3) prompt += "<think>\n\n</think>\n\n";
        // Limit work on very long inputs before running the vocabulary regexes.
        if (prompt.size() > 16384) {
            if (first + 2 < turns.size()) continue;
            return 2;
        }
        auto count = -llama_tokenize(vocab, prompt.data(), prompt.size(), nullptr, 0, true, true);
        if (count <= 0) return 1;
        if (count + min(budget, 512) > (int)cp.n_ctx && first + 2 < turns.size()) continue;
        if (count + 64 > (int)cp.n_ctx) return 2;
        tokens.resize(count);
        if (llama_tokenize(vocab, prompt.data(), prompt.size(), tokens.data(), count, true, true) !=
            count)
            return 1;
        break;
    }
    unique_ptr<llama_context, decltype(&llama_free)> ctx(llama_init_from_model(model.get(), cp),
                                                         llama_free);
    if (!ctx) return 3;
    // Adapter lifetime belongs to the model. A failed attachment must never
    // silently fall through to an unadapted reply.
    vector<llama_adapter_lora*> loaded;
    vector<float> scales;
    for (const auto& a : adapters) {
        auto* lora = llama_adapter_lora_init(model.get(), a.first.c_str());
        if (!lora) return 5;
        loaded.push_back(lora);
        scales.push_back(a.second);
    }
    if (!loaded.empty() && llama_set_adapters_lora(ctx.get(), loaded.data(), loaded.size(), scales.data()) != 0) return 5;
    if (progress) progress(0, tokens.size());
    for (size_t i = 0; i < tokens.size(); i += cp.n_batch) {
        auto b = llama_batch_get_one(tokens.data() + i, min<size_t>(cp.n_batch, tokens.size() - i));
        if (llama_decode(ctx.get(), b)) return 3;
        if (progress) progress(min(tokens.size(), i + cp.n_batch), tokens.size());
    }
    unique_ptr<llama_sampler, decltype(&llama_sampler_free)> sampler(
        llama_sampler_chain_init(llama_sampler_chain_default_params()), llama_sampler_free);
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 64, 1.08f, 0, 0));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_k(20));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_p(0.8f, 1));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_temp(0.35f));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_dist(LLAMA_DEFAULT_SEED));
    vector<char> piece(512);
    for (int i = 0; i < budget && tokens.size() + i < cp.n_ctx; ++i) {
        auto token = llama_sampler_sample(sampler.get(), ctx.get(), -1);
        if (llama_vocab_is_eog(vocab, token)) return 0;
        int n = llama_token_to_piece(vocab, token, piece.data(), piece.size(), 0, false);
        if (n < 0) {
            piece.resize(-n);
            n = llama_token_to_piece(vocab, token, piece.data(), piece.size(), 0, false);
        }
        if (n > 0) emit(piece.data(), n);
        if (llama_decode(ctx.get(), llama_batch_get_one(&token, 1))) return 3;
    }
    return 4;
}

#ifdef __ANDROID__
#include <jni.h>
extern "C" JNIEXPORT jint JNICALL Java_jp_nagi_chat_Inference_chat(JNIEnv* env, jobject me,
                                                                   jstring path, jobjectArray input,
                                                                   jint budget, jobjectArray paths,
                                                                   jfloatArray weights) {
    try {
        NagiAdapters adapters;
        if (!readAdapters(env, paths, weights, adapters)) return 5;
        auto file = env->GetStringUTFChars(path, nullptr);
        string name(file);
        env->ReleaseStringUTFChars(path, file);
        vector<string> turns;
        for (int i = 0; i < env->GetArrayLength(input); i++) {
            auto raw = (jbyteArray)env->GetObjectArrayElement(input, i);
            string text(env->GetArrayLength(raw), 0);
            env->GetByteArrayRegion(raw, 0, text.size(), (jbyte*)&text[0]);
            turns.push_back(std::move(text));
            env->DeleteLocalRef(raw);
        }
        auto prefill = env->GetMethodID(env->GetObjectClass(me), "prefill", "(II)V");
        auto method = env->GetMethodID(env->GetObjectClass(me), "piece", "([B)V");
        auto device = nagiSelectDevice(nagiComputeMode());
        nagiReportDevice(env, me, device);
        return generate(
            name, turns, budget,
            [&](const char* data, int n) {
                auto b = env->NewByteArray(n);
                env->SetByteArrayRegion(b, 0, n, (const jbyte*)data);
                env->CallVoidMethod(me, method, b);
                env->DeleteLocalRef(b);
            },
            [&](int done, int total) { env->CallVoidMethod(me, prefill, done, total); }, adapters, device);
    } catch (...) {
        return 3;
    }
}
#else
#include <cstdio>
int main(int argc, char** argv) {
    if (argc < 3) return 1;
    NagiAdapters adapters;
    if (const char* file = std::getenv("NAGI_TEST_LORA")) adapters.emplace_back(file, .8f);
    return generate(argv[1], vector<string>(argv + 2, argv + argc), 512, [](const char* p, int n) {
        fwrite(p, 1, n, stdout);
        fflush(stdout);
    }, {}, adapters);
}
#endif
