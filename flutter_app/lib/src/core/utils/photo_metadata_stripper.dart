import 'dart:typed_data';

import 'package:flutter/foundation.dart' show visibleForTesting;

import '../../rust/api.dart' as rust_api;
import '../../rust/api/capture/metadata_edit.dart' as rust_meta;

/// Container-preserving metadata privacy scrubber for sharing photos and videos
/// with either full metadata stripping (`ShareMetadataPolicy.stripAll`) or
/// location-only GPS stripping (`ShareMetadataPolicy.stripLocationOnly`),
/// while preserving color-management ICC profiles (`APP2` / `ICCP` / `iCCP` / `colr`).
abstract final class PhotoMetadataStripper {
  /// Optional test hook overriding [stripPhotoLocationOnlyForShare].
  @visibleForTesting
  static Uint8List Function(Uint8List bytes)?
      debugStripPhotoLocationOnlyOverride;

  /// Optional test hook overriding [scrubVideoLocationOnlyBytesForShare].
  @visibleForTesting
  static Uint8List Function(Uint8List videoBytes)?
      debugScrubVideoLocationOnlyBytesOverride;

  /// Optional test hook overriding [scrubVideoLocationOnlyFileForShare].
  @visibleForTesting
  static String Function(String inputPath, String outputPath)?
      debugScrubVideoLocationOnlyFileOverride;

  /// Strips all non-allowlisted metadata (`EXIF`, `GPS`, `XMP`, `IPTC`, `COM`,
  /// `C2PA`/`JUMBF`, PNG text/time) in Rust while preserving bitstreams, ICC
  /// color profiles, and HDR gain maps. Throws on malformed/unsupported input.
  static Uint8List stripForShare(Uint8List bytes) =>
      rust_meta.stripMetadataForShare(encodedBytes: bytes);

  /// Removes GPS / location metadata from an encoded photo (`JPEG`, `PNG`,
  /// `WebP`, `JPEG XL`, `TIFF`/`DNG`) while preserving non-location EXIF,
  /// timestamps, recipe XMP, and ICC color profiles.
  static Uint8List stripPhotoLocationOnlyForShare(Uint8List bytes) {
    final override = debugStripPhotoLocationOnlyOverride;
    if (override != null) {
      return override(bytes);
    }
    return rust_meta.stripPhotoLocationForShare(photoBytes: bytes);
  }

  /// Removes GPS / location atoms from an in-memory `MP4`/`MOV` video buffer
  /// (used for Web Blob shares) while keeping non-location camera metadata.
  static Uint8List scrubVideoLocationOnlyBytesForShare(Uint8List videoBytes) {
    final override = debugScrubVideoLocationOnlyBytesOverride;
    if (override != null) {
      return override(videoBytes);
    }
    return rust_meta.scrubVideoLocationForShare(videoBytes: videoBytes);
  }

  /// Streams a location-only GPS scrub of an `MP4`/`MOV` file from [inputPath]
  /// to [outputPath] in Rust without buffering `mdat` video frames, returning
  /// [outputPath] on success.
  static String scrubVideoLocationOnlyFileForShare(
    String inputPath,
    String outputPath,
  ) {
    final override = debugScrubVideoLocationOnlyFileOverride;
    if (override != null) {
      return override(inputPath, outputPath);
    }
    rust_meta.scrubVideoLocationFileForShare(
      inputPath: inputPath,
      outputPath: outputPath,
    );
    return outputPath;
  }
}

/// Blends a `.cube` 1D, 3D, or combined 1D+3D LUT text linearly toward its
/// domain identity lattice by [strength] in `[0.0, 1.0]` using `wide::f64x4`
/// SIMD in Rust (`cube-lut`).
String blendCubeLutTextStrength(String cubeText, double strength) =>
    rust_api.blendCubeLutTextStrength(cubeText: cubeText, strength: strength);
