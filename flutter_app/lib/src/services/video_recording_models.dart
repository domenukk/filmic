import 'dart:typed_data';

import 'hardware_camera_models.dart';

/// Standard 180-degree shutter-angle rule (`1 / (2 * fps)`) for cinema motion cadence (`S7`).
int default180DegreeShutterDenominator(int fps) {
  final clampedFps = fps < 1 ? 1 : fps;
  return clampedFps * 2;
}

/// Candidate video recording resolutions (`S7`).
enum VideoResolutionPreset {
  hd720p(width: 1280, height: 720, label: '720p'),
  fhd1080p(width: 1920, height: 1080, label: '1080p'),
  uhd4k(width: 3840, height: 2160, label: '4K');

  const VideoResolutionPreset({
    required this.width,
    required this.height,
    required this.label,
  });

  final int width;
  final int height;
  final String label;

  int get pixelCount => width * height;

  static VideoResolutionPreset fromDimensions(int width, int height) {
    for (final preset in values) {
      if (preset.width == width && preset.height == height) {
        return preset;
      }
    }
    if (width >= uhd4k.width || height >= uhd4k.height) {
      return uhd4k;
    }
    if (width >= fhd1080p.width || height >= fhd1080p.height) {
      return fhd1080p;
    }
    return hd720p;
  }
}

/// Candidate video frame rates (`S7`).
enum VideoFrameRate {
  fps24(24),
  fps30(30),
  fps60(60);

  const VideoFrameRate(this.fps);

  final int fps;

  String get label => '${fps}fps';

  /// 180-degree shutter denominator (`2 * fps`: `24 -> 48`, `30 -> 60`, `60 -> 120`) (`S7`).
  int get default180DegreeShutterDenominator => (fps < 1 ? 1 : fps) * 2;

  /// 180-degree shutter speed in seconds (`1 / (2 * fps)`) (`S7`).
  double get default180DegreeShutterSeconds =>
      1.0 / default180DegreeShutterDenominator;

  /// 180-degree sensor exposure duration in nanoseconds (`S7`).
  int get default180DegreeExposureTimeNs =>
      (1000000000 / default180DegreeShutterDenominator).round();

  /// Frame budget in milliseconds (`1000.0 / fps`).
  double get frameBudgetMs => 1000.0 / fps;

  static VideoFrameRate fromFps(int fps) {
    for (final rate in values) {
      if (rate.fps == fps) {
        return rate;
      }
    }
    if (fps >= fps60.fps) {
      return fps60;
    }
    if (fps >= fps30.fps) {
      return fps30;
    }
    return fps24;
  }
}

/// On-device benchmark result for a `(resolution, fps)` mode (`S7`).
final class VideoModeOption {
  const VideoModeOption({
    required this.resolution,
    required this.fps,
    required this.isSustainable,
    required this.measuredFrameMs,
    this.droppedFrames = 0,
  });

  final VideoResolutionPreset resolution;
  final VideoFrameRate fps;
  final bool isSustainable;
  final double measuredFrameMs;
  final int droppedFrames;

  double get frameBudgetMs => fps.frameBudgetMs;

  String get label => '${resolution.label} ${fps.label}';
}

/// Parameters for starting a graded SDR or 10-bit Log video recording (`S7` & `S7b`).
final class VideoRecordingRequest {
  const VideoRecordingRequest({
    this.resolution = VideoResolutionPreset.fhd1080p,
    this.fps = VideoFrameRate.fps24,
    this.orientationDegrees = 0,
    this.record10BitLog = false,
    this.logSource = HardwareLogSource.none,
    this.recipeJson,
    this.enableAudio = true,
  });

  final VideoResolutionPreset resolution;
  final VideoFrameRate fps;
  final int orientationDegrees;
  final bool record10BitLog;
  final HardwareLogSource logSource;
  final String? recipeJson;
  final bool enableAudio;

  int get width => resolution.width;
  int get height => resolution.height;
  int get fpsValue => fps.fps;
  int get default180DegreeShutterDenominator =>
      fps.default180DegreeShutterDenominator;
  int get default180DegreeExposureTimeNs => fps.default180DegreeExposureTimeNs;
}

/// Completed video clip returned by `stopVideoRecording` or `developLogVideoClip` (`S7` & `S7b`).
final class RecordedVideoClip {
  const RecordedVideoClip({
    required this.videoFilePath,
    required this.posterBmpBytes,
    required this.width,
    required this.height,
    required this.fps,
    required this.durationMs,
    required this.droppedFrames,
    required this.orientationDegrees,
    required this.is10BitLog,
    required this.logSource,
    this.xmpSidecarPath,
    this.mp4ColrBoxBytes,
  });

  final String videoFilePath;
  final String? xmpSidecarPath;
  final Uint8List posterBmpBytes;
  final int width;
  final int height;
  final int fps;
  final int durationMs;
  final int droppedFrames;
  final int orientationDegrees;
  final bool is10BitLog;
  final HardwareLogSource logSource;
  final Uint8List? mp4ColrBoxBytes;

  VideoResolutionPreset get resolutionPreset =>
      VideoResolutionPreset.fromDimensions(width, height);

  VideoFrameRate get frameRatePreset => VideoFrameRate.fromFps(fps);
}

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) box for 10-bit Log MP4/MOV tracks (`S7b`).
///
/// Strictly rejects `bitDepth < 10` or `HardwareLogSource.none` (`S7b`: never derive or encode
/// log in 8-bit).
Uint8List buildMp4ColrBox10Bit(
  HardwareLogSource logSource, {
  int bitDepth = 10,
}) {
  if (bitDepth < 10) {
    throw StateError(
      'S7b violation: Log video requires 10-bit encoding, got $bitDepth-bit',
    );
  }
  if (logSource == HardwareLogSource.none) {
    throw StateError(
      'S7b violation: Cannot build a 10-bit Log colr box when HardwareLogSource is none',
    );
  }
  final transferCharacteristics = switch (logSource) {
    HardwareLogSource.hlg10 => 18,
    HardwareLogSource.filmicLogFromRaw => 16,
    HardwareLogSource.appleLog => 2,
    HardwareLogSource.none => 2,
  };
  return Uint8List.fromList(<int>[
    0x00,
    0x00,
    0x00,
    0x13, // size = 19
    0x63,
    0x6F,
    0x6C,
    0x72, // 'colr'
    0x6E,
    0x63,
    0x6C,
    0x78, // 'nclx'
    0x00,
    0x09, // colour_primaries = 9 (BT.2020 / AP1)
    (transferCharacteristics >> 8) & 0xFF,
    transferCharacteristics & 0xFF,
    0x00,
    0x09, // matrix_coefficients = 9 (BT.2020 NCL)
    0x00, // full_range_flag = 0
  ]);
}

/// Builds an XMP sidecar XML document embedding the active `.filmic` recipe and 10-bit Log
/// transfer metadata alongside a recorded video clip (`S7b`).
String buildVideoRecipeXmpSidecar({
  required String recipeJson,
  required HardwareLogSource logSource,
  required int width,
  required int height,
  required int fps,
  required int bitDepth,
}) {
  if (bitDepth < 10) {
    throw StateError(
      'S7b violation: Log video XMP sidecar requires >= 10-bit depth, got $bitDepth',
    );
  }
  final escapedRecipe = recipeJson
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;');
  return '<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>\n'
      '<x:xmpmeta xmlns:x="adobe:ns:meta/">\n'
      '  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">\n'
      '    <rdf:Description rdf:about=""\n'
      '        xmlns:filmic="https://filmic.camera/ns/1.0/"\n'
      '        filmic:LogSource="${logSource.wire}"\n'
      '        filmic:BitDepth="$bitDepth"\n'
      '        filmic:Width="$width"\n'
      '        filmic:Height="$height"\n'
      '        filmic:Fps="$fps"\n'
      '        filmic:RecipeJson="$escapedRecipe"/>\n'
      '  </rdf:RDF>\n'
      '</x:xmpmeta>\n'
      '<?xpacket end="w"?>\n';
}

const int _bmpHeaderSizeBytes = 54;
const int _bmpSignatureByte0 = 0x42; // 'B'
const int _bmpSignatureByte1 = 0x4D; // 'M'
const int _bmpInfoHeaderSizeBytes = 40;
const int _bmpPlanes = 1;
const int _bmpBitsPerPixel24 = 24;
const int _rgbChannelsPerPixel = 3;

/// Encodes a compact 24-bit uncompressed BMP poster thumbnail (`S7`).
Uint8List encodeSolidPosterBmp({
  int width = 16,
  int height = 9,
  int r = 36,
  int g = 32,
  int b = 28,
}) {
  final safeWidth = width < 1 ? 1 : width;
  final safeHeight = height < 1 ? 1 : height;
  final rowStride =
      ((safeWidth * _rgbChannelsPerPixel + 3) ~/ 4) * 4;
  final pixelArraySize = rowStride * safeHeight;
  final fileSize = _bmpHeaderSizeBytes + pixelArraySize;
  final bytes = ByteData(fileSize);

  // 'BM' signature
  bytes.setUint8(0, _bmpSignatureByte0);
  bytes.setUint8(1, _bmpSignatureByte1);
  bytes.setUint32(2, fileSize, Endian.little);
  bytes.setUint32(10, _bmpHeaderSizeBytes, Endian.little);

  // BITMAPINFOHEADER (40 bytes)
  bytes.setUint32(14, _bmpInfoHeaderSizeBytes, Endian.little);
  bytes.setInt32(18, safeWidth, Endian.little);
  bytes.setInt32(22, safeHeight, Endian.little);
  bytes.setUint16(26, _bmpPlanes, Endian.little);
  bytes.setUint16(28, _bmpBitsPerPixel24, Endian.little);
  bytes.setUint32(34, pixelArraySize, Endian.little);

  final out = bytes.buffer.asUint8List();
  for (var y = 0; y < safeHeight; y++) {
    final rowOffset = _bmpHeaderSizeBytes + y * rowStride;
    for (var x = 0; x < safeWidth; x++) {
      final px = rowOffset + x * _rgbChannelsPerPixel;
      out[px] = (b + x) & 0xFF;
      out[px + 1] = (g + y) & 0xFF;
      out[px + 2] = (r + x + y) & 0xFF;
    }
  }
  return out;
}

/// Decodes a 24-bit uncompressed BMP poster thumbnail into a 10-bit Log RGB frame (`S13.3`).
///
/// Returns `(Uint16List logFrame10Bit, int width, int height)` or `null` if the buffer is invalid.
({Uint16List logFrame10Bit, int width, int height})? decodeBmpTo10BitLogFrame(
  Uint8List bmpBytes,
) {
  if (bmpBytes.length < _bmpHeaderSizeBytes) {
    return null;
  }
  if (bmpBytes[0] != _bmpSignatureByte0 || bmpBytes[1] != _bmpSignatureByte1) {
    return null;
  }
  final bd = ByteData.sublistView(bmpBytes);
  final width = bd.getInt32(18, Endian.little);
  final height = bd.getInt32(22, Endian.little);
  final bpp = bd.getUint16(28, Endian.little);
  if (width <= 0 || height <= 0 || bpp != _bmpBitsPerPixel24) {
    return null;
  }
  final rowStride =
      ((width * _rgbChannelsPerPixel + 3) ~/ 4) * 4;
  final expectedSize = _bmpHeaderSizeBytes + rowStride * height;
  if (bmpBytes.length < expectedSize) {
    return null;
  }
  final logFrame = Uint16List(width * height * _rgbChannelsPerPixel);
  for (var y = 0; y < height; y++) {
    final rowOffset = _bmpHeaderSizeBytes + y * rowStride;
    for (var x = 0; x < width; x++) {
      final pxOffset = rowOffset + x * _rgbChannelsPerPixel;
      final b = bmpBytes[pxOffset];
      final g = bmpBytes[pxOffset + 1];
      final r = bmpBytes[pxOffset + 2];
      final dstIdx = (y * width + x) * _rgbChannelsPerPixel;
      logFrame[dstIdx] = (r << 2) | (r >> 6);
      logFrame[dstIdx + 1] = (g << 2) | (g >> 6);
      logFrame[dstIdx + 2] = (b << 2) | (b >> 6);
    }
  }
  return (logFrame10Bit: logFrame, width: width, height: height);
}

/// Encodes an 8-bit RGB buffer into a 24-bit uncompressed BMP image buffer (`S13.3`).
Uint8List encodeRgb8ToBmp({
  required Uint8List rgbBytes,
  required int width,
  required int height,
}) {
  final safeWidth = width < 1 ? 1 : width;
  final safeHeight = height < 1 ? 1 : height;
  final rowStride =
      ((safeWidth * _rgbChannelsPerPixel + 3) ~/ 4) * 4;
  final pixelArraySize = rowStride * safeHeight;
  final fileSize = _bmpHeaderSizeBytes + pixelArraySize;
  final bytes = ByteData(fileSize);

  bytes.setUint8(0, _bmpSignatureByte0);
  bytes.setUint8(1, _bmpSignatureByte1);
  bytes.setUint32(2, fileSize, Endian.little);
  bytes.setUint32(10, _bmpHeaderSizeBytes, Endian.little);

  bytes.setUint32(14, _bmpInfoHeaderSizeBytes, Endian.little);
  bytes.setInt32(18, safeWidth, Endian.little);
  bytes.setInt32(22, safeHeight, Endian.little);
  bytes.setUint16(26, _bmpPlanes, Endian.little);
  bytes.setUint16(28, _bmpBitsPerPixel24, Endian.little);
  bytes.setUint32(34, pixelArraySize, Endian.little);

  final out = bytes.buffer.asUint8List();
  for (var y = 0; y < safeHeight; y++) {
    final rowOffset = _bmpHeaderSizeBytes + y * rowStride;
    for (var x = 0; x < safeWidth; x++) {
      final srcPx = (y * safeWidth + x) * _rgbChannelsPerPixel;
      final dstPx = rowOffset + x * _rgbChannelsPerPixel;
      if (srcPx + 2 < rgbBytes.length) {
        final r = rgbBytes[srcPx];
        final g = rgbBytes[srcPx + 1];
        final b = rgbBytes[srcPx + 2];
        out[dstPx] = b;
        out[dstPx + 1] = g;
        out[dstPx + 2] = r;
      }
    }
  }
  return out;
}
