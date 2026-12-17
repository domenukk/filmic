import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import '../../rust/frb_generated.dart' show RustLib;
import '../../rust/recipe.dart' show FilmRecipe;
import '../../rust/scopes.dart' show SyntheticScenePreset;
import '../../services/filmic_capture_worker.dart';
import '../constants/app_constants.dart';
import '../models/recipe_extensions.dart';

const int _previewLongEdgePx = 120;
const int _sampleWidthPx = 120;
const int _sampleHeightPx = 76;
const int _minPreviewDimPx = 16;
const int _rgbaStride = 4;
const int _rgbStride = 3;
const int _sampleIso = 400;
const double _sampleShutterS = 1.0 / 125.0;
const double _sampleFocusM = 1.2;
const double _sampleTimeSec = 0.0;
const double _noRangefinderHistory = 0.0;

/// Off-thread worker plus optional ungraded photo/live-frame bytes used to
/// render `(?)` concept guide thumbnails. Guides without one show SVG diagrams
/// only.
@immutable
class FilmicConceptPreviewSource {
  const FilmicConceptPreviewSource({
    required this.worker,
    this.sourceBytes,
    this.sourceQuarterTurns = 0,
    this.resolveSourceBytes,
    this.resolveSourceQuarterTurns,
  });

  /// Preview-isolate worker so thumbnail grading never blocks the UI thread.
  final PlatformExtendedCaptureWorker worker;

  /// Static ungraded BMP/encoded bytes of the current photo or live frame; when
  /// absent (and [resolveSourceBytes] is unset or returns `null`), a built-in
  /// optical reference scene is rendered instead.
  final Uint8List? sourceBytes;

  /// Clockwise quarter turns from [sourceBytes] to how thumbnails should be
  /// displayed: a live camera frame inside a sideways-rotated stage is turned
  /// back so it stays registered with the real world.
  final int sourceQuarterTurns;

  /// Optional lazy resolver invoked when the guide sheet opens so controls
  /// slices that skip 30 fps `liveFrame` rebuilds still capture the latest
  /// upright live viewfinder frame instead of a stale build-time snapshot.
  final Uint8List? Function()? resolveSourceBytes;

  /// Optional lazy resolver paired with [resolveSourceBytes] so live-frame
  /// sideways rotation matches the bytes resolved at guide-open time.
  final int Function()? resolveSourceQuarterTurns;

  /// Resolves the freshest ungraded source bytes at guide-render time.
  Uint8List? get resolvedSourceBytes {
    final resolver = resolveSourceBytes;
    return resolver != null ? resolver() : sourceBytes;
  }

  /// Resolves the display rotation quarter turns matching [resolvedSourceBytes].
  int get resolvedSourceQuarterTurns {
    final resolver = resolveSourceQuarterTurns;
    return resolver != null ? resolver() : sourceQuarterTurns;
  }
}

/// Decoded downsampled RGB8 thumbnail ready to grade through the Rust engine.
@immutable
class ConceptPreviewSourceRgb {
  const ConceptPreviewSourceRgb({
    required this.rgbBytes,
    required this.width,
    required this.height,
  });

  final Uint8List rgbBytes;
  final int width;
  final int height;
}

/// Renders small, authentic Rust-graded BMP preview thumbnails for `(?)`
/// concept guide sheets using either the active photo/live frame or a built-in
/// optical reference scene when no photo or camera is available.
abstract final class FilmicConceptPreviewRenderer {
  /// Decodes and downsamples [encodedOrBmpBytes] via Flutter's native codec so
  /// all variant tiles can be graded quickly without re-decoding per option.
  static Future<ConceptPreviewSourceRgb?> decodeSourceRgb(
    Uint8List? encodedOrBmpBytes,
  ) async {
    if (encodedOrBmpBytes == null || encodedOrBmpBytes.isEmpty) {
      return null;
    }
    ui.Codec? codec;
    ui.Image? image;
    try {
      codec = await ui.instantiateImageCodec(
        encodedOrBmpBytes,
        targetWidth: _previewLongEdgePx,
      );
      final frame = await codec.getNextFrame();
      image = frame.image;
      final width = image.width;
      final height = image.height;
      if (width < _minPreviewDimPx || height < _minPreviewDimPx) {
        return null;
      }
      final byteData = await image.toByteData(
        format: ui.ImageByteFormat.rawRgba,
      );
      if (byteData == null) {
        return null;
      }
      final rgba = byteData.buffer.asUint8List(
        byteData.offsetInBytes,
        byteData.lengthInBytes,
      );
      final pixelCount = width * height;
      final rgb = Uint8List(pixelCount * _rgbStride);
      var src = 0;
      var dst = 0;
      for (var i = 0; i < pixelCount; i += 1) {
        rgb[dst] = rgba[src];
        rgb[dst + 1] = rgba[src + 1];
        rgb[dst + 2] = rgba[src + 2];
        src += _rgbaStride;
        dst += _rgbStride;
      }
      return ConceptPreviewSourceRgb(
        rgbBytes: rgb,
        width: width,
        height: height,
      );
    } on Object catch (err) {
      debugPrint('FilmicConceptPreviewRenderer: source decode failed: $err');
      return null;
    } finally {
      image?.dispose();
      codec?.dispose();
    }
  }

  /// Renders a single option thumbnail BMP via the Rust engine SSoT on
  /// [worker]'s background isolate.
  static Future<Uint8List?> renderVariantBmp({
    required PlatformExtendedCaptureWorker worker,
    required FilmRecipe recipe,
    required SyntheticScenePreset fallbackScene,
    ConceptPreviewSourceRgb? sourceRgb,
  }) async {
    if (!RustLib.instance.initialized) {
      return null;
    }
    try {
      final cleanRecipe = recipe.withoutMonitoringOverlays();
      if (sourceRgb != null) {
        final output = await worker.developLiveViewfinderFrameWithAf(
          rgbBytes: sourceRgb.rgbBytes,
          width: sourceRgb.width,
          height: sourceRgb.height,
          recipe: cleanRecipe,
          stockId: cleanRecipe.filmStock,
          jpegQuality: AppConstants.livePreviewGradedOnlyQuality,
          computeRangefinder: false,
          prevPeakSharpness: _noRangefinderHistory,
          prevSharpness: _noRangefinderHistory,
          dialDeltaM: _noRangefinderHistory,
          coalesceWithLivePreview: false,
        );
        final bmp = output.developed.previewBmpBytes;
        return bmp.isNotEmpty ? bmp : null;
      }
      final output = await worker.renderSimulatedViewfinderFrameAndPatch(
        scene: fallbackScene,
        width: _sampleWidthPx,
        height: _sampleHeightPx,
        recipe: cleanRecipe,
        stockId: cleanRecipe.filmStock,
        iso: _sampleIso,
        shutterSpeedS: _sampleShutterS,
        focusDistanceM: _sampleFocusM,
        timeSec: _sampleTimeSec,
        useBayerRawPipeline: false,
        prevPeakSharpness: _noRangefinderHistory,
        prevSharpness: _noRangefinderHistory,
        dialDeltaM: _noRangefinderHistory,
        coalesceWithLivePreview: false,
      );
      final bmp = output.liveFrame.gradedBmpBytes;
      return bmp.isNotEmpty ? bmp : null;
    } on Object catch (err) {
      debugPrint('FilmicConceptPreviewRenderer: renderVariantBmp failed: $err');
      return null;
    }
  }
}
