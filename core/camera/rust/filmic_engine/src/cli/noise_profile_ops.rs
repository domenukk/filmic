//! CLI `filmic noise-profile <raw>` subcommand measuring per-channel Poisson-Gaussian sensor
//! noise `(a_rgb, b_rgb)` from a Bayer or Fujifilm X-Trans RAW negative (using optical-black
//! margins / DNG `MaskedAreas` when present) and writing a persistent `.nprof` camera profile.

use std::path::{Path, PathBuf};

use clap::Args;
use dng_io::{
    CameraNoiseProfile, DngNoiseModel, extract_dng_noise_and_iso, extract_dng_tiff_metadata,
    save_camera_noise_profile, save_camera_noise_profile_to_dir,
};
use serde::Serialize;

use crate::{
    constants::RGB_CHANNELS,
    pipeline::{
        cfa::bayer_cfa_from_rawloader,
        negative::{
            decode_dng_mosaic, decode_raw_image, raf_xtrans::try_decode_rawloader_xtrans_bytes,
        },
        raw::rawloader_rgbg_to_phase_slots,
    },
};

const DEFAULT_FALLBACK_ISO: u32 = 400;
const WB_DIV_EPS: f32 = 1.0e-5;

/// CLI arguments for `filmic noise-profile`.
#[derive(Args, Debug, Clone)]
pub struct NoiseProfileArgs {
    /// Input camera RAW or DNG file to profile
    #[arg(value_name = "INPUT")]
    pub input: PathBuf,
    /// Optional explicit output .nprof file path (otherwise saved to the Filmic cache dir)
    #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
    pub output: Option<PathBuf>,
    /// Override target `.nprof` cache directory instead of `FILMIC_NPROF_DIR` / XDG cache.
    #[arg(
        long = "cache-dir",
        value_name = "DIR",
        help = "Override target .nprof cache directory instead of FILMIC_NPROF_DIR / XDG cache"
    )]
    pub cache_dir: Option<PathBuf>,
    /// Measure and print the profile without writing a .nprof file to disk
    #[arg(long = "no-save")]
    pub no_save: bool,
    /// Override EXIF camera maker string
    #[arg(long = "make", value_name = "MAKER")]
    pub make: Option<String>,
    /// Override EXIF camera model string
    #[arg(long = "model", value_name = "MODEL")]
    pub model: Option<String>,
    /// Override EXIF ISO sensitivity
    #[arg(long = "iso", value_name = "ISO")]
    pub iso: Option<u32>,
}

/// Strongly-typed JSON report emitted by `filmic --json noise-profile <raw>`.
#[derive(Debug, Clone, Serialize)]
pub struct CliNoiseProfileJsonReport {
    /// Input RAW path.
    pub input: PathBuf,
    /// Output `.nprof` path if saved.
    pub saved_path: Option<PathBuf>,
    /// Camera maker string.
    pub maker: String,
    /// Camera model string.
    pub model: String,
    /// ISO sensitivity of the profile.
    pub iso: u32,
    /// Pre-WB shot-noise variance slopes `[a_r, a_g, a_b]`.
    pub noise_a_rgb: [f32; RGB_CHANNELS],
    /// Pre-WB read-noise variance floors `[b_r, b_g, b_b]`.
    pub noise_b_rgb: [f32; RGB_CHANNELS],
    /// Whether read-noise variance was anchored by optical-black margins / `MaskedAreas`.
    pub optical_black_anchored: bool,
}

fn unscale_wb_noise(model: DngNoiseModel, wb_gains: [f32; RGB_CHANNELS]) -> ([f32; 3], [f32; 3]) {
    let a_rgb = std::array::from_fn(|c| {
        let w = wb_gains[c].max(WB_DIV_EPS);
        (model.noise_a_rgb[c] / w).max(0.0)
    });
    let b_rgb = std::array::from_fn(|c| {
        let w = wb_gains[c].max(WB_DIV_EPS);
        (model.noise_b_rgb[c] / (w * w)).max(0.0)
    });
    (a_rgb, b_rgb)
}

fn resolve_camera_identity(
    bytes: &[u8],
    args_make: Option<&str>,
    args_model: Option<&str>,
    args_iso: Option<u32>,
    fallback_make: &str,
    fallback_model: &str,
) -> (String, String, u32) {
    let meta = extract_dng_tiff_metadata(bytes);
    let exif = img_meta::inspect_exif(bytes);
    let (_, dng_iso) = extract_dng_noise_and_iso(bytes);

    let maker = args_make
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            meta.make
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            exif.make
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| (!fallback_make.trim().is_empty()).then_some(fallback_make.trim()))
        .unwrap_or("Unknown")
        .to_string();

    let model = args_model
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            meta.model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            exif.model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| (!fallback_model.trim().is_empty()).then_some(fallback_model.trim()))
        .unwrap_or("Camera")
        .to_string();

    let iso = args_iso
        .filter(|&v| v > 0)
        .or_else(|| dng_iso.filter(|&v| v > 0))
        .or_else(|| exif.iso.filter(|&v| v > 0))
        .unwrap_or(DEFAULT_FALLBACK_ISO);

    (maker, model, iso)
}

fn measure_adobe_dng_bayer_profile(
    bytes: &[u8],
    override_make: Option<&str>,
    override_model: Option<&str>,
    override_iso: Option<u32>,
) -> Option<Result<CameraNoiseProfile, String>> {
    if !dng_io::is_true_adobe_dng(bytes) {
        return None;
    }
    let decoded = match dng_io::decode_dng_mosaic(bytes) {
        Ok(d) => d,
        Err(err) => {
            log::debug!(
                "noise-profile direct dng-io decode failed, falling back to full mosaic decode: {err}"
            );
            return None;
        }
    };
    let (maker, model, iso) = resolve_camera_identity(
        bytes,
        override_make,
        override_model,
        override_iso,
        decoded.metadata.make.as_deref().unwrap_or(""),
        decoded.metadata.model.as_deref().unwrap_or(""),
    );
    let (w, h) = (decoded.size.width as usize, decoded.size.height as usize);
    let wb = decoded.calibration.wb_gains;
    let cell = decoded.cfa.cell();
    let phase_wb: [f32; 4] = std::array::from_fn(|s| match cell[s] {
        dng_io::CfaColor::Red => wb[0],
        dng_io::CfaColor::Green => wb[1],
        dng_io::CfaColor::Blue => wb[2],
    });
    let wb_cfa: Vec<f32> = if let Some(ref pre) = decoded.float_samples {
        pre.iter()
            .enumerate()
            .map(|(i, &v)| {
                let (y, x) = (i / w, i % w);
                v * phase_wb[((y & 1) << 1) | (x & 1)]
            })
            .collect()
    } else {
        let inv_span: [f32; 4] = std::array::from_fn(|s| {
            1.0 / (decoded.white_levels[s] - decoded.black_levels[s]).max(1.0)
        });
        decoded
            .samples
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                let (y, x) = (i / w, i % w);
                let slot = ((y & 1) << 1) | (x & 1);
                (f32::from(s) - decoded.black_levels[slot]) * inv_span[slot] * phase_wb[slot]
            })
            .collect()
    };
    let nm = DngNoiseModel::estimate_from_unprofiled_bayer_f32_with_ob(
        &wb_cfa,
        (w, h),
        decoded.cfa,
        wb,
        decoded.masked_read_var_rgb,
        iso,
    );
    Some(
        CameraNoiseProfile::new(
            &maker,
            &model,
            iso,
            nm.noise_a_rgb,
            nm.noise_b_rgb,
            decoded.masked_read_var_rgb.is_some(),
        )
        .map_err(|e| e.to_string()),
    )
}

/// Measures a pre-WB [`CameraNoiseProfile`] directly from a RAW/DNG byte buffer.
///
/// # Errors
///
/// Returns a descriptive error string if the RAW cannot be decoded or fails noise estimation.
pub fn measure_camera_noise_profile_from_bytes(
    bytes: &[u8],
    override_make: Option<&str>,
    override_model: Option<&str>,
    override_iso: Option<u32>,
) -> Result<CameraNoiseProfile, String> {
    if let Ok(Some(xt)) = dng_io::decode_dng_xtrans_mosaic(bytes) {
        let (maker, model, iso) = resolve_camera_identity(
            bytes,
            override_make,
            override_model,
            override_iso,
            xt.metadata.make.as_deref().unwrap_or(""),
            xt.metadata.model.as_deref().unwrap_or(""),
        );
        let nm = DngNoiseModel::estimate_from_unprofiled_xtrans_f32_with_ob(
            &xt.cfa_f32,
            (xt.size.width as usize, xt.size.height as usize),
            xt.cfa,
            xt.calibration.wb_gains,
            xt.masked_read_var_rgb,
            iso,
        );
        let (a_rgb, b_rgb) = unscale_wb_noise(nm, xt.calibration.wb_gains);
        return CameraNoiseProfile::new(
            &maker,
            &model,
            iso,
            a_rgb,
            b_rgb,
            xt.masked_read_var_rgb.is_some(),
        )
        .map_err(|e| e.to_string());
    }

    if let Some(raf_res) = try_decode_rawloader_xtrans_bytes(bytes, DEFAULT_FALLBACK_ISO) {
        let (xt, nm) = raf_res.map_err(|e| e.to_string())?;
        let (maker, model, iso) = resolve_camera_identity(
            bytes,
            override_make,
            override_model,
            override_iso,
            xt.metadata.make.as_deref().unwrap_or(""),
            xt.metadata.model.as_deref().unwrap_or(""),
        );
        let (a_rgb, b_rgb) = unscale_wb_noise(nm, xt.calibration.wb_gains);
        return CameraNoiseProfile::new(
            &maker,
            &model,
            iso,
            a_rgb,
            b_rgb,
            xt.masked_read_var_rgb.is_some(),
        )
        .map_err(|e| e.to_string());
    }

    if !dng_io::is_true_adobe_dng(bytes)
        && let Ok(raw_img) = decode_raw_image(bytes)
        && raw_img.cpp == 1
        && let Ok(cfa) = bayer_cfa_from_rawloader(&raw_img.cfa)
        && let dng_io::RawImageData::Integer(ref samples) = raw_img.data
    {
        let phase_blacks = rawloader_rgbg_to_phase_slots(cfa, raw_img.blacklevels.map(f32::from));
        let phase_whites = rawloader_rgbg_to_phase_slots(cfa, raw_img.whitelevels.map(f32::from));
        if let Some((shot_rgb, read_rgb)) = DngNoiseModel::estimate_unclamped_bayer_u16_rgb(
            samples,
            (raw_img.width, raw_img.height),
            raw_img.crops,
            cfa,
            (phase_blacks, phase_whites),
        ) {
            let (maker, model, iso) = resolve_camera_identity(
                bytes,
                override_make,
                override_model,
                override_iso,
                &raw_img.clean_make,
                &raw_img.clean_model,
            );
            let has_ob = raw_img.crops.iter().any(|&c| c >= 4);
            return CameraNoiseProfile::new(&maker, &model, iso, shot_rgb, read_rgb, has_ob)
                .map_err(|e| e.to_string());
        }
    }

    if let Some(res) =
        measure_adobe_dng_bayer_profile(bytes, override_make, override_model, override_iso)
    {
        return res;
    }

    let mosaic = decode_dng_mosaic(bytes).map_err(|e| e.to_string())?;
    let sl = mosaic.scene_linear.as_ref().ok_or_else(|| {
        "decoded RAW does not expose a calibrated scene-linear mosaic".to_string()
    })?;
    let (maker, model, iso) =
        resolve_camera_identity(bytes, override_make, override_model, override_iso, "", "");
    let nm = sl.resolve_empirical_noise_model(mosaic.size, mosaic.cfa, iso);
    let (a_rgb, b_rgb) = unscale_wb_noise(nm, sl.calibration.wb_gains);
    CameraNoiseProfile::new(&maker, &model, iso, a_rgb, b_rgb, false).map_err(|e| e.to_string())
}

fn persist_profile(
    profile: &CameraNoiseProfile,
    output: Option<&Path>,
    cache_dir: Option<&Path>,
    no_save: bool,
) -> Result<Option<PathBuf>, String> {
    if no_save {
        return Ok(None);
    }
    if let Some(out_path) = output {
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
        }
        std::fs::write(out_path, profile.format_nprof())
            .map_err(|e| format!("failed to write '{}': {e}", out_path.display()))?;
        return Ok(Some(out_path.to_path_buf()));
    }
    if let Some(dir) = cache_dir {
        let saved = save_camera_noise_profile_to_dir(profile, dir).map_err(|e| e.to_string())?;
        return Ok(Some(saved));
    }
    let saved = save_camera_noise_profile(profile).map_err(|e| e.to_string())?;
    Ok(Some(saved))
}

/// Executes `filmic noise-profile <raw>`.
///
/// # Errors
///
/// Returns a single-line error description if reading, profiling, or writing fails.
pub fn execute_noise_profile(args: &NoiseProfileArgs, as_json: bool) -> Result<(), String> {
    let bytes = std::fs::read(&args.input)
        .map_err(|e| format!("failed to read '{}': {e}", args.input.display()))?;
    let profile = measure_camera_noise_profile_from_bytes(
        &bytes,
        args.make.as_deref(),
        args.model.as_deref(),
        args.iso,
    )?;
    let saved_path = persist_profile(
        &profile,
        args.output.as_deref(),
        args.cache_dir.as_deref(),
        args.no_save,
    )?;

    if as_json {
        let report = CliNoiseProfileJsonReport {
            input: args.input.clone(),
            saved_path,
            maker: profile.maker,
            model: profile.model,
            iso: profile.iso,
            noise_a_rgb: profile.noise_a_rgb,
            noise_b_rgb: profile.noise_b_rgb,
            optical_black_anchored: profile.optical_black_anchored,
        };
        let json = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("JSON serialization failed: {e}"))?;
        println!("{json}");
    } else {
        println!(
            "Camera: {} {} (ISO {})",
            profile.maker, profile.model, profile.iso
        );
        println!(
            "Shot noise a_rgb: [{:.6e}, {:.6e}, {:.6e}]",
            profile.noise_a_rgb[0], profile.noise_a_rgb[1], profile.noise_a_rgb[2]
        );
        println!(
            "Read noise b_rgb: [{:.6e}, {:.6e}, {:.6e}] (optical_black={})",
            profile.noise_b_rgb[0],
            profile.noise_b_rgb[1],
            profile.noise_b_rgb[2],
            profile.optical_black_anchored
        );
        if let Some(ref path) = saved_path {
            println!("Saved .nprof: {}", path.display());
        }
    }
    Ok(())
}
