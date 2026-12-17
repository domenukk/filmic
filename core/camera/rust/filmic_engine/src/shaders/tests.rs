use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use naga::{
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};
use shader_bindings::embedded;

use super::*;
use crate::recipe::{SensorLogMode, TonemapMode};

/// Strongly-typed `(log_mode, lut_enabled, tonemap_mode)` specialization axes: `2^3 = 8` permutations.
const SPECIALIZATION_PERMUTATIONS: [(SensorLogMode, bool, TonemapMode); 8] = [
    (SensorLogMode::LinearScene, false, TonemapMode::AgX),
    (SensorLogMode::LinearScene, false, TonemapMode::Aces),
    (SensorLogMode::LinearScene, true, TonemapMode::AgX),
    (SensorLogMode::LinearScene, true, TonemapMode::Aces),
    (SensorLogMode::FilmicLog2, false, TonemapMode::AgX),
    (SensorLogMode::FilmicLog2, false, TonemapMode::Aces),
    (SensorLogMode::FilmicLog2, true, TonemapMode::AgX),
    (SensorLogMode::FilmicLog2, true, TonemapMode::Aces),
];

/// Prebaked specialized `film_grade_image` variants verified for zero cold-start Naga compiles.
const PREBAKED_SPECIALIZED_VARIANTS: [FilmGradeSpecialization; 8] = [
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Capture,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: false,
        tonemap_mode: TonemapMode::AgX,
        input_domain: FilmGradeInputDomain::SceneLinearRaw,
        io_binding: FilmGradeIoBinding::StorageBuffers,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Capture,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: true,
        tonemap_mode: TonemapMode::AgX,
        input_domain: FilmGradeInputDomain::SceneLinearRaw,
        io_binding: FilmGradeIoBinding::StorageBuffers,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Capture,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: false,
        tonemap_mode: TonemapMode::Sigmoid,
        input_domain: FilmGradeInputDomain::SceneLinearRaw,
        io_binding: FilmGradeIoBinding::StorageBuffers,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Capture,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: true,
        tonemap_mode: TonemapMode::Sigmoid,
        input_domain: FilmGradeInputDomain::SceneLinearRaw,
        io_binding: FilmGradeIoBinding::StorageBuffers,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Preview,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: false,
        tonemap_mode: TonemapMode::AgX,
        input_domain: FilmGradeInputDomain::DisplayRgb,
        io_binding: FilmGradeIoBinding::Textures,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Preview,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: true,
        tonemap_mode: TonemapMode::AgX,
        input_domain: FilmGradeInputDomain::DisplayRgb,
        io_binding: FilmGradeIoBinding::Textures,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Preview,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: false,
        tonemap_mode: TonemapMode::Sigmoid,
        input_domain: FilmGradeInputDomain::DisplayRgb,
        io_binding: FilmGradeIoBinding::Textures,
    },
    FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Preview,
        log_mode: SensorLogMode::LinearScene,
        lut_enabled: true,
        tonemap_mode: TonemapMode::Sigmoid,
        input_domain: FilmGradeInputDomain::DisplayRgb,
        io_binding: FilmGradeIoBinding::Textures,
    },
];

#[cfg(not(any(target_os = "linux", target_os = "android")))]
const FILM_GRADE_PRECOMPILED_HOT_POINTS: usize = 2;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

/// Whether `source` is a compute kernel (`@compute fn main`) rather than a render shader.
fn has_compute_main(source: &str) -> bool {
    wgsl::parse_str(source)
        .expect("embedded WGSL must parse")
        .entry_points
        .iter()
        .any(|ep| ep.stage == naga::ShaderStage::Compute && ep.name == DEFAULT_ENTRY_POINT)
}

/// Unique, empty-on-return temp directory for one test's persistent SPIR-V cache.
fn fresh_cache_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{prefix}_{}_{}",
        std::process::id(),
        TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clean temp dir");
    }
    dir
}

fn assert_binding_constants() {
    assert_eq!(shader_bindings::film_grade_image_capture::INPUT_TEX, 0);
    assert_eq!(shader_bindings::film_grade_image_capture::OUTPUT_TEX, 1);
    assert_eq!(shader_bindings::film_grade_image_capture::FILM_SIM, 5);
    assert_eq!(
        shader_bindings::film_grade_image_capture::ADV_COLOR_WORDS,
        6
    );
    assert_eq!(shader_bindings::film_grade_image_preview::INPUT_SAMP, 6);
    assert_eq!(
        shader_bindings::film_grade_image_preview::ADV_COLOR_WORDS,
        7
    );
    assert_eq!(shader_bindings::viewfinder_blit::GRADED_TEX, 0);
    assert_eq!(shader_bindings::viewfinder_blit::UNGRADED_TEX, 1);
    assert_eq!(shader_bindings::viewfinder_blit::LINEAR_SAMP, 2);
    assert_eq!(shader_bindings::viewfinder_blit::PARAMS, 3);
    assert_eq!(embedded::film_grade_image::WORKGROUP_SIZE_X, 16);
    assert_eq!(embedded::film_grade_image::WORKGROUP_SIZE_Y, 8);
    assert_eq!(embedded::blur::WORKGROUP_SIZE_X, 16);
    assert_eq!(embedded::blur::WORKGROUP_SIZE_Y, 16);
    assert!(
        embedded::film_grade_image::POINT_BINDINGS[1]
            .iter()
            .any(|slot| { slot.binding == 0 && slot.access == wgsl_tmpl::BindingAccess::Texture })
    );
    assert!(
        embedded::film_grade_image::POINT_BINDINGS[1]
            .iter()
            .any(|slot| {
                slot.binding == 1 && slot.access == wgsl_tmpl::BindingAccess::StorageTexture
            })
    );
    assert!(
        embedded::film_grade_image::POINT_BINDINGS[1]
            .iter()
            .any(|slot| { slot.binding == 6 && slot.access == wgsl_tmpl::BindingAccess::Sampler })
    );
    assert!(
        embedded::film_grade_image::POINT_BINDINGS[1]
            .iter()
            .any(|slot| {
                slot.binding == 7 && slot.access == wgsl_tmpl::BindingAccess::StorageRead
            })
    );
}

fn assert_film_grade_test_matrix_points() {
    let prebaked_only = SpirvLookup {
        in_process: false,
        prebaked: true,
        disk_cache_dir: None,
    };
    for (idx, point) in embedded::film_grade_image::TEST_MATRIX.iter().enumerate() {
        let expanded = point
            .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
            .expect("precompiled point expansion must succeed");
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert!(
            embedded::film_grade_image::PRECOMPILED_POINTS[idx]
                .vulkan_source
                .is_empty(),
            "native Vulkan targets strip duplicate PRECOMPILED_POINTS[{idx}] WGSL literals"
        );
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        if idx < FILM_GRADE_PRECOMPILED_HOT_POINTS {
            assert!(
                matches!(expanded.source, std::borrow::Cow::Borrowed(_)),
                "TEST_MATRIX hot point {idx} must return zero-allocation Cow::Borrowed"
            );
            assert_eq!(
                expanded.as_str(),
                embedded::film_grade_image::PRECOMPILED_POINTS[idx].vulkan_source,
                "TEST_MATRIX hot point {idx} must match PRECOMPILED_POINTS"
            );
        }
        assert!(
            !expanded.as_str().is_empty(),
            "TEST_MATRIX point {idx} must expand on demand cleanly"
        );
        let (words, origin) = compile_wgsl_to_spirv_traced(expanded.as_str(), prebaked_only)
            .unwrap_or_else(|e| panic!("TEST_MATRIX point {idx} SPIR-V resolve failed: {e}"));
        assert_ne!(words.len(), 0);
        assert_eq!(
            origin,
            SpirvOrigin::Prebaked,
            "TEST_MATRIX point {idx} must hit prebaked SPIR-V without Naga"
        );
    }
}

#[test]
fn test_static_shader_validation() {
    for kernel in embedded::ALL_KERNELS {
        for point_idx in 0..kernel.point_count {
            let vk_source = (kernel.render_point)(point_idx).unwrap_or_else(|e| {
                panic!(
                    "Vulkan expansion failed for {}[{point_idx}]: {e}",
                    kernel.name
                )
            });
            if has_compute_main(&vk_source) {
                compile_wgsl_to_spirv(&vk_source).unwrap_or_else(|e| {
                    panic!(
                        "Vulkan SPIR-V compilation failed for {}[{point_idx}]: {e}",
                        kernel.name
                    )
                });
            } else {
                let module = wgsl::parse_str(&vk_source).unwrap_or_else(|e| {
                    panic!("Vulkan parse failed for {}[{point_idx}]: {e}", kernel.name)
                });
                Validator::new(
                    ValidationFlags::all(),
                    Capabilities::IMMEDIATES.union(Capabilities::SHADER_FLOAT16_IN_FLOAT32),
                )
                .validate(&module)
                .unwrap_or_else(|e| {
                    panic!(
                        "Vulkan validation failed for {}[{point_idx}]: {e}",
                        kernel.name
                    )
                });
            }

            if !vk_source.contains("texture_storage_2d") {
                let wgpu_expanded =
                    wgsl_tmpl::lower_dialect(&vk_source, wgsl_tmpl::TargetDialect::WebGpu);
                let module = wgsl::parse_str(wgpu_expanded.as_str()).unwrap_or_else(|e| {
                    panic!("WebGPU parse failed for {}[{point_idx}]: {e}", kernel.name)
                });
                let mut validator = Validator::new(
                    ValidationFlags::all(),
                    Capabilities::SHADER_FLOAT16_IN_FLOAT32,
                );
                validator.validate(&module).unwrap_or_else(|e| {
                    panic!(
                        "WebGPU validation failed for {}[{point_idx}]: {e}",
                        kernel.name
                    )
                });
            }
        }
    }

    assert_film_grade_test_matrix_points();
    assert_binding_constants();

    let preview_log_spec = FilmGradeSpecialization {
        execution_mode: FilmGradeExecutionMode::Preview,
        log_mode: SensorLogMode::FilmicLog2,
        lut_enabled: true,
        tonemap_mode: TonemapMode::AgX,
        input_domain: FilmGradeInputDomain::SceneLinearRaw,
        io_binding: FilmGradeIoBinding::Textures,
    };
    let spec_vk =
        render_specialized_film_grade_spec(preview_log_spec, wgsl_tmpl::TargetDialect::Vulkan)
            .expect("Specialized Vulkan expansion failed");
    compile_wgsl_to_spirv(&spec_vk).expect("Specialized SPIR-V compilation failed");

    let spec_wgpu =
        render_specialized_film_grade_spec(preview_log_spec, wgsl_tmpl::TargetDialect::WebGpu)
            .expect("Specialized WebGPU expansion failed");
    let spec_mod = wgsl::parse_str(&spec_wgpu).expect("Specialized WebGPU parse failed");
    // W3C core WebGPU WGSL includes built-in `pack2x16float` / `unpack2x16float` without `enable f16;`;
    // `naga 30` gates those two core built-ins on `SHADER_FLOAT16_IN_FLOAT32` (unlike `SHADER_FLOAT16`).
    let mut validator = Validator::new(
        ValidationFlags::all(),
        Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    );
    validator
        .validate(&spec_mod)
        .expect("Specialized WebGPU validation failed");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_specialized_film_grade_permutations_populate_and_hit_disk_spirv_cache() {
    let temp_dir = fresh_cache_dir("filmic_spirv_cache_test");
    let disk_only = SpirvLookup {
        in_process: false,
        prebaked: false,
        disk_cache_dir: Some(&temp_dir),
    };
    let specs: Vec<FilmGradeSpecialization> = SPECIALIZATION_PERMUTATIONS
        .iter()
        .map(
            |&(log_mode, lut_enabled, tonemap_mode)| FilmGradeSpecialization {
                execution_mode: FilmGradeExecutionMode::Preview,
                log_mode,
                lut_enabled,
                tonemap_mode,
                input_domain: FilmGradeInputDomain::DisplayRgb,
                io_binding: FilmGradeIoBinding::Textures,
            },
        )
        .collect();
    let sources: Vec<String> = specs
        .iter()
        .map(|&spec| {
            render_specialized_film_grade_spec(spec, wgsl_tmpl::TargetDialect::Vulkan)
                .expect("specialized film_grade expansion must succeed")
        })
        .collect();

    let first_pass: Vec<Vec<u32>> = sources
        .iter()
        .map(|source| {
            let (words, origin) = compile_wgsl_to_spirv_traced(source, disk_only)
                .expect("cold specialized film_grade compilation must succeed");
            assert_eq!(
                origin,
                SpirvOrigin::Compiled,
                "an empty cache directory must compile every permutation with Naga"
            );
            words
        })
        .collect();
    let cached_files = fs::read_dir(&temp_dir)
        .expect("spirv_cache directory must exist")
        .map(|entry| entry.expect("readable cache entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "bin"))
        .count();
    assert_eq!(
        cached_files,
        SPECIALIZATION_PERMUTATIONS.len(),
        "every specialized film_grade_image permutation must populate the on-disk spirv_cache"
    );

    for (source, expected) in sources.iter().zip(&first_pass) {
        let (words, origin) = compile_wgsl_to_spirv_traced(source, disk_only)
            .expect("cached specialized film_grade compilation must succeed");
        assert_eq!(
            origin,
            SpirvOrigin::DiskCache,
            "a warm cache directory must serve every permutation without Naga"
        );
        assert_eq!(&words, expected);
    }

    assert_eq!(
        compile_specialized_film_grade_spec(specs[0])
            .expect("public specialized compilation must succeed"),
        first_pass[0],
        "the public wrapper must return the same SPIR-V as the traced cache path"
    );
    fs::remove_dir_all(&temp_dir).expect("cleanup temp spirv cache dir");
}

fn assert_kernel_matrix_prebaked_hits<T: Copy>(
    name: &str,
    matrix: &[T],
    expand: fn(T, wgsl_tmpl::TargetDialect) -> wgsl_tmpl::Result<wgsl_tmpl::ExpandedShader>,
    cold_start: SpirvLookup<'_>,
) {
    for (idx, &params) in matrix.iter().enumerate() {
        let expanded = expand(params, wgsl_tmpl::TargetDialect::Vulkan)
            .unwrap_or_else(|e| panic!("shader {name}[{idx}] template expansion failed: {e}"));
        let (words, origin) = compile_wgsl_to_spirv_traced(expanded.as_str(), cold_start)
            .unwrap_or_else(|e| panic!("prebaked shader {name}[{idx}] failed: {e}"));
        assert_ne!(words.len(), 0);
        assert_eq!(
            origin,
            SpirvOrigin::Prebaked,
            "compute shader {name}[{idx}] must hit prebaked SPIR-V without Naga"
        );
    }
}

fn assert_s54_s57_and_sigmoid_prebaked_hits(cold_start: SpirvLookup<'_>) {
    assert_kernel_matrix_prebaked_hits(
        "auto_ca",
        embedded::auto_ca::TEST_MATRIX,
        embedded::auto_ca::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "bayer_calibrate",
        embedded::bayer_calibrate::TEST_MATRIX,
        embedded::bayer_calibrate::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "bayer_prepare_and_hlrecon",
        embedded::bayer_prepare_and_hlrecon::TEST_MATRIX,
        embedded::bayer_prepare_and_hlrecon::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "capture_deconv_rl",
        embedded::capture_deconv_rl::TEST_MATRIX,
        embedded::capture_deconv_rl::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "demosaic_rcd",
        embedded::demosaic_rcd::TEST_MATRIX,
        embedded::demosaic_rcd::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "denoise_vst_atrous",
        embedded::denoise_vst_atrous::TEST_MATRIX,
        embedded::denoise_vst_atrous::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "guided_dehaze",
        embedded::guided_dehaze::TEST_MATRIX,
        embedded::guided_dehaze::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "local_laplacian",
        embedded::local_laplacian::TEST_MATRIX,
        embedded::local_laplacian::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "local_masks_apply",
        embedded::local_masks_apply::TEST_MATRIX,
        embedded::local_masks_apply::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "multiscale_pyramid",
        embedded::multiscale_pyramid::TEST_MATRIX,
        embedded::multiscale_pyramid::Params::expand_for,
        cold_start,
    );
    assert_kernel_matrix_prebaked_hits(
        "scopes_accumulate",
        embedded::scopes_accumulate::TEST_MATRIX,
        embedded::scopes_accumulate::Params::expand_for,
        cold_start,
    );

    for spec in PREBAKED_SPECIALIZED_VARIANTS {
        let wgsl_src = render_specialized_film_grade_spec(spec, wgsl_tmpl::TargetDialect::Vulkan)
            .expect("specialized Sigmoid/AgX WGSL expansion must succeed");
        let (words, origin) = compile_wgsl_to_spirv_traced(&wgsl_src, cold_start)
            .expect("prebaked Sigmoid/AgX specialized shader must resolve");
        assert_ne!(words.len(), 0);
        assert_eq!(
            origin,
            SpirvOrigin::Prebaked,
            "specialized film_grade_image({spec:?}) must hit prebaked SPIR-V"
        );
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_zero_cold_start_naga_compiles_for_default_filmic_shaders() {
    let temp_dir = fresh_cache_dir("filmic_cold_start_spirv_test");
    let cold_start = SpirvLookup {
        in_process: false,
        prebaked: true,
        disk_cache_dir: Some(&temp_dir),
    };
    let default_shaders: [(&str, std::borrow::Cow<'static, str>); 15] = [
        (
            "bayer_denoise",
            shader_bindings::bayer_denoise::expand_source().expect("expand bayer_denoise"),
        ),
        (
            "blur",
            shader_bindings::blur::expand_source().expect("expand blur"),
        ),
        (
            "blur_buffer",
            shader_bindings::blur_buffer::expand_source().expect("expand blur_buffer"),
        ),
        (
            "demosaic",
            shader_bindings::demosaic::expand_source().expect("expand demosaic"),
        ),
        (
            "frame_transform",
            shader_bindings::frame_transform::expand_source().expect("expand frame_transform"),
        ),
        (
            "luma_histogram",
            shader_bindings::luma_histogram::expand_source().expect("expand luma_histogram"),
        ),
        (
            "p010_decode",
            shader_bindings::p010_decode::expand_source().expect("expand p010_decode"),
        ),
        (
            "passthrough",
            shader_bindings::passthrough::expand_source().expect("expand passthrough"),
        ),
        (
            "preview_downsample",
            shader_bindings::preview_downsample::expand_source()
                .expect("expand preview_downsample"),
        ),
        (
            "preview_downsample_rgb8",
            shader_bindings::preview_downsample_rgb8::expand_source()
                .expect("expand preview_downsample_rgb8"),
        ),
        (
            "rgb8_codec",
            shader_bindings::rgb8_codec::expand_source().expect("expand rgb8_codec"),
        ),
        (
            "stage3_lens_warp",
            shader_bindings::stage3_lens_warp::expand_source().expect("expand stage3_lens_warp"),
        ),
        (
            "ycbcr_convert",
            shader_bindings::ycbcr_convert::expand_source().expect("expand ycbcr_convert"),
        ),
        (
            "film_grade_image_capture",
            shader_bindings::film_grade_image_capture::expand_source()
                .expect("expand film_grade_image_capture"),
        ),
        (
            "film_grade_image_preview",
            shader_bindings::film_grade_image_preview::expand_source()
                .expect("expand film_grade_image_preview"),
        ),
    ];
    let misses: Vec<&str> = default_shaders
        .iter()
        .filter_map(|(name, source)| {
            let (words, origin) = compile_wgsl_to_spirv_traced(source.as_ref(), cold_start)
                .unwrap_or_else(|e| panic!("default Filmic shader {name} must compile: {e}"));
            assert_ne!(words.len(), 0);
            (origin != SpirvOrigin::Prebaked).then_some(*name)
        })
        .collect();
    assert!(
        misses.is_empty(),
        "cold start must serve every default shader from the build-time table without Naga; \
         compiled at runtime: {misses:?}"
    );
    assert_s54_s57_and_sigmoid_prebaked_hits(cold_start);
    assert!(
        !temp_dir.exists(),
        "pre-baked hits must not touch the persistent SPIR-V cache"
    );
}
