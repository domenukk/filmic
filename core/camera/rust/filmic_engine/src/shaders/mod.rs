use naga::{
    back::spv,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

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

pub const GRAIN_SHADER_WGSL: &str = include_str!("grain.wgsl");
pub const LUT_SHADER_WGSL: &str = include_str!("lut.wgsl");
pub const DEMOSAIC_SHADER_WGSL: &str = include_str!("demosaic.wgsl");
pub const BLUR_SHADER_WGSL: &str = include_str!("blur.wgsl");
pub const BLUR_BUFFER_SHADER_WGSL: &str = include_str!("blur_buffer.wgsl");

#[cfg(test)]
mod isolated_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_static_shader_validation() {
        let shaders = [
            ("grain.wgsl", GRAIN_SHADER_WGSL),
            ("lut.wgsl", LUT_SHADER_WGSL),
            ("demosaic.wgsl", DEMOSAIC_SHADER_WGSL),
            ("blur.wgsl", BLUR_SHADER_WGSL),
            ("blur_buffer.wgsl", BLUR_BUFFER_SHADER_WGSL),
            ("film_grade.wgsl", include_str!("film_grade.wgsl")),
            (
                "film_grade_buffer.wgsl",
                include_str!("film_grade_buffer.wgsl"),
            ),
            (
                "film_grade_image.wgsl",
                include_str!("film_grade_image.wgsl"),
            ),
        ];

        for (name, source) in shaders {
            let processed_source = crate::vulkan::shader_bindings::preprocess_shader(source);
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
