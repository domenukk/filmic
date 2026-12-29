import 'dart:typed_data';

import 'package:flutter/foundation.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/layout_constants.dart';
import '../core/constants/s79_grading_constants.dart';
import '../core/models/focus_exposure_hud_state.dart' show DepthOfFieldZone;
import '../core/models/video_grade_keyframes.dart' show VideoGradeKeyframe;
import '../rust/api.dart' as rust_api;
import '../rust/api/capture.dart' as rust_capture;
import '../rust/api/capture/metadata_edit.dart' as rust_meta;
import '../rust/api/dng_preview_session.dart' as rust_dng_session;
import '../rust/api/framing_and_limits.dart' as rust_framing;
import '../rust/api/loupe_roi.dart' as rust_loupe_roi;
import '../rust/api/qr_and_cards.dart' as rust_qr;
import '../rust/api/ssot_camera.dart' as rust_ssot_camera;
import '../rust/api/ssot_recipe.dart' as rust_ssot_recipe;
import '../rust/api/ssot_recipe/edit_doc_api.dart' as rust_edit_doc;
import '../rust/api/video.dart' as rust_video;
import '../rust/api/viewfinder.dart' as rust_viewfinder;
import '../rust/capture/af_tracking.dart';
import '../rust/capture/exif_xmp/timestamp.dart';
import '../rust/capture/exposure_limits.dart' show ExposureControlMode;
import '../rust/capture/finishing.dart';
import '../rust/capture/gps.dart';
import '../rust/capture/qr.dart' show QrMatrix, QrScanDetection;
import '../rust/capture/qr/card.dart' show RecipeQrCardStyle;
import '../rust/capture/qr/thumbnails.dart' show StockCatalogThumbnail;
import '../rust/color_science/photo_encoder.dart';
import '../rust/frb_generated.dart';
import '../rust/pipeline/dng/archival.dart';
import '../rust/pipeline/multi_exposure.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/recipe/color_curves.dart' show SplineControlPoint;
import '../rust/recipe/edit_document/modifiers.dart' show ModifierKind;
import '../rust/scopes.dart';
import '../rust/video_pipeline/keyframes.dart' show KeyframeEasing;
import 'gpu_cache_location.dart';
import 'hardware_camera_models.dart' show CameraLensFacing;
import 'library_locator_web.dart'
    if (dart.library.io) 'library_locator_io.dart';
import 'video_recording_models.dart';

part 'filmic_bridge_ssot.dart';
part 'filmic_bridge_video.dart';

/// Thin FFI facade over `flutter_rust_bridge` and `libfilmic_engine`.
///
/// Maintains a strict Single Source of Truth in Rust for all recipe defaults,
/// film stock presets, tone curve evaluation, 3D LUT parsing, AWB, scopes,
/// live viewfinder grading, and RAW/DNG/Burst development.
class FilmicBridgeService {
  const FilmicBridgeService();

  static Future<void>? _initFuture;
  static Future<void>? _gpuCacheInitFuture;
  static bool _isInitialized = false;
  static int _decodedPhotoCacheEpoch = 0;

  /// Monotonic counter bumped whenever any non-sentinel encoded photo decode or
  /// worker isolate reset may replace Rust's process-wide `CACHED_DECODED_PHOTO`.
  static int get decodedPhotoCacheEpoch => _decodedPhotoCacheEpoch;

  /// Records a write or reset affecting Rust's `CACHED_DECODED_PHOTO` slot.
  static void noteDecodedPhotoCacheWrite() {
    _decodedPhotoCacheEpoch += 1;
  }

  static const int benchPortraitWidth = AppConstants.darkroomRenderWidth;
  static const int benchPortraitHeight = AppConstants.darkroomRenderHeight;
  static const int benchLandscapeWidth = AppConstants.darkroomRenderHeight;
  static const int benchLandscapeHeight = AppConstants.darkroomRenderWidth;
  static const int _benchmarkDefaultWidth = 64;

  /// Canonical Calibration Bench simulated frame dimensions (`640×480` `4:3`
  /// in landscape, `480×640` `3:4` in portrait).
  static ({int width, int height}) simulatedBenchFrameSize({
    required bool isLandscape,
  }) =>
      isLandscape
          ? (width: benchLandscapeWidth, height: benchLandscapeHeight)
          : (width: benchPortraitWidth, height: benchPortraitHeight);
  static const int _benchmarkDefaultHeight = 36;
  static const int _benchmarkSampleFrames = 2;
  static const int _benchmarkModeDownscaleFactor = 40;
  static const int _benchmarkMinSampleWidth = 16;
  static const int _benchmarkMaxSampleWidth = 192;
  static const int _benchmarkMinSampleHeight = 9;
  static const int _benchmarkMaxSampleHeight = 108;
  static const double _microsecondsPerMillisecond = 1000.0;
  static const double _minMeasuredFrameMs = 0.001;

  static rust_api.HardwareLogSource _effectiveLogSource(
    rust_api.HardwareLogSource source,
  ) =>
      source != rust_api.HardwareLogSource.none
          ? source
          : rust_api.HardwareLogSource.filmicLogFromRaw;

  /// Whether the `flutter_rust_bridge` runtime has finished initializing.
  static bool get isInitialized =>
      _isInitialized || RustLib.instance.initialized;

  /// Initializes the `flutter_rust_bridge` runtime once per process.
  static Future<void> ensureInitialized() {
    if (_isInitialized || RustLib.instance.initialized) {
      _isInitialized = true;
      return Future<void>.value();
    }
    return _initFuture ??= () async {
      try {
        final externalLibrary = resolveNativeExternalLibrary();
        await RustLib.init(externalLibrary: externalLibrary);
        _isInitialized = true;
      } on Object {
        _initFuture = null;
        rethrow;
      }
    }();
  }

  /// Ensures the platform persistent GPU pipeline & SPIR-V cache directory is
  /// configured once on native platforms (`Android`, `iOS`, `Desktop`).
  static Future<void> initPersistentGpuCacheOnce() =>
      _gpuCacheInitFuture ??= configurePersistentGpuCache();

  /// Queries engine version, active GPU compute backend, and shader/LUT counts.
  rust_api.EngineStatusInfo queryEngineInfo() => rust_api.filmicEngineInfo();

  /// Returns the currently active [FilmRecipe] stored in the Rust engine.
  FilmRecipe activeRecipe() => rust_api.getActiveEngineRecipe();

  /// Computes the viewfinder/sensor crop and output sizing plan for a given sensor and finishing spec (`S3`).
  FinishingPlan planCaptureFraming({
    required int sensorWidth,
    required int sensorHeight,
    required CaptureFinishing finishing,
  }) =>
      rust_capture.planCaptureFraming(
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        finishing: finishing,
      );

  /// Evaluates autofocus face and/or object subject tracking (`S5`) on an 8-bit RGB preview frame
  /// and/or hardware Camera2 face rectangles.
  AfTrackingUpdate evaluateAfSubjectTracking({
    required List<int> rgbBytes,
    required AfTrackingRequest request,
  }) =>
      rust_capture.evaluateAfSubjectTracking(
        rgbBytes: rgbBytes,
        request: request,
      );

  /// Computes thin-lens depth of field and hyperfocal distance for a physical sensor (`B8`),
  /// delegating directly to Rust SSOT `computeThinLensDof`.
  DepthOfFieldZone calculateDepthOfFieldZoneForSensor({
    required double focusDistanceM,
    required double apertureFNumber,
    required double focalLengthMm,
    required double sensorWidthMm,
    required double sensorHeightMm,
  }) =>
      DepthOfFieldZone.computeForSensor(
        focusDistanceM: focusDistanceM,
        apertureFNumber: apertureFNumber,
        focalLengthMm: focalLengthMm,
        sensorWidthMm: sensorWidthMm,
        sensorHeightMm: sensorHeightMm,
      );

  /// Latches a tracked autofocus subject template in the Rust `AfSubjectTracker` (`AF-09`).
  AfTrackingUpdate lockAfSubjectTracker({
    required List<int> rgbBytes,
    required rust_api.AfSubjectLockRequest request,
  }) =>
      rust_api.lockAfSubjectTracker(rgbBytes: rgbBytes, request: request);

  /// Advances the latched Rust `AfSubjectTracker` onto the current preview frame (`AF-09`).
  AfTrackingUpdate updateAfSubjectTracker({
    required List<int> rgbBytes,
    required int width,
    required int height,
  }) =>
      rust_api.updateAfSubjectTracker(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
      );

  /// Resets the latched Rust `AfSubjectTracker` (`AF-09`).
  void resetAfSubjectTracker() {
    if (RustLib.instance.initialized) {
      rust_api.resetAfSubjectTracker();
    }
  }

  /// Returns all 12 canonical built-in film simulation presets from Rust.
  List<FilmStockPreset> loadFilmStockCatalog() =>
      rust_api.getFilmStockPresets();

  /// Looks up a specific [FilmStockPreset] by its [FilmStockId].
  FilmStockPreset presetForStock(FilmStockId stockId) =>
      rust_api.getPresetById(stockId: stockId);

  /// Returns the canonical default neutral [FilmRecipe] from Rust.
  FilmRecipe defaultRecipe() => rust_api.getDefaultRecipe();

  /// Returns the privacy-preserving default [GpsTaggingMode] from Rust.
  GpsTaggingMode defaultGpsTaggingMode() =>
      rust_capture.defaultGpsTaggingMode();

  /// Clamps and sanitizes a [FilmRecipe] using Rust's pipeline bounds.
  FilmRecipe sanitize(FilmRecipe recipe) =>
      rust_api.sanitizeRecipe(recipe: recipe);

  /// Updates the active engine recipe in Rust and returns the sanitized recipe.
  FilmRecipe syncActiveRecipe(FilmRecipe recipe) =>
      rust_api.setActiveEngineRecipe(recipe: recipe);

  /// Evaluates the exact Rust/WGSL tone curves (`masterLuma`, `red`, `green`, `blue`).
  ToneCurveSamples evaluateToneCurves(
    FilmRecipe recipe, {
    int numPoints = AppConstants.toneCurveSamplePoints,
  }) =>
      rust_api.evaluateRecipeToneCurves(
        recipe: recipe,
        numPoints: numPoints,
      );

  /// Renders a live viewfinder frame from the Rust optical/Bayer sensor simulator.
  rust_api.LiveViewfinderFrame renderSimulatedViewfinderFrame({
    required SyntheticScenePreset scene,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required bool useBayerRawPipeline,
    int width = benchPortraitWidth,
    int height = benchPortraitHeight,
  }) =>
      rust_api.renderLiveViewfinderFrame(
        request: rust_api.LiveViewfinderFrameRequest(
          scene: scene,
          width: width,
          height: height,
          recipe: recipe,
          stockId: stockId,
          iso: iso,
          shutterSpeedS: shutterSpeedS,
          focusDistanceM: focusDistanceM,
          timeSec: timeSec,
          useBayerRawPipeline: useBayerRawPipeline,
        ),
      );

  /// Computes auto white balance telemetry on an 8-bit RGB frame.
  AwbTelemetry computeAwb({
    required Uint8List rgbBytes,
    required int width,
    required AwbAlgorithm algorithm,
  }) =>
      rust_api.calculateFrameAwb(
        rgbBytes: rgbBytes,
        width: width,
        algorithm: algorithm,
      );

  /// Computes 256-bin RGB/Luma histograms, 64-column IRE waveform, and focus sharpness.
  FrameScopes computeScopes({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required AwbAlgorithm awbAlgorithm,
  }) =>
      rust_api.computeLiveScopes(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        awbAlgorithm: awbAlgorithm,
      );

  /// Computes the optical rangefinder split-image patch state (`S5`) in Rust.
  RangefinderPatchState computeRangefinderPatch({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  }) =>
      rust_api.computeRangefinderPatch(
        rgb: rgbBytes,
        width: width,
        height: height,
        prevPeakSharpness: prevPeakSharpness,
        prevSharpness: prevSharpness,
        dialDeltaM: dialDeltaM,
      );

  /// Computes Zone V (`18%` linear middle-grey) `1/3`-stop spot-meter EV adjustment
  /// for a normalized viewfinder point `(normX, normY)` on an ungraded RGB8 or 24-bit BMP frame.
  double computeSpotMeterExposureEv({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required double normX,
    required double normY,
    double radiusNorm = AppConstants.spotMeterPatchRadiusNorm,
  }) =>
      rust_api.computeSpotMeterExposureEv(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        normX: normX,
        normY: normY,
        radiusNorm: radiusNorm,
      );

  /// Extracts `.filmic` recipe metadata from an embedded Filmic XMP packet in JPEG/DNG bytes (`S6.8`).
  FilmRecipe extractRecipeFromPhotoBytes(Uint8List jpegOrDngBytes) =>
      rust_capture.extractRecipeFromPhotoBytes(jpegOrDngBytes: jpegOrDngBytes);

  /// Imports recipe metadata from a photo file path (`S6.8`).
  FilmRecipe importRecipeFromPhotoPath(String path) =>
      rust_capture.importRecipeFromPhotoPath(path: path);

  /// Sets the thread-local crop factor (`>= 1.0`) applied to in-memory photo/RAW development on the current thread.
  double setEditCropFactor(double cropFactor) =>
      rust_framing.setActiveEditCropFactor(cropFactor: cropFactor);

  T _withEditCropFactor<T>(double cropFactor, T Function() action) {
    final effective =
        cropFactor.isFinite && cropFactor > 1.0 ? cropFactor : 1.0;
    if (effective <= 1.0) {
      return action();
    }
    setEditCropFactor(effective);
    try {
      return action();
    } finally {
      setEditCropFactor(1.0);
    }
  }

  /// Develops an 8-bit RGB image buffer (e.g. from Web `getUserMedia` or hardware camera).
  rust_api.DevelopedPhotoResult developRgbFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = 1.0,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => rust_api.developRgbImage(
          rgbBytes: rgbBytes,
          width: width,
          height: height,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
        ),
      );

  /// Develops an encoded JPEG/PNG/WebP/TIFF image buffer through the Filmic pipeline.
  rust_api.DevelopedPhotoResult developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = 1.0,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) {
    if (encodedBytes.isNotEmpty) {
      noteDecodedPhotoCacheWrite();
    }
    return _withEditCropFactor(
      cropFactor,
      () => format == PhotoDeliveryFormat.jpeg
          ? rust_api.developEncodedImageBytes(
              encodedBytes: encodedBytes,
              recipe: recipe,
              stockId: stockId,
              jpegQuality: jpegQuality,
            )
          : rust_api.developEncodedImageBytesWithFormat(
              encodedBytes: encodedBytes,
              recipe: recipe,
              stockId: stockId,
              format: format,
              quality: jpegQuality,
            ),
    );
  }

  /// Develops a Bayer RAW buffer and optionally archives a 16-bit uncompressed DNG.
  rust_api.DevelopedPhotoResult developBayerRaw({
    required Uint8List rawBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = 1.0,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => format == PhotoDeliveryFormat.jpeg
            ? rust_api.developBayerRawBytes(
                rawBytes: rawBytes,
                width: width,
                height: height,
                recipe: recipe,
                stockId: stockId,
                jpegQuality: jpegQuality,
                includeDng: includeDng,
              )
            : rust_api.developBayerRawBytesWithFormat(
                input: rust_api.BayerRawDevelopInput(
                  rawBytes: rawBytes,
                  width: width,
                  height: height,
                  recipe: recipe,
                  stockId: stockId,
                  format: format,
                  quality: jpegQuality,
                  includeDng: includeDng,
                ),
              ),
      );

  /// Decodes a DNG/RAW file via `rawloader` and develops it through the Filmic pipeline.
  rust_api.DevelopedPhotoResult developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = 1.0,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => format == PhotoDeliveryFormat.jpeg
            ? rust_api.developDngBytes(
                dngBytes: dngBytes,
                recipe: recipe,
                stockId: stockId,
                jpegQuality: jpegQuality,
              )
            : rust_api.developDngBytesWithFormat(
                dngBytes: dngBytes,
                recipe: recipe,
                stockId: stockId,
                format: format,
                quality: jpegQuality,
              ),
      );

  /// Composites 2 or more DNG/RAW or encoded image frames in Rust (`pipeline::multi_exposure`)
  /// and develops the result in [format] (`Jpeg` or `Webp`).
  rust_api.DevelopedPhotoResult compositeAndDevelop({
    required List<Uint8List> frames,
    required MultiExposureBlendMode blendMode,
    required bool autoEv,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
    double cropFactor = 1.0,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => rust_capture.compositeAndDevelopFrames(
          request: rust_capture.CompositeFramesRequest(
            frames: frames,
            blendMode: blendMode,
            autoEv: autoEv,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
          ),
        ),
      );

  /// Extracts EXIF/CFA/BlackLevel/WhiteLevel metadata from a DNG/RAW buffer.
  rust_api.RawMetadataInfo inspectDngMetadata(Uint8List dngBytes) =>
      rust_api.inspectRawDngBytes(dngBytes: dngBytes);

  /// Generates a standards-compliant 16-bit synthetic Bayer DNG file from `scene`.
  Uint8List exportSyntheticDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
  }) =>
      rust_api.exportSyntheticRawDng(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
      );

  /// Aligns and merges multiple burst RAW frames to boost SNR and develops the stacked result.
  rust_api.DevelopedPhotoResult mergeAndDevelopBurst({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = 1.0,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => format == PhotoDeliveryFormat.jpeg
            ? rust_api.mergeAndDevelopBurstRaw(
                frames: frames,
                width: width,
                height: height,
                recipe: recipe,
                stockId: stockId,
                jpegQuality: jpegQuality,
              )
            : rust_api.mergeAndDevelopBurstRawWithFormat(
                frames: frames,
                width: width,
                height: height,
                recipe: recipe,
                stockId: stockId,
                format: format,
                quality: jpegQuality,
              ),
      );

  /// Parses and validates an Adobe/Iridas `.cube` 3D LUT string.
  CustomLutSummary parseCustomCubeLut(String cubeText) =>
      rust_api.parseCustomCubeLut(cubeText: cubeText);

  /// Evaluates [recipe] (and optional [stockId]) through the Rust color-science
  /// pipeline on an `N×N×N` identity lattice and formats a standards-compliant
  /// Adobe `.cube` 3D LUT string that can be fine-tuned or shared.
  String exportRecipeToCubeLut({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    int dimension = 5,
  }) =>
      rust_api.exportSrgbRecipeCubeLut(
        recipe: recipe,
        stockId: stockId,
        dimension: dimension.clamp(
          S79GradingBounds.minCubeLutDimension,
          S79GradingBounds.maxCubeLutDimension,
        ),
      );

  /// Encodes a [FilmRecipe] into a compact `filmic://recipe?json=...` deep-link URL.
  String encodeDeepLink(FilmRecipe recipe) =>
      rust_api.encodeRecipeDeepLink(recipe: recipe);

  /// Encodes a [FilmRecipe] into a clickable `https://<host>/?recipe=...` web share URL.
  String encodeWebShareUrl({
    required String baseUrl,
    required FilmRecipe recipe,
  }) =>
      rust_api.encodeRecipeWebShareUrl(baseUrl: baseUrl, recipe: recipe);

  /// Returns a clickable `https://` web share URL on every platform (anchored at the live
  /// Web origin on Web, or Filmic's canonical hosted Web Studio URL on native).
  String preferredShareLink(FilmRecipe recipe) {
    final String? webBase;
    if (kIsWeb) {
      final base = Uri.base.toString();
      webBase = (base.startsWith('http://') || base.startsWith('https://'))
          ? base
          : null;
    } else {
      webBase = null;
    }
    return rust_qr.preferredRecipeShareUrl(
      recipe: recipe,
      webBaseUrl: webBase,
    );
  }

  /// Decodes and sanitizes a [FilmRecipe] from a `filmic://recipe?json=...` deep-link URL.
  FilmRecipe decodeDeepLink(String url) =>
      rust_api.decodeRecipeDeepLink(url: url);

  /// Serializes a [FilmRecipe] to formatted JSON.
  String toJson(FilmRecipe recipe) =>
      rust_api.serializeRecipeToJson(recipe: recipe);

  /// Deserializes and sanitizes a [FilmRecipe] from JSON.
  FilmRecipe fromJson(String jsonStr) =>
      rust_api.deserializeRecipeFromJson(jsonStr: jsonStr);

  /// Deserializes [recipeJson] into a [FilmRecipe], or falls back to [defaultRecipe]
  /// if [recipeJson] is empty or a partial test snippet.
  FilmRecipe resolveRecipeOrDefault(String? recipeJson) {
    if (recipeJson != null && recipeJson.trim().isNotEmpty) {
      try {
        return fromJson(recipeJson);
      } on Object catch (err, st) {
        debugPrint(
          '[FilmicBridgeService] Failed to parse recipe JSON, falling back to default: $err\n$st',
        );
        return defaultRecipe();
      }
    }
    return defaultRecipe();
  }

  /// Evaluates pre-supplied candidate [VideoModeOption]s for sustainability (`S7`).
  static List<VideoModeOption> filterBenchmarkCandidateModes(
    List<VideoModeOption> candidates, {
    required bool onlySustainable,
  }) =>
      _filterBenchmarkCandidateModesImpl(
        candidates,
        onlySustainable: onlySustainable,
      );

  /// Solves bounded auto-exposure (`Max ISO`, `Min Shutter`, `1/f`, `Min ISO`, `Max Shutter`) in Rust.
  rust_framing.BoundedExposureResult solveBoundedAutoExposure({
    required double meteredShutterS,
    required int meteredIso,
    required double focalLengthMm,
    required double sensorMinShutterS,
    required double sensorMaxShutterS,
    required int sensorMinIso,
    required int sensorMaxIso,
    required rust_framing.AutoExposureLimits limits,
  }) =>
      rust_framing.solveBoundedAutoExposure(
        metered: rust_framing.MeteredExposureInput(
          shutterS: meteredShutterS,
          iso: meteredIso,
          focalLengthMm: focalLengthMm,
        ),
        sensor: rust_framing.SensorExposureCapabilities(
          minShutterS: sensorMinShutterS,
          maxShutterS: sensorMaxShutterS,
          minIso: sensorMinIso,
          maxIso: sensorMaxIso,
        ),
        limits: limits,
      );

  /// Computes scene-metered auto-exposure for a synthetic Calibration Bench scene in Rust.
  rust_framing.BoundedExposureResult meteredBenchAutoExposure({
    required SyntheticScenePreset scene,
    required double exposureBiasEv,
    required double focalLengthMm,
    required rust_framing.AutoExposureLimits limits,
  }) =>
      rust_framing.meteredBenchAutoExposure(
        scene: scene,
        exposureBiasEv: exposureBiasEv,
        focalLengthMm: focalLengthMm,
        limits: limits,
      );

  /// Stabilizes live Auto-Exposure ISO and shutter speed readouts onto classic
  /// 1/3-stop photographic scales with EV hysteresis, hold-time damping,
  /// fast-pan response, and active guardrail clamping in Rust.
  rust_framing.StabilizedExposureReadout stabilizeAutoExposureReadout({
    required int rawIso,
    required double rawShutterS,
    required int prevDisplayIso,
    required double prevDisplayShutterS,
    required int elapsedSinceIsoChangeMs,
    required int elapsedSinceShutterChangeMs,
    required rust_framing.AutoExposureLimits limits,
    required double focalLengthMm,
  }) =>
      rust_framing.stabilizeAutoExposureReadout(
        input: rust_framing.AutoExposureReadoutInput(
          rawIso: rawIso,
          rawShutterS: rawShutterS,
          prevDisplayIso: prevDisplayIso,
          prevDisplayShutterS: prevDisplayShutterS,
          elapsedSinceIsoChangeMs: elapsedSinceIsoChangeMs,
          elapsedSinceShutterChangeMs: elapsedSinceShutterChangeMs,
          limits: limits,
          focalLengthMm: focalLengthMm,
        ),
      );

  /// Renders a photographic frame with Film Simulation & EXIF metadata around [jpegBytes] in Rust.
  Uint8List renderFramedJpeg({
    required Uint8List jpegBytes,
    required rust_framing.PhotoFrameSpec spec,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      rust_framing.renderFramedJpeg(
        jpegBytes: jpegBytes,
        spec: spec,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  /// Renders a photographic frame with Film Simulation & EXIF metadata around [photoBytes]
  /// in [format] (`Jpeg` or `Webp`) in Rust.
  Uint8List renderFramedPhoto({
    required Uint8List photoBytes,
    required rust_framing.PhotoFrameSpec spec,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  }) =>
      format == PhotoDeliveryFormat.jpeg
          ? renderFramedJpeg(
              jpegBytes: photoBytes,
              spec: spec,
              recipe: recipe,
              stockId: stockId,
              jpegQuality: quality,
            )
          : rust_framing.renderFramedPhoto(
              photoBytes: photoBytes,
              spec: spec,
              recipe: recipe,
              stockId: stockId,
              format: format,
              quality: quality,
            );

  /// Renders a photographic frame around [previewBytes] (BMP or JPEG) and returns 24-bit BMP bytes.
  Uint8List renderFramedPreviewBmp({
    required Uint8List previewBytes,
    required rust_framing.PhotoFrameSpec spec,
  }) =>
      rust_framing.renderFramedPreviewBmp(
        previewBytes: previewBytes,
        spec: spec,
      );

  /// Parses human GPS coordinate input (decimal, hemisphere, ISO-6709, or DMS) in Rust.
  GpsCoordinates? parseUserGpsCoordinates(String input) =>
      rust_meta.parseUserGpsCoordinates(input: input);

  /// Parses human civil capture timestamp input into [CaptureTimestamp] in Rust.
  CaptureTimestamp? parseUserCaptureTimestamp(
    String input, {
    required int defaultUtcOffsetMinutes,
  }) =>
      rust_meta.parseUserCaptureTimestamp(
        input: input,
        defaultUtcOffsetMinutes: defaultUtcOffsetMinutes,
      );

  /// Extracts `filmic:UserCaption` from the XMP packet of a JPEG, WebP, or DNG buffer.
  String? extractPhotoUserCaption(Uint8List photoBytes) =>
      rust_meta.extractPhotoUserCaption(photoBytes: photoBytes);

  /// Losslessly re-stamps EXIF and XMP metadata into a JPEG or WebP buffer without pixel re-encoding.
  Uint8List reStampEncodedPhotoMetadata({
    required Uint8List encodedBytes,
    required rust_meta.PhotoMetadataRestampRequest request,
  }) =>
      rust_meta.reStampEncodedPhotoMetadata(
        encodedBytes: encodedBytes,
        request: request,
      );

  /// Losslessly updates `TAG_XMP` (`0x02BC`), `GPSInfoIFD` (`0x8825`), and
  /// optionally EXIF `DateTimeOriginal`/`OffsetTimeOriginal`/`SubSecTimeOriginal`
  /// inside a DNG negative without re-encoding Bayer pixel strips.
  Uint8List reStampDngMetadata({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    GpsCoordinates? gps,
    String? userCaption,
    CaptureTimestamp? captureTimestamp,
  }) =>
      captureTimestamp != null
          ? rust_meta.reStampDngMetadataWithTimestamp(
              dngBytes: dngBytes,
              recipe: recipe,
              stockId: stockId,
              gps: gps,
              userCaption: userCaption,
              captureTimestamp: captureTimestamp,
            )
          : rust_meta.reStampDngMetadata(
              dngBytes: dngBytes,
              recipe: recipe,
              stockId: stockId,
              gps: gps,
              userCaption: userCaption,
            );

  /// Re-grades a cached linear DNG preview session in Rust, optionally using a
  /// cached downscaled linear scrub plane when [scrubMaxLongEdge] `> 0`.
  rust_api.DevelopedPhotoResult gradeDngPreviewSessionWithLod({
    required BigInt sessionId,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    int scrubMaxLongEdge = 0,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => rust_dng_session.gradeDngPreviewSessionWithLod(
          sessionId: sessionId,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
          scrubMaxLongEdge: scrubMaxLongEdge,
        ),
      );

  /// Propagates a clip-level base film stock switch and/or Layer-3 Filter Stack
  /// change across [keyframes] in Rust without wiping per-keyframe WB/EV, point
  /// color, local masks, color curves, reframe, or easing.
  List<VideoGradeKeyframe> applyClipLayerChangeToKeyframes({
    required List<VideoGradeKeyframe> keyframes,
    FilmRecipe? newStockRecipe,
    List<rust_edit_doc.FrbRecipeModifier> modifiersToApply =
        const <rust_edit_doc.FrbRecipeModifier>[],
    List<ModifierKind> removedModifierKinds = const <ModifierKind>[],
  }) {
    if (keyframes.isEmpty) {
      return const <VideoGradeKeyframe>[];
    }
    final frbKeyframes = <rust_edit_doc.FrbVideoGradeKeyframe>[
      for (final kf in keyframes)
        rust_edit_doc.FrbVideoGradeKeyframe(
          timeFraction: kf.clampedFraction,
          stockId: kf.stockId,
          recipe: kf.recipe,
          cropZoom: kf.cropZoom,
          panX: kf.panX,
          panY: kf.panY,
          easing: kf.easing,
        ),
    ];
    final updated = rust_edit_doc.applyClipLayerChangeToVideoKeyframes(
      keyframes: frbKeyframes,
      newStockRecipe: newStockRecipe,
      modifiersToApply: modifiersToApply,
      removedModifierKinds: removedModifierKinds,
    );
    return List<VideoGradeKeyframe>.unmodifiable(<VideoGradeKeyframe>[
      for (var i = 0; i < updated.length; i++)
        VideoGradeKeyframe(
          timeFraction: updated[i].timeFraction,
          stockId: updated[i].stockId ??
              newStockRecipe?.filmStock ??
              keyframes[i].stockId,
          recipe: updated[i].recipe,
          cropZoom: updated[i].cropZoom,
          panX: updated[i].panX,
          panY: updated[i].panY,
          easing: updated[i].easing,
        ),
    ]);
  }

  static CameraLensFacing _mapRustLensFacing(rust_api.LensFacing facing) =>
      switch (facing) {
        rust_api.LensFacing.front => CameraLensFacing.front,
        rust_api.LensFacing.back => CameraLensFacing.back,
        rust_api.LensFacing.external_ => CameraLensFacing.external,
      };

  /// Classifies a Windows camera friendly name into [CameraLensFacing] via Rust SSOT.
  CameraLensFacing classifyWindowsCameraLensFacing(String name) =>
      _mapRustLensFacing(rust_api.classifyWindowsCameraLensFacing(name: name));

  /// Parses `ffmpeg -list_devices true -f dshow` output via Rust SSOT.
  List<rust_api.FrbWindowsCameraDevice> parseWindowsCameraDeviceList(
    String output,
  ) =>
      rust_api.parseWindowsCameraDeviceList(output: output);

  /// Parses `Win32_PnPEntity` camera names into deduplicated records via Rust SSOT.
  List<rust_api.FrbWindowsCameraDevice> parseWindowsPnpCameraList(
    String output,
  ) =>
      rust_api.parseWindowsPnpCameraList(output: output);

  /// Parses `ffmpeg -list_options true -f dshow` output via Rust SSOT.
  List<rust_api.FrbWindowsCameraFormat> parseWindowsCameraFormatOptions(
    String output,
  ) =>
      rust_api.parseWindowsCameraFormatOptions(output: output);

  /// Selects the best Windows camera format (max resolution, preferring `mjpeg` on ties) via Rust SSOT.
  rust_api.FrbWindowsCameraFormat selectBestWindowsCameraFormat(
    List<rust_api.FrbWindowsCameraFormat> options,
  ) =>
      rust_api.selectBestWindowsCameraFormat(options: options);
}
