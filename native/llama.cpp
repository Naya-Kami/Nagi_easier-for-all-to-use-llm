#include "wifi/dispatch.h"
#include "chat.h"

using namespace std;

#ifdef __ANDROID__
#include <jni.h>
#include "wifi/control.h"
extern "C" JNIEXPORT jstring JNICALL Java_jp_nagi_chat_Inference_wifi(JNIEnv* env, jclass, jstring request) {
    const char* raw = env->GetStringUTFChars(request, nullptr);
    if (!raw) return nullptr;
    try {
        string command(raw);
        env->ReleaseStringUTFChars(request, raw);
        raw = nullptr;
        return env->NewStringUTF(nagiWifiControl(command).c_str());
    } catch (...) {
        if (raw) env->ReleaseStringUTFChars(request, raw);
        return env->NewStringUTF("error");
    }
}
#include <new>
#include <stdexcept>
extern "C" JNIEXPORT jint JNICALL Java_jp_nagi_chat_Inference_chat(JNIEnv* env, jobject me,
                                                                   jstring path, jobjectArray input,
                                                                   jint budget, jobjectArray paths,
                                                                   jfloatArray weights, jstring wifiPeers) {
    try {
        if (!nagiSetWifiPeers(env, wifiPeers)) return 3;
        NagiAdapters adapters;
        if (!readAdapters(env, paths, weights, adapters)) return 5;
        auto file = env->GetStringUTFChars(path, nullptr);
        if (!file) return 3;
        string name(file);
        env->ReleaseStringUTFChars(path, file);
        vector<string> turns;
        for (int i = 0; i < env->GetArrayLength(input); i++) {
            auto raw = (jbyteArray)env->GetObjectArrayElement(input, i);
            if (!raw) return 3;
            string text(env->GetArrayLength(raw), 0);
            env->GetByteArrayRegion(raw, 0, text.size(), (jbyte*)&text[0]);
            turns.push_back(std::move(text));
            env->DeleteLocalRef(raw);
        }
        auto prefill = env->GetMethodID(env->GetObjectClass(me), "prefill", "(IIIII)V");
        auto method = env->GetMethodID(env->GetObjectClass(me), "piece", "([BI)V");
        // Java appends the supplied bytes synchronously. Keep a single JNI
        // array for the job, growing it only for unusually large pieces.
        jbyteArray buffer = nullptr;
        int capacity = 0;
        return nagi_chat::generate(
            name, turns, budget,
            [&](const char* data, int n) {
                if (n > capacity) {
                    if (buffer) env->DeleteLocalRef(buffer);
                    capacity = max(512, n);
                    buffer = env->NewByteArray(capacity);
                    if (!buffer) throw bad_alloc();
                }
                env->SetByteArrayRegion(buffer, 0, n, (const jbyte*)data);
                env->CallVoidMethod(me, method, buffer, n);
                if (env->ExceptionCheck()) throw runtime_error("reply callback failed");
            },
            [&](int done, int total) {
                const auto wifi = nagi_wifi_stats();
                env->CallVoidMethod(me, prefill, done, total, wifi.remote_mib, wifi.peers, wifi.gpu_mib);
                if (env->ExceptionCheck()) throw runtime_error("prefill callback failed");
            }, adapters,
            [&](const NagiDevice& device) {
                nagiReportDevice(env, me, device);
                if (env->ExceptionCheck()) throw runtime_error("device callback failed");
            });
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
    return nagi_chat::generate(argv[1], vector<string>(argv + 2, argv + argc), 512, [](const char* p, int n) {
        fwrite(p, 1, n, stdout);
        fflush(stdout);
    }, {}, adapters);
}
#endif
