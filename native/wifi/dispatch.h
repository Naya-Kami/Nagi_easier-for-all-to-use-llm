#pragma once
#include <stddef.h>
#include <stdbool.h>
#ifdef __cplusplus
extern "C" {
#endif
struct ggml_tensor;
bool nagi_wifi_enabled(void);
typedef struct { int remote_mib, peers, gpu_mib; } NagiWifiStats;
NagiWifiStats nagi_wifi_stats(void);
bool nagi_wifi_compute(struct ggml_tensor *dst, unsigned threads);
// The loader object stays unique even after a trimmed address is reused.
void nagi_wifi_map(const void *owner, void *ptr, size_t size);
void nagi_wifi_trim(const void *owner, void *ptr, size_t size);
void nagi_wifi_unmap(const void *owner);
#ifdef __cplusplus
}
#endif
