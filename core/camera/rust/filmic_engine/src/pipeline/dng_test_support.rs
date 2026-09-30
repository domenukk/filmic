//! Test helper: reads IFD0 tags back with an off-the-shelf TIFF/EXIF reader (`kamadak-exif`),
//! which, unlike the `tiff` crate decoder, accepts CFA photometric interpretation.

/// Unsigned values of TIFF tag `tag` in IFD0, or `None` when the tag is absent.
pub(crate) fn ifd0_uints(tiff: &[u8], tag: u16) -> Option<Vec<u32>> {
    let parsed = exif::Reader::new()
        .read_raw(tiff.to_vec())
        .expect("TIFF structure parses");
    parsed
        .get_field(exif::Tag(exif::Context::Tiff, tag), exif::In::PRIMARY)
        .map(|field| {
            field
                .value
                .iter_uint()
                .expect("unsigned tag value")
                .collect()
        })
}
