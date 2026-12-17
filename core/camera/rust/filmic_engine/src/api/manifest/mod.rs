//! Versioned JSON codec for [`DevelopedFrameManifest`], the per-frame record stored in the
//! persistent Darkroom roll index next to the negative, developed JPEG, and preview.
//!
//! The JSON document carries a `format_version` field. Decoding checks that field before the
//! rest of the document so a manifest written by a newer app fails with a typed
//! [`ManifestCodecErrorKind::UnsupportedFormatVersion`] error instead of a vague schema error.

use serde::{Deserialize, Serialize};

use super::RawMetadataInfo;
use crate::{
    capture::manifest_schema::{DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION, FORMAT_VERSION_FIELD},
    scopes::FrameScopes,
};

/// Metadata of one developed frame, persisted as JSON in the roll index.
#[flutter_rust_bridge::frb]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevelopedFrameManifest {
    /// Schema version of this manifest ([`DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION`]).
    pub format_version: u32,
    /// Developed image width in pixels (after crop, rotation, and output scaling).
    pub width: u32,
    /// Developed image height in pixels (after crop, rotation, and output scaling).
    pub height: u32,
    /// Execution backend that graded the frame.
    pub execution_backend: String,
    /// Development time in milliseconds.
    pub processing_time_ms: f32,
    /// Scopes computed on the developed frame.
    pub scopes: FrameScopes,
    /// Sensor metadata of the negative, when the frame was developed from a RAW/DNG file.
    pub raw_metadata: Option<RawMetadataInfo>,
    /// GPS location at time of capture, if enabled and available.
    pub gps: Option<crate::capture::gps::GpsCoordinates>,
    /// Optional stack group identifier linking sibling renders of the same capture event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_id: Option<String>,
    /// Optional frame identifier of the sibling entry that owns the shared RAW/DNG negative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_owner_id: Option<String>,
    /// 1-based ordinal of this render within its stack (`0` when unset in legacy manifests).
    #[serde(default)]
    #[frb(default = 0)]
    pub render_ordinal: u32,
    /// `true` when this entry holds an undeveloped RAW/DNG negative without a developed JPEG.
    #[serde(default)]
    #[frb(default = false)]
    pub is_raw_only: bool,
}

/// Failure category of the manifest codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManifestCodecErrorKind {
    /// The input is not valid JSON or is not a JSON object.
    MalformedJson,
    /// The JSON object has no numeric `format_version` field.
    MissingFormatVersion,
    /// The `format_version` is newer than this engine understands (or zero).
    UnsupportedFormatVersion,
    /// The JSON object does not match the manifest schema for its version.
    InvalidSchema,
    /// The manifest holds values that cannot be written (e.g. zero dimensions, non-finite time).
    InvalidManifest,
    /// JSON serialization failed.
    EncodeFailed,
}

/// Typed error returned by the manifest codec.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("developed frame manifest {kind:?}: {detail}")]
pub struct ManifestCodecError {
    /// Failure category.
    pub kind: ManifestCodecErrorKind,
    /// Human-readable detail (serde message or offending value).
    pub detail: String,
}

impl ManifestCodecError {
    fn new(kind: ManifestCodecErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// Builds a [`DevelopedFrameManifest`] at the current format version.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn build_developed_frame_manifest(
    width: u32,
    height: u32,
    execution_backend: String,
    processing_time_ms: f32,
    scopes: FrameScopes,
    raw_metadata: Option<RawMetadataInfo>,
    gps: Option<crate::capture::gps::GpsCoordinates>,
) -> DevelopedFrameManifest {
    DevelopedFrameManifest {
        format_version: DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION,
        width,
        height,
        execution_backend,
        processing_time_ms,
        scopes,
        raw_metadata,
        gps,
        stack_id: None,
        raw_owner_id: None,
        render_ordinal: 0,
        is_raw_only: false,
    }
}

/// Serializes a [`DevelopedFrameManifest`] to pretty-printed JSON.
///
/// # Errors
///
/// Returns [`ManifestCodecErrorKind::UnsupportedFormatVersion`] when `format_version` is not
/// the current version, [`ManifestCodecErrorKind::InvalidManifest`] for zero dimensions or a
/// non-finite processing time, and [`ManifestCodecErrorKind::EncodeFailed`] if serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn encode_developed_frame_manifest(
    manifest: DevelopedFrameManifest,
) -> Result<String, ManifestCodecError> {
    encode_manifest(&manifest)
}

/// Parses a [`DevelopedFrameManifest`] from JSON written by [`encode_developed_frame_manifest`].
///
/// # Errors
///
/// Returns a [`ManifestCodecError`] whose kind says whether the JSON was malformed, lacked a
/// version, carried an unsupported version, or did not match the schema.
#[flutter_rust_bridge::frb(sync)]
pub fn decode_developed_frame_manifest(
    json: String,
) -> Result<DevelopedFrameManifest, ManifestCodecError> {
    decode_manifest(&json)
}

pub(crate) fn encode_manifest(
    manifest: &DevelopedFrameManifest,
) -> Result<String, ManifestCodecError> {
    check_supported_version(manifest.format_version)?;
    validate_manifest(manifest)?;
    serde_json::to_string_pretty(manifest).map_err(|err| {
        log::error!("DevelopedFrameManifest serialization failed: {err}");
        ManifestCodecError::new(ManifestCodecErrorKind::EncodeFailed, err.to_string())
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum VersionFieldProbe {
    Valid(u64),
    Invalid(serde::de::IgnoredAny),
}

#[derive(Deserialize)]
struct ManifestHeaderProbe {
    #[serde(default)]
    format_version: Option<VersionFieldProbe>,
}

pub(crate) fn decode_manifest(json: &str) -> Result<DevelopedFrameManifest, ManifestCodecError> {
    if !json.trim_start().starts_with('{') {
        log::error!("DevelopedFrameManifest JSON root is not an object");
        return Err(ManifestCodecError::new(
            ManifestCodecErrorKind::MalformedJson,
            "manifest root must be a JSON object",
        ));
    }
    let header: ManifestHeaderProbe = serde_json::from_str(json).map_err(|err| {
        log::error!("DevelopedFrameManifest JSON is malformed: {err}");
        ManifestCodecError::new(ManifestCodecErrorKind::MalformedJson, err.to_string())
    })?;
    let Some(VersionFieldProbe::Valid(version)) = header.format_version else {
        log::error!("DevelopedFrameManifest JSON has no numeric {FORMAT_VERSION_FIELD}");
        return Err(ManifestCodecError::new(
            ManifestCodecErrorKind::MissingFormatVersion,
            FORMAT_VERSION_FIELD,
        ));
    };
    let version = u32::try_from(version).map_err(|_| {
        log::error!("DevelopedFrameManifest {FORMAT_VERSION_FIELD} {version} overflows u32");
        ManifestCodecError::new(
            ManifestCodecErrorKind::UnsupportedFormatVersion,
            version.to_string(),
        )
    })?;
    check_supported_version(version)?;
    let manifest: DevelopedFrameManifest = serde_json::from_str(json).map_err(|err| {
        log::error!("DevelopedFrameManifest JSON does not match schema v{version}: {err}");
        ManifestCodecError::new(ManifestCodecErrorKind::InvalidSchema, err.to_string())
    })?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn check_supported_version(version: u32) -> Result<(), ManifestCodecError> {
    if version == DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION {
        return Ok(());
    }
    log::error!(
        "DevelopedFrameManifest format_version {version} is not supported (supported: {DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION})"
    );
    Err(ManifestCodecError::new(
        ManifestCodecErrorKind::UnsupportedFormatVersion,
        format!("found {version}, supported {DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION}"),
    ))
}

fn validate_manifest(manifest: &DevelopedFrameManifest) -> Result<(), ManifestCodecError> {
    if manifest.width == 0 || manifest.height == 0 {
        log::error!(
            "DevelopedFrameManifest has zero dimensions {}x{}",
            manifest.width,
            manifest.height
        );
        return Err(ManifestCodecError::new(
            ManifestCodecErrorKind::InvalidManifest,
            format!("dimensions {}x{}", manifest.width, manifest.height),
        ));
    }
    if !manifest.processing_time_ms.is_finite() {
        log::error!(
            "DevelopedFrameManifest processing_time_ms is not finite: {}",
            manifest.processing_time_ms
        );
        return Err(ManifestCodecError::new(
            ManifestCodecErrorKind::InvalidManifest,
            format!("processing_time_ms {}", manifest.processing_time_ms),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
