use super::*;
use crate::scopes::{
    AwbAlgorithm, SyntheticScenePreset, compute_frame_scopes, generate_synthetic_rgb_frame,
};

const TEST_W: u32 = 32;
const TEST_H: u32 = 24;
const TEST_ISO: u32 = 200;
const TEST_SHUTTER_S: f32 = 1.0 / 125.0;
const TEST_FOCUS_M: f32 = 1.2;
const TEST_TIME_S: f32 = 0.0;
const TEST_PROCESSING_MS: f32 = 12.5;
const TEST_BACKEND: &str = "CPU Reference Pipeline";
const TEST_SCENE: SyntheticScenePreset = SyntheticScenePreset::ColorCheckerStudio;
const FUTURE_VERSION: u32 = DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION + 1;

fn sample_manifest() -> DevelopedFrameManifest {
    let rgb = generate_synthetic_rgb_frame(
        TEST_SCENE,
        TEST_W,
        TEST_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        TEST_TIME_S,
    );
    let scopes = compute_frame_scopes(&rgb, TEST_W, TEST_H, AwbAlgorithm::WeightedGrayWorld)
        .expect("scopes");
    let dng = crate::api::export_synthetic_raw_dng(
        TEST_SCENE,
        TEST_W,
        TEST_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("synthetic DNG");
    let raw_metadata = crate::api::inspect_raw_dng_bytes(dng).expect("DNG metadata");
    build_developed_frame_manifest(
        TEST_W,
        TEST_H,
        TEST_BACKEND.to_string(),
        TEST_PROCESSING_MS,
        scopes,
        Some(raw_metadata),
    )
}

fn json_with_version(manifest: &DevelopedFrameManifest, version: serde_json::Value) -> String {
    let mut value = serde_json::to_value(manifest).expect("to_value");
    value
        .as_object_mut()
        .expect("object")
        .insert(FORMAT_VERSION_FIELD.to_string(), version);
    value.to_string()
}

#[test]
fn manifest_round_trips_through_json() {
    let manifest = sample_manifest();
    assert_eq!(
        manifest.format_version,
        DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION
    );
    let json = encode_developed_frame_manifest(manifest.clone()).expect("encode");
    assert!(json.contains(FORMAT_VERSION_FIELD));
    let decoded = decode_developed_frame_manifest(json).expect("decode");
    assert_eq!(decoded, manifest);
    assert_eq!(
        decoded.raw_metadata.as_ref().map(|meta| meta.width),
        Some(TEST_W)
    );
}

#[test]
fn manifest_without_raw_metadata_round_trips() {
    let mut manifest = sample_manifest();
    manifest.raw_metadata = None;
    let json = encode_manifest(&manifest).expect("encode");
    assert_eq!(decode_manifest(&json).expect("decode"), manifest);
}

#[test]
fn decode_rejects_malformed_json() {
    let err = decode_manifest("{ not json").expect_err("malformed");
    assert_eq!(err.kind, ManifestCodecErrorKind::MalformedJson);
    let err = decode_manifest("[1, 2]").expect_err("array root");
    assert_eq!(err.kind, ManifestCodecErrorKind::MalformedJson);
}

#[test]
fn decode_rejects_missing_version() {
    let manifest = sample_manifest();
    let mut value = serde_json::to_value(&manifest).expect("to_value");
    assert!(
        value
            .as_object_mut()
            .expect("object")
            .remove(FORMAT_VERSION_FIELD)
            .is_some()
    );
    let err = decode_manifest(&value.to_string()).expect_err("missing version");
    assert_eq!(err.kind, ManifestCodecErrorKind::MissingFormatVersion);
    let err = decode_manifest(&json_with_version(&manifest, serde_json::json!("1")))
        .expect_err("string version");
    assert_eq!(err.kind, ManifestCodecErrorKind::MissingFormatVersion);
}

#[test]
fn decode_rejects_future_and_zero_versions() {
    let manifest = sample_manifest();
    let err = decode_manifest(&json_with_version(&manifest, FUTURE_VERSION.into()))
        .expect_err("future version");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
    assert!(err.detail.contains(&FUTURE_VERSION.to_string()));
    let err = decode_manifest(&json_with_version(&manifest, 0.into())).expect_err("zero");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
    let err =
        decode_manifest(&json_with_version(&manifest, u64::MAX.into())).expect_err("overflow");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
}

#[test]
fn decode_rejects_schema_mismatch() {
    let manifest = sample_manifest();
    let mut value = serde_json::to_value(&manifest).expect("to_value");
    assert!(
        value
            .as_object_mut()
            .expect("object")
            .remove("scopes")
            .is_some()
    );
    let err = decode_manifest(&value.to_string()).expect_err("no scopes");
    assert_eq!(err.kind, ManifestCodecErrorKind::InvalidSchema);
}

#[test]
fn encode_rejects_invalid_manifests() {
    let mut manifest = sample_manifest();
    manifest.width = 0;
    let err = encode_manifest(&manifest).expect_err("zero width");
    assert_eq!(err.kind, ManifestCodecErrorKind::InvalidManifest);

    let mut manifest = sample_manifest();
    manifest.processing_time_ms = f32::NAN;
    let err = encode_manifest(&manifest).expect_err("nan time");
    assert_eq!(err.kind, ManifestCodecErrorKind::InvalidManifest);

    let mut manifest = sample_manifest();
    manifest.format_version = FUTURE_VERSION;
    let err = encode_manifest(&manifest).expect_err("future version");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
}
