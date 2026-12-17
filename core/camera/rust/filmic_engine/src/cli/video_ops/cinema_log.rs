//! Cinema camera log IDT (`ARRI LogC4`, `RED Log3G10`, `DaVinci Intermediate`, `FilmLight T-Log`,
//! `S-Log3`, `F-Log2`, `V-Log`, `ARRI LogC3`) and `PQ ST-2084` P010 stream decoding for
//! `filmic video develop`.

use std::io::{Read, Write};

use wide::f32x8;
use yuv_log::{
    CinemaLogCurve, PQ_DIFFUSE_WHITE_NITS, PQ_REFERENCE_PEAK_NITS,
    decode_cinema_log_plane_to_linear_rec2020_simd, pq_st2084_eotf, pq_st2084_eotf_simd,
};

use super::{FramePumpOutcome, FramePumpSpec, read_exact_or_eof};
use crate::{
    constants::RGB_CHANNELS,
    native_video_bridge::develop_session::NegativeTransfer,
    pipeline::grading::grade_scene_rec2020_plane_into_or_fallback,
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
    video_pipeline::{
        VideoGradeTimelineEnvelope, evaluate_video_timeline_for_frame,
        prepare_log_video_frame_recipe,
    },
};

const P010_SHIFT: u32 = 6;
const VIDEO_Y_OFFSET_10BIT: f32 = 64.0;
const VIDEO_Y_SCALE_10BIT: f32 = 876.0;
const VIDEO_C_OFFSET_10BIT: f32 = 512.0;
const VIDEO_C_SCALE_10BIT: f32 = 896.0;
const BT2020_R_CR: f32 = 1.4746;
const BT2020_G_CB: f32 = 0.164_553;
const BT2020_G_CR: f32 = 0.571_353;
const BT2020_B_CB: f32 = 1.8814;
const OPAQUE_ALPHA: u8 = 0xFF;
const BGRA_CHANNELS: usize = 4;
const SIMD_LANES: usize = 8;
const PQ_TO_DIFFUSE_WHITE_SCALE: f32 = PQ_REFERENCE_PEAK_NITS / PQ_DIFFUSE_WHITE_NITS;

/// Resolved video input transfer covering native [`NegativeTransfer`] profiles, all 8 cinema log
/// camera IDTs, and `ITU-R BT.2100` `PQ ST-2084` (`203 cd/m²` diffuse white = `1.0` linear).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VideoInputTransfer {
    /// Native `VideoDevelopSession` transfer (`Sdr`, `Hlg10`, `AcesCct`, `AppleLog`).
    Native(NegativeTransfer),
    /// Cinema camera log curve + native wide-gamut IDT (`ARRI LogC4`, `RED Log3G10`,
    /// `DaVinci Intermediate`, `FilmLight T-Log`, `S-Log3`, `F-Log2`, `V-Log`, `ARRI LogC3`).
    CinemaLog(CinemaLogCurve),
    /// `ITU-R BT.2100` `SMPTE ST-2084` 10-bit PQ (`BT.2020` primaries).
    PqSt2084,
}

impl VideoInputTransfer {
    /// Canonical lowercase CLI/JSON transfer label.
    #[must_use]
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Native(NegativeTransfer::Sdr) => "sdr",
            Self::Native(NegativeTransfer::AcesCct) | Self::CinemaLog(CinemaLogCurve::AcesCct) => {
                "aces-cct"
            }
            Self::Native(NegativeTransfer::Hlg10) | Self::CinemaLog(CinemaLogCurve::HlgBt2408) => {
                "hlg10"
            }
            Self::Native(NegativeTransfer::AppleLog)
            | Self::CinemaLog(CinemaLogCurve::AppleLog) => "apple-log",
            Self::CinemaLog(CinemaLogCurve::SonySLog3) => "s-log3",
            Self::CinemaLog(CinemaLogCurve::FujiFLog2) => "f-log2",
            Self::CinemaLog(CinemaLogCurve::PanasonicVLog) => "v-log",
            Self::CinemaLog(CinemaLogCurve::ArriLogC3) => "arri-logc3",
            Self::CinemaLog(CinemaLogCurve::ArriLogC4) => "arri-logc4",
            Self::CinemaLog(CinemaLogCurve::RedLog3G10) => "red-log3g10",
            Self::CinemaLog(CinemaLogCurve::DaVinciIntermediate) => "davinci-intermediate",
            Self::CinemaLog(CinemaLogCurve::FilmLightTLog) => "filmlight-tlog",
            Self::PqSt2084 => "pq-st2084",
        }
    }

    /// Returns `true` when this transfer requires 10-bit `P010` input frames.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub(super) const fn is_p010(self) -> bool {
        !matches!(self, Self::Native(NegativeTransfer::Sdr))
    }

    /// Maps to [`NegativeTransfer`] for recipe working-space preparation (`Raw` vs `Rgb`).
    #[must_use]
    pub(super) const fn recipe_transfer(self) -> NegativeTransfer {
        match self {
            Self::Native(native) => native,
            Self::CinemaLog(_) | Self::PqSt2084 => NegativeTransfer::Hlg10,
        }
    }
}

fn unpack_p010_bt2020_to_normalized_rgb(
    y_plane: &[u8],
    y_stride: usize,
    uv_plane: &[u8],
    uv_stride: usize,
    width: usize,
    height: usize,
    dst_norm_rgb: &mut [[f32; RGB_CHANNELS]],
) {
    for row in 0..height {
        let y_row = &y_plane[row * y_stride..row * y_stride + width * 2];
        let uv_row_idx = row / 2;
        let uv_row = &uv_plane[uv_row_idx * uv_stride..];
        let out_row = &mut dst_norm_rgb[row * width..(row + 1) * width];
        for (col, out_px) in out_row.iter_mut().enumerate() {
            let luma_10 = u16::from_le_bytes([y_row[col * 2], y_row[col * 2 + 1]]) >> P010_SHIFT;
            let uv_off = (col / 2) * 4;
            let blue_diff_10 =
                u16::from_le_bytes([uv_row[uv_off], uv_row[uv_off + 1]]) >> P010_SHIFT;
            let red_diff_10 =
                u16::from_le_bytes([uv_row[uv_off + 2], uv_row[uv_off + 3]]) >> P010_SHIFT;

            let y_norm =
                ((f32::from(luma_10) - VIDEO_Y_OFFSET_10BIT) / VIDEO_Y_SCALE_10BIT).clamp(0.0, 1.0);
            let cb = (f32::from(blue_diff_10) - VIDEO_C_OFFSET_10BIT) / VIDEO_C_SCALE_10BIT;
            let cr = (f32::from(red_diff_10) - VIDEO_C_OFFSET_10BIT) / VIDEO_C_SCALE_10BIT;
            let r = (y_norm + BT2020_R_CR * cr).clamp(0.0, 1.0);
            let g = (y_norm - BT2020_G_CB * cb - BT2020_G_CR * cr).clamp(0.0, 1.0);
            let b = (y_norm + BT2020_B_CB * cb).clamp(0.0, 1.0);
            *out_px = [r, g, b];
        }
    }
}

fn decode_pq_bt2020_plane_to_linear_rec2020(
    norm_rgb: &[[f32; RGB_CHANNELS]],
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; norm_rgb.len()];
    let scale_v = f32x8::splat(PQ_TO_DIFFUSE_WHITE_SCALE);
    let (sb, sr) = norm_rgb.as_chunks::<SIMD_LANES>();
    let (db, dr) = out.as_chunks_mut::<SIMD_LANES>();
    for (d_blk, s_blk) in db.iter_mut().zip(sb) {
        let r = (pq_st2084_eotf_simd(f32x8::from(s_blk.map(|p| p[0]))) * scale_v).to_array();
        let g = (pq_st2084_eotf_simd(f32x8::from(s_blk.map(|p| p[1]))) * scale_v).to_array();
        let b = (pq_st2084_eotf_simd(f32x8::from(s_blk.map(|p| p[2]))) * scale_v).to_array();
        *d_blk = std::array::from_fn(|l| [r[l], g[l], b[l]]);
    }
    for (d, &s) in dr.iter_mut().zip(sr) {
        *d = [
            pq_st2084_eotf(s[0]) * PQ_TO_DIFFUSE_WHITE_SCALE,
            pq_st2084_eotf(s[1]) * PQ_TO_DIFFUSE_WHITE_SCALE,
            pq_st2084_eotf(s[2]) * PQ_TO_DIFFUSE_WHITE_SCALE,
        ];
    }
    out
}

fn pack_rgb8_to_bgra8(rgb8: &[u8], bgra8: &mut [u8]) {
    let (rgb_pixels, _) = rgb8.as_chunks::<RGB_CHANNELS>();
    let (bgra_pixels, _) = bgra8.as_chunks_mut::<BGRA_CHANNELS>();
    for (src, dst) in rgb_pixels.iter().zip(bgra_pixels.iter_mut()) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = OPAQUE_ALPHA;
    }
}

/// Context for pumping Cinema Log / `PQ ST-2084` `P010` frames through the Filmic grading pipeline.
pub(super) struct CinemaLogPumpContext<'a> {
    pub(super) transfer: VideoInputTransfer,
    pub(super) base_recipe: &'a FilmRecipe,
    pub(super) stock_id: Option<FilmStockId>,
    pub(super) timeline: Option<&'a VideoGradeTimelineEnvelope>,
    pub(super) dims: (u32, u32),
}

/// Pumps 10-bit `P010` frames decoded via a Cinema Log IDT or `PQ ST-2084` EOTF into `Linear Rec.2020`,
/// grades through the shared Filmic pipeline, and writes tightly packed `BGRA8` frames.
///
/// # Errors
///
/// Returns an error string when reading, decoding, or writing fails.
pub(super) fn pump_cinema_log_or_pq_p010_frames(
    ctx: &CinemaLogPumpContext<'_>,
    reader: &mut impl Read,
    writer: &mut impl Write,
    spec: &FramePumpSpec,
) -> Result<FramePumpOutcome, String> {
    let CinemaLogPumpContext {
        transfer,
        base_recipe,
        stock_id,
        timeline,
        dims: (width, height),
    } = *ctx;
    let Some((y_stride, y_bytes, uv_stride)) = spec.p010_layout else {
        return Err("Cinema Log / PQ ST-2084 stream requires 10-bit P010 input layout".to_string());
    };
    let w = usize::try_from(width).map_err(|_| "video width overflow".to_string())?;
    let h = usize::try_from(height).map_err(|_| "video height overflow".to_string())?;
    let pixels = w
        .checked_mul(h)
        .ok_or_else(|| "video pixel count overflow".to_string())?;
    let rgb8_len = pixels
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| "video RGB8 byte count overflow".to_string())?;
    let resolved_stock = stock_id.or(base_recipe.film_stock);
    let mut cached_stock = resolved_stock;
    let mut cached_lut = resolve_active_lut(cached_stock).map(|l| l.floats);

    let mut in_buf = vec![0_u8; spec.in_frame_bytes];
    let mut norm_rgb = vec![[0.0_f32; RGB_CHANNELS]; pixels];
    let mut graded_rgb8 = vec![0_u8; rgb8_len];
    let mut out_bgra = vec![0_u8; spec.bgra_bytes];
    let mut frames_processed = 0_u64;

    while frames_processed < spec.frame_limit && read_exact_or_eof(reader, &mut in_buf)? {
        unpack_p010_bt2020_to_normalized_rgb(
            &in_buf[..y_bytes],
            y_stride,
            &in_buf[y_bytes..],
            uv_stride,
            w,
            h,
            &mut norm_rgb,
        );
        let linear_rec2020 = match transfer {
            VideoInputTransfer::CinemaLog(curve) => decode_cinema_log_plane_to_linear_rec2020_simd(
                &norm_rgb,
                curve,
                curve.native_gamut(),
            ),
            VideoInputTransfer::PqSt2084 => decode_pq_bt2020_plane_to_linear_rec2020(&norm_rgb),
            VideoInputTransfer::Native(_) => {
                return Err("Internal error: native transfer routed to cinema_log pump".to_string());
            }
        };
        let (active_recipe, frame_stock) = match timeline
            .and_then(|env| evaluate_video_timeline_for_frame(env, frames_processed))
        {
            Some((r, s)) => (r, s),
            None => (base_recipe.clone(), resolved_stock),
        };
        let frame_recipe = prepare_log_video_frame_recipe(&active_recipe, frames_processed);
        if frame_stock != cached_stock {
            cached_stock = frame_stock;
            cached_lut = resolve_active_lut(cached_stock).map(|l| l.floats);
        }
        let frame_lut_slice = cached_lut.as_deref().map(Vec::as_slice);
        let backend = grade_scene_rec2020_plane_into_or_fallback(
            &linear_rec2020,
            &mut graded_rgb8,
            (width, height),
            &frame_recipe,
            frame_lut_slice,
            frame_stock,
            None,
        );
        log::trace!(
            "developed {} frame {frames_processed} via {backend}",
            transfer.label()
        );
        pack_rgb8_to_bgra8(&graded_rgb8, &mut out_bgra);
        match writer.write_all(&out_bgra) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe && frames_processed > 0 => {
                return Ok(FramePumpOutcome {
                    frames_processed,
                    encoder_closed_early: true,
                });
            }
            Err(err) => {
                return Err(format!(
                    "failed writing graded frame {frames_processed}: {err}"
                ));
            }
        }
        frames_processed += 1;
    }
    let encoder_closed_early = match writer.flush() {
        Ok(()) => false,
        Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe && frames_processed > 0 => true,
        Err(err) => {
            return Err(format!("failed flushing video output stream: {err}"));
        }
    };
    Ok(FramePumpOutcome {
        frames_processed,
        encoder_closed_early,
    })
}
