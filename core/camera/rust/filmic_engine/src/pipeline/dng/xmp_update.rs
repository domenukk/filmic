//! Zero-pixel-move TIFF/DNG IFD0 `TAG_XMP` (`0x02BC`) injector and in-place trailing updater,
//! delegated to [`dng_io`].

pub use dng_io::is_true_adobe_dng;

use crate::capture::error::CaptureError;

/// Updates or inserts `TAG_XMP` (`0x02BC`) in `dng_bytes` in-place without moving pixel strips,
/// shrinking at EOF when rewriting a prior self-contained trailing IFD0+XMP block.
///
/// # Errors
///
/// Returns [`CaptureError`] if `dng_bytes` is not a valid TIFF/DNG or `xmp_packet` exceeds bounds.
pub fn embed_or_update_dng_xmp_in_place(
    dng_bytes: &mut Vec<u8>,
    xmp_packet: &[u8],
) -> Result<(), CaptureError> {
    dng_io::embed_or_update_dng_xmp_in_place(dng_bytes, xmp_packet).map_err(CaptureError::from)
}

/// Returns a copy of `dng_bytes` with `TAG_XMP` (`0x02BC`) updated or inserted without moving
/// pixel strips.
///
/// # Errors
///
/// See [`embed_or_update_dng_xmp_in_place`].
pub fn embed_or_update_dng_xmp(
    dng_bytes: &[u8],
    xmp_packet: &[u8],
) -> Result<Vec<u8>, CaptureError> {
    dng_io::embed_or_update_dng_xmp(dng_bytes, xmp_packet).map_err(CaptureError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::dng::{DngExportOptions, export_dng_with_options};

    #[test]
    fn xmp_in_place_update_round_trips_and_shrinks_without_growth() {
        let raw = vec![128_u8; 8 * 8 * 2];
        let mut dng = Vec::new();
        export_dng_with_options(
            std::io::Cursor::new(&mut dng),
            &raw,
            crate::capture::transform::PixelSize {
                width: 8,
                height: 8,
            },
            &DngExportOptions::default(),
        )
        .expect("export dng");
        assert!(is_true_adobe_dng(&dng));

        let large = format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">{}</x:xmpmeta>",
            "a".repeat(2048)
        );
        embed_or_update_dng_xmp_in_place(&mut dng, large.as_bytes()).expect("embed large XMP");
        let len_large = dng.len();
        assert_eq!(dng_io::extract_dng_xmp_slice(&dng), Some(large.as_bytes()));

        let small = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">tiny</x:xmpmeta>";
        embed_or_update_dng_xmp_in_place(&mut dng, small).expect("shrink XMP");
        assert!(dng.len() < len_large);
        assert_eq!(dng_io::extract_dng_xmp_slice(&dng), Some(&small[..]));
    }
}
