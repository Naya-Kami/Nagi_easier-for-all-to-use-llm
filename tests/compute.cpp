// Test the selection policy against the same ggml declarations as each engine.
#include "compute.h"
#include "performance.h"
#include <cassert>
#include <vector>

struct ggml_backend_device {
    enum ggml_backend_dev_type type;
    const char* name;
    size_t freeBytes = 0, totalBytes = 0;
};
static std::vector<ggml_backend_dev_t> inventory;
static int scans;
#ifdef __APPLE__
bool nagiMetalIntegrated() { return false; }
#endif
size_t ggml_backend_dev_count() { ++scans; return inventory.size(); }
ggml_backend_dev_t ggml_backend_dev_get(size_t i) { return inventory.at(i); }
enum ggml_backend_dev_type ggml_backend_dev_type(ggml_backend_dev_t d) { return d->type; }
const char* ggml_backend_dev_name(ggml_backend_dev_t d) { return d->name; }
const char* ggml_backend_dev_description(ggml_backend_dev_t d) { return d->name; }
void ggml_backend_dev_memory(ggml_backend_dev_t d, size_t* free, size_t* total) {
    *free = d->freeBytes;
    *total = d->totalBytes;
}

static void check(const char* mode, ggml_backend_dev_t expected) {
    auto choice = nagiSelectDevice(mode);
    assert(choice.devices[0] == expected && choice.devices[1] == nullptr);
    assert(!std::strcmp(choice.backend(), expected ? expected->name : "CPU"));
}

int main() {
    assert(nagiThreadCount(0, 0) == 1);
    assert(nagiThreadCount(24, 0) == 8);
    assert(nagiThreadCount(24, 16) == 16);
    assert(nagiThreadCount(8, 24) == 8);
    assert(nagiThreadCount(4096, 4096) == GGML_MAX_N_THREADS);
    assert(nagiPoolThreads(8, {}) == 8);
    assert(nagiPoolThreads(8, 16) == 1);
    assert(nagiPoolThreads(1, 0) == 1);
    assert(nagiPoolThreads(4, 17) <= 2);
    assert(nagiPromptBatch(19, 8192, true) == 19);
    assert(nagiPromptBatch(600, {}, true) == 128);
    assert(nagiPromptBatch(600, 0, true) == 32);
    assert(nagiPromptBatch(600, 255, false) == 32);
    assert(nagiPromptBatch(600, 256, true) == 64);
    assert(nagiPromptBatch(600, 511, false) == 64);
    assert(nagiPromptBatch(600, 512, false) == 128);
    assert(nagiPromptBatch(600, 1023, true) == 128);
    assert(nagiPromptBatch(1200, 8192, false) == 128);
    if (sizeof(void*) >= 8) {
        assert(nagiPromptBatch(129, 4096, true) == 129);
        assert(nagiPromptBatch(512, 1024, true) == 256);
        assert(nagiPromptBatch(1024, 2048, true) == 512);
        assert(nagiPromptBatch(1200, 4096, true) == 1024);
    } else {
        assert(nagiPromptBatch(1200, 4096, true) == 128);
    }
    assert(!nagiRemaining({}, 100));
    assert(nagiRemaining(42, 100) == 0);
    assert(nagiRemaining(2048, 1024) == 1024);
    assert(nagiMinimum(1024, {}) == 1024);
    assert(nagiMinimum(2048, 512) == 512);
    assert(!nagiMinimum({}, {}));
    assert(nagiMinimum(0, 1024) == 0);
#ifndef _WIN32
    for (const char* value : {"", "-1", "1024MB", " 2048", "18446744073709551616"}) {
        setenv("NAGI_AVAILABLE_MIB", value, 1);
        assert(!nagiLimit("NAGI_AVAILABLE_MIB"));
    }
    setenv("NAGI_AVAILABLE_MIB", "0", 1);
    assert(nagiAvailableMiB() == 0);
    setenv("NAGI_CPU_THREADS", "1", 1);
    setenv("NAGI_PERFORMANCE_THREADS", "16", 1);
    assert(nagiThreads() == 1);
#ifdef __linux__
    struct rlimit previous;
    assert(getrlimit(RLIMIT_AS, &previous) == 0);
    auto capped = previous;
    capped.rlim_cur = std::min<rlim_t>(previous.rlim_cur, 800 * nagiMiB);
    assert(setrlimit(RLIMIT_AS, &capped) == 0);
    setenv("NAGI_AVAILABLE_MIB", "8192", 1);
    const auto room = nagiAvailableMiB();
    assert(room && *room <= 800);
    assert(nagiAddressSpaceMiB().value() <= 800);
    setenv("NAGI_AVAILABLE_MIB", "128", 1);
    assert(nagiAvailableMiB().value() <= 128);
    assert(setrlimit(RLIMIT_AS, &previous) == 0);
    unsetenv("NAGI_CPU_THREADS");
    cpu_set_t allowed;
    if (sched_getaffinity(0, sizeof(allowed), &allowed) == 0)
        assert(nagiThreads() == nagiThreadCount(CPU_COUNT(&allowed), 16));
    setenv("NAGI_CPU_THREADS", "1", 1);
#endif
    unsetenv("NAGI_PERFORMANCE_THREADS");
    assert(nagiThreads() == 1);
#endif
    ggml_backend_device cpu{GGML_BACKEND_DEVICE_TYPE_CPU, "CPU"};
    ggml_backend_device integrated{GGML_BACKEND_DEVICE_TYPE_IGPU, "Vulkan0"};
    ggml_backend_device discrete{GGML_BACKEND_DEVICE_TYPE_GPU, "Vulkan1"};
    ggml_backend_device software{GGML_BACKEND_DEVICE_TYPE_GPU, "llvmpipe (LLVM)"};
    ggml_backend_device shader{GGML_BACKEND_DEVICE_TYPE_IGPU, "SwiftShader Device"};
    assert(!nagiGpuMiB(nullptr));
    assert(!nagiGpuMiB(&discrete));
    discrete.totalBytes = 2048 * nagiMiB;
    assert(nagiGpuMiB(&discrete) == 0);
    discrete.freeBytes = SIZE_MAX;
    assert(nagiGpuMiB(&discrete) == 0);
    discrete.freeBytes = 1024 * nagiMiB + 123;
    assert(nagiGpuMiB(&discrete) == 1024);
    integrated.freeBytes = 1024 * nagiMiB;
    assert(!nagiDeviceMiB({}, 128));
    assert(nagiDeviceMiB({{&integrated}, "integrated"}, 128) == 128);
    assert(nagiDeviceMiB({{&integrated}, "integrated"}, {}) == 1024);
    assert(nagiDeviceMiB({{&discrete}, "discrete"}, 128) == 1024);
    inventory = {&cpu, &integrated, &discrete};
    check("cpu", nullptr);
    assert(scans == 0);
    check("auto", &discrete);
    check("integrated", &integrated);
    check("discrete", &discrete);
    check("invalid", nullptr);
    ggml_backend_device second{GGML_BACKEND_DEVICE_TYPE_GPU, "Vulkan1"};
    ggml_backend_device other{GGML_BACKEND_DEVICE_TYPE_GPU, "Other"};
    inventory = {&other, &discrete, &integrated, &second};
    check("discrete:0:Vulkan1", &discrete);
    check("discrete:1:Vulkan1", &second);
    check("integrated:0:Vulkan0", &integrated);
    check("integrated:0:Vulkan1", nullptr);
    check("discrete:0:Missing", nullptr);
    inventory = {&discrete, &integrated};
    check("discrete:1:Vulkan1", nullptr);
    check("integrated", &integrated);
    check("auto", &discrete);
    inventory = {&cpu, &integrated};
    check("auto", &integrated);
    check("discrete", nullptr);
    inventory = {&discrete};
    check("integrated", nullptr);
    assert(!std::strcmp(nagiGpuKind(&software), "software"));
    assert(!std::strcmp(nagiGpuKind(&shader), "software"));
    inventory = {&software, &shader};
    check("auto", nullptr);
    check("discrete", nullptr);
    check("integrated", nullptr);
    inventory = {&software, &integrated};
    check("auto", &integrated);
    inventory = {&cpu};
    check("auto", nullptr);
    check("integrated", nullptr);
    check("discrete", nullptr);

    // Swap-avoidance budgets, parsers, and live guard state machine.
    assert(nagiFormatGiB(0) == "0");
    assert(nagiFormatGiB(1) == "0.001");
    assert(nagiFormatGiB(512) == "0.500");
    assert(nagiFormatGiB(1024) == "1.000");
    assert(nagiFormatGiB(2560) == "2.500");
    assert(nagiSwapReserveMiB(100) == 100);
    assert(nagiSwapReserveMiB(2560) == 256);
    assert(nagiSwapReserveMiB(8192) == 512);
    assert(nagiSwapReserveMiB(8192, 300) == 300);

    const std::string procMem =
        "MemTotal:       16384000 kB\n"
        "MemFree:         1024000 kB\n"
        "MemAvailable:    8388608 kB\n"
        "SwapTotal:       4194304 kB\n"
        "SwapFree:        4096000 kB\n"
        "VmRSS:            524288 kB\n"
        "VmSwap:            65536 kB\n";
    assert(nagiParseProcKiB(procMem, "MemAvailable:") == 8192);
    assert(nagiParseProcKiB(procMem, "VmRSS:") == 512);
    assert(nagiParseProcKiB(procMem, "VmSwap:") == 64);
    assert(!nagiParseProcKiB(procMem, "Missing:"));
    assert(!nagiParseProcKiB("MemTotal: 100 MB\n", "MemTotal:"));

    namespace fs = std::filesystem;
    const fs::path tmpRoot = fs::temp_directory_path() / ("nagi-swap-test-" + std::to_string(
#ifdef _WIN32
        GetCurrentProcessId()
#else
        getpid()
#endif
    ));
    fs::create_directories(tmpRoot / "zram0");
    fs::create_directories(tmpRoot / "zram1");
    {
        std::ofstream(tmpRoot / "zram0" / "backing_dev") << "none\n";
        std::ofstream(tmpRoot / "zram1" / "backing_dev") << "/dev/nvme0n1p3\n";
    }
    assert(!nagiLinuxHasDiskSwapText("Filename\tType\tSize\tUsed\tPriority\n", tmpRoot.string()));
    assert(!nagiLinuxHasDiskSwapText(
        "Filename\tType\tSize\tUsed\tPriority\n/dev/zram0 partition 4096 0 100\n",
        tmpRoot.string()));
    assert(nagiLinuxHasDiskSwapText(
        "Filename\tType\tSize\tUsed\tPriority\n/dev/zram1 partition 4096 0 100\n",
        tmpRoot.string()));
    assert(nagiLinuxHasDiskSwapText(
        "Filename\tType\tSize\tUsed\tPriority\n/swapfile file 8388608 0 -2\n",
        tmpRoot.string()));

#ifdef __linux__
    const fs::path cgRoot = tmpRoot / "cg";
    fs::create_directories(cgRoot / "app");
    {
        std::ofstream(cgRoot / "app" / "memory.max") << (2048ULL * nagiMiB) << "\n";
        std::ofstream(cgRoot / "app" / "memory.current") << (1024ULL * nagiMiB) << "\n";
        std::ofstream(cgRoot / "app" / "memory.stat") << "inactive_file " << (256ULL * nagiMiB) << "\n";
    }
    NagiMemorySnapshot cgSnap;
    cgSnap.availRamMiB = 8192;
    nagiLinuxApplyCgroup(cgSnap, cgRoot.string(), "0::/app\n");
    assert(cgSnap.availRamMiB == 1280);
#endif
    fs::remove_all(tmpRoot);

    NagiMemorySnapshot base;
    base.totalRamMiB = 8192;
    base.availRamMiB = 4096;
    base.processRssMiB = 100;
    base.processSwapMiB = 0;
    base.diskSwapActive = true;
    assert(nagiNoSwapRamMiB(base, {}, {}) == 4096 - 409);
    assert(nagiNoSwapRamMiB(base, 1000, {}) == 900);
    assert(nagiNoSwapRamMiB(base, 50, {}) == 0);

    // Guard: system-wide RAM dips alone never abort while worker stays in budget and unswapped.
    {
        NagiMemoryGuard g;
        g.init(base, 3500, {});
        auto ok = base;
        ok.availRamMiB = 100;
        ok.processRssMiB = 1500;
        assert(!g.evaluate(ok));
        assert(!g.evaluate(ok));
        // Exceeding this worker's explicit RAM limit trips immediately.
        auto over = ok;
        over.processRssMiB = 3600;
        assert(g.evaluate(over));
    }
    // Guard: this worker's own VmSwap growth trips when disk swap is active, not on RAM-only zram.
    {
        NagiMemoryGuard g;
        g.init(base, {}, {});
        auto noDisk = base;
        noDisk.diskSwapActive = false;
        noDisk.processSwapMiB = 128;
        assert(!g.evaluate(noDisk));
        auto swapped = base;
        swapped.availRamMiB = 400;
        swapped.processSwapMiB = 64;
        assert(g.evaluate(swapped));
    }
}
