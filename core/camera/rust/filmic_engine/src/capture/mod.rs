//! Capture finishing domain shared by every platform: framing, orientation, output size, lens
//! routing, and manifest schema constants. Pure Rust, no FFI glue.

pub mod develop;
pub mod error;
pub mod exif_xmp;
pub mod finishing;
pub mod image_ops;
pub mod lens;
pub mod manifest_schema;
pub mod orientation;
pub mod transform;
pub mod view_transform;

pub use exif_xmp::{
    PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_xmp,
    import_recipe_from_photo_file, parse_jpeg_exif_metadata,
};
