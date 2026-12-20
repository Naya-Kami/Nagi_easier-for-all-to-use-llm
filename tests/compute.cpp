// Test the selection policy against the same ggml declarations as each engine.
#include "compute.h"
#include "performance.h"
#include <cassert>
#include <vector>

struct ggml_backend_device {
    enum ggml_backend_dev_type type;
    const char* name;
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
    assert(nagiPromptBatch(128, 8192) == 128);
    assert(nagiPromptBatch(600, 1023) == 128);
    assert(nagiPromptBatch(129, 4096) == 256);
    assert(nagiPromptBatch(512, 1024) == 256);
    assert(nagiPromptBatch(512, 2048) == 512);
    ggml_backend_device cpu{GGML_BACKEND_DEVICE_TYPE_CPU, "CPU"};
    ggml_backend_device integrated{GGML_BACKEND_DEVICE_TYPE_IGPU, "Vulkan0"};
    ggml_backend_device discrete{GGML_BACKEND_DEVICE_TYPE_GPU, "Vulkan1"};
    ggml_backend_device software{GGML_BACKEND_DEVICE_TYPE_GPU, "llvmpipe (LLVM)"};
    ggml_backend_device shader{GGML_BACKEND_DEVICE_TYPE_IGPU, "SwiftShader Device"};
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
}
