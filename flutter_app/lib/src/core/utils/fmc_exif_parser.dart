import 'dart:typed_data';

import '../../rust/api/capture/metadata_edit.dart' show inspectPhotoExif;
import '../../rust/capture/gps.dart';

/// Strongly-typed EXIF metadata extracted in Rust (`img-meta`) from an imported JPEG, WebP,
/// JPEG XL, PNG, or DNG/TIFF buffer (`B9`).
final class ParsedPhotoExif {
  const ParsedPhotoExif({
    this.make,
    this.model,
    this.lensModel,
    this.apertureFNumber,
    this.iso,
    this.shutterSpeedS,
    this.focalLengthMm,
    this.focalLength35mmEquiv,
    this.capturedAtUtc,
    this.utcOffsetMinutes,
    this.gps,
  });

  static const ParsedPhotoExif empty = ParsedPhotoExif();

  final String? make;
  final String? model;
  final String? lensModel;
  final double? apertureFNumber;
  final int? iso;
  final double? shutterSpeedS;
  final double? focalLengthMm;
  final double? focalLength35mmEquiv;
  final DateTime? capturedAtUtc;
  final int? utcOffsetMinutes;
  final GpsCoordinates? gps;

  /// Effective focal length for roll/HUD display, preferring 35mm-equivalent when present.
  double? get effectiveFocalLengthMm =>
      (focalLength35mmEquiv != null && focalLength35mmEquiv! > 0.0)
          ? focalLength35mmEquiv
          : ((focalLengthMm != null && focalLengthMm! > 0.0)
              ? focalLengthMm
              : null);
}

/// Thin FFI facade delegating 100% of binary EXIF/TIFF/GPS/timestamp parsing to Rust (`img-meta`).
abstract final class FmcExifParser {
  /// Parses EXIF optical, exposure, camera make/model, timestamp, and GPS tags in Rust.
  static ParsedPhotoExif parse(Uint8List bytes) {
    if (bytes.isEmpty) {
      return ParsedPhotoExif.empty;
    }
    final info = inspectPhotoExif(photoBytes: bytes);
    final ts = info.captureTimestamp;
    return ParsedPhotoExif(
      make: info.make,
      model: info.model,
      lensModel: info.lensModel,
      apertureFNumber: info.apertureFNumber,
      iso: info.iso,
      shutterSpeedS: info.shutterSpeedS,
      focalLengthMm: info.focalLengthMm,
      focalLength35mmEquiv: info.focalLength35MmEquiv,
      capturedAtUtc: ts != null
          ? DateTime.fromMillisecondsSinceEpoch(
              ts.unixEpochMs.toInt(),
              isUtc: true,
            )
          : null,
      utcOffsetMinutes: ts?.utcOffsetMinutes,
      gps: info.gps,
    );
  }
}
