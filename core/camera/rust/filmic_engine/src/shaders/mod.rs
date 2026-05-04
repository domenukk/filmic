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
