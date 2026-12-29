//! Hardware-SIMD JPEG XL 8-bit & 16-bit encoding (`jixel`) and bounded-Rayon SIMD wide-gamut
//! decoding (`jxl` `libjxl/jxl-rs` -> `RGB8` or `Linear Rec.2020`).

#![forbid(unsafe_code)]

use jixel::{
    ColorEncoding, EncodeConfig, Primaries, RenderingIntent, Speed, TransferFunction, WhitePoint,
    encode_image, encode_image_16bit, encode_image_f16, encode_image_f32,
};
#[cfg(not(target_arch = "wasm32"))]
use jixel::{FlMeta, encode_fast_lossless};
use jxl::api::{
    AlphaMode, Event, ExtraChannel, JxlColorEncoding, JxlColorProfile, JxlDecoder,
    JxlDecoderOptions, JxlOutputBuffer, JxlPixelFormat, JxlPrimaries, JxlTransferFunction,
    Orientation as JxlOrientation, ProfileLevel,
};

use crate::{
    icc::{DisplayP3TransferCurve, classify_icc_profile_bytes},
    jxl_color_simd::{
        JxlSourcePrimaries, JxlTransferCurve, convert_float_frame_to_rec2020_simd,
        convert_float_frame_to_rgb8_simd, encode_linear_rec2020_to_pq_flat_simd,
    },
    types::{
        DISPLAY_P3_ICC_PROFILE, DecodedRgb8, MAX_ENCODE_QUALITY, MIN_ENCODE_QUALITY,
        OutputColorSpace, PhotoEncodeError, PhotoMetadataPayloads, Rgb8Image, validate_quality,
    },
};

/// Maximum canvas edge accepted for JPEG XL encoding (`65,535` px).
pub const JXL_MAX_DIMENSION: u32 = u16::MAX as u32;
/// Unbounded scene-linear HDR upper clamp (`64.0` = `+6.0 EV` above diffuse white) preserved on JXL import.
pub const MAX_JXL_HDR_LINEAR: f32 = 64.0;
#[cfg(target_os = "android")]
const MAX_JXL_SAMPLES: usize = 64 * 1024 * 1024;
#[cfg(not(target_os = "android"))]
const MAX_JXL_SAMPLES: usize = 256 * 1024 * 1024;
const JXL_PQ_INTENSITY_TARGET_NITS: f32 = 10_000.0;
const JXL_F16_NEAR_LOSSLESS_DISTANCE: f32 = 0.05;

/// Floating-point HDR encoding mode for JPEG XL export from `Linear Rec.2020 (D65)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JxlHdrEncoding {
    /// IEEE-754 `f16` half-float `BT.2020` with SMPTE ST-2084 `PQ` transfer (`1.0` linear =
    /// `203 cd/m²` diffuse white, preserving up to `~49.26×` / `10,000 cd/m²` peak headroom).
    PqF16,
    /// Bit-exact lossless IEEE-754 `f32` modular `BT.2020` linear light (`[0.0, +inf)` finite
    /// non-negative radiance with 0-ULP round-trip on finite non-negative HDR values).
    LinearF32Lossless,
}

/// Metadata and optional ISO 21496-1 highlight-headroom gain map embedded into a JPEG XL file.
#[derive(Debug, Clone, Copy, Default)]
pub struct JxlMetadata<'a> {
    /// Optional ICC profile bytes (`sRGB` or `Display P3`).
    pub icc_profile: Option<&'a [u8]>,
    /// Optional raw TIFF EXIF payload (`II*\0...`, without `Exif\0\0`).
    pub exif_tiff: Option<&'a [u8]>,
    /// Optional UTF-8 Adobe XMP XML packet (`xml ` box).
    pub xmp: Option<&'a [u8]>,
    /// Optional shoulder-gated ISO 21496-1 gain map (`jhgm` box).
    #[cfg(feature = "gainmap")]
    pub gain_map: Option<&'a gainmap_iso::SynthesizedGainMap>,
}

/// Decoded wide-gamut `Linear Rec.2020 (D65)` float frame.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedJxlLinearRec2020 {
    /// Stored width in pixels.
    pub width: u32,
    /// Stored height in pixels.
    pub height: u32,
    /// `true` when source primaries exceed `sRGB` (`Display P3` or `BT.2020`) or transfer is `PQ`/`HLG`.
    pub is_wide_gamut: bool,
    /// Row-major `Linear Rec.2020 (D65)` `[R, G, B]` float triples.
    pub pixels: Vec<[f32; 3]>,
}

fn worker_threads() -> usize {
    #[cfg(target_arch = "wasm32")]
    {
        1
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4))
    }
}

fn infer_space(icc: Option<&[u8]>) -> OutputColorSpace {
    let Some(b) = icc else {
        return OutputColorSpace::Srgb;
    };
    if b == DISPLAY_P3_ICC_PROFILE || classify_icc_profile_bytes(b, None).is_some() {
        OutputColorSpace::DisplayP3
    } else {
        OutputColorSpace::Srgb
    }
}

fn build_base_cfg(quality: u8, space: OutputColorSpace, meta: &JxlMetadata<'_>) -> EncodeConfig {
    let q = quality.clamp(MIN_ENCODE_QUALITY, MAX_ENCODE_QUALITY);
    let lossless = q == MAX_ENCODE_QUALITY;
    let enc = match space {
        OutputColorSpace::Srgb => ColorEncoding::srgb(),
        OutputColorSpace::DisplayP3 => ColorEncoding::display_p3(),
    };
    let mut cfg = EncodeConfig::default()
        .with_color_encoding(enc)
        .with_num_threads(worker_threads())
        .with_speed(if q >= 92 { Speed::Fast } else { Speed::Fastest })
        .with_lossless(lossless);
    if !lossless {
        cfg = cfg.with_quality(f32::from(q));
    }
    if let Some(icc) = meta.icc_profile.filter(|b| !b.is_empty()) {
        cfg = cfg.with_icc_profile(icc.to_vec());
    }
    if let Some(exif) = meta.exif_tiff.filter(|b| !b.is_empty()) {
        cfg = cfg.with_exif(exif.to_vec());
    }
    if let Some(xmp) = meta.xmp.filter(|b| !b.is_empty()) {
        cfg = cfg.with_xmp(xmp.to_vec());
    }
    cfg
}

#[cfg(feature = "gainmap")]
fn build_cfg(
    quality: u8,
    space: OutputColorSpace,
    meta: &JxlMetadata<'_>,
) -> Result<EncodeConfig, PhotoEncodeError> {
    let cfg = build_base_cfg(quality, space, meta);
    if let Some(gm) = meta.gain_map {
        let gamut = match space {
            OutputColorSpace::Srgb => gainmap_iso::GainMapGamut::Srgb,
            OutputColorSpace::DisplayP3 => gainmap_iso::GainMapGamut::DisplayP3,
        };
        return Ok(cfg.with_gain_map(
            gm.to_jixel_gain_map(gamut)
                .map_err(|err| PhotoEncodeError::Jxl(err.to_string()))?,
        ));
    }
    Ok(cfg)
}

fn check_dims(width: u32, height: u32) -> Result<(usize, usize), PhotoEncodeError> {
    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::Jxl(format!(
            "JPEG XL dimensions {width}x{height} outside 1..={JXL_MAX_DIMENSION}"
        )));
    }
    if width > JXL_MAX_DIMENSION || height > JXL_MAX_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    Ok((width as usize, height as usize))
}

/// Encodes packed `RGB8` bytes as hardware-SIMD JPEG XL (`q == 100` Modular lossless, `1..=99` XYB).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] if dimensions/buffer size are invalid or JPEG XL encoding fails.
pub fn encode_rgb8_jxl_slice(
    pixels: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    metadata: JxlMetadata<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let (w, h) = check_dims(width, height)?;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(3))
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if expected != pixels.len() {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected,
            actual: pixels.len(),
        });
    }
    let space = infer_space(metadata.icc_profile);
    #[cfg(not(target_arch = "wasm32"))]
    {
        #[cfg(feature = "gainmap")]
        let has_gm = metadata.gain_map.is_some();
        #[cfg(not(feature = "gainmap"))]
        let has_gm = false;
        let has_icc = metadata.icc_profile.is_some_and(|b| !b.is_empty());
        // `jixel::encode_fast_lossless` sizes its multi-group header `BitWriter` without reserving
        // space for `append_icc_stream`, which panics on >256x256 images with an embedded ICC
        // profile; route ICC-bearing lossless encodes through `encode_image`.
        if quality >= MAX_ENCODE_QUALITY && !has_gm && !has_icc {
            let fl = FlMeta {
                alpha_premultiplied: false,
                orientation: jixel::Orientation::Normal,
                white_point: WhitePoint::D65,
                primaries: match space {
                    OutputColorSpace::Srgb => Primaries::Bt709,
                    OutputColorSpace::DisplayP3 => Primaries::Smpte431,
                },
                transfer: TransferFunction::Srgb,
                rendering_intent: RenderingIntent::Relative,
                intrinsic_size: None,
                icc: None,
                exif: metadata
                    .exif_tiff
                    .filter(|b| !b.is_empty())
                    .map(<[u8]>::to_vec),
                xmp: metadata.xmp.filter(|b| !b.is_empty()).map(<[u8]>::to_vec),
                num_threads: worker_threads(),
            };
            return encode_fast_lossless(pixels, w, h, jixel::ColorSpace::Rgb, false, &fl)
                .map_err(|e| PhotoEncodeError::Jxl(e.to_string()));
        }
    }
    #[cfg(feature = "gainmap")]
    let cfg = build_cfg(quality, space, &metadata)?;
    #[cfg(not(feature = "gainmap"))]
    let cfg = build_base_cfg(quality, space, &metadata);
    encode_image(pixels, w, h, &cfg).map_err(|e| PhotoEncodeError::Jxl(e.to_string()))
}

/// Encodes packed 16-bit `RGB16` samples as high-bit-depth JPEG XL (`sRGB` or `Display P3`).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] if dimensions/sample count are invalid or encoding fails.
pub fn encode_rgb16_jxl_slice(
    samples: &[u16],
    width: u32,
    height: u32,
    quality: u8,
    space: OutputColorSpace,
    metadata: JxlMetadata<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let (w, h) = check_dims(width, height)?;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(3))
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if expected != samples.len() {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected,
            actual: samples.len(),
        });
    }
    #[cfg(feature = "gainmap")]
    let cfg = build_cfg(quality, space, &metadata)?;
    #[cfg(not(feature = "gainmap"))]
    let cfg = build_base_cfg(quality, space, &metadata);
    encode_image_16bit(samples, w, h, &cfg).map_err(|e| PhotoEncodeError::Jxl(e.to_string()))
}

/// Encodes unbounded `Linear Rec.2020 (D65)` HDR pixels (`1.0` = `203 cd/m²` diffuse white) as
/// floating-point HDR JPEG XL (`PqF16` via `jixel::encode_image_f16` with native `BT.2020` +
/// `SMPTE ST-2084` CICP signaling, or `LinearF32Lossless` via `jixel::encode_image_f32` modular
/// lossless `BT.2020` linear).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid quality, zero/oversized dimensions, buffer mismatch, or
/// JPEG XL encoder failure.
pub fn encode_linear_rec2020_jxl_hdr(
    linear_rec2020: &[[f32; 3]],
    width: u32,
    height: u32,
    quality: u8,
    encoding: JxlHdrEncoding,
    metadata: JxlMetadata<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let q = validate_quality(quality)?;
    let (w, h) = check_dims(width, height)?;
    let expected_px = w
        .checked_mul(h)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if linear_rec2020.len() != expected_px {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected: expected_px,
            actual: linear_rec2020.len(),
        });
    }
    let attach_exif_xmp = |mut cfg: EncodeConfig| -> EncodeConfig {
        if let Some(exif) = metadata.exif_tiff.filter(|b| !b.is_empty()) {
            cfg = cfg.with_exif(exif.to_vec());
        }
        if let Some(xmp) = metadata.xmp.filter(|b| !b.is_empty()) {
            cfg = cfg.with_xmp(xmp.to_vec());
        }
        cfg
    };
    match encoding {
        JxlHdrEncoding::PqF16 => {
            let pq_flat = encode_linear_rec2020_to_pq_flat_simd(linear_rec2020);
            let mut cfg = EncodeConfig::default()
                .with_color_encoding(ColorEncoding::bt2020_pq())
                .with_intensity_target(JXL_PQ_INTENSITY_TARGET_NITS)
                .with_num_threads(worker_threads())
                .with_speed(if q >= MAX_ENCODE_QUALITY {
                    Speed::Fast
                } else {
                    Speed::Fastest
                });
            cfg = if q >= MAX_ENCODE_QUALITY {
                cfg.with_distance(JXL_F16_NEAR_LOSSLESS_DISTANCE)
            } else {
                cfg.with_quality(f32::from(q))
            };
            let cfg = attach_exif_xmp(cfg);
            encode_image_f16(&pq_flat, w, h, &cfg).map_err(|e| PhotoEncodeError::Jxl(e.to_string()))
        }
        JxlHdrEncoding::LinearF32Lossless => {
            let mut flat = Vec::with_capacity(expected_px.saturating_mul(3));
            for &[r, g, b] in linear_rec2020 {
                flat.push(if r.is_finite() { r.max(0.0) } else { 0.0 });
                flat.push(if g.is_finite() { g.max(0.0) } else { 0.0 });
                flat.push(if b.is_finite() { b.max(0.0) } else { 0.0 });
            }
            let cfg = attach_exif_xmp(
                EncodeConfig::default()
                    .with_color_encoding(ColorEncoding {
                        white_point: WhitePoint::D65,
                        primaries: Primaries::Bt2020,
                        transfer: TransferFunction::Linear,
                        rendering_intent: RenderingIntent::Relative,
                    })
                    .with_num_threads(worker_threads())
                    .with_lossless(true),
            );
            encode_image_f32(&flat, w, h, &cfg).map_err(|e| PhotoEncodeError::Jxl(e.to_string()))
        }
    }
}

/// Encodes [`Rgb8Image`] as JPEG XL at `quality` (`1..=100`) with [`PhotoMetadataPayloads`].
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid quality, mismatched buffer size, or encoder failure.
pub fn encode_rgb8_jxl(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let q = validate_quality(quality)?;
    image.validate()?;
    encode_rgb8_jxl_slice(
        image.pixels,
        image.width,
        image.height,
        q,
        JxlMetadata {
            icc_profile: metadata.icc_profile,
            exif_tiff: metadata.exif_tiff,
            xmp: metadata.xmp_packet,
            #[cfg(feature = "gainmap")]
            gain_map: None,
        },
    )
}

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
struct BoundedRayonRunner(usize);

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
impl jxl::api::JxlParallelRunner for BoundedRayonRunner {
    fn run(
        &mut self,
        num: usize,
        fun: &jxl::api::JxlParallelRunnerFun<'_>,
    ) -> jxl::error::Result<()> {
        use rayon::prelude::*;
        (0..num).into_par_iter().try_for_each(fun)
    }

    fn num_threads(&self) -> usize {
        self.0
    }
}

const fn map_trc(tf: &JxlTransferFunction) -> JxlTransferCurve {
    match tf {
        JxlTransferFunction::Linear => JxlTransferCurve::Linear,
        JxlTransferFunction::SRGB => JxlTransferCurve::Srgb,
        JxlTransferFunction::BT709 => JxlTransferCurve::Bt709,
        JxlTransferFunction::PQ => JxlTransferCurve::Pq,
        JxlTransferFunction::HLG => JxlTransferCurve::Hlg,
        JxlTransferFunction::DCI => JxlTransferCurve::Dci,
        JxlTransferFunction::Gamma(g) => JxlTransferCurve::Gamma(*g),
    }
}

struct FloatFrame {
    width: u32,
    height: u32,
    samples: Vec<f32>,
    has_alpha: bool,
    profile: Option<JxlColorProfile>,
}

fn step_jxl_decode(
    dec: &mut JxlDecoder,
    input: &mut &[u8],
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))] runner: &mut BoundedRayonRunner,
    (w, h, has_alpha): (usize, usize, bool),
    main_f32: &mut [f32],
    extra_bufs: &mut [Vec<f32>],
    want_px: bool,
) -> Result<Event, PhotoEncodeError> {
    let res = if want_px {
        let main_rb = w * (if has_alpha { 4 } else { 3 }) * size_of::<f32>();
        let ext_rb = w * size_of::<f32>();
        let mut bufs = Vec::with_capacity(1 + extra_bufs.len());
        bufs.push(JxlOutputBuffer::new_with_stride(
            bytemuck::cast_slice_mut(main_f32),
            h,
            main_rb,
            main_rb,
        ));
        for ex in extra_bufs {
            bufs.push(JxlOutputBuffer::new_with_stride(
                bytemuck::cast_slice_mut(ex),
                h,
                ext_rb,
                ext_rb,
            ));
        }
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        {
            dec.process(input, Some(&mut bufs), Some(runner))
        }
        #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
        {
            dec.process(input, Some(&mut bufs), None)
        }
    } else {
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        {
            dec.process(input, None, Some(runner))
        }
        #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
        {
            dec.process(input, None, None)
        }
    };
    res.map_err(|e| PhotoEncodeError::Jxl(format!("JXL decode failed: {e}")))
}

fn allocate_jxl_planes(
    w: usize,
    h: usize,
    has_alpha: bool,
    extras: usize,
) -> Result<(Vec<f32>, Vec<Vec<f32>>), PhotoEncodeError> {
    let main_ch = if has_alpha { 4_usize } else { 3_usize };
    let extra_ch = extras.saturating_sub(usize::from(has_alpha));
    let total_ch = main_ch
        .checked_add(extra_ch)
        .ok_or_else(|| PhotoEncodeError::Jxl("JXL channel count overflow".to_owned()))?;
    let px = w
        .checked_mul(h)
        .ok_or_else(|| PhotoEncodeError::Jxl("JXL pixel count overflow".to_owned()))?;
    let total_samples = px
        .checked_mul(total_ch)
        .ok_or_else(|| PhotoEncodeError::Jxl("JXL sample count overflow".to_owned()))?;
    if total_samples > MAX_JXL_SAMPLES {
        return Err(PhotoEncodeError::Jxl(format!(
            "JXL sample count {total_samples} exceeds limit {MAX_JXL_SAMPLES}"
        )));
    }
    let main_len = px
        .checked_mul(main_ch)
        .ok_or_else(|| PhotoEncodeError::Jxl("JXL main plane length overflow".to_owned()))?;
    let mut main_f32 = Vec::new();
    main_f32
        .try_reserve_exact(main_len)
        .map_err(|err| PhotoEncodeError::Jxl(format!("JXL main plane allocation failed: {err}")))?;
    main_f32.resize(main_len, 0.0_f32);
    let mut extra_bufs = Vec::new();
    extra_bufs.try_reserve_exact(extra_ch).map_err(|err| {
        PhotoEncodeError::Jxl(format!("JXL extra buffer list allocation failed: {err}"))
    })?;
    for _ in 0..extra_ch {
        let mut plane = Vec::new();
        plane.try_reserve_exact(px).map_err(|err| {
            PhotoEncodeError::Jxl(format!("JXL extra plane allocation failed: {err}"))
        })?;
        plane.resize(px, 0.0_f32);
        extra_bufs.push(plane);
    }
    Ok((main_f32, extra_bufs))
}

fn decode_float_frame(
    jxl_bytes: &[u8],
    adjust_orientation: bool,
) -> Result<FloatFrame, PhotoEncodeError> {
    let mut opts = JxlDecoderOptions::default();
    opts.adjust_orientation = adjust_orientation;
    opts.alpha_mode = AlphaMode::Unpremultiplied;
    opts.sample_limit = Some(MAX_JXL_SAMPLES);
    opts.max_profile_level = ProfileLevel::Main10;
    let mut dec = JxlDecoder::new(opts);
    let mut input = jxl_bytes;
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let mut runner = BoundedRayonRunner(worker_threads());
    let (mut w, mut h, mut has_alpha, mut extras) = (0_usize, 0_usize, false, 0_usize);
    let mut profile: Option<JxlColorProfile> = None;
    let mut main_f32: Vec<f32> = Vec::new();
    let mut extra_bufs: Vec<Vec<f32>> = Vec::new();
    let mut want_px = false;

    loop {
        let ev = step_jxl_decode(
            &mut dec,
            &mut input,
            #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
            &mut runner,
            (w, h, has_alpha),
            &mut main_f32,
            &mut extra_bufs,
            want_px,
        )?;

        match ev {
            Event::NeedMoreInput { .. } => {
                if input.is_empty() {
                    dec.close_input();
                    return Err(PhotoEncodeError::Jxl(
                        "truncated JPEG XL bitstream".to_owned(),
                    ));
                }
            }
            Event::BasicInfo => {
                let info = dec
                    .basic_info()
                    .ok_or_else(|| PhotoEncodeError::Jxl("missing JXL BasicInfo".to_owned()))?;
                (w, h) = info.size;
                if w == 0 || h == 0 {
                    return Err(PhotoEncodeError::Jxl(
                        "JXL image has zero dimensions".to_owned(),
                    ));
                }
                extras = info.extra_channels.len();
                has_alpha = info
                    .extra_channels
                    .iter()
                    .any(|c| matches!(c.ec_type, ExtraChannel::Alpha));
                let fmt = if has_alpha {
                    JxlPixelFormat::rgba_f32(extras.saturating_sub(1))
                } else {
                    JxlPixelFormat::rgb_f32(extras)
                };
                dec.set_pixel_format(fmt)
                    .map_err(|e| PhotoEncodeError::Jxl(format!("JXL pixel format failed: {e}")))?;
                profile = dec
                    .output_color_profile()
                    .or_else(|| dec.embedded_color_profile())
                    .cloned();
            }
            Event::FrameHeader => {
                (main_f32, extra_bufs) = allocate_jxl_planes(w, h, has_alpha, extras)?;
                want_px = true;
            }
            Event::FrameComplete { .. } => {
                return Ok(FloatFrame {
                    width: u32::try_from(w)
                        .map_err(|_| PhotoEncodeError::Jxl("JXL width exceeds u32".to_owned()))?,
                    height: u32::try_from(h)
                        .map_err(|_| PhotoEncodeError::Jxl("JXL height exceeds u32".to_owned()))?,
                    samples: main_f32,
                    has_alpha,
                    profile,
                });
            }
            Event::Complete => {
                return Err(PhotoEncodeError::Jxl(
                    "JXL stream contained no image frame".to_owned(),
                ));
            }
        }
    }
}

/// Inspects the TIFF orientation code (`1..=8`) declared in the JPEG XL codestream `BasicInfo`
/// without decoding pixel groups.
#[must_use]
pub fn extract_jxl_tiff_orientation_code(jxl_bytes: &[u8]) -> u16 {
    let mut dec = JxlDecoder::new(JxlDecoderOptions::default());
    let mut input = jxl_bytes;
    while let Ok(ev) = dec.process(&mut input, None, None) {
        if matches!(ev, Event::BasicInfo) {
            return dec.basic_info().map_or(1, |i| match i.orientation {
                JxlOrientation::Identity => 1,
                JxlOrientation::FlipHorizontal => 2,
                JxlOrientation::Rotate180 => 3,
                JxlOrientation::FlipVertical => 4,
                JxlOrientation::Transpose => 5,
                JxlOrientation::Rotate90Cw => 6,
                JxlOrientation::AntiTranspose => 7,
                JxlOrientation::Rotate90Ccw => 8,
            });
        }
        if matches!(ev, Event::NeedMoreInput { .. }) && input.is_empty() {
            break;
        }
    }
    1
}

/// Decodes a JPEG XL file into stored-orientation 8-bit `RGB8` plus any detected `Display P3` TRC.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jxl`] on corrupt bitstreams or unsupported dimensions.
pub fn decode_jxl_raw_rgb8(
    jxl_bytes: &[u8],
) -> Result<(DecodedRgb8, Option<DisplayP3TransferCurve>), PhotoEncodeError> {
    let f = decode_float_frame(jxl_bytes, false)?;
    let (p3, curve, bt2020_to_p3) = match f.profile.as_ref() {
        Some(JxlColorProfile::Icc(icc)) => (classify_icc_profile_bytes(icc, None), None, false),
        Some(JxlColorProfile::Simple(JxlColorEncoding::RgbColorSpace {
            primaries,
            transfer_function,
            ..
        })) => {
            let c = (!matches!(transfer_function, JxlTransferFunction::SRGB)
                || matches!(primaries, JxlPrimaries::BT2100))
            .then(|| map_trc(transfer_function));
            match primaries {
                JxlPrimaries::P3 => (Some(DisplayP3TransferCurve::SrgbPiecewise), c, false),
                JxlPrimaries::BT2100 => (
                    Some(DisplayP3TransferCurve::SrgbPiecewise),
                    Some(map_trc(transfer_function)),
                    true,
                ),
                JxlPrimaries::SRGB | JxlPrimaries::Chromaticities { .. } => (None, c, false),
            }
        }
        Some(JxlColorProfile::Simple(JxlColorEncoding::GrayscaleColorSpace {
            transfer_function,
            ..
        })) => (
            None,
            (!matches!(transfer_function, JxlTransferFunction::SRGB))
                .then(|| map_trc(transfer_function)),
            false,
        ),
        Some(JxlColorProfile::Simple(JxlColorEncoding::XYB { .. })) | None => {
            (None, Some(JxlTransferCurve::Linear), false)
        }
    };
    let pixels = convert_float_frame_to_rgb8_simd(
        &f.samples,
        f.has_alpha,
        curve,
        bt2020_to_p3,
        MAX_JXL_HDR_LINEAR,
    );
    Ok((
        DecodedRgb8 {
            width: f.width,
            height: f.height,
            pixels,
        },
        p3,
    ))
}

#[cfg(feature = "gainmap")]
fn apply_jxl_jhgm_gain_map_if_present(
    jxl_bytes: &[u8],
    base_pixels: &mut Vec<[f32; 3]>,
    width: u32,
    height: u32,
) -> bool {
    let Some(jhgm_box) = crate::jxl_container::extract_jxl_gain_map_box(jxl_bytes) else {
        return false;
    };
    let Ok(bundle) = gainmap_iso::parse_jhgm_bundle(&jhgm_box) else {
        return false;
    };
    let max_headroom = bundle
        .params
        .alternate_hdr_headroom
        .max(bundle.params.base_hdr_headroom)
        .max(0.0);
    if max_headroom <= gainmap_iso::HEADROOM_ACTIVE_EPSILON {
        return false;
    }
    let Ok(gm_frame) = decode_float_frame(bundle.codestream, false) else {
        return false;
    };
    let stride = if gm_frame.has_alpha { 4 } else { 3 };
    let gm_px = (gm_frame.width as usize).saturating_mul(gm_frame.height as usize);
    let mut samples = Vec::with_capacity(gm_px);
    for px in gm_frame.samples.chunks_exact(stride).take(gm_px) {
        let v = if px[0].is_finite() {
            px[0].clamp(0.0, 1.0)
        } else {
            0.0
        };
        samples.push(v);
    }
    if samples.len() != gm_px {
        return false;
    }
    let decoded_gm = gainmap_iso::DecodedGainMap {
        width: gm_frame.width,
        height: gm_frame.height,
        channels: 1,
        samples,
        params: bundle.params,
    };
    let Ok(hdr) = gainmap_iso::reconstruct_hdr_linear_rgb(
        base_pixels,
        width,
        height,
        &decoded_gm,
        Some(max_headroom),
    ) else {
        return false;
    };
    *base_pixels = hdr;
    true
}

/// Decodes a JPEG XL file directly into stored-orientation wide-gamut `Linear Rec.2020 (D65)`,
/// honoring `moxcms` ICC v2/v4 profiles, unbounded `[0.0..=64.0]` HDR transfers (PQ/HLG OOTF/Linear),
/// and ISO 21496-1 `jhgm` gain-map reconstruction.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jxl`] on corrupt bitstreams or unsupported dimensions.
pub fn decode_jxl_to_linear_rec2020(
    jxl_bytes: &[u8],
) -> Result<DecodedJxlLinearRec2020, PhotoEncodeError> {
    let f = decode_float_frame(jxl_bytes, false)?;
    if let Some(JxlColorProfile::Icc(icc)) = f.profile.as_ref() {
        let stride = if f.has_alpha { 4 } else { 3 };
        let px_count = (f.width as usize).saturating_mul(f.height as usize);
        let mut rgb_f32 = Vec::with_capacity(px_count.saturating_mul(3));
        let mut alphas = Vec::new();
        if f.has_alpha {
            alphas.reserve(px_count);
        }
        for chunk in f.samples.chunks_exact(stride).take(px_count) {
            rgb_f32.extend_from_slice(&chunk[..3]);
            if f.has_alpha {
                alphas.push(chunk[3]);
            }
        }
        if let Ok((mut pixels, space)) =
            crate::icc_cmm::transform_icc_rgb_f32_to_linear_rec2020(&rgb_f32, icc)
        {
            if f.has_alpha {
                for (px, &a) in pixels.iter_mut().zip(&alphas) {
                    let ac = if a.is_finite() {
                        a.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    *px = [px[0] * ac, px[1] * ac, px[2] * ac];
                }
            }
            #[cfg(feature = "gainmap")]
            let has_gm =
                apply_jxl_jhgm_gain_map_if_present(jxl_bytes, &mut pixels, f.width, f.height);
            #[cfg(not(feature = "gainmap"))]
            let has_gm = false;
            return Ok(DecodedJxlLinearRec2020 {
                width: f.width,
                height: f.height,
                is_wide_gamut: space.is_wide_gamut() || has_gm,
                pixels,
            });
        }
    }
    let (prim, curve, wide) = match f.profile.as_ref() {
        Some(JxlColorProfile::Icc(icc)) => match classify_icc_profile_bytes(icc, None) {
            Some(DisplayP3TransferCurve::SrgbPiecewise) => {
                (JxlSourcePrimaries::DisplayP3, JxlTransferCurve::Srgb, true)
            }
            Some(DisplayP3TransferCurve::PureGamma(g)) => (
                JxlSourcePrimaries::DisplayP3,
                JxlTransferCurve::Gamma(g),
                true,
            ),
            None => (JxlSourcePrimaries::Srgb, JxlTransferCurve::Srgb, false),
        },
        Some(JxlColorProfile::Simple(JxlColorEncoding::RgbColorSpace {
            primaries,
            transfer_function,
            ..
        })) => {
            let p = match primaries {
                JxlPrimaries::P3 => JxlSourcePrimaries::DisplayP3,
                JxlPrimaries::BT2100 => JxlSourcePrimaries::Rec2020,
                JxlPrimaries::SRGB | JxlPrimaries::Chromaticities { .. } => {
                    JxlSourcePrimaries::Srgb
                }
            };
            let c = map_trc(transfer_function);
            let is_wide = !matches!(p, JxlSourcePrimaries::Srgb)
                || matches!(c, JxlTransferCurve::Pq | JxlTransferCurve::Hlg);
            (p, c, is_wide)
        }
        Some(JxlColorProfile::Simple(JxlColorEncoding::GrayscaleColorSpace {
            transfer_function,
            ..
        })) => (JxlSourcePrimaries::Srgb, map_trc(transfer_function), false),
        Some(JxlColorProfile::Simple(JxlColorEncoding::XYB { .. })) | None => {
            (JxlSourcePrimaries::Srgb, JxlTransferCurve::Linear, false)
        }
    };
    let pixels = convert_float_frame_to_rec2020_simd(
        &f.samples,
        f.has_alpha,
        curve,
        prim,
        MAX_JXL_HDR_LINEAR,
    );
    #[cfg(feature = "gainmap")]
    let (pixels, wide) = {
        let mut pixels = pixels;
        let has_gm = apply_jxl_jhgm_gain_map_if_present(jxl_bytes, &mut pixels, f.width, f.height);
        (pixels, wide || has_gm)
    };
    Ok(DecodedJxlLinearRec2020 {
        width: f.width,
        height: f.height,
        is_wide_gamut: wide,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jxl_lossless_encode_and_decode_roundtrip_without_rayon() {
        let (width, height) = (16_u32, 12_u32);
        let pixels: Vec<u8> = (0..(width * height) as usize)
            .flat_map(|i| {
                let r = u8::try_from((i * 7) % 256).unwrap_or(0);
                let g = u8::try_from((i * 13) % 256).unwrap_or(0);
                let b = u8::try_from((i * 29) % 256).unwrap_or(0);
                [r, g, b]
            })
            .collect();
        let encoded =
            encode_rgb8_jxl_slice(&pixels, width, height, 100, JxlMetadata::default()).unwrap();
        let (decoded_rgb, _) = decode_jxl_raw_rgb8(&encoded).unwrap();
        assert_eq!((decoded_rgb.width, decoded_rgb.height), (width, height));
        assert_eq!(decoded_rgb.pixels, pixels);
        let decoded_lin = decode_jxl_to_linear_rec2020(&encoded).unwrap();
        assert_eq!((decoded_lin.width, decoded_lin.height), (width, height));
        assert_eq!(decoded_lin.pixels.len(), (width * height) as usize);
    }

    #[test]
    fn jxl_lossless_multigroup_with_and_without_icc_roundtrips_cleanly() {
        const WIDTH: u32 = 320;
        const HEIGHT: u32 = 288;
        let pixels: Vec<u8> = (0..(WIDTH * HEIGHT) as usize)
            .flat_map(|i| {
                let r = u8::try_from((i * 7) % 256).unwrap_or(0);
                let g = u8::try_from((i * 13) % 256).unwrap_or(0);
                let b = u8::try_from((i * 29) % 256).unwrap_or(0);
                [r, g, b]
            })
            .collect();
        // Multi-group (>256x256) without ICC exercises `FlMeta::num_threads` in `encode_fast_lossless`.
        let no_icc =
            encode_rgb8_jxl_slice(&pixels, WIDTH, HEIGHT, 100, JxlMetadata::default()).unwrap();
        let (dec_no_icc, _) = decode_jxl_raw_rgb8(&no_icc).unwrap();
        assert_eq!(dec_no_icc.pixels, pixels);

        // Multi-group (>256x256) with embedded ICC must not hit `jixel`'s fixed header-buffer panic.
        let with_icc = encode_rgb8_jxl_slice(
            &pixels,
            WIDTH,
            HEIGHT,
            100,
            JxlMetadata {
                icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
                ..JxlMetadata::default()
            },
        )
        .unwrap();
        let (dec_with_icc, _) = decode_jxl_raw_rgb8(&with_icc).unwrap();
        assert_eq!(dec_with_icc.pixels, pixels);
    }
}
