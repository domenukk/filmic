use naga::{
    back::spv,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

/// Compiles a WGSL shader source string into SPIR-V bytecode.
///
/// # Errors
///
/// Returns an error if WGSL parsing, validation, or SPIR-V code generation fails.
pub fn compile_wgsl_to_spirv(source: &str) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
    let module = wgsl::parse_str(source)?;

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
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

pub const DEMOSAIC_SHADER_WGSL: &str = include_str!("demosaic.wgsl");
pub const BLUR_BUFFER_SHADER_WGSL: &str = include_str!("blur_buffer.wgsl");
pub const FILM_GRADE_IMAGE_SHADER_WGSL: &str = include_str!("film_grade_image.wgsl");

#[cfg(test)]
mod isolated_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_static_shader_validation() {
        let shaders = [
            ("demosaic.wgsl", DEMOSAIC_SHADER_WGSL),
            ("blur_buffer.wgsl", BLUR_BUFFER_SHADER_WGSL),
            (
                "film_grade_image.wgsl",
                include_str!("film_grade_image.wgsl"),
            ),
        ];

        for (name, source) in shaders {
            let mut global_bindings = std::collections::HashMap::new();
            let mut counter = 0;
            let processed_source = shader_preprocessor::preprocess_shader(
                source,
                std::path::Path::new("src/shaders"),
                &mut global_bindings,
                &mut counter,
                &["STATIC"],
            );
            match compile_wgsl_to_spirv(&processed_source) {
                Ok(_) => println!(
                    "Shader {} statically validated and compiled to SPIR-V successfully.",
                    name
                ),
                Err(e) => panic!("Static validation failed for shader {}: {}", name, e),
            }
        }
    }
}
