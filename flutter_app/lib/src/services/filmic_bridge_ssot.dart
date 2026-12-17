part of 'filmic_bridge_service.dart';

const int _defaultLogVideoBitDepth = 10;

/// Rust Single-Source-of-Truth (`S67.1`) FFI facades on [FilmicBridgeService]:
/// direct BMP AWB/scopes/rangefinder, cached linear DNG preview sessions,
/// 1:1 full-res ROI loupe crops, share privacy scrubbing, Web AE solver,
/// multi-lens close-focus handoff & thin-lens DoF, 3D IMU complementary filter,
/// recipe SSOT helpers, video XMP sidecar builder, and GPS formatters.
extension FilmicBridgeSsotX on FilmicBridgeService {
  /// Returns `true` when [bytes] starts with a valid uncompressed BMP header.
  static bool isBmpBuffer(Uint8List bytes) =>
      bytes.length >= AppConstants.bmpHeaderMinBytes &&
      bytes[0] == AppConstants.bmpMagicByte0 &&
      bytes[1] == AppConstants.bmpMagicByte1;

  /// Computes auto white balance telemetry directly from a 24-bit BMP buffer in Rust.
  AwbTelemetry calculateBmpAwb({
    required Uint8List bmpBytes,
    required AwbAlgorithm algorithm,
  }) =>
      rust_viewfinder.calculateBmpAwb(
        bmpBytes: bmpBytes,
        algorithm: algorithm,
      );

  /// Computes full [FrameScopes] directly from a 24-bit BMP buffer in Rust.
  FrameScopes computeBmpScopes({
    required Uint8List bmpBytes,
    required AwbAlgorithm algorithm,
  }) =>
      rust_viewfinder.computeBmpScopes(
        bmpBytes: bmpBytes,
        algorithm: algorithm,
      );

  /// Computes the optical rangefinder split-image patch directly from a 24-bit BMP buffer in Rust.
  RangefinderPatchState computeBmpRangefinderPatch({
    required Uint8List bmpBytes,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  }) =>
      rust_viewfinder.computeBmpRangefinderPatch(
        bmpBytes: bmpBytes,
        prevPeakSharpness: prevPeakSharpness,
        prevSharpness: prevSharpness,
        dialDeltaM: dialDeltaM,
      );

  /// Opens a cached preview-resolution linear DNG session in Rust for instant Film Lab scrubbing.
  rust_dng_session.DngPreviewSessionInfo openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  }) =>
      rust_dng_session.openDngPreviewSession(
        dngBytes: dngBytes,
        maxLongEdge: maxLongEdge,
        recipe: recipe,
      );

  /// Re-grades a cached linear DNG preview session in Rust without re-demosaicing the source DNG.
  rust_api.DevelopedPhotoResult gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
  }) =>
      _withEditCropFactor(
        cropFactor,
        () => rust_dng_session.gradeDngPreviewSession(
          sessionId: sessionId,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
        ),
      );

  /// Closes and evicts a cached linear DNG preview session in Rust, freeing its float plane.
  bool closeDngPreviewSession(BigInt sessionId) =>
      rust_dng_session.closeDngPreviewSession(sessionId: sessionId);

  /// Extracts a true 1:1 native-pixel ROI window from an encoded photo (`JPEG`, `PNG`, `WebP`,
  /// `JPEG XL`, `TIFF`, or `BMP`) as 24-bit BMP bytes in Rust.
  rust_loupe_roi.LoupeRoiCropResult renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      rust_loupe_roi.renderEncodedPhotoRoiCropBmp(
        encodedBytes: encodedBytes,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      );

  /// Extracts and develops a true 1:1 native-pixel ROI window from a DNG negative in Rust.
  rust_loupe_roi.LoupeRoiCropResult renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      rust_loupe_roi.renderDngFullResRoiCropBmp(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      );

  /// Losslessly strips privacy metadata (`EXIF`, `GPS`, `XMP`, `IPTC`, `COM`, PNG text/time)
  /// from JPEG, PNG, WebP, or JPEG XL bytes in Rust while preserving pixels & ICC profiles.
  Uint8List stripMetadataForShare(Uint8List encodedBytes) =>
      rust_meta.stripMetadataForShare(encodedBytes: encodedBytes);

  /// Encodes `payload` into a deterministic boolean QR module matrix in Rust.
  QrMatrix encodeQrMatrix(String payload) =>
      rust_qr.encodeQrMatrix(payload: payload);

  /// Scans an upright `RGB8` camera viewfinder buffer for QR codes in Rust.
  QrScanDetection? scanQrFromRgb8({
    required Uint8List rgbBytes,
    required int width,
    required int height,
  }) =>
      rust_qr.scanQrFromRgb8(rgbBytes: rgbBytes, width: width, height: height);

  /// Scans an encoded image (`BMP`, `JPEG`, `PNG`, `WebP`, `JXL`) for QR codes in Rust.
  QrScanDetection? scanQrFromEncodedImage(Uint8List imageBytes) =>
      rust_qr.scanQrFromEncodedImage(imageBytes: imageBytes);

  /// Renders a shareable `1080×1350` PNG Film Sim Recipe Card with embedded QR + XMP in Rust.
  Uint8List renderRecipeQrCardPng({
    required FilmRecipe recipe,
    Uint8List? samplePhotoBytes,
    required String shareUrl,
    RecipeQrCardStyle style = RecipeQrCardStyle.obsidian,
  }) =>
      rust_qr.renderRecipeQrCardPng(
        recipe: recipe,
        samplePhotoBytes: samplePhotoBytes,
        shareUrl: shareUrl,
        style: style,
      );

  /// Renders compact graded BMP mini-thumbnails across all 12 built-in stocks and `customRecipes`.
  List<StockCatalogThumbnail> renderStockCatalogThumbnails({
    required Uint8List sourceImageBytes,
    List<FilmRecipe> customRecipes = const <FilmRecipe>[],
    int maxEdgePx = 96,
  }) =>
      rust_qr.renderStockCatalogThumbnails(
        sourceImageBytes: sourceImageBytes,
        customRecipes: customRecipes,
        maxEdgePx: maxEdgePx,
      );

  /// Resolves effective [rust_framing.AutoExposureLimits] for [ExposureControlMode].
  rust_framing.AutoExposureLimits resolveExposurePriorityLimits({
    required ExposureControlMode mode,
    required double lockedShutterS,
    required int lockedIso,
    required rust_framing.AutoExposureLimits guardrails,
  }) =>
      rust_framing.resolveExposurePriorityLimits(
        mode: mode,
        lockedShutterS: lockedShutterS,
        lockedIso: lockedIso,
        guardrails: guardrails,
      );

  /// Evaluates one step of the Web `MediaStreamTrack` bounded auto-exposure solver in Rust.
  rust_ssot_camera.WebAutoExposureDecision solveWebBoundedAutoExposureStep(
    rust_ssot_camera.WebAutoExposureInput input,
  ) =>
      rust_ssot_camera.solveWebBoundedAutoExposureStep(input: input);

  /// Resolves rear multi-lens close-focus Schmitt handoff planning in Rust.
  rust_ssot_camera.CloseFocusHandoffResult? resolveCloseFocusHandoff(
    rust_ssot_camera.CloseFocusHandoffRequest request,
  ) =>
      rust_ssot_camera.resolveCloseFocusHandoff(request: request);

  /// Computes `f64` physical-sensor thin-lens depth of field and hyperfocal distance in Rust.
  rust_ssot_camera.ThinLensDofResult computeThinLensDof({
    required double focalLengthMm,
    required double apertureFNumber,
    required double focusDistanceM,
    required double sensorWidthMm,
    required double sensorHeightMm,
  }) =>
      rust_ssot_camera.computeThinLensDof(
        focalLengthMm: focalLengthMm,
        apertureFNumber: apertureFNumber,
        focusDistanceM: focusDistanceM,
        sensorWidthMm: sensorWidthMm,
        sensorHeightMm: sensorHeightMm,
      );

  /// Advances the `dt`-clamped 3D IMU complementary orientation and gravity filter in Rust.
  rust_ssot_camera.ImuOrientationState stepImuOrientationFilter({
    required rust_ssot_camera.ImuOrientationState prev,
    required rust_ssot_camera.ImuSampleInput sample,
  }) =>
      rust_ssot_camera.stepImuOrientationFilter(prev: prev, sample: sample);

  /// Derives an exhaustive human-readable Film Lab undo/redo label for a recipe delta in Rust.
  String describeRecipeEditDelta({
    required FilmRecipe previous,
    required FilmRecipe next,
  }) =>
      rust_ssot_recipe.describeRecipeEditDelta(previous: previous, next: next);

  /// Extracts a reusable Film Simulation [FilmRecipe] preserving creative look parameters in Rust.
  FilmRecipe extractFilmSimRecipe(FilmRecipe recipe) =>
      rust_ssot_recipe.extractFilmSimRecipe(recipe: recipe);

  /// Applies [filmSim] onto [rawState] while preserving per-shot RAW development state in Rust.
  FilmRecipe applyFilmSimPreservingRawDevelop({
    required FilmRecipe filmSim,
    required FilmRecipe rawState,
  }) =>
      rust_ssot_recipe.applyFilmSimPreservingRawDevelop(
        filmSim: filmSim,
        rawState: rawState,
      );

  /// Applies a non-destructive push/pull stop delta (`-2.0..+3.0`) onto [recipe] in Rust.
  FilmRecipe applyFilmPushPullStops({
    required FilmRecipe recipe,
    required double deltaStops,
  }) =>
      rust_ssot_recipe.applyFilmPushPullStops(
        recipe: recipe,
        deltaStops: deltaStops,
      );

  /// Applies a monochrome optical Wratten glass filter while preserving calibrated monochrome matrix in Rust.
  FilmRecipe applyMonoContrastFilterPreservingMatrix({
    required FilmRecipe recipe,
    required MonoContrastFilter filter,
    required List<double> baselineColorMatrix,
  }) =>
      rust_ssot_recipe.applyMonoContrastFilterPreservingMatrix(
        recipe: recipe,
        filter: filter,
        baselineColorMatrix: baselineColorMatrix,
      );

  /// Builds the 19-byte ISO BMFF `colr` (`nclx`) container atom for a 10-bit Log
  /// MP4/MOV track in Rust (`S7b`, `S67.1`).
  Uint8List build10BitMp4ColrBox({
    required rust_api.HardwareLogSource source,
    int bitDepth = _defaultLogVideoBitDepth,
  }) =>
      rust_video.build10BitMp4ColrBox(
        source: source,
        bitDepth: bitDepth,
      );

  /// Builds an Adobe XMP sidecar XML document for a recorded SDR or 10-bit Log video clip in Rust.
  String buildVideoRecipeXmpSidecarXml({
    required String recipeJson,
    required rust_api.HardwareLogSource logSource,
    required int width,
    required int height,
    required int fps,
    required int bitDepth,
    GpsCoordinates? gps,
  }) =>
      rust_video.buildVideoRecipeXmpSidecarXml(
        recipeJson: recipeJson,
        logSource: logSource,
        width: width,
        height: height,
        fps: fps,
        bitDepth: bitDepth,
        gps: gps,
      );

  /// Formats decimal GPS coordinates into DMS notation (`47°22'35"N 8°32'53"E`) in Rust.
  String formatGpsDms({
    required double latitude,
    required double longitude,
  }) =>
      rust_meta.formatGpsDms(latitude: latitude, longitude: longitude);

  /// Formats decimal GPS coordinates with optional altitude into DMS notation in Rust.
  String formatGpsDmsWithAltitude({
    required double latitude,
    required double longitude,
    double? altitudeM,
  }) =>
      rust_meta.formatGpsDmsWithAltitude(
        latitude: latitude,
        longitude: longitude,
        altitudeM: altitudeM,
      );

  /// Formats decimal GPS coordinates with optional altitude into ISO-6709 notation in Rust.
  String formatGpsIso6709({
    required double latitude,
    required double longitude,
    double? altitudeM,
  }) =>
      rust_meta.formatGpsIso6709(
        latitude: latitude,
        longitude: longitude,
        altitudeM: altitudeM,
      );

  /// Evaluates a Rust SSOT [KeyframeEasing] curve at normalized fraction [t] in `[0.0, 1.0]`.
  double evaluateKeyframeEasing({
    required KeyframeEasing easing,
    required double t,
  }) =>
      rust_video.evaluateKeyframeEasing(easing: easing, t: t);

  /// Interpolates two [FilmRecipe] keyframes in Rust using [easing] across all grading,
  /// optical, negative-scan, graduated-ND, Local Laplacian, and curve parameters.
  FilmRecipe lerpFilmRecipeWithEasing({
    required FilmRecipe from,
    required FilmRecipe to,
    required double t,
    required KeyframeEasing easing,
  }) =>
      rust_video.lerpFilmRecipeWithEasing(
        from: from,
        to: to,
        t: t,
        easing: easing,
      );

  /// Resolves target preview dimensions `(width, height)` under [mode] (`Full` vs `Scrubbing`)
  /// and optional [targetMaxEdge] ceiling (`0` = no extra long-edge clamp) in Rust.
  (int, int) resolveInteractiveLodPreviewDims({
    required int fullWidth,
    required int fullHeight,
    required rust_ssot_recipe.FrbInteractiveLodMode mode,
    int targetMaxEdge = 0,
  }) =>
      rust_ssot_recipe.resolveInteractiveLodPreviewDims(
        fullWidth: fullWidth,
        fullHeight: fullHeight,
        mode: mode,
        targetMaxEdge: targetMaxEdge,
      );

  /// Applies the requested [rust_ssot_recipe.FrbInteractiveLodMode] policy to [recipe] in Rust.
  FilmRecipe applyInteractiveLodMode({
    required FilmRecipe recipe,
    required rust_ssot_recipe.FrbInteractiveLodMode mode,
  }) =>
      rust_ssot_recipe.applyInteractiveLodMode(recipe: recipe, mode: mode);

  /// Uniformly samples a freeform monotone cubic spline across `[0.0, 1.0]` in Rust.
  Float32List sampleFreeformSplineCurve({
    required List<SplineControlPoint> points,
    int sampleCount = 64,
  }) =>
      rust_ssot_recipe.sampleFreeformSplineCurve(
        points: points,
        sampleCount: sampleCount,
      );

  /// Losslessly recompresses a DNG negative at [path] in place (DNG 1.4 Deflate + horizontal
  /// predictor; atomic rename; no-op if already compressed) via Rust.
  Future<ArchivalDngReport> compressDngArchivalLossless({
    required String path,
  }) =>
      rust_capture.compressDngArchivalLossless(path: path);
}
