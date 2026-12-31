#include "wifi/dispatch.h"
#include "chat.h"
#include "wifi/control.h"
#include "protocol.h"
#include <charconv>
#include <cmath>

using namespace std;

static int runChatJob(nagi_chat::Session& session, const vector<NagiJobField>& fields, bool resident) {
    string modelPath;
    int budget = 512;
    bool thinking = false;
    vector<string> turns;
    NagiAdapters adapters;
    string pendingLora;
    bool havePendingLora = false;
    for (const auto& f : fields) {
        if (f.key == "model") modelPath = f.value;
        else if (f.key == "budget") {
            int parsed = 512;
            const char* begin = f.value.data();
            const char* end = begin + f.value.size();
            auto res = std::from_chars(begin, end, parsed);
            if (res.ec == std::errc{} && res.ptr == end &&
                (parsed == 256 || parsed == 512 || parsed == 1024))
                budget = parsed;
        } else if (f.key == "thinking") {
            thinking = (f.value == "1" || f.value == "true");
        } else if (f.key == "turn") turns.push_back(f.value);
        else if (f.key == "lora_path") {
            if (havePendingLora) return 5;
            pendingLora = f.value;
            havePendingLora = true;
        } else if (f.key == "lora_weight") {
            if (!havePendingLora) return 5;
            char* endp = nullptr;
            float w = std::strtof(f.value.c_str(), &endp);
            if (endp == f.value.c_str() || *endp != '\0' || !std::isfinite(w) || w < 0.05f || w > 2.0f) return 5;
            adapters.emplace_back(pendingLora, w);
            havePendingLora = false;
        }
    }
    if (havePendingLora || modelPath.empty() || turns.empty()) return 1;
    try {
        return session.generate(
            modelPath, turns, budget,
            [](const char* data, int n) {
                fprintf(stdout, "T %d\n", n);
                fwrite(data, 1, static_cast<size_t>(n), stdout);
                fflush(stdout);
            },
            [](int done, int total) {
                const auto wifi = nagi_wifi_stats();
                fprintf(stdout, "P %d %d %d %d %d\n", done, total, wifi.remote_mib, wifi.peers, wifi.gpu_mib);
                fflush(stdout);
            },
            adapters, nagiReportDevice, thinking, resident);
    } catch (...) {
        session.reset();
        return 3;
    }
}

int main(int argc, char** argv) {
    nagiBinaryStdio();
    if (argc == 2 && !std::strcmp(argv[1], "--devices")) return nagiListGpus();
    if (argc == 2 && !std::strcmp(argv[1], "--probe")) {
        return nagiProbeGpu();
    }
    if (argc == 2 && !std::strcmp(argv[1], "--wifi")) {
        string line;
        while (getline(cin, line)) cout << nagiWifiControl(line) << endl;
        nagiWifiControl("stop");
        nagiWifiControl("clear");
        return 0;
    }
    if (argc == 2 && !std::strcmp(argv[1], "--serve")) {
        nagi_chat::Session session;
        for (;;) {
            vector<NagiJobField> fields;
            if (!readJobFields(cin, fields)) break;
            const int code = runChatJob(session, fields, true);
            fprintf(stdout, "R %d\n", code);
            fflush(stdout);
        }
        return 0;
    }
    vector<NagiJobField> fields;
    if (!readJobFields(cin, fields)) return 1;
    nagi_chat::Session session;
    return runChatJob(session, fields, false);
}
