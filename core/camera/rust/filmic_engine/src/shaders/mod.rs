use naga::{
    back::spv,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    clippy::all,
    clippy::pedantic
)]
pub mod shader_bindings {
    include!(concat!(env!("OUT_DIR"), "/shader_bindings.rs"));
}

/// Compiles a WGSL shader source string into SPIR-V bytecode.
///
/// # Errors
///
/// Returns an error if WGSL parsing, validation, or SPIR-V code generation fails.
pub fn compile_wgsl_to_spirv(source: &str) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    let module = wgsl::parse_str(source)?;

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::IMMEDIATES);
    let info = validator.validate(&module)?;

    let mut flags = spv::WriterFlags::empty();
    flags.insert(spv::WriterFlags::DEBUG);
    let options = spv::Options {
        flags,
        ..Default::default()
    };

    let spv = spv::write_vec(&module, &info, &options, None)?;
    Ok(spv)
}

/// Renders a specialized `film_grade_image` WGSL shader for the given target (`Vulkan` or `WebGpu`).
#[must_use]
pub fn render_specialized_film_grade(
    is_preview: bool,
    log_mode: i32,
    lut_enabled: i32,
    tonemap_mode: i32,
    is_raw: i32,
    dialect: wgsl_tmpl::TargetDialect,
) -> String {
    render_specialized_film_grade_with_mode(
        is_preview,
        log_mode,
        lut_enabled,
        tonemap_mode,
        is_raw,
        false,
        dialect,
    )
}

/// Renders a specialized `film_grade_image` WGSL shader with explicit `buffer_mode` selection.
///
/// # Panics
///
/// Panics if `film_grade_image` template expansion fails.
#[must_use]
#[allow(clippy::fn_params_excessive_bools)]
pub fn render_specialized_film_grade_with_mode(
    is_preview: bool,
    log_mode: i32,
    lut_enabled: i32,
    tonemap_mode: i32,
    is_raw: i32,
    buffer_mode: bool,
    dialect: wgsl_tmpl::TargetDialect,
) -> String {
    let params = shader_bindings::embedded::film_grade_image::Params::builder()
        .preview(is_preview)
        .specialized(true)
        .spec_log_mode(log_mode)
        .spec_lut_enabled(lut_enabled)
        .spec_tonemap_mode(tonemap_mode)
        .spec_is_raw(is_raw)
        .buffer_mode(buffer_mode)
        .build();
    params
        .expand_for(dialect)
        .expect("Specialized film_grade_image expansion failed")
        .source
}

pub const DEMOSAIC_SHADER_WGSL: &str = shader_bindings::demosaic::SOURCE;
pub const BLUR_BUFFER_SHADER_WGSL: &str = shader_bindings::blur_buffer::SOURCE;
pub const FILM_GRADE_IMAGE_SHADER_WGSL: &str = shader_bindings::film_grade_image_capture::SOURCE;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod isolated_tests;

#[cfg(test)]
mod tests {
    use shader_bindings::embedded;

    use super::*;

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
                compile_wgsl_to_spirv(&vk_source).unwrap_or_else(|e| {
                    panic!(
                        "Vulkan SPIR-V compilation failed for {}[{point_idx}]: {e}",
                        kernel.name
                    )
                });

                // Also validate WebGPU dialect lowering (var<push_constant> rewritten to @group(1) @binding(0) var<uniform>)
                if !vk_source.contains("texture_storage_2d") {
                    let wgpu_expanded =
                        wgsl_tmpl::lower_dialect(&vk_source, wgsl_tmpl::TargetDialect::WebGpu);
                    let module = wgsl::parse_str(&wgpu_expanded.source).unwrap_or_else(|e| {
                        panic!("WebGPU parse failed for {}[{point_idx}]: {e}", kernel.name)
                    });
                    let mut validator =
                        Validator::new(ValidationFlags::all(), Capabilities::empty());
                    validator.validate(&module).unwrap_or_else(|e| {
                        panic!(
                            "WebGPU validation failed for {}[{point_idx}]: {e}",
                            kernel.name
                        )
                    });
                }
            }
        }

        // Also validate specialized variants of `film_grade_image` via typed `Params`
        let spec_vk =
            render_specialized_film_grade(true, 1, 1, 0, 1, wgsl_tmpl::TargetDialect::Vulkan);
        compile_wgsl_to_spirv(&spec_vk).expect("Specialized SPIR-V compilation failed");

        let spec_wgpu =
            render_specialized_film_grade(true, 1, 1, 0, 1, wgsl_tmpl::TargetDialect::WebGpu);
        let spec_mod = wgsl::parse_str(&spec_wgpu).expect("Specialized WebGPU parse failed");
        let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
        validator
            .validate(&spec_mod)
            .expect("Specialized WebGPU validation failed");
    }
}
