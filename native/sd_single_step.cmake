# stable-diffusion.cpp 25168e5 divides by (steps - 1) in the Karras and
# Exponential interpolations. A one-step job only needs the model's starting
# noise level and zero. Fix the resolved schedule (including auto selection)
# in a build-local copy so the downloaded sources remain untouched.
set(binding "${ENGINES}/sd/src/dgl/bindings/components.cpp")
set(call [=[auto sigmas      = schedule->get_sigmas(int(get_int(args, "steps")), seq_len, scheduler, engine.version(), extra.c_str());]=])
set(fixed [=[const int steps = int(get_int(args, "steps"));
        auto sigmas = steps == 1 && (scheduler == KARRAS_SCHEDULER || scheduler == EXPONENTIAL_SCHEDULER)
            ? std::vector<float>{schedule->sigma_max(), 0.f}
            : schedule->get_sigmas(steps, seq_len, scheduler, engine.version(), extra.c_str());]=])
nagi_patch_source(stable-diffusion "${binding}" nagi-sd-components.cpp "${call}" "${fixed}")
