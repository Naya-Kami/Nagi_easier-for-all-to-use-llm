# Compatibility patches for community checkpoints in stable-diffusion.cpp.
# Applied to build-local copies so the downloaded engine sources stay untouched.
# 1. Ignore quantized/non-strict alphas_cumprod (e.g. BF16/FP16 checkpoints such as
#    Hassaku XL v3.4 where alphas_cumprod[0] rounds to 1.0 -> sigma=0 -> log(0)=-inf -> NaN),
#    while accepting pure Zero-Terminal-SNR schedules whose final entry is 0.0f.
# 2. Auto-detect v_pred / ztsnr / edm_v checkpoints regardless of key prefix
#    (bare, model.diffusion_model., diffusion_model., unet., etc.), support
#    manual ztsnr=1/0 via model_args, and keep sigmas strictly finite.
# 3. Accept BOOL (mapped to I8) and preserve v_pred/ztsnr/edm_v marker tensors
#    even when stored as U8/I16/U16/U32/U64 in safetensors_io.cpp.
# 4. Adapt Karras / Exponential / AYS sigma schedules when ZTSNR sigma_max > 100
#    so step 0 starts at pure noise (t=999) without starving low-sigma detail steps,
#    and implement RescaleCFG (cfg_rescale) via sample.args.

set(sd_dit_src "${ENGINES}/sd/src/dgl/models/dit.cpp")
nagi_patch_source(stable-diffusion "${sd_dit_src}" nagi-sd-dit.cpp
[=[        for (float alpha : loaded_alphas) {
            if (!std::isfinite(alpha) || alpha <= 0.0f || alpha > 1.0f) {
                LOG_WARN("ignore invalid alphas_cumprod from model file");
                return;
            }
        }]=]
[=[        for (size_t i = 0; i < loaded_alphas.size(); ++i) {
            const float alpha   = loaded_alphas[i];
            const bool terminal = (i + 1 == loaded_alphas.size());
            if (!std::isfinite(alpha) || alpha >= 1.0f ||
                (terminal ? (alpha < 0.0f) : (alpha <= 0.0f)) ||
                (i > 0 && alpha >= loaded_alphas[i - 1])) {
                LOG_WARN("ignore non-strict or quantized alphas_cumprod from model file");
                return;
            }
        }]=])

set(sd_dit_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-dit.cpp")
if(EXISTS "${sd_dit_copy}")
  file(READ "${sd_dit_copy}" sd_dit_body)
  string(REPLACE "namespace sd::dgl::models {"
    "extern thread_local int nagi_ztsnr_override;\n\nnamespace sd::dgl::models {"
    sd_dit_body "${sd_dit_body}")
  set(sd_dit_param_orig [=[        if (found == parameterizations_.end()) {
            auto value = std::make_shared<const DenoisingParameterization>(version(), prediction, model_weights->loader().get_tensor_storage_map(), file_alphas_cumprod);
            found      = parameterizations_.emplace(prediction, std::move(value)).first;
        }]=])
  set(sd_dit_param_new [=[        if (found == parameterizations_.end()) {
            struct NagiZtsnrGuard {
                int prev;
                explicit NagiZtsnrGuard(int next) : prev(::nagi_ztsnr_override) { ::nagi_ztsnr_override = next; }
                ~NagiZtsnrGuard() { ::nagi_ztsnr_override = prev; }
            };
            int ztsnr_mode = 0;
            const auto build_ctx = runtime_.model_build_context();
            if (!build_ctx.params.model_args.empty()) {
                for (const auto& [k, v] : parse_key_value_args(build_ctx.params.model_args.c_str(), "model arg")) {
                    if (k == "ztsnr") {
                        bool parsed = false;
                        if (parse_strict_bool(v, parsed))
                            ztsnr_mode = parsed ? 1 : -1;
                    }
                }
            }
            NagiZtsnrGuard ztsnr_guard(ztsnr_mode);
            auto value = std::make_shared<const DenoisingParameterization>(version(), prediction, model_weights->loader().get_tensor_storage_map(), file_alphas_cumprod);
            found      = parameterizations_.emplace(prediction, std::move(value)).first;
        }]=])
  string(REPLACE "${sd_dit_param_orig}" "${sd_dit_param_new}" sd_dit_body2 "${sd_dit_body}")
  if(sd_dit_body2 STREQUAL sd_dit_body)
    message(FATAL_ERROR "Unknown dit.cpp make_parameterization block. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_dit_copy}" CONTENT "${sd_dit_body2}" @ONLY)
  endif()
endif()

set(sd_param_src "${ENGINES}/sd/src/dgl/models/denoising_parameterization.cpp")
nagi_patch_source(stable-diffusion "${sd_param_src}" nagi-sd-denoising-parameterization.cpp
[=[        } else {
            calculate_alphas_cumprod(alphas_cumprod.data());
        }
        for (int i = 0; i < TIMESTEPS; i++) {
            comp_vis_denoiser->sigmas[i]     = std::sqrt((1 - alphas_cumprod[i]) / alphas_cumprod[i]);
            comp_vis_denoiser->log_sigmas[i] = std::log(comp_vis_denoiser->sigmas[i]);
        }]=]
[=[        } else {
            calculate_alphas_cumprod(alphas_cumprod.data());
        }
        static auto nagi_has_key_suffix = [](const String2TensorStorage& map, const char* suffix) {
            const size_t sl = std::strlen(suffix);
            for (const auto& kv : map) {
                const auto& k = kv.first;
                if (k == suffix || (k.size() > sl && k[k.size() - sl - 1] == '.' &&
                                    k.compare(k.size() - sl, sl, suffix) == 0))
                    return true;
            }
            return false;
        };
        const bool has_ztsnr_key    = nagi_has_key_suffix(tensors, "ztsnr");
        const bool file_is_ztsnr    = file_alphas.size() == TIMESTEPS && file_alphas.back() <= 1e-6f;
        const bool use_ztsnr        = (::nagi_ztsnr_override > 0) ||
                                      (::nagi_ztsnr_override == 0 && (has_ztsnr_key || file_is_ztsnr));
        if (use_ztsnr && alphas_cumprod.back() > 1e-4f) {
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
        } else if (use_ztsnr && file_is_ztsnr) {
            LOG_INFO("using file zero-terminal-SNR schedule (alphas_cumprod[999]=%.6g)", alphas_cumprod.back());
        }
        for (int i = 0; i < TIMESTEPS; i++) {
            const float alpha = std::max(alphas_cumprod[i], 1e-6f);
            comp_vis_denoiser->sigmas[i]     = std::sqrt((1.0f - alpha) / alpha);
            comp_vis_denoiser->log_sigmas[i] = std::log(comp_vis_denoiser->sigmas[i]);
        }]=])

set(sd_param_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-denoising-parameterization.cpp")
if(EXISTS "${sd_param_copy}")
  file(READ "${sd_param_copy}" sd_param_body)
  string(REPLACE "namespace sd::dgl::models {"
    "thread_local int nagi_ztsnr_override = 0;\n\nnamespace sd::dgl::models {"
    sd_param_body2 "${sd_param_body}")
  if(sd_param_body2 STREQUAL sd_param_body)
    message(FATAL_ERROR "Unknown denoising_parameterization.cpp namespace. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_param_copy}" CONTENT "${sd_param_body2}" @ONLY)
  endif()
endif()

set(sd_integ_src "${ENGINES}/sd/src/model/integrations/sd.cpp")
nagi_patch_source(stable-diffusion "${sd_integ_src}" nagi-sd-integrations-sd.cpp
[=[static prediction_t detect_sdxl_prediction(const String2TensorStorage& weights) {
    if (weights.count("edm_vpred.sigma_max"))
        return EDM_V_PRED;
    return weights.count("v_pred") ? V_PRED : EPS_PRED;
}]=]
[=[static bool nagi_has_weight_suffix(const String2TensorStorage& weights, const char* suffix) {
    const size_t sl = std::strlen(suffix);
    for (const auto& kv : weights) {
        const auto& k = kv.first;
        if (k == suffix || (k.size() > sl && k[k.size() - sl - 1] == '.' &&
                            k.compare(k.size() - sl, sl, suffix) == 0))
            return true;
    }
    return false;
}
static prediction_t detect_sdxl_prediction(const String2TensorStorage& weights) {
    if (nagi_has_weight_suffix(weights, "edm_vpred.sigma_max") ||
        nagi_has_weight_suffix(weights, "edm_v"))
        return EDM_V_PRED;
    return (nagi_has_weight_suffix(weights, "v_pred") ||
            nagi_has_weight_suffix(weights, "ztsnr"))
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
            uint64_t bytes = 1;
            for (const auto& dimension : shape) {
                const int64_t size = dimension.get<int64_t>();
                if (size < 0 || (bytes != 0 && static_cast<uint64_t>(size) > UINT64_MAX / bytes)) {
                    set_error(error, "invalid dimensions for tensor '" + name + "'");
                    return false;
                }
                bytes *= size;
            }
            if (bytes != end - begin) {
                set_error(error, "size mismatch for tensor '" + name + "'");
                return false;
            }
            continue;
        }]=])
  set(sd_st_u8_new [=[        if (dtype == "U8" || dtype == "I16" || dtype == "U16" || dtype == "U32" || dtype == "U64") {
            uint64_t bytes = (dtype == "U8") ? 1 : (dtype == "I16" || dtype == "U16") ? 2 : (dtype == "U32") ? 4 : 8;
            for (const auto& dimension : shape) {
                const int64_t size = dimension.get<int64_t>();
                if (size < 0 || (bytes != 0 && static_cast<uint64_t>(size) > UINT64_MAX / bytes)) {
                    set_error(error, "invalid dimensions for tensor '" + name + "'");
                    return false;
                }
                bytes *= size;
            }
            if (bytes != end - begin) {
                set_error(error, "size mismatch for tensor '" + name + "'");
                return false;
            }
            auto is_marker = [&](const char* k) {
                const size_t kl = std::strlen(k);
                return name == k || (name.size() > kl && name[name.size() - kl - 1] == '.' &&
                                     name.compare(name.size() - kl, kl, k) == 0);
            };
            if (is_marker("v_pred") || is_marker("ztsnr") || is_marker("edm_v") ||
                is_marker("edm_vpred.sigma_max") || is_marker("edm_vpred.sigma_min")) {
                int64_t marker_ne[SD_MAX_DIMS] = {1, 1, 1, 1, 1};
                tensor_storages.emplace_back(name, GGML_TYPE_I8, marker_ne, 1, 0, data_start + begin);
            }
            continue;
        }]=])
  string(REPLACE "${sd_st_u8_orig}" "${sd_st_u8_new}" sd_st_body2 "${sd_st_body}")
  if(sd_st_body2 STREQUAL sd_st_body)
    message(FATAL_ERROR "Unknown safetensors_io.cpp U8 skip block. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_st_copy}" CONTENT "${sd_st_body2}" @ONLY)
  endif()
endif()

# 4. ZTSNR-aware Karras / Exponential / AYS sigma scheduling and RescaleCFG (cfg_rescale).
set(sd_comp_src "${ENGINES}/sd/src/dgl/bindings/components.cpp")
nagi_patch_source(stable-diffusion "${sd_comp_src}" nagi-sd-bindings-components.cpp
[=[        const auto extra = get_string(args, "extra_args");
        auto schedule    = leaf.resolved_parameterization().schedule(float(get_number(args, "flow_shift")));
        auto sigmas      = schedule->get_sigmas(int(get_int(args, "steps")), seq_len, scheduler, engine.version(), extra.c_str());
        return tensor_value(sd::Tensor<float>::from_vector(std::move(sigmas)));
    }

    Value sample_tensor(Values& args, RunState& state) {
        const auto rng       = object<RNG>(args, "rng");
        const auto predictor = object<ops::Predictor>(args, "predict");
        const auto& input    = float_tensor(args, "start");
        const auto& sigmas   = ops::sampling_schedule(sigma_tensor(args, "sigmas"));
        const auto options   = sigmas.size() == 1 ? ops::SamplingOptions{} : sampling_options(args, state.context);
        return tensor_value(ops::sample(input, sigmas, *predictor, rng, options, state.events));
    }]=]
[=[        const auto extra = get_string(args, "extra_args");
        auto schedule    = leaf.resolved_parameterization().schedule(float(get_number(args, "flow_shift")));
        const int steps  = int(get_int(args, "steps"));
        const bool is_ztsnr_compvis =
            dynamic_cast<const CompVisDenoiser*>(schedule.get()) != nullptr &&
            dynamic_cast<const EDMVDenoiser*>(schedule.get()) == nullptr &&
            schedule->sigma_max() > 100.0f;
        std::vector<float> sigmas;
        if (is_ztsnr_compvis && steps > 0 &&
            (scheduler == KARRAS_SCHEDULER || scheduler == EXPONENTIAL_SCHEDULER || scheduler == AYS_SCHEDULER)) {
            const float z_max     = schedule->sigma_max();
            const float z_min     = std::max(schedule->sigma_min(), 1e-6f);
            const float sigma_cap = std::min(z_max, 14.614641f);
            if (steps == 1) {
                sigmas = {z_max, 0.0f};
            } else if (steps == 2) {
                sigmas = {z_max, sigma_cap, 0.0f};
            } else if (scheduler == AYS_SCHEDULER) {
                sigmas = schedule->get_sigmas(steps - 1, seq_len, AYS_SCHEDULER, engine.version(), extra.c_str());
                sigmas.insert(sigmas.begin(), z_max);
            } else if (scheduler == KARRAS_SCHEDULER) {
                sigmas.reserve(steps + 1);
                sigmas.push_back(z_max);
                const float rho = 7.0f;
                const float min_inv = std::pow(z_min, 1.0f / rho);
                const float max_inv = std::pow(sigma_cap, 1.0f / rho);
                const int sub = steps - 1;
                for (int i = 0; i < sub; ++i) {
                    sigmas.push_back(std::pow(max_inv + float(i) / float(sub - 1) * (min_inv - max_inv), rho));
                }
                sigmas.push_back(0.0f);
            } else {
                sigmas.reserve(steps + 1);
                sigmas.push_back(z_max);
                const float log_min = std::log(z_min);
                const float log_max = std::log(sigma_cap);
                const int sub = steps - 1;
                const float step = (log_max - log_min) / float(sub - 1);
                for (int i = 0; i < sub; ++i) {
                    sigmas.push_back(std::exp(log_max - step * float(i)));
                }
                sigmas.push_back(0.0f);
            }
            LOG_INFO("adapted %s scheduler for zero-terminal-SNR (sigma_max=%.1f -> %.2f)",
                     name.c_str(), z_max, sigma_cap);
        } else {
            sigmas = schedule->get_sigmas(steps, seq_len, scheduler, engine.version(), extra.c_str());
        }
        return tensor_value(sd::Tensor<float>::from_vector(std::move(sigmas)));
    }

    Value sample_tensor(Values& args, RunState& state) {
        struct NagiCfgRescaleGuard {
            float prev;
            explicit NagiCfgRescaleGuard(float next) : prev(::nagi_cfg_rescale) { ::nagi_cfg_rescale = next; }
            ~NagiCfgRescaleGuard() { ::nagi_cfg_rescale = prev; }
        };
        float cfg_rescale = 0.0f;
        const auto extra  = get_string(args, "extra_args");
        if (!extra.empty()) {
            for (const auto& [k, v] : parse_key_value_args(extra.c_str(), "extra sample arg")) {
                if (k == "cfg_rescale") {
                    float parsed = 0.0f;
                    if (parse_strict_float(v, parsed) && std::isfinite(parsed) && parsed >= 0.0f && parsed <= 1.0f)
                        cfg_rescale = parsed;
                }
            }
        }
        NagiCfgRescaleGuard rescale_guard(cfg_rescale);
        const auto rng       = object<RNG>(args, "rng");
        const auto predictor = object<ops::Predictor>(args, "predict");
        const auto& input    = float_tensor(args, "start");
        const auto& sigmas   = ops::sampling_schedule(sigma_tensor(args, "sigmas"));
        const auto options   = sigmas.size() == 1 ? ops::SamplingOptions{} : sampling_options(args, state.context);
        return tensor_value(ops::sample(input, sigmas, *predictor, rng, options, state.events));
    }]=])

set(sd_comp_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-bindings-components.cpp")
if(EXISTS "${sd_comp_copy}")
  file(READ "${sd_comp_copy}" sd_comp_body)
  string(REPLACE "namespace sd::dgl {"
    "extern thread_local float nagi_cfg_rescale;\n\nnamespace sd::dgl {"
    sd_comp_body2 "${sd_comp_body}")
  if(sd_comp_body2 STREQUAL sd_comp_body)
    message(FATAL_ERROR "Unknown bindings/components.cpp namespace. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_comp_copy}" CONTENT "${sd_comp_body2}" @ONLY)
  endif()
endif()

set(sd_pred_src "${ENGINES}/sd/src/dgl/ops/predictor.cpp")
nagi_patch_source(stable-diffusion "${sd_pred_src}" nagi-sd-predictor.cpp
[=[            if (scale == 1.f)
                return {{}, pos};
            const auto& neg = denoised(*branches.negative);
            return {{}, neg + (pos - neg) * scale};]=]
[=[            if (scale == 1.f)
                return {{}, pos};
            const auto& neg = denoised(*branches.negative);
            auto guided     = neg + (pos - neg) * scale;
            if (::nagi_cfg_rescale > 0.f && ::nagi_cfg_rescale <= 1.f) {
                const float* p_data = pos.data();
                const float* g_data = guided.data();
                const int64_t n     = guided.numel();
                if (n > 1 && pos.numel() == n) {
                    double p_sum = 0.0, g_sum = 0.0;
                    for (int64_t i = 0; i < n; ++i) {
                        p_sum += p_data[i];
                        g_sum += g_data[i];
                    }
                    const double p_mean = p_sum / double(n);
                    const double g_mean = g_sum / double(n);
                    double p_var = 0.0, g_var = 0.0;
                    for (int64_t i = 0; i < n; ++i) {
                        const double dp = p_data[i] - p_mean;
                        const double dg = g_data[i] - g_mean;
                        p_var += dp * dp;
                        g_var += dg * dg;
                    }
                    if (g_var > 1e-12 && p_var > 0.0) {
                        const float factor = static_cast<float>(std::sqrt(p_var / g_var));
                        auto rescaled      = guided * factor;
                        guided             = rescaled * ::nagi_cfg_rescale + guided * (1.f - ::nagi_cfg_rescale);
                    }
                }
            }
            return {{}, std::move(guided)};]=])

set(sd_pred_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-predictor.cpp")
if(EXISTS "${sd_pred_copy}")
  file(READ "${sd_pred_copy}" sd_pred_body)
  string(REPLACE "namespace sd::dgl::ops {"
    "thread_local float nagi_cfg_rescale = 0.0f;\n\nnamespace sd::dgl::ops {"
    sd_pred_body2 "${sd_pred_body}")
  if(sd_pred_body2 STREQUAL sd_pred_body)
    message(FATAL_ERROR "Unknown predictor.cpp namespace. Check sd_compat customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_pred_copy}" CONTENT "${sd_pred_body2}" @ONLY)
  endif()
endif()

# 5. Auto-dispatch EasyCache (DiT) and UCache (UNet) to the matching family so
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
