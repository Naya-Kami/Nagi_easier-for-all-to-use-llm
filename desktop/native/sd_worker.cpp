#include "wifi/dispatch.h"
#include "image_generation.h"
#include "protocol.h"

#define STB_IMAGE_WRITE_STATIC
#define STB_IMAGE_WRITE_IMPLEMENTATION
#ifdef _WIN32
#define STBIW_WINDOWS_UTF8
#endif
#include <stb_image_write.h>

#include <algorithm>
#include <charconv>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

using namespace std;

static bool parseInt(const string& s, int& out) {
    if (s.empty()) return false;
    const char* begin = s.data();
    const char* end = begin + s.size();
    auto res = from_chars(begin, end, out);
    return res.ec == errc{} && res.ptr == end;
}

int main(int argc, char** argv) {
    nagiBinaryStdio();
    if (argc == 2 && !std::strcmp(argv[1], "--devices")) return nagiListGpus();
    if (argc == 2 && !std::strcmp(argv[1], "--probe")) {
        return nagiProbeGpu();
    }
    vector<NagiJobField> fields;
    if (!readJobFields(cin, fields)) return 1;

    NagiPicture picture{512, 512, 16, 0, 0, 7.0f, "auto", "auto", "", ""};
    NagiImageInputs inputs;
    string outPath;
    string pendingInputKey;
    string pendingLoraPath;
    bool haveInputKey = false;
    bool haveLoraPath = false;

    for (const auto& f : fields) {
        if (f.key == "out") outPath = f.value;
        else if (f.key == "prompt") picture.prompt = f.value;
        else if (f.key == "negative") picture.negative = f.value;
        else if (f.key == "sampler") picture.sampler = f.value.empty() ? "auto" : f.value;
        else if (f.key == "schedule") picture.schedule = f.value.empty() ? "auto" : f.value;
        else if (f.key == "prediction") picture.prediction = f.value.empty() ? "auto" : f.value;
        else if (f.key == "rng_type") picture.rngType = f.value.empty() ? "auto" : f.value;
        else if (f.key == "sampler_rng_type") picture.samplerRngType = f.value.empty() ? "auto" : f.value;
        else if (f.key == "cache") picture.cache = f.value.empty() ? "off" : f.value;
        else if (f.key == "weight_type") picture.weightType = f.value.empty() ? "auto" : f.value;
        else if (f.key == "flow_shift") {
            char* endp = nullptr;
            picture.flowShift = strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(picture.flowShift)) return 1;
        } else if (f.key == "eta") {
            char* endp = nullptr;
            picture.eta = strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(picture.eta)) return 1;
        } else if (f.key == "distilled_guidance") {
            char* endp = nullptr;
            picture.distilledGuidance = strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(picture.distilledGuidance)) return 1;
        } else if (f.key == "cfg_rescale") {
            char* endp = nullptr;
            picture.cfgRescale = strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(picture.cfgRescale)) return 1;
        } else if (f.key == "ztsnr") {
            picture.ztsnr = f.value.empty() ? "auto" : f.value;
        } else if (f.key == "detected_prediction") {
            picture.detectedPrediction = f.value;
        } else if (f.key == "width") {
            if (!parseInt(f.value, picture.width)) return 1;
        } else if (f.key == "height") {
            if (!parseInt(f.value, picture.height)) return 1;
        } else if (f.key == "steps") {
            if (!parseInt(f.value, picture.steps)) return 1;
        } else if (f.key == "seed") {
            if (!parseInt(f.value, picture.seed)) return 1;
        } else if (f.key == "clip_skip") {
            if (!parseInt(f.value, picture.clipSkip)) return 1;
        } else if (f.key == "cfg") {
            char* endp = nullptr;
            picture.cfg = strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(picture.cfg)) return 1;
        } else if (f.key == "input_key") {
            if (haveInputKey) return 1;
            pendingInputKey = f.value;
            haveInputKey = true;
        } else if (f.key == "input_path") {
            if (!haveInputKey) return 1;
            inputs.emplace_back(pendingInputKey, f.value);
            haveInputKey = false;
        } else if (f.key == "lora_path") {
            if (haveLoraPath) return 5;
            pendingLoraPath = f.value;
            haveLoraPath = true;
        } else if (f.key == "lora_weight") {
            if (!haveLoraPath) return 5;
            char* endp = nullptr;
            float w = strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(w)) return 5;
            picture.adapters.emplace_back(pendingLoraPath, w);
            haveLoraPath = false;
        }
    }

    if (haveInputKey || haveLoraPath || outPath.empty() || inputs.empty() || picture.prompt.empty())
        return 1;

    try {
        struct LogCapture {
            mutex mu;
            string lastError;
        } logs;
        sd_set_log_callback(
            [](sd_log_level_t level, const char* text, void* data) {
                if (level != SD_LOG_ERROR || !text || !*text || !data) return;
                auto* cap = static_cast<LogCapture*>(data);
                const string clean = nagi_image::sanitizeError(text);
                if (clean.empty()) return;
                lock_guard<mutex> lock(cap->mu);
                cap->lastError = clean;
            },
            &logs, false);
        string apiError;
        nagi_image::Result result(nullptr, sd_result_free);
        const int code = nagi_image::generate(
            picture, inputs, result,
            [](const NagiDevice& device, sd_opt_t*) {
                nagiReportDevice(device);
                return true;
            },
            [](int done, int total) {
                const auto wifi = nagi_wifi_stats();
                fprintf(stdout, "S %d %d %d %d %d\n", done, total, wifi.remote_mib, wifi.peers, wifi.gpu_mib);
                fflush(stdout);
            },
            &apiError,
            [](const char* stage) {
                fprintf(stdout, "D %s\n", stage);
                fflush(stdout);
            });
        sd_set_log_callback(nullptr, nullptr, false);
        if (code) {
            string detail = apiError;
            if (detail.empty()) {
                lock_guard<mutex> lock(logs.mu);
                detail = logs.lastError;
            }
            if (!detail.empty()) {
                fprintf(stdout, "E %s\n", detail.c_str());
                fflush(stdout);
            }
            return code;
        }
        auto pixels = picture.pixels(sd_result_get_image(result.get(), 0));
        if (!pixels.data) return 4;

        if (!stbi_write_png(outPath.c_str(), picture.width, picture.height, 3, pixels.data,
                            pixels.stride)) {
            return 5;
        }
        return 0;
    } catch (...) {
        sd_set_log_callback(nullptr, nullptr, false);
        return 4;
    }
}
