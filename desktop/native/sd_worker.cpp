#include "compute.h"
#include "image_options.h"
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
#include <string>
#include <thread>
#include <vector>

using namespace std;

static bool parseInt(const string& s, int& out) {
    if (s.empty()) return false;
    const char* begin = s.data();
    const char* end = begin + s.size();
    auto res = from_chars(begin, end, out);
    return res.ec == errc{} && res.ptr == end;
}

static void updateProgress(const sd_generation_progress_t* info, void*) {
    if (!info || !info->stage || strcmp(info->stage, "sampling") != 0) return;
    fprintf(stdout, "S %d %d\n", info->completed, info->total);
    fflush(stdout);
}

int main(int argc, char** argv) {
    if (argc == 2 && !std::strcmp(argv[1], "--devices")) return nagiListGpus();
    if (argc == 2 && !std::strcmp(argv[1], "--probe")) {
        return nagiProbeGpu();
    }
    nagiBinaryStdio();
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
        else if (f.key == "width") {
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
            if (endp == f.value.c_str() || *endp != '\0') return 1;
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
            if (endp == f.value.c_str() || *endp != '\0') return 5;
            picture.adapters.emplace_back(pendingLoraPath, w);
            haveLoraPath = false;
        }
    }

    if (haveInputKey || haveLoraPath || outPath.empty() || inputs.empty() || picture.prompt.empty())
        return 1;

    try {
        sd_set_log_callback([](sd_log_level_t, const char*, void*) {}, nullptr, false);
        using Option = unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
        Option model(sd_ctx_opt_create(), sd_opt_free),
            gen(sd_img_gen_opt_create(), sd_opt_free);
        auto device = nagiSelectDevice(nagiComputeMode());
        nagiReportDevice(device);
        if (!model || sd_opt_set_string(model.get(), "backend", device.backend()) ||
            sd_opt_set_string(model.get(), "params_backend", device.backend())) return 2;
        if (!picture.configure(model.get(), gen.get(), inputs)) return 2;

        unsigned threads = max(1u, min(8u, thread::hardware_concurrency()));
        if (sd_opt_set_int(model.get(), "n_threads", threads)) return 2;

        sd_ctx_t* raw = nullptr;
        if (sd_ctx_create(model.get(), &raw) != SD_STATUS_OK || !raw) return 3;
        unique_ptr<sd_ctx_t, decltype(&sd_ctx_free)> ctx(raw, sd_ctx_free);

        sd_ctx_set_progress_callback(raw, updateProgress, nullptr, nullptr);

        sd_result_t* output = nullptr;
        auto status = sd_generate_image(raw, gen.get(), &output);
        ctx.reset();
        unique_ptr<sd_result_t, decltype(&sd_result_free)> result(output, sd_result_free);
        if (status != SD_STATUS_OK || !output || !sd_result_get_image_count(output)) return 4;

        auto pixels = picture.pixels(sd_result_get_image(output, 0));
        if (pixels.size() != size_t(picture.width) * size_t(picture.height) * 3) return 4;

        if (!stbi_write_png(outPath.c_str(), picture.width, picture.height, 3, pixels.data(),
                            picture.width * 3)) {
            return 5;
        }
        return 0;
    } catch (...) {
        return 4;
    }
}
