//! Little-endian TIFF EXIF IFD0, Exif `SubIFD`, and GPS `SubIFD` binary serializer for
//! [`super::PhotoExifMetadata`].

use super::{
    DEFAULT_EXIF_IDENTITY, EXIF_COLOR_SPACE_SRGB, EXIF_COLOR_SPACE_UNCALIBRATED,
    EXIF_SENSITIVITY_TYPE_REI, EXIF_TIFF_INITIAL_CAPACITY, EXIF_VERSION_2_32, IFD_COUNT_BYTES,
    IFD_ENTRY_BYTES, IFD_NEXT_OFFSET_BYTES, INLINE_VALUE_LIMIT, PhotoExifMetadata, RATIONAL_BYTES,
    TAG_APERTURE_VALUE, TAG_COLOR_SPACE, TAG_DATE_TIME, TAG_DATE_TIME_DIGITIZED,
    TAG_DATE_TIME_ORIGINAL, TAG_DIGITAL_ZOOM_RATIO, TAG_EXIF_IFD_POINTER, TAG_EXIF_VERSION,
    TAG_EXPOSURE_BIAS_VALUE, TAG_EXPOSURE_MODE, TAG_EXPOSURE_PROGRAM, TAG_EXPOSURE_TIME,
    TAG_F_NUMBER, TAG_FLASH, TAG_FOCAL_LENGTH, TAG_FOCAL_LENGTH_35MM, TAG_ISO_SPEED_RATINGS,
    TAG_LENS_MAKE, TAG_LENS_MODEL, TAG_LENS_SPECIFICATION, TAG_MAKE, TAG_MAX_APERTURE_VALUE,
    TAG_METERING_MODE, TAG_MODEL, TAG_OFFSET_TIME, TAG_OFFSET_TIME_DIGITIZED,
    TAG_OFFSET_TIME_ORIGINAL, TAG_ORIENTATION, TAG_PIXEL_X_DIMENSION, TAG_PIXEL_Y_DIMENSION,
    TAG_RECOMMENDED_EXPOSURE_INDEX, TAG_SENSITIVITY_TYPE, TAG_SOFTWARE, TAG_SUB_SEC_TIME_ORIGINAL,
    TAG_WHITE_BALANCE, TIFF_TYPE_ASCII, TIFF_TYPE_BYTE, TIFF_TYPE_LONG, TIFF_TYPE_RATIONAL,
    TIFF_TYPE_SHORT, TIFF_TYPE_SRATIONAL, TIFF_TYPE_UNDEFINED, focal_length_rational,
    rational_f_number_to_apex, timestamp::CaptureTimestamp,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        gps::{
            EXIF_GPS_VERSION_ID, GpsCoordinates, TAG_GPS_ALTITUDE, TAG_GPS_ALTITUDE_REF,
            TAG_GPS_DATE_STAMP, TAG_GPS_IFD_POINTER, TAG_GPS_LATITUDE, TAG_GPS_LATITUDE_REF,
            TAG_GPS_LONGITUDE, TAG_GPS_LONGITUDE_REF, TAG_GPS_TIMESTAMP, TAG_GPS_VERSION_ID,
        },
    },
    constants::{
        MILLIS_PER_SECOND_I64, MIN_TIFF_HEADER_BYTES, TIFF_LE_HEADER, unix_ms_to_utc_ymdhms,
    },
};

#[derive(Clone)]
enum IfdValue {
    Bytes(Vec<u8>),
    Short(u16),
    Long(u32),
    Rational(u32, u32),
    Srational(i32, i32),
    RationalArray(Vec<(u32, u32)>),
    Ascii(Vec<u8>),
    Undefined(Vec<u8>),
}

impl IfdValue {
    fn tiff_type(&self) -> u16 {
        match self {
            Self::Bytes(_) => TIFF_TYPE_BYTE,
            Self::Undefined(_) => TIFF_TYPE_UNDEFINED,
            Self::Ascii(_) => TIFF_TYPE_ASCII,
            Self::Short(_) => TIFF_TYPE_SHORT,
            Self::Long(_) => TIFF_TYPE_LONG,
            Self::Rational(_, _) | Self::RationalArray(_) => TIFF_TYPE_RATIONAL,
            Self::Srational(_, _) => TIFF_TYPE_SRATIONAL,
        }
    }

    fn count(&self) -> u32 {
        match self {
            Self::Bytes(bytes) | Self::Ascii(bytes) | Self::Undefined(bytes) => {
                u32::try_from(bytes.len()).unwrap_or(0)
            }
            Self::RationalArray(items) => u32::try_from(items.len()).unwrap_or(0),
            Self::Short(_) | Self::Long(_) | Self::Rational(_, _) | Self::Srational(_, _) => 1,
        }
    }

    fn encoded_bytes(&self) -> Vec<u8> {
        match self {
            Self::Bytes(bytes) | Self::Ascii(bytes) | Self::Undefined(bytes) => bytes.clone(),
            Self::Short(v) => v.to_le_bytes().to_vec(),
            Self::Long(v) => v.to_le_bytes().to_vec(),
            Self::Rational(num, den) => {
                let mut buf = Vec::with_capacity(RATIONAL_BYTES);
                buf.extend_from_slice(&num.to_le_bytes());
                buf.extend_from_slice(&den.to_le_bytes());
                buf
            }
            Self::Srational(num, den) => {
                let mut buf = Vec::with_capacity(RATIONAL_BYTES);
                buf.extend_from_slice(&num.to_le_bytes());
                buf.extend_from_slice(&den.to_le_bytes());
                buf
            }
            Self::RationalArray(items) => {
                let mut buf = Vec::with_capacity(items.len() * RATIONAL_BYTES);
                for &(num, den) in items {
                    buf.extend_from_slice(&num.to_le_bytes());
                    buf.extend_from_slice(&den.to_le_bytes());
                }
                buf
            }
        }
    }
}

fn ascii_with_nul(text: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.bytes().filter(|&b| b != 0 && b.is_ascii()).collect();
    bytes.push(0);
    bytes
}

fn write_ifd_section(
    tiff_buf: &mut Vec<u8>,
    entries: &[(u16, IfdValue)],
) -> Result<(), CaptureError> {
    let entry_count = u16::try_from(entries.len()).map_err(|_| {
        CaptureError::new(CaptureErrorKind::Encode, "IFD entry count exceeds u16::MAX")
    })?;
    tiff_buf.extend_from_slice(&entry_count.to_le_bytes());

    let entries_start = tiff_buf.len();
    let table_bytes = entries.len() * IFD_ENTRY_BYTES;
    tiff_buf.resize(entries_start + table_bytes + IFD_NEXT_OFFSET_BYTES, 0);

    for (idx, (tag, val)) in entries.iter().enumerate() {
        let entry_offset = entries_start + idx * IFD_ENTRY_BYTES;
        tiff_buf[entry_offset..entry_offset + 2].copy_from_slice(&tag.to_le_bytes());
        tiff_buf[entry_offset + 2..entry_offset + 4]
            .copy_from_slice(&val.tiff_type().to_le_bytes());
        tiff_buf[entry_offset + 4..entry_offset + 8].copy_from_slice(&val.count().to_le_bytes());

        let raw = val.encoded_bytes();
        if raw.len() <= INLINE_VALUE_LIMIT {
            let mut inline = [0u8; INLINE_VALUE_LIMIT];
            inline[..raw.len()].copy_from_slice(&raw);
            tiff_buf[entry_offset + 8..entry_offset + 12].copy_from_slice(&inline);
        } else {
            if !tiff_buf.len().is_multiple_of(2) {
                tiff_buf.push(0);
            }
            let data_offset = u32::try_from(tiff_buf.len()).map_err(|_| {
                CaptureError::new(CaptureErrorKind::Encode, "TIFF IFD data offset overflow")
            })?;
            tiff_buf[entry_offset + 8..entry_offset + 12]
                .copy_from_slice(&data_offset.to_le_bytes());
            tiff_buf.extend_from_slice(&raw);
        }
    }
    if !tiff_buf.len().is_multiple_of(2) {
        tiff_buf.push(0);
    }
    Ok(())
}

fn patch_ifd0_sub_ifd_pointer(
    tiff_buf: &mut [u8],
    entry_index: usize,
    label: &str,
) -> Result<(), CaptureError> {
    let sub_ifd_offset = u32::try_from(tiff_buf.len()).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::Encode,
            format!("{label} SubIFD offset overflow"),
        )
    })?;
    let slot = MIN_TIFF_HEADER_BYTES + IFD_COUNT_BYTES + entry_index * IFD_ENTRY_BYTES + 8;
    tiff_buf[slot..slot + 4].copy_from_slice(&sub_ifd_offset.to_le_bytes());
    Ok(())
}

fn write_gps_ifd_section(
    tiff_buf: &mut Vec<u8>,
    gps_pointer_entry_idx: usize,
    gps: &GpsCoordinates,
) -> Result<(), CaptureError> {
    patch_ifd0_sub_ifd_pointer(tiff_buf, gps_pointer_entry_idx, "GPS")?;

    let mut gps_entries = vec![
        (
            TAG_GPS_VERSION_ID,
            IfdValue::Bytes(EXIF_GPS_VERSION_ID.to_vec()),
        ),
        (
            TAG_GPS_LATITUDE_REF,
            IfdValue::Ascii(ascii_with_nul(&gps.latitude_ref().to_string())),
        ),
        (
            TAG_GPS_LATITUDE,
            IfdValue::RationalArray(gps.latitude_dms_rationals().to_vec()),
        ),
        (
            TAG_GPS_LONGITUDE_REF,
            IfdValue::Ascii(ascii_with_nul(&gps.longitude_ref().to_string())),
        ),
        (
            TAG_GPS_LONGITUDE,
            IfdValue::RationalArray(gps.longitude_dms_rationals().to_vec()),
        ),
    ];
    if let Some(alt_rat) = gps.altitude_rational() {
        gps_entries.push((
            TAG_GPS_ALTITUDE_REF,
            IfdValue::Bytes(vec![gps.altitude_ref().unwrap_or(0)]),
        ));
        gps_entries.push((TAG_GPS_ALTITUDE, IfdValue::Rational(alt_rat.0, alt_rat.1)));
    }
    if let Some(unix_s) = gps.timestamp_utc_unix_s
        && let Ok(unix_s_i64) = i64::try_from(unix_s)
        && let Some(unix_ms) = unix_s_i64.checked_mul(MILLIS_PER_SECOND_I64)
    {
        let (year, month, day, hour, minute, second) = unix_ms_to_utc_ymdhms(unix_ms);
        gps_entries.push((
            TAG_GPS_TIMESTAMP,
            IfdValue::RationalArray(vec![
                (u32::from(hour), 1),
                (u32::from(minute), 1),
                (u32::from(second), 1),
            ]),
        ));
        gps_entries.push((
            TAG_GPS_DATE_STAMP,
            IfdValue::Ascii(ascii_with_nul(&format!("{year:04}:{month:02}:{day:02}"))),
        ));
    }
    write_ifd_section(tiff_buf, &gps_entries)
}

/// Builds the little-endian TIFF-structured EXIF body (`II*\0`, without the JPEG `Exif\0\0`
/// header) shared by JPEG APP1 segments, PNG `eXIf` chunks, JXL `Exif` boxes, and WebP `EXIF`
/// chunks.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if an IFD offset or entry count overflows.
pub fn build_exif_tiff_body(
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
) -> Result<Vec<u8>, CaptureError> {
    build_exif_tiff_body_for_color_space(
        exif,
        capture_time,
        crate::color_science::OutputColorSpace::Srgb,
    )
}

/// Builds the little-endian TIFF EXIF body with `ColorSpace` (`0xA001`) set to `1` (`sRGB`) for
/// [`crate::color_science::OutputColorSpace::Srgb`] and `0xFFFF` (`Uncalibrated`, ICC-governed)
/// for [`crate::color_science::OutputColorSpace::DisplayP3`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Encode`] if an IFD offset or entry count overflows.
pub fn build_exif_tiff_body_for_color_space(
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
    color_space: crate::color_science::OutputColorSpace,
) -> Result<Vec<u8>, CaptureError> {
    let mut tiff_buf = Vec::with_capacity(EXIF_TIFF_INITIAL_CAPACITY);
    tiff_buf.extend_from_slice(TIFF_LE_HEADER);
    let ifd0_offset = u32::try_from(MIN_TIFF_HEADER_BYTES).unwrap_or(8);
    tiff_buf.extend_from_slice(&ifd0_offset.to_le_bytes());

    let mut ifd0_entries = vec![
        (TAG_MAKE, IfdValue::Ascii(ascii_with_nul(&exif.make))),
        (TAG_MODEL, IfdValue::Ascii(ascii_with_nul(&exif.model))),
        (TAG_ORIENTATION, IfdValue::Short(exif.orientation)),
        (
            TAG_SOFTWARE,
            IfdValue::Ascii(ascii_with_nul(DEFAULT_EXIF_IDENTITY)),
        ),
    ];
    if let Some(time) = capture_time {
        ifd0_entries.push((
            TAG_DATE_TIME,
            IfdValue::Ascii(ascii_with_nul(&time.exif_datetime())),
        ));
    } else if let Some(dt) = &exif.date_time_original {
        ifd0_entries.push((TAG_DATE_TIME, IfdValue::Ascii(ascii_with_nul(dt))));
    }
    ifd0_entries.push((TAG_EXIF_IFD_POINTER, IfdValue::Long(0)));
    let exif_ptr_idx = ifd0_entries.len() - 1;
    let gps_ptr_idx = if exif.gps.is_some() {
        ifd0_entries.push((TAG_GPS_IFD_POINTER, IfdValue::Long(0)));
        Some(ifd0_entries.len() - 1)
    } else {
        None
    };
    write_ifd_section(&mut tiff_buf, &ifd0_entries)?;

    patch_ifd0_sub_ifd_pointer(&mut tiff_buf, exif_ptr_idx, "Exif")?;

    write_ifd_section(
        &mut tiff_buf,
        &exif_sub_ifd_entries(exif, capture_time, color_space),
    )?;

    if let (Some(gps), Some(ptr_idx)) = (&exif.gps, gps_ptr_idx) {
        write_gps_ifd_section(&mut tiff_buf, ptr_idx, gps)?;
    }
    Ok(tiff_buf)
}

fn push_optional_camera_exif_entries(entries: &mut Vec<(u16, IfdValue)>, exif: &PhotoExifMetadata) {
    if let Some(program) = exif.exposure_program {
        entries.push((TAG_EXPOSURE_PROGRAM, IfdValue::Short(program)));
    }
    if let Some(rei) = exif.recommended_exposure_index.filter(|&v| v > 0) {
        entries.push((
            TAG_SENSITIVITY_TYPE,
            IfdValue::Short(EXIF_SENSITIVITY_TYPE_REI),
        ));
        entries.push((TAG_RECOMMENDED_EXPOSURE_INDEX, IfdValue::Long(rei)));
    }
    if let Some((num, den)) = exif.exposure_bias_ev.filter(|&(_, d)| d != 0) {
        entries.push((TAG_EXPOSURE_BIAS_VALUE, IfdValue::Srational(num, den)));
    }
    if let Some(metering) = exif.metering_mode {
        entries.push((TAG_METERING_MODE, IfdValue::Short(metering)));
    }
    if let Some(flash) = exif.flash {
        entries.push((TAG_FLASH, IfdValue::Short(flash)));
    }
    if let Some(px) = exif.pixel_x_dimension.filter(|&v| v > 0) {
        entries.push((TAG_PIXEL_X_DIMENSION, IfdValue::Long(px)));
    }
    if let Some(py) = exif.pixel_y_dimension.filter(|&v| v > 0) {
        entries.push((TAG_PIXEL_Y_DIMENSION, IfdValue::Long(py)));
    }
    if let Some(exp_mode) = exif.exposure_mode {
        entries.push((TAG_EXPOSURE_MODE, IfdValue::Short(exp_mode)));
    }
    if let Some(wb) = exif.white_balance {
        entries.push((TAG_WHITE_BALANCE, IfdValue::Short(wb)));
    }
    if let Some((num, den)) = exif.digital_zoom_ratio.filter(|&(n, d)| n > 0 && d > 0) {
        entries.push((TAG_DIGITAL_ZOOM_RATIO, IfdValue::Rational(num, den)));
    }
    if let Some(spec) = exif
        .lens_specification
        .filter(|arr| arr.iter().all(|&(_, d)| d > 0))
    {
        entries.push((
            TAG_LENS_SPECIFICATION,
            IfdValue::RationalArray(spec.to_vec()),
        ));
    }
    if let Some(lens_make) = exif
        .lens_make
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        entries.push((TAG_LENS_MAKE, IfdValue::Ascii(ascii_with_nul(lens_make))));
    }
}

/// Exif `SubIFD` entries in ascending tag order.
fn exif_sub_ifd_entries(
    exif: &PhotoExifMetadata,
    capture_time: Option<CaptureTimestamp>,
    color_space: crate::color_science::OutputColorSpace,
) -> Vec<(u16, IfdValue)> {
    let (focal_num, focal_den) = focal_length_rational(exif.focal_length_mm);
    let mut entries = vec![(
        TAG_EXPOSURE_TIME,
        IfdValue::Rational(exif.exposure_time_num, exif.exposure_time_den.max(1)),
    )];
    if let Some((num, den)) = exif.f_number.filter(|&(n, d)| n > 0 && d > 0) {
        entries.push((TAG_F_NUMBER, IfdValue::Rational(num, den)));
    }
    entries.push((TAG_ISO_SPEED_RATINGS, IfdValue::Short(exif.iso_speed)));
    entries.push((
        TAG_EXIF_VERSION,
        IfdValue::Undefined(EXIF_VERSION_2_32.to_vec()),
    ));
    let subsec = if let Some(time) = capture_time {
        let datetime = ascii_with_nul(&time.exif_datetime());
        let offset = ascii_with_nul(&time.exif_offset());
        entries.extend([
            (TAG_DATE_TIME_ORIGINAL, IfdValue::Ascii(datetime.clone())),
            (TAG_DATE_TIME_DIGITIZED, IfdValue::Ascii(datetime)),
            (TAG_OFFSET_TIME, IfdValue::Ascii(offset.clone())),
            (TAG_OFFSET_TIME_ORIGINAL, IfdValue::Ascii(offset.clone())),
            (TAG_OFFSET_TIME_DIGITIZED, IfdValue::Ascii(offset)),
        ]);
        Some(ascii_with_nul(&time.exif_subsec()))
    } else {
        if let Some(dt) = &exif.date_time_original {
            let datetime = ascii_with_nul(dt);
            entries.push((TAG_DATE_TIME_ORIGINAL, IfdValue::Ascii(datetime.clone())));
            entries.push((TAG_DATE_TIME_DIGITIZED, IfdValue::Ascii(datetime)));
            if let Some(offset_str) = &exif.offset_time_original {
                let offset = ascii_with_nul(offset_str);
                entries.push((TAG_OFFSET_TIME, IfdValue::Ascii(offset.clone())));
                entries.push((TAG_OFFSET_TIME_ORIGINAL, IfdValue::Ascii(offset.clone())));
                entries.push((TAG_OFFSET_TIME_DIGITIZED, IfdValue::Ascii(offset)));
            }
        }
        exif.subsec_time_original
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ascii_with_nul)
    };
    if let Some(f_rat) = exif.f_number.filter(|&(n, d)| n > 0 && d > 0)
        && let Some((av_num, av_den)) = rational_f_number_to_apex(f_rat)
    {
        entries.push((TAG_APERTURE_VALUE, IfdValue::Rational(av_num, av_den)));
    }
    let effective_max_f = exif
        .max_aperture_f_number
        .filter(|&(n, d)| n > 0 && d > 0)
        .or_else(|| exif.f_number.filter(|&(n, d)| n > 0 && d > 0));
    if let Some(max_f_rat) = effective_max_f
        && let Some((mav_num, mav_den)) = rational_f_number_to_apex(max_f_rat)
    {
        entries.push((TAG_MAX_APERTURE_VALUE, IfdValue::Rational(mav_num, mav_den)));
    }
    entries.push((TAG_FOCAL_LENGTH, IfdValue::Rational(focal_num, focal_den)));
    if let Some(subsec_ascii) = subsec {
        entries.push((TAG_SUB_SEC_TIME_ORIGINAL, IfdValue::Ascii(subsec_ascii)));
    }
    let exif_color_space = match color_space {
        crate::color_science::OutputColorSpace::Srgb => EXIF_COLOR_SPACE_SRGB,
        crate::color_science::OutputColorSpace::DisplayP3 => EXIF_COLOR_SPACE_UNCALIBRATED,
    };
    entries.push((TAG_COLOR_SPACE, IfdValue::Short(exif_color_space)));
    entries.push((
        TAG_FOCAL_LENGTH_35MM,
        IfdValue::Short(exif.focal_length_35mm_equiv),
    ));
    entries.push((
        TAG_LENS_MODEL,
        IfdValue::Ascii(ascii_with_nul(&exif.lens_model)),
    ));
    push_optional_camera_exif_entries(&mut entries, exif);
    entries.sort_by_key(|(tag, _)| *tag);
    entries
}
