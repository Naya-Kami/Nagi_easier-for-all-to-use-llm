#pragma once
#include <cmath>
#include <string>
#include <utility>
#include <vector>
using NagiAdapters = std::vector<std::pair<std::string,float>>;
#ifdef __ANDROID__
#include <jni.h>
static bool readAdapters(JNIEnv* env, jobjectArray paths, jfloatArray weights, NagiAdapters& out) {
    if (!paths || !weights) return false;
    int n = env->GetArrayLength(paths);
    if (n > 3 || n != env->GetArrayLength(weights)) return false;
    for (int i=0; i<n; i++) {
        jfloat value = 0;
        env->GetFloatArrayRegion(weights, i, 1, &value);
        if (!std::isfinite(value) || value < 0.05f || value > 2.f) return false;
        auto path = (jstring)env->GetObjectArrayElement(paths, i);
        if (!path) return false;
        auto raw = env->GetStringUTFChars(path, nullptr);
        if (!raw) return false;
        out.emplace_back(raw,value);
        env->ReleaseStringUTFChars(path,raw);
        env->DeleteLocalRef(path);
    }
    return true;
}
#endif
