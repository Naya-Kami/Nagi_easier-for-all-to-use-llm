#include "wifi/dispatch.h"
#include "image_generation.h"
#include <jni.h>
#include <mutex>

using namespace std;
#ifdef NAGI_EMULATOR_GLES
bool nagiStartEmulatorGemm();
#endif
static string utf8(JNIEnv* env, jbyteArray input) {
    if (!input) return {};
    string out(env->GetArrayLength(input), 0);
    if (!out.empty()) env->GetByteArrayRegion(input, 0, out.size(), (jbyte*)out.data());
    return out;
}
extern "C" JNIEXPORT jintArray JNICALL Java_jp_nagi_chat_Inference_image(
        JNIEnv* env, jobject me, jobjectArray bindings, jbyteArray text, jbyteArray negative,
        jint width, jint height, jint steps, jint seed, jint clipSkip, jfloat cfg,
        jbyteArray sampler, jbyteArray schedule, jbyteArray prediction, jbyteArray rngType,
        jbyteArray samplerRngType, jfloat flowShift, jfloat eta, jfloat distilledGuidance,
        jfloat cfgRescale, jbyteArray ztsnr, jbyteArray detectedPrediction,
        jbyteArray cache, jbyteArray weightType,
        jobjectArray paths, jfloatArray weights, jstring wifiPeers) {
    struct LogCapture {
        mutex mu;
        string lastError;
    } logs;
    struct LogGuard {
        ~LogGuard() { sd_set_log_callback(nullptr, nullptr, false); }
    } guard;
    try {
        if (!nagiSetWifiPeers(env, wifiPeers)) return nullptr;
        sd_set_log_callback(
            [](sd_log_level_t level, const char* msg, void* data) {
                if (level != SD_LOG_ERROR || !msg || !*msg || !data) return;
                auto* cap = static_cast<LogCapture*>(data);
                const string clean = nagi_image::sanitizeError(msg);
                if (clean.empty()) return;
                lock_guard<mutex> lock(cap->mu);
                cap->lastError = clean;
            },
            &logs, false);
        NagiPicture picture{width, height, steps, seed, clipSkip, cfg, utf8(env, sampler),
                            utf8(env, schedule), utf8(env, text), utf8(env, negative)};
        const string pred = utf8(env, prediction);
        picture.prediction = pred.empty() ? "auto" : pred;
        const string rng = utf8(env, rngType);
        picture.rngType = rng.empty() ? "auto" : rng;
        const string srng = utf8(env, samplerRngType);
        picture.samplerRngType = srng.empty() ? "auto" : srng;
        picture.flowShift = flowShift;
        picture.eta = eta;
        picture.distilledGuidance = distilledGuidance;
        picture.cfgRescale = cfgRescale;
        const string ztsnrVal = utf8(env, ztsnr);
        picture.ztsnr = ztsnrVal.empty() ? "auto" : ztsnrVal;
        picture.detectedPrediction = utf8(env, detectedPrediction);
        const string cacheVal = utf8(env, cache);
        picture.cache = cacheVal.empty() ? "off" : cacheVal;
        const string wtVal = utf8(env, weightType);
        picture.weightType = wtVal.empty() ? "auto" : wtVal;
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
        auto cls = env->GetObjectClass(me);
        if (!cls) return nullptr;
        auto deviceMethod = env->GetMethodID(cls, "device", "(Ljava/lang/String;)V");
        auto errorMethod = env->GetMethodID(cls, "imageError", "(Ljava/lang/String;)V");
        auto method = env->GetMethodID(cls, "progress", "(IIIII)V");
        env->DeleteLocalRef(cls);
        if (!method) {
            if (env->ExceptionCheck()) env->ExceptionClear();
            return nullptr;
        }
        auto prepare = [&](const NagiDevice& device, sd_opt_t* model) {
            nagiReportDevice(env, me, device);
            if (env->ExceptionCheck()) return false;
#ifdef NAGI_EMULATOR_GLES
            // One ggml worker keeps the GLES context on its owning thread.
            if (!device.devices[0] && !strcmp(nagiGraphMode(), "auto") && nagiStartEmulatorGemm()) {
                if (sd_opt_set_int(model, "n_threads", 1)) return false;
                // On a small canvas standard attention exposes both matrix
                // products to GLES. Keep the engine's memory policy at larger sizes.
                if (picture.aligned(width) * picture.aligned(height) <= 384 * 384 &&
                    (sd_opt_set_string(model, "flash_attn_mode", "off") ||
                     sd_opt_set_string(model, "conv_direct_mode", "off"))) return false;
            }
#else
            (void)model;
#endif
            return true;
        };
        string apiError;
        nagi_image::Result result(nullptr, sd_result_free);
        const int code = nagi_image::generate(
            picture, inputs, result, prepare,
            [&](int done, int total) {
                const auto wifi = nagi_wifi_stats();
                if (!env->ExceptionCheck()) env->CallVoidMethod(me, method, done, total, wifi.remote_mib, wifi.peers, wifi.gpu_mib);
            },
            &apiError,
            [&](const char* stage) {
                if (!deviceMethod || env->ExceptionCheck()) return;
                auto label = env->NewStringUTF(stage);
                if (!label) return;
                env->CallVoidMethod(me, deviceMethod, label);
                env->DeleteLocalRef(label);
            });
        if (env->ExceptionCheck()) return nullptr;
        if (code) {
            string detail = apiError;
            if (detail.empty()) {
                lock_guard<mutex> lock(logs.mu);
                detail = logs.lastError;
            }
            if (errorMethod && !detail.empty()) {
                auto msg = env->NewStringUTF(detail.c_str());
                if (msg) {
                    env->CallVoidMethod(me, errorMethod, msg);
                    env->DeleteLocalRef(msg);
                }
            }
            return nullptr;
        }
        auto pixels = picture.pixels(sd_result_get_image(result.get(), 0));
        if (!pixels.data) return nullptr;
        auto colors = env->NewIntArray(width * height);
        if (!colors) return nullptr;
        vector<jint> row(width);
        for (int y = 0; y < height; ++y) {
            pixels.argbRow(y, row.data());
            env->SetIntArrayRegion(colors, y * width, width, row.data());
            if (env->ExceptionCheck()) return nullptr;
        }
        return colors;
    } catch (...) {
        return nullptr;
    }
}
