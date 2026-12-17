import 'package:flutter/foundation.dart' show Uint8List, debugPrint;

import '../../rust/api/video.dart' as rust_video;

/// Tightly packed top-down 8-bit `RGB` (`R, G, B`) pixel plane.
final class DecodedRgbFrame {
  const DecodedRgbFrame({
    required this.rgbBytes,
    required this.width,
    required this.height,
  });

  final Uint8List rgbBytes;
  final int width;
  final int height;
}

/// Thin FFI facade delegating 24-bit `BI_RGB`, 32-bit `BI_RGB`, and 32-bit
/// `BI_BITFIELDS` BMP decoding and encoding to Rust (`img-codecs`).
abstract final class BmpRgbDecoder {
  static const int rgbChannels = 3;
  static const int rgbaChannels = 4;
  static const int fileHeaderBytes = 14;
  static const int infoHeaderBytes = 40;
  static const int standardHeaderBytes = fileHeaderBytes + infoHeaderBytes;
  static const int bitfieldMasksBytes = 12;

  static const int _signatureB = 0x42;
  static const int _signatureM = 0x4D;
  static const int _bpp24 = 24;
  static const int _bpp32 = 32;
  static const int _maxDimension = 32768;
  static const int _maxPixelCount = 67108864;

  /// Returns `true` when [bytes] starts with a plausible `'BM'` header.
  static bool hasBmpSignature(Uint8List bytes) =>
      bytes.length >= standardHeaderBytes &&
      bytes[0] == _signatureB &&
      bytes[1] == _signatureM;

  /// Returns a tightly packed top-down `RGB8` frame from [bytes].
  ///
  /// When [bytes] is already a tightly packed `RGB8` buffer of exact size
  /// `width * height * 3`, returns it without copying; when [bytes] is a
  /// 24-bit or 32-bit BMP, decodes channel order, row stride, and orientation
  /// in Rust (`img-codecs`).
  static DecodedRgbFrame? extractRgb8Frame(
    Uint8List bytes, {
    required int width,
    required int height,
  }) {
    if (bytes.isEmpty) {
      return null;
    }
    if (hasBmpSignature(bytes)) {
      return decodeBmpToRgb8(bytes);
    }
    if (width <= 0 ||
        height <= 0 ||
        width > _maxDimension ||
        height > _maxDimension) {
      return null;
    }
    final pixelCount = width * height;
    if (pixelCount <= 0 || pixelCount > _maxPixelCount) {
      return null;
    }
    if (bytes.length != pixelCount * rgbChannels) {
      return null;
    }
    return DecodedRgbFrame(rgbBytes: bytes, width: width, height: height);
  }

  /// Decodes a 24-bit or 32-bit uncompressed (or 32-bit bitfield) BMP buffer
  /// into tightly packed top-down `RGB8` in Rust, or returns `null` if invalid.
  static DecodedRgbFrame? decodeBmpToRgb8(Uint8List bmpBytes) {
    if (!hasBmpSignature(bmpBytes)) {
      return null;
    }
    try {
      final decoded = rust_video.decodeBmpToRgb8Frame(bmpBytes: bmpBytes);
      return DecodedRgbFrame(
        rgbBytes: decoded.rgbBytes,
        width: decoded.width,
        height: decoded.height,
      );
    } on Object catch (err) {
      debugPrint('BmpRgbDecoder.decodeBmpToRgb8 rejected invalid BMP: $err');
      return null;
    }
  }

  /// Encodes a tightly packed top-down `RGB8` plane into a standard 24-bit or
  /// 32-bit `BI_RGB` BMP container in Rust (`img-codecs`).
  static Uint8List encodeRgb8ToBmp(
    Uint8List rgbBytes, {
    required int width,
    required int height,
    bool topDown = true,
    int bitsPerPixel = _bpp24,
  }) {
    if (width <= 0 ||
        height <= 0 ||
        (bitsPerPixel != _bpp24 && bitsPerPixel != _bpp32)) {
      throw ArgumentError(
        'Invalid BMP encode arguments: ${width}x$height @ ${bitsPerPixel}bpp',
      );
    }
    final expectedInput = width * height * rgbChannels;
    if (rgbBytes.length < expectedInput) {
      throw ArgumentError(
        'RGB8 buffer too short: got ${rgbBytes.length}, expected $expectedInput',
      );
    }
    return rust_video.encodeRgb8ToBmpWithOptions(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
      topDown: topDown,
      bitsPerPixel: bitsPerPixel,
    );
  }
}
