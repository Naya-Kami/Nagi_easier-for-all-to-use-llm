#include "compute.h"
#include <jni.h>
#include "image_options.h"

using namespace std;
#ifdef NAGI_EMULATOR_GLES
bool nagiStartEmulatorGemm();
#endif
struct Progress {
    JavaVM* vm;
    jobject receiver;
    jmethodID method;
};
static void update(const sd_generation_progress_t* info, void* data) {
    if (!info || !info->stage || strcmp(info->stage, "sampling") != 0) return;
    auto p = static_cast<Progress*>(data);
    JNIEnv* env = nullptr;
    bool attach = p->vm->GetEnv((void**)&env, JNI_VERSION_1_6) != JNI_OK;
    if (attach && p->vm->AttachCurrentThread(&env, nullptr) != JNI_OK) return;
    env->CallVoidMethod(p->receiver, p->method, (jint)info->completed, (jint)info->total);
    if (attach) p->vm->DetachCurrentThread();
}
static string utf8(JNIEnv* env, jbyteArray input) {
    string out(env->GetArrayLength(input), 0);
    if (!out.empty()) env->GetByteArrayRegion(input, 0, out.size(), (jbyte*)out.data());
    return out;
}
extern "C" JNIEXPORT jbyteArray JNICALL Java_jp_nagi_chat_Inference_image(
        JNIEnv* env, jobject me, jobjectArray bindings, jbyteArray text, jbyteArray negative,
        jint width, jint height, jint steps, jint seed, jint clipSkip, jfloat cfg,
        jbyteArray sampler, jbyteArray schedule, jobjectArray paths, jfloatArray weights) {
    try {
        sd_set_log_callback([](sd_log_level_t, const char*, void*) {}, nullptr, false);
        using Option = unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        NagiPicture picture{width, height, steps, seed, clipSkip, cfg, utf8(env, sampler),
                            utf8(env, schedule), utf8(env, text), utf8(env, negative)};
        if (!readAdapters(env, paths, weights, picture.adapters)) return nullptr;
        if (!bindings) return nullptr;
        const auto count = env->GetArrayLength(bindings);
        if (count < 2 || count % 2 || count > 32) return nullptr;
        NagiImageInputs inputs;
        for (int i = 0; i < count; ++i) {
            auto item = (jstring)env->GetObjectArrayElement(bindings, i);
            if (!item) return nullptr;
            auto raw = env->GetStringUTFChars(item, nullptr);
            if (!raw) return nullptr;
            if (i % 2) inputs.back().second = raw;
            else inputs.emplace_back(raw, "");
            env->ReleaseStringUTFChars(item, raw);
            env->DeleteLocalRef(item);
        }
        auto device = nagiSelectDevice(nagiComputeMode());
        nagiReportDevice(env, me, device);
        if (!model || sd_opt_set_string(model.get(), "backend", device.backend()) ||
            sd_opt_set_string(model.get(), "params_backend", device.backend())) return nullptr;
        if (!picture.configure(model.get(), gen.get(), inputs)) return nullptr;
#ifdef NAGI_EMULATOR_GLES
        // One ggml worker keeps the GLES context on its owning thread.
        if (!device.devices[0] && !strcmp(nagiComputeMode(), "auto") && nagiStartEmulatorGemm()) {
            if (sd_opt_set_int(model.get(), "n_threads", 1)) return nullptr;
            // On a small canvas standard attention exposes both matrix
            // products to GLES. Keep the engine's memory policy at larger sizes.
            if (picture.aligned(width) * picture.aligned(height) <= 384 * 384 &&
                (sd_opt_set_string(model.get(), "flash_attn_mode", "off") ||
                 sd_opt_set_string(model.get(), "conv_direct_mode", "off"))) return nullptr;
        }
#endif
        sd_ctx_t* raw = nullptr;
        if (sd_ctx_create(model.get(), &raw) != SD_STATUS_OK || !raw) return nullptr;
        unique_ptr<sd_ctx_t, decltype(&sd_ctx_free)> ctx(raw, sd_ctx_free);
        Progress p;
        env->GetJavaVM(&p.vm);
        p.method = env->GetMethodID(env->GetObjectClass(me), "progress", "(II)V");
        p.receiver = env->NewGlobalRef(me);
        sd_ctx_set_progress_callback(raw, update, &p, nullptr);
        sd_result_t* output = nullptr;
        auto status = sd_generate_image(raw, gen.get(), &output);
        ctx.reset();
        env->DeleteGlobalRef(p.receiver);
        unique_ptr<sd_result_t, decltype(&sd_result_free)> result(output, sd_result_free);
        if (status || !output || !sd_result_get_image_count(output)) return nullptr;
        auto pixels = picture.pixels(sd_result_get_image(output, 0));
        if (pixels.empty()) return nullptr;
        auto bytes = env->NewByteArray(pixels.size());
        if (bytes) env->SetByteArrayRegion(bytes, 0, pixels.size(), (const jbyte*)pixels.data());
        return bytes;
    } catch (...) {
        return nullptr;
    }
}
