// Host check against the pinned llama.cpp and GGUF APIs. Optionally pass a
// chat model to exercise tokenization, real context allocation and decoding.
#include "chat.h"
#include <cstdio>

static void check(bool ok, const char* what) {
    if (!ok) {
        std::fprintf(stderr, "failed: %s\n", what);
        std::exit(1);
    }
}

static void placement() {
    std::unique_ptr<gguf_context, decltype(&gguf_free)> meta(gguf_init_empty(), gguf_free);
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({4096, nullptr, true}), ggml_free);
    auto add = [&](const char* name, int floats) {
        auto* tensor = ggml_new_tensor_1d(ctx.get(), GGML_TYPE_F32, floats);
        gguf_add_tensor(meta.get(), ggml_set_name(tensor, name));
    };
    // Deliberately different block sizes, interleaved tensors, tied output.
    add("blk.0.a", 128);
    add("blk.1.a", 16);
    add("token_embd.weight", 32);
    add("blk.1.b", 8);
    check(nagiFittingLayers(meta.get(), 4096) == 0, "missing architecture");
    gguf_set_val_str(meta.get(), "general.architecture", "example");
    gguf_set_val_str(meta.get(), "example.block_count", "2");
    check(nagiFittingLayers(meta.get(), 4096) == 0, "wrong metadata type");
    gguf_set_val_u32(meta.get(), "example.block_count", 2);
    check(nagiFittingLayers(meta.get(), 127) == 0, "insufficient output space");
    check(nagiFittingLayers(meta.get(), 128) == 1, "output fits exactly");
    check(nagiFittingLayers(meta.get(), 223) == 1, "no split within a block");
    check(nagiFittingLayers(meta.get(), 224) == 2, "last block precedes first");
    check(nagiFittingLayers(meta.get(), 736) == 3, "all layers fit");
    add("output.weight", 64);
    add("per_layer_token_embd.weight", 512);
    check(nagiFittingLayers(meta.get(), 256) == 1, "untied input tables stay on CPU");
    gguf_set_val_u32(meta.get(), "example.block_count", 3);
    check(nagiFittingLayers(meta.get(), 4096) == 0, "missing block");
    gguf_set_val_u32(meta.get(), "example.block_count", 2);
    add("blk.5.a", 4);
    check(nagiFittingLayers(meta.get(), 4096) == 0, "out of range block");
    check(nagiGpuLayers("", 400, 0, {}) == -1, "unreported GPU memory");
#ifdef _WIN32
    constexpr uint64_t discreteReserve = 1024;
#else
    constexpr uint64_t discreteReserve = 768;
#endif
    check(nagiGpuLayers("", 400, 0, discreteReserve, false) == 0, "reserve GPU work space");
    check(nagiGpuLayers("", 400, 0, discreteReserve + 400, false) == -1,
          "skip extra read when model fits");
    check(nagiGpuLayers("", 400, 400, discreteReserve + 400, false) == 0, "reserve adapter memory");
    check(nagiGpuLayers("", 400, 0, 1400, false) == -1, "discrete GPU fits at 1400 MiB");
#ifndef __APPLE__
    check(nagiGpuLayers("", 400, 0, 1500, true) == 0,
          "non-Apple integrated GPU prefers CPU mmap when headroom is tight");
    check(nagiGpuLayers("", 400, 0, 2048, true) == -1,
          "non-Apple integrated GPU allows offload with ample headroom");
#endif
    check(nagiGpuRoom(4096, 4096, 3072, 48, -1) == 976, "static Vulkan heap");
    check(nagiGpuRoom(4096, 512, 3072, 48, -1) == 464, "less VRAM after upload");
    check(nagiGpuRoom(4096, 512, 8192, 48, 5) == 464, "partial upload");
    check(!nagiGpuRoom({}, {}, 4096, 0, -1), "no estimate");
    check(!nagiCanRepack(false, 1024, 512, 4096), "default keeps mmap");
    check(!nagiCanRepack(true, 512, 512, 4096), "short replies keep mmap even with boost");
    check(!nagiCanRepack(true, 1024, 512, {}), "unknown memory keeps mmap");
    check(!nagiCanRepack(true, 1024, 0, 8192), "unknown model size keeps mmap");
    check(!nagiCanRepack(true, 1024, 512, 1535), "no room for a second copy");
    check(nagiCanRepack(true, 1024, 512, 1536) == (sizeof(void*) >= 8), "repack budget");

    // Verify CPU-resident byte accounting and no-swap fit checks.
    std::unique_ptr<gguf_context, decltype(&gguf_free)> planMeta(gguf_init_empty(), gguf_free);
    std::unique_ptr<ggml_context, decltype(&ggml_free)> planCtx(
        ggml_init({4096, nullptr, true}), ggml_free);
    auto addPlan = [&](const char* name, int floats) {
        auto* tensor = ggml_new_tensor_1d(planCtx.get(), GGML_TYPE_F32, floats);
        gguf_add_tensor(planMeta.get(), ggml_set_name(tensor, name));
    };
    gguf_set_val_str(planMeta.get(), "general.architecture", "example");
    gguf_set_val_u32(planMeta.get(), "example.block_count", 2);
    addPlan("token_embd.weight", 64); // 256 B CPU-only (untied)
    addPlan("output.weight", 32);     // 128 B
    addPlan("blk.0.w", 128);          // 512 B
    addPlan("blk.1.w", 64);           // 256 B
    const auto partial = nagiPlanFittingLayers(planMeta.get(), 384); // output + blk.1 fit
    check(partial.layers == 2 && partial.knownCpuBytes && partial.cpuBytes == 256 + 512,
          "partial GPU offload tracks exact CPU-resident bytes");
    const auto all = nagiPlanFittingLayers(planMeta.get(), 4096);
    check(all.layers == 3 && all.knownCpuBytes && all.cpuBytes == 256,
          "full GPU offload leaves only untied embeddings on CPU");
    std::puts("GGUF placement, adapter and CPU memory budgets OK");
}

static void contextRetries() {
    auto cp = llama_context_default_params();
    cp.n_ctx = 2048;
    cp.n_batch = cp.n_ubatch = 1024;
    for (unsigned batch : {128, 64, 32}) {
        check(nagiReduceContextMemory(cp, true) && cp.n_batch == batch && cp.n_ubatch == batch,
              "reduce batches before touching the cache");
        check(cp.type_k == GGML_TYPE_F16 && cp.type_v == GGML_TYPE_F16, "keep regular cache");
    }
    check(!nagiReduceContextMemory(cp, false), "prefer normal CPU cache after GPU failure");
    check(nagiReduceContextMemory(cp, true) && cp.type_k == GGML_TYPE_Q8_0 && cp.type_v == GGML_TYPE_Q8_0,
          "compact cache to Q8_0 on CPU allocation failure");
    check(nagiReduceContextMemory(cp, true) && cp.type_k == GGML_TYPE_Q4_0 && cp.type_v == GGML_TYPE_Q4_0,
          "compact cache further to Q4_0 if Q8_0 still fails");
    check(cp.n_ctx == 2048 && cp.n_batch == 32 && !nagiReduceContextMemory(cp, true),
          "preserve requested length and stop after Q4_0");
    for (unsigned n : {8, 2, 1}) {
        check(nagiReduceMicrobatch(cp) && cp.n_ubatch == n && cp.n_batch == 32 && cp.n_ctx == 2048,
              "reduce physical microbatch only");
    }
    check(!nagiReduceMicrobatch(cp), "single-token fallback terminates");
    check(nagiChatContextLimit(32768, {}) == 2048, "unknown room keeps 2048 context");
    check(nagiChatContextLimit(32768, 512) == 2048, "tight room keeps 2048 context");
    check(nagiChatContextLimit(32768, 1024) == (sizeof(void*) >= 8 ? 4096 : 2048),
          "1 GiB room expands context to 4096 on 64-bit");
    check(nagiChatContextLimit(32768, 3072) == (sizeof(void*) >= 8 ? 8192 : 2048),
          "3 GiB room expands context to 8192 on 64-bit");
    check(nagiChatContextLimit(1024, 8192) == 1024, "respect model train context cap");
    check(nagiThoughtBudget(256) == 128 && nagiThoughtBudget(512) == 256 &&
          nagiThoughtBudget(1024) == 384 && nagiThoughtBudget(64) == 96,
          "thought budget bounded for small models");
    check(nagi_chat::stripThought("<think>\nstep 1\n</think>\n\n答えです") == "答えです",
          "strip Qwen3 thought block from history");
    check(nagi_chat::stripThought("<|channel>thought\nreasoning<channel|>\n回答") == "回答",
          "strip Gemma 4 thought block from history");
    check(nagi_chat::stripThought("通常の返答") == "通常の返答",
          "leave plain assistant replies intact");
    check(nagi_chat::stripThought("<think>\n途中で止まった思考").empty(),
          "drop an unclosed Qwen3 thought from history");
    check(nagi_chat::stripThought("<|channel>thought\nunfinished").empty(),
          "drop an unclosed Gemma 4 thought from history");
}

static void chat(const char* file) {
    llama_log_set([](ggml_log_level, const char*, void*) {}, nullptr);
    llama_backend_init();
    auto mp = llama_model_default_params();
    mp.n_gpu_layers = 0;
    mp.use_extra_bufts = false;
    mp.load_mode = LLAMA_LOAD_MODE_MMAP;
    std::unique_ptr<llama_model, decltype(&llama_model_free)> model(
        llama_model_load_from_file(file, mp), llama_model_free);
    check(model != nullptr, "load GGUF");
    const int limit = std::min(2048, llama_model_n_ctx_train(model.get()));
    const std::string text = "こんにちは";
    std::vector<llama_token> first, trimmed;
    check(nagi_chat::tokenize(model.get(), {text}, 256, limit, first) == 0, "short prompt");
    const std::string past(16384, 'a');
    check(nagi_chat::tokenize(model.get(), {past, "answer", text}, 256, limit, trimmed) == 0 &&
              trimmed == first, "remove a whole pair");
    check(nagi_chat::tokenize(model.get(), {past}, 256, limit, trimmed) == 2, "keep latest turn intact");

    for (unsigned budget : {256, 512, 1024}) {
        auto cp = llama_context_default_params();
        cp.n_ctx = limit;
        std::unique_ptr<llama_context, decltype(&llama_free)> ctx(
            nagiCreateContext(model.get(), cp, first.size(), budget, 8192, false), llama_free);
        check(ctx && cp.n_ctx == std::min<size_t>(limit, first.size() + budget), "preserve reply limit");
        check(llama_n_ctx(ctx.get()) >= cp.n_ctx, "allocated context covers prompt and reply");
        check(cp.n_outputs_max == 1 && cp.n_batch == std::min<size_t>(first.size(), 128) &&
                  cp.n_ubatch == cp.n_batch, "one output and bounded short batch");
    }
    std::puts("Prompt trimming, context allocation and reply limits OK");
}

static void decode(const char* file) {
    std::string text;
    for (int i = 0; i < 48; ++i) text += " a";
    int previous = -1, total = -1, pieces = 0;
    const int code = nagi_chat::generate(
        file, {text}, 3,
        [&](const char*, int n) {
            check(n > 0 && previous == total && total > 0, "prefill before reply");
            ++pieces;
        },
        [&](int done, int count) {
            check(total < 0 ? done == 0 : count == total && done - previous <= 32,
                  "memory-constrained batches");
            check(done > previous && done <= count, "monotone progress");
            previous = done;
            total = count;
        });
    check((code == 0 || code == 4) && total > 0 && previous == total && pieces <= 3,
          "streamed generation");
    std::puts("Low-memory prefill and streamed decoding OK");
}

int main(int argc, char** argv) {
    placement();
    contextRetries();
    if (argc == 2) {
#ifdef _WIN32
        _putenv_s("NAGI_COMPUTE", "cpu");
        _putenv_s("NAGI_AVAILABLE_MIB", "0");
#else
        setenv("NAGI_COMPUTE", "cpu", 1);
        setenv("NAGI_AVAILABLE_MIB", "0", 1);
#endif
        chat(argv[1]);
        decode(argv[1]);
    }
}
