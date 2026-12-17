import 'dart:typed_data';

import 'package:flutter/foundation.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/layout_constants.dart';
import '../core/utils/bmp_rgb_decoder.dart';
import '../rust/api.dart' as rust_api;
import '../rust/api/dng_preview_session.dart' show DngPreviewSessionInfo;
import '../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../rust/capture/af_tracking.dart';
import '../rust/capture/photo_frame.dart';
import '../rust/color_science/photo_encoder.dart';
import '../rust/pipeline/multi_exposure.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'filmic_bridge_service.dart';
import 'filmic_capture_worker_web.dart'
    if (dart.library.io) 'filmic_capture_worker_io.dart' as platform_worker;

part 'filmic_capture_worker_sync_helpers.dart';
part 'filmic_capture_worker_offload.dart';

/// Result of synthesizing, inspecting, and developing a 16-bit synthetic RAW DNG.
typedef SyntheticRawCaptureOutput = ({
  Uint8List dngBytes,
  rust_api.RawMetadataInfo metadata,
  rust_api.DevelopedPhotoResult developed,
});

/// Result of stacking and developing a multi-frame synthetic burst or HDR bracket.
typedef SyntheticBurstCaptureOutput = ({
  rust_api.DevelopedPhotoResult developed,
  rust_api.RawMetadataInfo? metadata,
});

/// Result of developing an in-memory hardware RAW/DNG buffer.
typedef InMemoryRawCaptureOutput = ({
  rust_api.DevelopedPhotoResult developed,
  rust_api.RawMetadataInfo metadata,
});

/// Result of developing a live camera RGB preview frame, optional S5 rangefinder patch,
/// and optional S5 AF subject tracking update.
typedef LiveFrameDevelopOutput = ({
  rust_api.DevelopedPhotoResult developed,
  RangefinderPatchState? computedPatch,
  AfTrackingUpdate? afTrackingUpdate,
});

/// Result of rendering a simulated Calibration Bench viewfinder frame, computing the S5
/// rangefinder patch, and optionally evaluating S5 AF subject tracking.
typedef SimulatedFrameDevelopOutput = ({
  rust_api.LiveViewfinderFrame liveFrame,
  RangefinderPatchState patchState,
  AfTrackingUpdate? afTrackingUpdate,
});

/// Result of grading an interactive 10-bit Log video preview frame off the UI thread.
typedef LogVideoPreviewOutput = ({
  Uint8List gradedBmpBytes,
  Uint8List? neutralBmpBytes,
  FrameScopes? scopes,
});

/// Canonical ±1.5 EV shutter-speed multipliers for 3-frame HDR exposure bracketing.
const List<double> hdrBracketShutterMultipliers = <double>[
  0.35355339,
  1.0,
  2.82842712,
];

/// Minimum clamped shutter speed (seconds) for HDR bracket frames.
const double minHdrBracketShutterSeconds = 1.0 / 8000.0;

/// Maximum clamped shutter speed (seconds) for HDR bracket frames.
const double maxHdrBracketShutterSeconds = 1.0;

/// Typed [StateError] thrown when a coalescable live preview frame is skipped
/// or superseded due to normal worker backpressure (for example while a prior
/// GPU shader compile finishes or a newer camera frame replaces a queued slot).
final class LivePreviewFrameSkippedError extends StateError {
  LivePreviewFrameSkippedError(super.message);
}

/// Off-thread capture and image development worker service.
///
/// On Native IO (`dart:io`), executes heavy Rust FFI image synthesis, DNG
/// decoding, Bayer demosaicing, burst alignment/merging, and JPEG encoding on a
/// persistent background [Isolate] so the Flutter UI thread can animate the
/// mechanical shutter curtain and flying contact print at a locked 60–120 fps.
abstract interface class FilmicCaptureWorker {
  factory FilmicCaptureWorker({
    required FilmicBridgeService bridge,
    bool forceBackgroundIsolate = false,
  }) =>
      platform_worker.createPlatformCaptureWorker(
        bridge: bridge,
        forceBackgroundIsolate: forceBackgroundIsolate,
      );

  /// Whether jobs execute synchronously on the caller isolate (`FLUTTER_TEST` mode).
  bool get runsSynchronouslyInTests;

  /// Pre-spawns and initializes the background worker isolate on platforms that
  /// support it so the first shutter press incurs zero isolate startup delay.
  Future<void> warmUp();

  /// Develops a live RGB camera preview frame (and optional S5 rangefinder patch)
  /// off the UI thread.
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  });

  /// Synthesizes a 16-bit Bayer DNG, extracts its metadata, and develops it.
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  });

  /// Renders a simulated viewfinder frame and encodes an ICC-profiled Film JPEG.
  Future<rust_api.DevelopedPhotoResult> captureSyntheticFilmJpeg({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  });

  /// Synthesizes 4 Bayer RAW frames, aligns/merges them, and develops the stack.
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStack({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  });

  /// Synthesizes 3 bracketed Bayer RAW frames (`±1.5 EV`), merges HDR, and develops.
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdr({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
  });

  /// Synthesizes and merges a 2-pass multi-exposure composite off the UI thread.
  Future<SyntheticBurstCaptureOutput> captureSyntheticMultiExposurePass2({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int pass1Iso,
    required double pass1ShutterSpeedS,
    required int pass2Iso,
    required double pass2ShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe compositeRecipe,
    required FilmStockId? stockId,
  });

  /// Develops an in-memory hardware RAW/DNG payload off the UI thread.
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDng({
    required Uint8List bytes,
    required bool isTiff,
    required int sensorWidth,
    required int sensorHeight,
    required String deviceMake,
    required String deviceModel,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
  });

  /// Develops an encoded JPEG/PNG/BMP buffer off the UI thread.
  Future<rust_api.DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  });

  /// Develops a 16-bit DNG byte buffer off the UI thread.
  Future<rust_api.DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  });
}

/// Extended platform worker interface supporting off-thread AF tracking, simulated
/// Calibration Bench viewfinder rendering, and arbitrary multi-frame burst merging.
abstract interface class PlatformExtendedCaptureWorker
    implements FilmicCaptureWorker {
  /// Develops a live RGB camera preview frame with optional S5 rangefinder patch
  /// and AF subject tracking update off the UI thread.
  ///
  /// Pass [coalesceWithLivePreview] `false` for discrete UI thumbnails (such as
  /// concept guide variants) so incoming live viewfinder frames never supersede
  /// and drop the request.
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrameWithAf({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
    AfTrackingRequest? afTrackingRequest,
    bool coalesceWithLivePreview = true,
  });

  /// Renders a simulated Calibration Bench viewfinder frame, computes the S5
  /// rangefinder patch, and optionally evaluates S5 AF subject tracking off the UI thread.
  ///
  /// Pass [coalesceWithLivePreview] `false` for discrete UI thumbnails so live
  /// preview coalescing never drops the job.
  Future<SimulatedFrameDevelopOutput> renderSimulatedViewfinderFrameAndPatch({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required bool useBayerRawPipeline,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
    AfTrackingRequest? afTrackingRequest,
    bool coalesceWithLivePreview = true,
  });

  /// Aligns, merges, and develops a multi-frame RAW/DNG burst (and inspects its DNG metadata)
  /// off the UI thread.
  Future<SyntheticBurstCaptureOutput> mergeAndDevelopBurstFrames({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Synthesizes a 16-bit Bayer DNG, extracts its metadata, and develops it with [cropFactor].
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDngWithCrop({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Renders a simulated viewfinder frame and encodes an ICC-profiled Film photo with [cropFactor].
  Future<rust_api.DevelopedPhotoResult> captureSyntheticFilmJpegWithCrop({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Synthesizes 4 Bayer RAW frames, aligns/merges them, and develops the stack with [cropFactor].
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStackWithCrop({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Synthesizes 3 bracketed Bayer RAW frames (`±1.5 EV`), merges HDR, and develops with [cropFactor].
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdrWithCrop({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Synthesizes and merges a 2-pass multi-exposure composite off the UI thread with [cropFactor].
  Future<SyntheticBurstCaptureOutput>
      captureSyntheticMultiExposurePass2WithCrop({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int pass1Iso,
    required double pass1ShutterSpeedS,
    required int pass2Iso,
    required double pass2ShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe compositeRecipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Develops an in-memory hardware RAW/DNG payload off the UI thread with [cropFactor].
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDngWithCrop({
    required Uint8List bytes,
    required bool isTiff,
    required int sensorWidth,
    required int sensorHeight,
    required String deviceMake,
    required String deviceModel,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Develops an encoded JPEG/PNG/BMP/WebP buffer off the UI thread with [cropFactor] and [format].
  Future<rust_api.DevelopedPhotoResult> developEncodedPhotoWithCrop({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  });

  /// Develops a 16-bit DNG byte buffer off the UI thread with [cropFactor] and [format].
  Future<rust_api.DevelopedPhotoResult> developDngFileBytesWithCrop({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  });

  /// Develops an imported external RAW/DNG or JPEG/PNG/BMP/WebP buffer off the UI thread.
  Future<SyntheticBurstCaptureOutput> developImportedPhoto({
    required Uint8List bytes,
    required bool isRaw,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  });

  /// Composites 2+ RAW/DNG or encoded frames in Rust (`pipeline::multi_exposure`) off the UI thread.
  Future<SyntheticBurstCaptureOutput> compositeMultiExposureFrames({
    required List<Uint8List> frames,
    required MultiExposureBlendMode blendMode,
    required bool autoEv,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
  });
}

/// Optional off-UI-thread auxiliary worker interface for heavy framed photo
/// rendering, `.cube` 3D LUT parsing, and standalone AF subject tracking so
/// large buffers never block the UI isolate or browser main thread.
abstract interface class AuxiliaryOffThreadCaptureWorker
    implements FilmicCaptureWorker {
  /// Renders a photographic print border and EXIF imprint off the UI thread.
  Future<Uint8List> renderFramedPhoto({
    required Uint8List photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  });

  /// Parses and activates (or clears when empty) a `.cube` 3D LUT off the UI thread.
  Future<CustomLutSummary> parseCustomCubeLut(String cubeText);

  /// Evaluates face/object autofocus subject tracking off the UI thread.
  Future<AfTrackingUpdate> evaluateAfSubjectTracking({
    required Uint8List rgbBytes,
    required AfTrackingRequest request,
  });

  /// Opens a cached preview-resolution linear DNG session off the UI thread.
  Future<DngPreviewSessionInfo> openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  });

  /// Re-grades an open cached linear DNG preview session off the UI thread.
  ///
  /// Pass [scrubMaxLongEdge] `> 0` while dragging a slider to grade from the
  /// session's cached downscaled float plane without re-decoding the DNG.
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    int scrubMaxLongEdge = 0,
  });

  /// Closes and evicts a cached linear DNG preview session off the UI thread.
  Future<bool> closeDngPreviewSession(BigInt sessionId);

  /// Renders a true 1:1 native-pixel ROI crop from an encoded photo off the UI thread.
  Future<LoupeRoiCropResult> renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  });

  /// Renders a true 1:1 native-pixel ROI crop from a DNG negative off the UI thread.
  Future<LoupeRoiCropResult> renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  });

  /// Grades an interactive 10-bit Log video preview frame (plus optional
  /// display-neutral baseline and scopes) off the UI thread so Film Lab sliders
  /// respond immediately without waiting for frame rendering.
  Future<LogVideoPreviewOutput> developLogVideoPreview({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  });

  /// Computes full [FrameScopes] from an encoded preview/BMP frame off the UI thread.
  Future<FrameScopes?> computePreviewScopes({
    required Uint8List encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  });
}

/// Scrub-LOD extension on [FilmicCaptureWorker] forwarding [scrubMaxLongEdge]
/// to the cached DNG preview session without closing or re-demosaicing.
extension FilmicCaptureWorkerDngLodX on FilmicCaptureWorker {
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSessionWithLod({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    int scrubMaxLongEdge = 0,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.gradeDngPreviewSession(
        sessionId: sessionId,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
        scrubMaxLongEdge: scrubMaxLongEdge,
      );
    }
    return SynchronousFuture<rust_api.DevelopedPhotoResult>(
      const FilmicBridgeService().gradeDngPreviewSessionWithLod(
        sessionId: sessionId,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
        scrubMaxLongEdge: scrubMaxLongEdge,
      ),
    );
  }
}
