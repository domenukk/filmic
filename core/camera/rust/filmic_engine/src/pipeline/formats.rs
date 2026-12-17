//! Pipeline output format definitions and container structures.

use serde::{Deserialize, Serialize};

/// Output encoding format for developed image frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum OutputFormat {
    /// Standard 8-bit JPEG encoding.
    #[default]
    Jpeg,
    /// JPEG image alongside raw Bayer sensor payload.
    JpegPlusRaw,
}

/// Container holding multi-format encoded outputs from pipeline processing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PipelineOutput {
    /// JPEG compressed byte buffer.
    pub jpeg: Option<Vec<u8>>,
    /// Uncompressed raw Bayer byte buffer.
    pub raw: Option<Vec<u8>>,
}
