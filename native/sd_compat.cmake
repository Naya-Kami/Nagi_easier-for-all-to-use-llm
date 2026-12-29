# Compatibility patches for community checkpoints in stable-diffusion.cpp.
# Applied to build-local copies so the downloaded engine sources stay untouched.
# 1. Ignore quantized/non-strict alphas_cumprod (e.g. BF16/FP16 checkpoints such as
#    Hassaku XL v3.4 where alphas_cumprod[0] rounds to 1.0 -> sigma=0 -> log(0)=-inf -> NaN).
# 2. Auto-detect ztsnr checkpoints as v-prediction (including split models with
#    model.diffusion_model. prefix and SD 1.5 checkpoints) and apply a strictly
#    monotonic Zero-Terminal-SNR schedule when ztsnr is present.
# 3. Accept BOOL (mapped to I8 so marker tensors stay visible) and skip metadata
#    tensors of type I16/U16/U32/U64 in safetensors_io.cpp, matching src/tensors.rs.

set(sd_dit_src "${ENGINES}/sd/src/dgl/models/dit.cpp")
nagi_patch_source(stable-diffusion "${sd_dit_src}" nagi-sd-dit.cpp
[=[        for (float alpha : loaded_alphas) {
            if (!std::isfinite(alpha) || alpha <= 0.0f || alpha > 1.0f) {
                LOG_WARN("ignore invalid alphas_cumprod from model file");
                return;
            }
        }]=]
[=[        for (size_t i = 0; i < loaded_alphas.size(); ++i) {
            const float alpha = loaded_alphas[i];
            if (!std::isfinite(alpha) || alpha <= 0.0f || alpha >= 1.0f ||
                (i > 0 && alpha >= loaded_alphas[i - 1])) {
                LOG_WARN("ignore non-strict or quantized alphas_cumprod from model file");
                return;
            }
        }]=])

set(sd_param_src "${ENGINES}/sd/src/dgl/models/denoising_parameterization.cpp")
nagi_patch_source(stable-diffusion "${sd_param_src}" nagi-sd-denoising-parameterization.cpp
[=[        } else {
            calculate_alphas_cumprod(alphas_cumprod.data());
        }
        for (int i = 0; i < TIMESTEPS; i++) {]=]
[=[        } else {
            calculate_alphas_cumprod(alphas_cumprod.data());
        }
        const bool has_ztsnr = tensors.count("ztsnr") || tensors.count("model.diffusion_model.ztsnr");
        if (has_ztsnr && alphas_cumprod.back() > 1e-4f) {
            const float sqrt_0   = std::sqrt(alphas_cumprod.front());
            const float sqrt_T   = std::sqrt(alphas_cumprod.back());
            const float sqrt_min = 1e-3f; // sigma_max ~= 1000, strictly monotonic and finite
            if (sqrt_0 > sqrt_T && sqrt_0 > sqrt_min) {
                const float scale = (sqrt_0 - sqrt_min) / (sqrt_0 - sqrt_T);
                for (int i = 0; i < TIMESTEPS; ++i) {
                    const float s     = sqrt_min + (std::sqrt(alphas_cumprod[i]) - sqrt_T) * scale;
                    alphas_cumprod[i] = s * s;
                }
                LOG_INFO("applying zero-terminal-SNR schedule (ztsnr)");
            }
        }
        for (int i = 0; i < TIMESTEPS; i++) {]=])

set(sd_integ_src "${ENGINES}/sd/src/model/integrations/sd.cpp")
nagi_patch_source(stable-diffusion "${sd_integ_src}" nagi-sd-integrations-sd.cpp
[=[static prediction_t detect_sdxl_prediction(const String2TensorStorage& weights) {
    if (weights.count("edm_vpred.sigma_max"))
        return EDM_V_PRED;
    return weights.count("v_pred") ? V_PRED : EPS_PRED;
}]=]
[=[static prediction_t detect_sdxl_prediction(const String2TensorStorage& weights) {
    if (weights.count("edm_vpred.sigma_max") || weights.count("model.diffusion_model.edm_vpred.sigma_max"))
        return EDM_V_PRED;
    return (weights.count("v_pred") || weights.count("model.diffusion_model.v_pred") ||
            weights.count("ztsnr") || weights.count("model.diffusion_model.ztsnr"))
               ? V_PRED
               : EPS_PRED;
}]=])

set(sd_integ_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-integrations-sd.cpp")
if(EXISTS "${sd_integ_copy}")
  file(READ "${sd_integ_copy}" sd_integ_body)
  set(sd1_orig [=[            definition.version  = VERSION_SD1;
            definition.geometry = {8, 4, 3};
            definition.name     = "SD 1.x";
            definition.id       = "sd1";

            definition.sampling                       = {EPS_PRED, INFINITY};
            definition.sampling.default_sample_method = EULER_A_SAMPLE_METHOD;
            definition.sampling.default_scheduler     = DISCRETE_SCHEDULER;
            definition.build                          = build_sd;]=])
  set(sd1_new [=[            definition.version  = VERSION_SD1;
            definition.geometry = {8, 4, 3};
            definition.name     = "SD 1.x";
            definition.id       = "sd1";

            definition.sampling                         = {EPS_PRED, INFINITY};
            definition.sampling.default_sample_method   = EULER_A_SAMPLE_METHOD;
            definition.sampling.default_scheduler       = DISCRETE_SCHEDULER;
            definition.sampling.prediction_from_weights = detect_sdxl_prediction;
            definition.build                            = build_sd;]=])
  string(REPLACE "${sd1_orig}" "${sd1_new}" sd_integ_body2 "${sd_integ_body}")
  if(sd_integ_body2 STREQUAL sd_integ_body)
    message(FATAL_ERROR "Unknown integrations/sd.cpp VERSION_SD1 block. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_integ_copy}" CONTENT "${sd_integ_body2}" @ONLY)
  endif()
endif()

set(sd_st_src "${ENGINES}/sd/src/model_io/safetensors_io.cpp")
nagi_patch_source(stable-diffusion "${sd_st_src}" nagi-sd-safetensors-io.cpp
[=[    } else if (dtype == "I8") {
        ttype = GGML_TYPE_I8;
    }]=]
[=[    } else if (dtype == "I8" || dtype == "BOOL") {
        ttype = GGML_TYPE_I8;
    }]=])

set(sd_st_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-safetensors-io.cpp")
if(EXISTS "${sd_st_copy}")
  file(READ "${sd_st_copy}" sd_st_body)
  set(sd_st_u8_orig [=[        if (dtype == "U8") {
            uint64_t bytes = 1;]=])
  set(sd_st_u8_new [=[        if (dtype == "U8" || dtype == "I16" || dtype == "U16" || dtype == "U32" || dtype == "U64") {
            uint64_t bytes = (dtype == "U8") ? 1 : (dtype == "I16" || dtype == "U16") ? 2 : (dtype == "U32") ? 4 : 8;]=])
  string(REPLACE "${sd_st_u8_orig}" "${sd_st_u8_new}" sd_st_body2 "${sd_st_body}")
  if(sd_st_body2 STREQUAL sd_st_body)
    message(FATAL_ERROR "Unknown safetensors_io.cpp U8 skip block. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_st_copy}" CONTENT "${sd_st_body2}" @ONLY)
  endif()
endif()

# 4. Auto-dispatch EasyCache (DiT) and UCache (UNet) to the matching family so
#    Nagi's "fast" cache setting accelerates SD1.5/SD2/SDXL as well as FLUX/SD3/Z-Image/Qwen-Image.
set(sd_cache_src "${ENGINES}/sd/src/runtime/sample-cache.cpp")
nagi_patch_source(stable-diffusion "${sd_cache_src}" nagi-sd-sample-cache.cpp
[=[        switch (cache_params->mode) {
            case SD_CACHE_EASYCACHE:
                init_easycache_runtime(runtime, version, *cache_params, denoiser);
                break;
            case SD_CACHE_UCACHE:
                init_ucache_runtime(runtime, version, *cache_params, denoiser, sigmas);
                break;]=]
[=[        switch (cache_params->mode) {
            case SD_CACHE_EASYCACHE:
                if (sd_version_is_unet(version)) {
                    sd::CacheConfig ucache_params = *cache_params;
                    ucache_params.mode            = SD_CACHE_UCACHE;
                    init_ucache_runtime(runtime, version, ucache_params, denoiser, sigmas);
                } else {
                    init_easycache_runtime(runtime, version, *cache_params, denoiser);
                }
                break;
            case SD_CACHE_UCACHE:
                if (sd_version_is_dit(version)) {
                    sd::CacheConfig easy_params = *cache_params;
                    easy_params.mode            = SD_CACHE_EASYCACHE;
                    init_easycache_runtime(runtime, version, easy_params, denoiser);
                } else {
                    init_ucache_runtime(runtime, version, *cache_params, denoiser, sigmas);
                }
                break;]=])
