import 'dart:typed_data';

import '../../rust/api/video.dart' show buildMinimalMp4Container;

/// Builds a compact ISO BMFF MP4 container (`ftyp` + `moov` [with optional 10-bit `colr` `nclx`
/// box] + `mdat`) in Rust (`img-meta`, `S7`/`S7b`).
Uint8List buildMinimalMp4ContainerBytes({
  required int width,
  required int height,
  required int fps,
  required int durationMs,
  required int orientationDegrees,
  required Uint8List? colrBoxBytes,
  required String payloadTag,
}) =>
    buildMinimalMp4Container(
      width: width < 0 ? 0 : width,
      height: height < 0 ? 0 : height,
      fps: fps < 0 ? 0 : fps,
      durationMs: durationMs < 0 ? 0 : durationMs,
      orientationDegrees: orientationDegrees,
      colrBoxBytes: colrBoxBytes,
      payloadTag: payloadTag,
    );
