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
        None,
    )
}

fn json_with_version_literal(manifest: &DevelopedFrameManifest, version_literal: &str) -> String {
    let encoded = encode_manifest(manifest).expect("encode manifest");
    encoded.replacen(
        &format!("\"{FORMAT_VERSION_FIELD}\": {DEVELOPED_FRAME_MANIFEST_FORMAT_VERSION}"),
        &format!("\"{FORMAT_VERSION_FIELD}\": {version_literal}"),
        1,
    )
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
    let encoded = encode_manifest(&manifest).expect("encode");
    let without_version = encoded.replacen(
        &format!("\"{FORMAT_VERSION_FIELD}\""),
        "\"omitted_format_version\"",
        1,
    );
    let err = decode_manifest(&without_version).expect_err("missing version");
    assert_eq!(err.kind, ManifestCodecErrorKind::MissingFormatVersion);
    let err = decode_manifest(&json_with_version_literal(&manifest, "\"1\""))
        .expect_err("string version");
    assert_eq!(err.kind, ManifestCodecErrorKind::MissingFormatVersion);
}

#[test]
fn decode_rejects_future_and_zero_versions() {
    let manifest = sample_manifest();
    let err = decode_manifest(&json_with_version_literal(
        &manifest,
        &FUTURE_VERSION.to_string(),
    ))
    .expect_err("future version");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
    assert!(err.detail.contains(&FUTURE_VERSION.to_string()));
    let err = decode_manifest(&json_with_version_literal(&manifest, "0")).expect_err("zero");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
    let err = decode_manifest(&json_with_version_literal(&manifest, &u64::MAX.to_string()))
        .expect_err("overflow");
    assert_eq!(err.kind, ManifestCodecErrorKind::UnsupportedFormatVersion);
}

#[test]
fn decode_rejects_schema_mismatch() {
    let manifest = sample_manifest();
    let encoded = encode_manifest(&manifest).expect("encode");
    let without_scopes = encoded.replacen("\"scopes\"", "\"omitted_scopes\"", 1);
    let err = decode_manifest(&without_scopes).expect_err("no scopes");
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

#[test]
fn manifest_round_trips_with_gps() {
    let mut manifest = sample_manifest();
    let coords = crate::capture::gps::GpsCoordinates::with_timestamp(
        47.3769,
        8.5417,
        Some(408.0),
        Some(1_700_000_000),
    )
    .expect("valid coords");
    manifest.gps = Some(coords);

    let json = encode_manifest(&manifest).expect("encode manifest");
    let decoded = decode_manifest(&json).expect("decode manifest");
    assert_eq!(decoded.gps, Some(coords));
}

#[test]
fn manifest_stack_fields_default_on_legacy_json_and_round_trip_when_set() {
    let default_manifest = sample_manifest();
    assert_eq!(default_manifest.stack_id, None);
    assert_eq!(default_manifest.raw_owner_id, None);
    assert_eq!(default_manifest.render_ordinal, 0);
    assert!(!default_manifest.is_raw_only);

    let encoded_default = encode_manifest(&default_manifest).expect("encode default");
    assert!(
        !encoded_default.contains("\"stack_id\""),
        "None stack_id must be skipped when serializing"
    );
    assert!(
        !encoded_default.contains("\"raw_owner_id\""),
        "None raw_owner_id must be skipped when serializing"
    );

    let mut legacy_val: serde_json::Value =
        serde_json::from_str(&encoded_default).expect("parse encoded default");
    let obj = legacy_val.as_object_mut().expect("manifest root object");
    obj.remove("stack_id");
    obj.remove("raw_owner_id");
    obj.remove("render_ordinal");
    obj.remove("is_raw_only");
    let legacy_json = serde_json::to_string_pretty(&legacy_val).expect("serialize legacy json");

    let decoded_legacy =
        decode_manifest(&legacy_json).expect("decode legacy json without S61 keys");
    assert_eq!(decoded_legacy, default_manifest);

    let mut stacked = sample_manifest();
    stacked.stack_id = Some("stack_01".to_string());
    stacked.raw_owner_id = Some("frame_01_raw".to_string());
    stacked.render_ordinal = 2;
    stacked.is_raw_only = true;
    let stacked_json = encode_manifest(&stacked).expect("encode stacked manifest");
    assert!(stacked_json.contains("\"stack_id\": \"stack_01\""));
    assert!(stacked_json.contains("\"raw_owner_id\": \"frame_01_raw\""));
    assert!(stacked_json.contains("\"render_ordinal\": 2"));
    assert!(stacked_json.contains("\"is_raw_only\": true"));
    let decoded_stacked = decode_manifest(&stacked_json).expect("decode stacked manifest");
    assert_eq!(decoded_stacked, stacked);
}
