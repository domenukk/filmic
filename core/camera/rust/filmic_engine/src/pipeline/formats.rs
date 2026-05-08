#[derive(Debug, PartialEq, Clone, Copy)]
pub enum OutputFormat {
    Jpeg,
    JpegPlusRaw,
    JpegXl,
}

#[derive(Debug, PartialEq)]
pub struct PipelineOutput {
    pub jpeg: Option<Vec<u8>>,
    pub raw: Option<Vec<u8>>,
    pub jxl: Option<Vec<u8>>,
}
