#import <Metal/Metal.h>

// Both pinned ggml Metal backends use MTLCreateSystemDefaultDevice and
// report it as GPU regardless of whether the device shares system memory.
bool nagiMetalIntegrated() {
    @autoreleasepool {
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        if (!device) return false;
        if (@available(macOS 10.15, *)) return device.hasUnifiedMemory;
        return device.lowPower;
    }
}
