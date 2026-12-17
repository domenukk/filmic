//! Hardware-accelerated JPEG XL (`ISO/IEC 18181`, `.jxl`, `image/jxl`) delivery encoder,
//! wide-gamut/high-bit-depth decoder, and zero-reencode `Exif`/`XMP`/`jhgm` container tools.
//!
//! Combines `jixel` (`AVX2`/`SSE`/`NEON`/`WASM128` SIMD + bounded worker pool) for encoding with
//! `jxl` (`libjxl/jxl-rs`, `#![deny(unsafe_code)]`, `AVX-512`/`AVX2`/`SSE4.2`/`NEON`/`WASM128` SIMD
//! + bounded Rayon parallel runner) for decoding, feeding directly into Filmic's Vulkan/WebGPU
//!   `SceneLinearRec2020` and `Display P3` pipeline.

pub mod container;
pub mod decode;
pub mod encode;

pub use container::{
    JXL_CODESTREAM_MAGIC, JXL_CONTAINER_SIGNATURE, extract_jxl_exif_tiff, extract_jxl_xmp_packet,
    extract_jxl_xmp_packets, has_jxl_gain_map_box, is_jxl, is_jxl_container,
    replace_jxl_exif_and_xmp,
};
pub use decode::{
    decode_jxl_raw_rgb8, decode_jxl_to_linear_rec2020_stored, extract_jxl_orientation,
};
pub use encode::{JXL_MAX_DIMENSION, JxlMetadata, encode_rgb8_jxl_slice, encode_rgb16_jxl_slice};
