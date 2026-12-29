# stable-diffusion.cpp 25168e5 divides by (steps - 1) in the Karras and
# Exponential interpolations, underflows (steps - 2) in GITS, has a broken
# else-if fallthrough for SD 2.x in AYSScheduler (empty vector -> crash),
# and returns all-zero sigmas when AYS is used on non-SD1/SDXL/SVD models.
set(binding "${ENGINES}/sd/src/dgl/bindings/components.cpp")
set(call [=[auto sigmas      = schedule->get_sigmas(int(get_int(args, "steps")), seq_len, scheduler, engine.version(), extra.c_str());]=])
set(fixed [=[const int steps = int(get_int(args, "steps"));
        auto resolved_scheduler = scheduler;
        auto resolved_version   = engine.version();
        if (resolved_scheduler == AYS_SCHEDULER) {
            if (sd_version_is_sd2(resolved_version)) {
                resolved_version = VERSION_SD1;
            } else if (!sd_version_is_sd1(resolved_version) &&
                       !sd_version_is_sdxl(resolved_version) &&
                       resolved_version != VERSION_SVD) {
                resolved_scheduler = DISCRETE_SCHEDULER;
            }
        }
        auto sigmas = steps == 1 && (resolved_scheduler == KARRAS_SCHEDULER ||
                                     resolved_scheduler == EXPONENTIAL_SCHEDULER ||
                                     resolved_scheduler == GITS_SCHEDULER ||
                                     resolved_scheduler == AYS_SCHEDULER)
            ? std::vector<float>{schedule->sigma_max(), 0.f}
            : schedule->get_sigmas(steps, seq_len, resolved_scheduler, resolved_version, extra.c_str());]=])
nagi_patch_source(stable-diffusion "${binding}" nagi-sd-components.cpp "${call}" "${fixed}")
