//! Persistent per-camera, per-ISO `.nprof` Poisson-Gaussian sensor noise profile cache
//! (`sigma_c^2(X) = a_c * X + b_c`) with env-overridable XDG cache directory (`FILMIC_NPROF_DIR`),
//! atomic file persistence, and exact + bracketing log-linear ISO lookup.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::DngNoiseModel;
use crate::types::{DngError, DngErrorKind, f64_to_f32};

/// Schema version tag stored in `.nprof` files (`1`).
pub const NPROF_SCHEMA_VERSION: u32 = 1;
/// Environment variable overriding the persistent `.nprof` camera profile cache directory.
pub const ENV_FILMIC_NPROF_DIR: &str = "FILMIC_NPROF_DIR";
/// Canonical file extension for camera noise profiles.
pub const NPROF_FILE_EXTENSION: &str = "nprof";

const NPROF_MAGIC_HEADER: &str = "filmic-nprof-v1";
const NPROF_MAX_SLUG_LEN: usize = 64;
const NPROF_MIN_ISO: u32 = 25;
const NPROF_MAX_ISO: u32 = 10_000_000;
const NPROF_MAX_RAW_A: f32 = 0.25;
const NPROF_MAX_RAW_B: f32 = 0.05;
const NPROF_MAX_FILE_BYTES: usize = 16_384;
const NPROF_ISO_MARKER: &str = "_iso";
#[cfg(not(target_arch = "wasm32"))]
const NPROF_CACHE_APP_DIR: &str = "filmic";
#[cfg(not(target_arch = "wasm32"))]
const NPROF_CACHE_SUB_DIR: &str = "nprof";
const NPROF_LOG_EPS: f64 = 1.0e-12;

/// Persistent per-camera, per-ISO pre-WB Poisson-Gaussian sensor noise profile
/// (`sigma_c^2(X) = a_c * X + b_c`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraNoiseProfile {
    /// Schema version (`NPROF_SCHEMA_VERSION`).
    pub version: u32,
    /// Camera manufacturer string (`EXIF Make`).
    pub maker: String,
    /// Camera model string (`EXIF Model`).
    pub model: String,
    /// Calibrated ISO sensitivity (`>= 25`).
    pub iso: u32,
    /// Pre-WB per-channel `[R, G, B]` shot-noise slopes `a_c`.
    pub noise_a_rgb: [f32; 3],
    /// Pre-WB per-channel `[R, G, B]` read-noise variances `b_c`.
    pub noise_b_rgb: [f32; 3],
    /// `true` when optical-black `MaskedAreas` / dark-border pixels anchored the read-noise floor.
    pub optical_black_anchored: bool,
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(NPROF_MAX_SLUG_LEN));
    let mut prev_dash = true;
    for ch in raw.trim().chars() {
        if out.len() >= NPROF_MAX_SLUG_LEN {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        let _popped = out.pop();
    }
    out
}

fn sanitize_field_value(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn camera_prefix_slug(maker: &str, model: &str) -> Option<String> {
    let mk = sanitize_slug(maker);
    let md = sanitize_slug(model);
    if mk.is_empty() && md.is_empty() {
        return None;
    }
    if mk.is_empty() {
        Some(md)
    } else if md.is_empty() {
        Some(mk)
    } else {
        Some(format!("{mk}_{md}"))
    }
}

/// Builds the canonical `<maker>_<model>_iso<iso>.nprof` filename for `(maker, model, iso)`,
/// returning `None` if both `maker` and `model` have no ASCII alphanumeric characters or `iso == 0`.
#[must_use]
pub fn nprof_filename(maker: &str, model: &str, iso: u32) -> Option<String> {
    if iso == 0 {
        return None;
    }
    let prefix = camera_prefix_slug(maker, model)?;
    Some(format!(
        "{prefix}{NPROF_ISO_MARKER}{iso}.{NPROF_FILE_EXTENSION}"
    ))
}

/// Resolves the persistent `.nprof` cache directory (`FILMIC_NPROF_DIR` > `XDG_CACHE_HOME` >
/// `LOCALAPPDATA` > `HOME/.cache`, always `None` on `wasm32`).
#[must_use]
pub fn nprof_cache_dir() -> Option<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(override_dir) = std::env::var_os(ENV_FILMIC_NPROF_DIR)
            && !override_dir.is_empty()
        {
            return Some(PathBuf::from(override_dir));
        }
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME")
            && !xdg.is_empty()
        {
            return Some(
                PathBuf::from(xdg)
                    .join(NPROF_CACHE_APP_DIR)
                    .join(NPROF_CACHE_SUB_DIR),
            );
        }
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA")
            && !local_app.is_empty()
        {
            return Some(
                PathBuf::from(local_app)
                    .join(NPROF_CACHE_APP_DIR)
                    .join(NPROF_CACHE_SUB_DIR),
            );
        }
        let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
        Some(
            PathBuf::from(home)
                .join(".cache")
                .join(NPROF_CACHE_APP_DIR)
                .join(NPROF_CACHE_SUB_DIR),
        )
    }
}

fn validate_rgb_bounds(arr: [f32; 3], max_val: f32, field: &str) -> Result<[f32; 3], DngError> {
    for &v in &arr {
        if !v.is_finite() || v < 0.0 || v > max_val {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                format!("invalid .nprof {field} value {v} (expected finite in [0.0, {max_val}])"),
            ));
        }
    }
    Ok(arr)
}

fn parse_f32_triple(raw: &str, field: &str, max_val: f32) -> Result<[f32; 3], DngError> {
    let parts: Vec<&str> = raw
        .split([',', ' ', '\t'])
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 3 {
        return Err(DngError::new(
            DngErrorKind::Decode,
            format!("expected 3 floats for .nprof {field}, got {}", parts.len()),
        ));
    }
    let mut out = [0.0_f32; 3];
    for (slot, tok) in out.iter_mut().zip(parts) {
        *slot = tok.parse::<f32>().map_err(|err| {
            DngError::new(
                DngErrorKind::Decode,
                format!("invalid float '{tok}' in .nprof {field}: {err}"),
            )
        })?;
    }
    validate_rgb_bounds(out, max_val, field)
}

impl CameraNoiseProfile {
    /// Constructs a validated [`CameraNoiseProfile`] from camera identity, ISO, and pre-WB `(a, b)`.
    ///
    /// # Errors
    ///
    /// Returns [`DngError`] if `(maker, model)` is empty, `iso` is out of range, or any `(a, b)`
    /// coefficient is non-finite or outside physical sensor bounds.
    pub fn new(
        maker: &str,
        model: &str,
        iso: u32,
        shot_a_rgb: [f32; 3],
        read_b_rgb: [f32; 3],
        optical_black_anchored: bool,
    ) -> Result<Self, DngError> {
        let clean_maker = sanitize_field_value(maker);
        let clean_model = sanitize_field_value(model);
        if camera_prefix_slug(&clean_maker, &clean_model).is_none() {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                "camera noise profile requires non-empty maker or model",
            ));
        }
        if !(NPROF_MIN_ISO..=NPROF_MAX_ISO).contains(&iso) {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                format!("invalid .nprof ISO {iso} (expected {NPROF_MIN_ISO}..={NPROF_MAX_ISO})"),
            ));
        }
        let shot_rgb = validate_rgb_bounds(shot_a_rgb, NPROF_MAX_RAW_A, "noise_a_rgb")?;
        let read_rgb = validate_rgb_bounds(read_b_rgb, NPROF_MAX_RAW_B, "noise_b_rgb")?;
        if !shot_rgb.iter().chain(&read_rgb).any(|&v| v > 0.0) {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                "camera noise profile requires at least one positive noise coefficient",
            ));
        }
        Ok(Self {
            version: NPROF_SCHEMA_VERSION,
            maker: clean_maker,
            model: clean_model,
            iso,
            noise_a_rgb: shot_rgb,
            noise_b_rgb: read_rgb,
            optical_black_anchored,
        })
    }

    /// Converts this pre-WB camera profile into a [`DngNoiseModel`] (call `.with_wb_gains(...)`
    /// to propagate into white-balanced camera space).
    #[must_use]
    pub fn to_noise_model(&self) -> DngNoiseModel {
        DngNoiseModel::from_rgb_profile(self.noise_a_rgb, self.noise_b_rgb, self.iso)
    }

    /// Serializes this profile into canonical `filmic-nprof-v1` text format.
    #[must_use]
    pub fn format_nprof(&self) -> String {
        let mut out = String::with_capacity(256);
        let write_res = (|| -> std::fmt::Result {
            writeln!(out, "{NPROF_MAGIC_HEADER}")?;
            writeln!(out, "version = {}", self.version)?;
            writeln!(out, "maker = {}", sanitize_field_value(&self.maker))?;
            writeln!(out, "model = {}", sanitize_field_value(&self.model))?;
            writeln!(out, "iso = {}", self.iso)?;
            writeln!(
                out,
                "a_rgb = {:.9e}, {:.9e}, {:.9e}",
                self.noise_a_rgb[0], self.noise_a_rgb[1], self.noise_a_rgb[2]
            )?;
            writeln!(
                out,
                "b_rgb = {:.9e}, {:.9e}, {:.9e}",
                self.noise_b_rgb[0], self.noise_b_rgb[1], self.noise_b_rgb[2]
            )?;
            writeln!(
                out,
                "optical_black_anchored = {}",
                if self.optical_black_anchored {
                    "true"
                } else {
                    "false"
                }
            )
        })();
        debug_assert!(write_res.is_ok(), "String formatting is infallible");
        out
    }

    /// Parses and validates a `filmic-nprof-v1` text payload.
    ///
    /// # Errors
    ///
    /// Returns [`DngError`] if header, version, required keys, or numeric bounds are invalid.
    pub fn parse_nprof(text: &str) -> Result<Self, DngError> {
        if text.len() > NPROF_MAX_FILE_BYTES {
            return Err(DngError::new(
                DngErrorKind::Decode,
                format!(".nprof payload exceeds {NPROF_MAX_FILE_BYTES} bytes"),
            ));
        }
        let mut lines = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        let Some(first) = lines.next() else {
            return Err(DngError::new(DngErrorKind::Decode, "empty .nprof payload"));
        };
        if first != NPROF_MAGIC_HEADER {
            return Err(DngError::new(
                DngErrorKind::Decode,
                format!("unexpected .nprof header '{first}' (expected '{NPROF_MAGIC_HEADER}')"),
            ));
        }
        let mut parsed = ParsedNprofFields::default();
        for line in lines {
            parsed.apply_line(line)?;
        }
        parsed.into_profile()
    }
}

#[derive(Default)]
struct ParsedNprofFields {
    version: Option<u32>,
    maker: Option<String>,
    model: Option<String>,
    iso: Option<u32>,
    shot_rgb: Option<[f32; 3]>,
    read_rgb: Option<[f32; 3]>,
    optical_black_anchored: bool,
}

impl ParsedNprofFields {
    fn apply_line(&mut self, line: &str) -> Result<(), DngError> {
        let Some((k, v)) = line.split_once('=') else {
            return Err(DngError::new(
                DngErrorKind::Decode,
                format!("malformed .nprof line '{line}'"),
            ));
        };
        let (key, val) = (k.trim(), v.trim());
        match key {
            "version" => {
                let ver = val.parse::<u32>().map_err(|err| {
                    DngError::new(
                        DngErrorKind::Decode,
                        format!("invalid .nprof version '{val}': {err}"),
                    )
                })?;
                if ver != NPROF_SCHEMA_VERSION {
                    return Err(DngError::new(
                        DngErrorKind::UnsupportedFormat,
                        format!("unsupported .nprof version {ver}"),
                    ));
                }
                self.version = Some(ver);
            }
            "maker" => self.maker = Some(val.to_owned()),
            "model" => self.model = Some(val.to_owned()),
            "iso" => {
                self.iso = Some(val.parse::<u32>().map_err(|err| {
                    DngError::new(
                        DngErrorKind::Decode,
                        format!("invalid .nprof iso '{val}': {err}"),
                    )
                })?);
            }
            "a_rgb" => self.shot_rgb = Some(parse_f32_triple(val, "a_rgb", NPROF_MAX_RAW_A)?),
            "b_rgb" => self.read_rgb = Some(parse_f32_triple(val, "b_rgb", NPROF_MAX_RAW_B)?),
            "optical_black_anchored" => {
                self.optical_black_anchored = match val {
                    "true" | "1" => true,
                    "false" | "0" => false,
                    other => {
                        return Err(DngError::new(
                            DngErrorKind::Decode,
                            format!("invalid .nprof optical_black_anchored '{other}'"),
                        ));
                    }
                };
            }
            other => {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    format!("unknown .nprof key '{other}'"),
                ));
            }
        }
        Ok(())
    }

    fn into_profile(self) -> Result<CameraNoiseProfile, DngError> {
        let _ver = self.version.ok_or_else(|| {
            DngError::new(
                DngErrorKind::Decode,
                "missing required .nprof key 'version'",
            )
        })?;
        let iso_val = self.iso.ok_or_else(|| {
            DngError::new(DngErrorKind::Decode, "missing required .nprof key 'iso'")
        })?;
        let shot = self.shot_rgb.ok_or_else(|| {
            DngError::new(DngErrorKind::Decode, "missing required .nprof key 'a_rgb'")
        })?;
        let read = self.read_rgb.ok_or_else(|| {
            DngError::new(DngErrorKind::Decode, "missing required .nprof key 'b_rgb'")
        })?;
        CameraNoiseProfile::new(
            self.maker.as_deref().unwrap_or_default(),
            self.model.as_deref().unwrap_or_default(),
            iso_val,
            shot,
            read,
            self.optical_black_anchored,
        )
    }
}

/// Saves `profile` atomically inside `dir` under its canonical `<maker>_<model>_iso<iso>.nprof`
/// filename, creating `dir` if missing.
///
/// # Errors
///
/// Returns [`DngError`] if the filename is invalid or filesystem I/O fails.
pub fn save_camera_noise_profile_to_dir(
    profile: &CameraNoiseProfile,
    dir: &Path,
) -> Result<PathBuf, DngError> {
    let fname = nprof_filename(&profile.maker, &profile.model, profile.iso).ok_or_else(|| {
        DngError::new(
            DngErrorKind::InvalidInput,
            "cannot derive canonical .nprof filename from empty maker/model or zero ISO",
        )
    })?;
    std::fs::create_dir_all(dir).map_err(|err| {
        DngError::new(
            DngErrorKind::Io,
            format!(
                "failed to create .nprof cache dir '{}': {err}",
                dir.display()
            ),
        )
    })?;
    let target = dir.join(fname);
    let body = profile.format_nprof();
    crate::archival::write_file_atomically(&target, body.as_bytes())?;
    Ok(target)
}

/// Saves `profile` into the default resolved `.nprof` cache directory ([`nprof_cache_dir`]).
///
/// # Errors
///
/// Returns [`DngError`] if no cache directory is available on this platform or I/O fails.
pub fn save_camera_noise_profile(profile: &CameraNoiseProfile) -> Result<PathBuf, DngError> {
    let dir = nprof_cache_dir().ok_or_else(|| {
        DngError::new(
            DngErrorKind::Io,
            "no persistent .nprof cache directory available (set FILMIC_NPROF_DIR)",
        )
    })?;
    save_camera_noise_profile_to_dir(profile, &dir)
}

/// Result of a `.nprof` cache directory lookup carrying both the resolved profile (exact or
/// log-linearly bracketed) and any skipped corrupt/unreadable candidate files for diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct NprofLookupOutcome {
    /// Resolved exact or interpolated [`CameraNoiseProfile`], if available.
    pub profile: Option<CameraNoiseProfile>,
    /// Corrupt, oversized, or mismatched `.nprof` files skipped during lookup (`(path, reason)`).
    pub skipped_corrupt: Vec<(PathBuf, String)>,
}

fn read_nprof_file(path: &Path) -> Result<CameraNoiseProfile, DngError> {
    let meta = std::fs::metadata(path).map_err(|err| {
        DngError::new(
            DngErrorKind::Io,
            format!("stat failed for '{}': {err}", path.display()),
        )
    })?;
    let file_len = usize::try_from(meta.len()).map_err(|_| {
        DngError::new(
            DngErrorKind::InvalidInput,
            format!("file size overflows usize for '{}'", path.display()),
        )
    })?;
    if file_len > NPROF_MAX_FILE_BYTES {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!(
                ".nprof file '{}' exceeds {NPROF_MAX_FILE_BYTES} bytes ({file_len})",
                path.display()
            ),
        ));
    }
    let text = std::fs::read_to_string(path).map_err(|err| {
        DngError::new(
            DngErrorKind::Io,
            format!("read failed for '{}': {err}", path.display()),
        )
    })?;
    CameraNoiseProfile::parse_nprof(&text)
}

fn log_interp_channel(v_lo: f32, v_hi: f32, t: f64) -> f32 {
    if v_lo > 0.0 && v_hi > 0.0 {
        let ln_lo = f64::from(v_lo).ln();
        let ln_hi = f64::from(v_hi).ln();
        f64_to_f32((ln_lo + (ln_hi - ln_lo) * t).exp())
    } else {
        f64_to_f32(f64::from(v_lo) + (f64::from(v_hi) - f64::from(v_lo)) * t)
    }
}

fn interpolate_bracketing_profiles(
    lo: &CameraNoiseProfile,
    hi: &CameraNoiseProfile,
    target_iso: u32,
) -> Result<CameraNoiseProfile, DngError> {
    let ln_lo = f64::from(lo.iso).ln();
    let ln_hi = f64::from(hi.iso).ln();
    let span = ln_hi - ln_lo;
    if span <= NPROF_LOG_EPS {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!("degenerate ISO bracket [{}, {}]", lo.iso, hi.iso),
        ));
    }
    let t = ((f64::from(target_iso).ln() - ln_lo) / span).clamp(0.0, 1.0);
    let a = std::array::from_fn(|c| log_interp_channel(lo.noise_a_rgb[c], hi.noise_a_rgb[c], t));
    let b = std::array::from_fn(|c| log_interp_channel(lo.noise_b_rgb[c], hi.noise_b_rgb[c], t));
    CameraNoiseProfile::new(
        &lo.maker,
        &lo.model,
        target_iso,
        a,
        b,
        lo.optical_black_anchored && hi.optical_black_anchored,
    )
}

fn parse_nprof_candidate_iso(path: &Path, prefix: &str, suffix: &str) -> Option<u32> {
    let iso_str = path
        .file_name()?
        .to_str()?
        .strip_prefix(prefix)?
        .strip_suffix(suffix)?;
    if iso_str.is_empty() || !iso_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match iso_str.parse::<u32>() {
        Ok(iso) if iso > 0 => Some(iso),
        Ok(_) | Err(_) => None,
    }
}

fn read_validated_nprof(
    path: &Path,
    expected_iso: u32,
    skipped_corrupt: &mut Vec<(PathBuf, String)>,
) -> Option<CameraNoiseProfile> {
    match read_nprof_file(path) {
        Ok(profile) if profile.iso == expected_iso => Some(profile),
        Ok(profile) => {
            skipped_corrupt.push((
                path.to_path_buf(),
                format!(
                    "ISO mismatch: filename={expected_iso}, body={}",
                    profile.iso
                ),
            ));
            None
        }
        Err(err) => {
            skipped_corrupt.push((path.to_path_buf(), err.detail));
            None
        }
    }
}

/// Looks up a persisted `.nprof` profile for `(maker, model, iso)` inside `dir`, validating
/// candidate files **before** choosing the tightest bracketing ISOs so corrupt or truncated
/// mid-bracket files are skipped cleanly and recorded in [`NprofLookupOutcome::skipped_corrupt`].
#[must_use]
pub fn lookup_camera_noise_profile_in_dir_with_diagnostics(
    dir: &Path,
    maker: &str,
    model: &str,
    iso: u32,
) -> NprofLookupOutcome {
    let mut outcome = NprofLookupOutcome {
        profile: None,
        skipped_corrupt: Vec::new(),
    };
    if iso == 0 || !dir.is_dir() {
        return outcome;
    }
    let Some(exact_name) = nprof_filename(maker, model, iso) else {
        return outcome;
    };
    let exact_path = dir.join(exact_name);
    if exact_path.is_file()
        && let Some(profile) = read_validated_nprof(&exact_path, iso, &mut outcome.skipped_corrupt)
    {
        outcome.profile = Some(profile);
        return outcome;
    }

    let Some(cam_slug) = camera_prefix_slug(maker, model) else {
        return outcome;
    };
    let prefix = format!("{cam_slug}{NPROF_ISO_MARKER}");
    let suffix = format!(".{NPROF_FILE_EXTENSION}");
    let entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(err) => {
            outcome
                .skipped_corrupt
                .push((dir.to_path_buf(), format!("read_dir failed: {err}")));
            return outcome;
        }
    };
    let mut best_lo: Option<CameraNoiseProfile> = None;
    let mut best_hi: Option<CameraNoiseProfile> = None;
    for entry_res in entries {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) => {
                outcome
                    .skipped_corrupt
                    .push((dir.to_path_buf(), format!("dir entry error: {err}")));
                continue;
            }
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(cand_iso) = parse_nprof_candidate_iso(&path, &prefix, &suffix) else {
            continue;
        };
        if cand_iso == iso {
            continue;
        }
        let is_better_lo = cand_iso < iso && best_lo.as_ref().is_none_or(|p| cand_iso > p.iso);
        let is_better_hi = cand_iso > iso && best_hi.as_ref().is_none_or(|p| cand_iso < p.iso);
        if !is_better_lo && !is_better_hi {
            continue;
        }
        let Some(parsed) = read_validated_nprof(&path, cand_iso, &mut outcome.skipped_corrupt)
        else {
            continue;
        };
        if is_better_lo {
            best_lo = Some(parsed);
        } else if is_better_hi {
            best_hi = Some(parsed);
        }
    }
    if let (Some(lo_prof), Some(hi_prof)) = (best_lo, best_hi) {
        match interpolate_bracketing_profiles(&lo_prof, &hi_prof, iso) {
            Ok(interpolated) => outcome.profile = Some(interpolated),
            Err(err) => outcome
                .skipped_corrupt
                .push((dir.to_path_buf(), err.detail)),
        }
    }
    outcome
}

/// Looks up a persisted `.nprof` profile for `(maker, model, iso)` inside `dir`, checking an
/// exact ISO file match first and falling back to log-linear interpolation between the tightest
/// valid bracketing calibrated ISOs (`iso_lo < iso < iso_hi`) for the same camera when available.
#[must_use]
pub fn lookup_camera_noise_profile_in_dir(
    dir: &Path,
    maker: &str,
    model: &str,
    iso: u32,
) -> Option<CameraNoiseProfile> {
    lookup_camera_noise_profile_in_dir_with_diagnostics(dir, maker, model, iso).profile
}

/// Looks up a persisted `.nprof` profile for `(maker, model, iso)` in [`nprof_cache_dir`].
#[must_use]
pub fn lookup_camera_noise_profile(
    maker: &str,
    model: &str,
    iso: u32,
) -> Option<CameraNoiseProfile> {
    let dir = nprof_cache_dir()?;
    lookup_camera_noise_profile_in_dir(&dir, maker, model, iso)
}
