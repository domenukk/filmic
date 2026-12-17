part of 'filmic_capture_worker.dart';

/// Merges a multi-frame RAW burst via [bridge] and inspects the stacked DNG metadata.
SyntheticBurstCaptureOutput mergeBurstAndInspectSync(
  FilmicBridgeService bridge, {
  required List<Uint8List> frames,
  required int width,
  required int height,
  required FilmRecipe recipe,
  required FilmStockId? stockId,
  double cropFactor = LayoutConstants.unscaledCropFactor,
  PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  int quality = AppConstants.defaultJpegQuality,
}) {
  final merged = bridge.mergeAndDevelopBurst(
    frames: frames,
    width: width,
    height: height,
    recipe: recipe,
    stockId: stockId,
    jpegQuality: quality,
    cropFactor: cropFactor,
    format: format,
  );
  rust_api.RawMetadataInfo? meta;
  final dngBytes = merged.dngBytes;
  if (dngBytes != null && dngBytes.isNotEmpty) {
    try {
      meta = bridge.inspectDngMetadata(dngBytes);
    } on Object catch (err) {
      debugPrint(
        'FilmicCaptureWorker: failed to inspect merged DNG metadata: $err',
      );
    }
  }
  return (developed: merged, metadata: meta);
}

/// Composites 2+ RAW/DNG or encoded frames in Rust (`pipeline::multi_exposure`) via [bridge].
SyntheticBurstCaptureOutput compositeFramesAndInspectSync(
  FilmicBridgeService bridge, {
  required List<Uint8List> frames,
  required MultiExposureBlendMode blendMode,
  required bool autoEv,
  required FilmRecipe recipe,
  required FilmStockId? stockId,
  PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  int quality = AppConstants.defaultJpegQuality,
  double cropFactor = LayoutConstants.unscaledCropFactor,
}) {
  final composited = bridge.compositeAndDevelop(
    frames: frames,
    blendMode: blendMode,
    autoEv: autoEv,
    recipe: recipe,
    stockId: stockId,
    format: format,
    quality: quality,
    cropFactor: cropFactor,
  );
  rust_api.RawMetadataInfo? meta;
  final dngBytes = composited.dngBytes;
  if (dngBytes != null && dngBytes.isNotEmpty) {
    try {
      meta = bridge.inspectDngMetadata(dngBytes);
    } on Object catch (err) {
      debugPrint(
        'FilmicCaptureWorker: failed to inspect composited DNG metadata: $err',
      );
    }
  }
  return (developed: composited, metadata: meta);
}

/// Develops a live RGB preview frame, optional S5 rangefinder coincidence patch, and
/// optional S5 AF subject tracking via [bridge].
LiveFrameDevelopOutput developLiveViewfinderFrameSync(
  FilmicBridgeService bridge, {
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
}) {
  final developed = bridge.developRgbFrame(
    rgbBytes: rgbBytes,
    width: width,
    height: height,
    recipe: recipe,
    stockId: stockId,
    jpegQuality: jpegQuality,
  );
  final computedPatch = computeRangefinder
      ? bridge.computeRangefinderPatch(
          rgbBytes: rgbBytes,
          width: width,
          height: height,
          prevPeakSharpness: prevPeakSharpness,
          prevSharpness: prevSharpness,
          dialDeltaM: dialDeltaM,
        )
      : null;
  final afTrackingUpdate = afTrackingRequest != null
      ? bridge.evaluateAfSubjectTracking(
          rgbBytes: rgbBytes,
          request: afTrackingRequest,
        )
      : null;
  return (
    developed: developed,
    computedPatch: computedPatch,
    afTrackingUpdate: afTrackingUpdate,
  );
}

/// Renders a simulated Calibration Bench viewfinder frame, computes the S5 rangefinder
/// coincidence patch, and optionally evaluates S5 AF subject tracking via [bridge].
SimulatedFrameDevelopOutput renderSimulatedViewfinderFrameAndPatchSync(
  FilmicBridgeService bridge, {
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
}) {
  final liveFrame = bridge.renderSimulatedViewfinderFrame(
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
  );
  final patchState = bridge.computeBmpRangefinderPatch(
    bmpBytes: liveFrame.gradedBmpBytes,
    prevPeakSharpness: prevPeakSharpness,
    prevSharpness: prevSharpness,
    dialDeltaM: dialDeltaM,
  );
  final decodedUngraded = afTrackingRequest != null
      ? BmpRgbDecoder.extractRgb8Frame(
          liveFrame.ungradedBmpBytes,
          width: liveFrame.width,
          height: liveFrame.height,
        )
      : null;
  final afTrackingUpdate =
      (afTrackingRequest != null && decodedUngraded != null)
          ? bridge.evaluateAfSubjectTracking(
              rgbBytes: decodedUngraded.rgbBytes,
              request: AfTrackingRequest(
                mode: afTrackingRequest.mode,
                width: decodedUngraded.width,
                height: decodedUngraded.height,
                hardwareFaces: afTrackingRequest.hardwareFaces,
                hasAnchorPoint: afTrackingRequest.hasAnchorPoint,
                anchorXNorm: afTrackingRequest.anchorXNorm,
                anchorYNorm: afTrackingRequest.anchorYNorm,
                hasPreviousTrack: afTrackingRequest.hasPreviousTrack,
                prevCenterXNorm: afTrackingRequest.prevCenterXNorm,
                prevCenterYNorm: afTrackingRequest.prevCenterYNorm,
                prevWidthNorm: afTrackingRequest.prevWidthNorm,
                prevHeightNorm: afTrackingRequest.prevHeightNorm,
              ),
            )
          : null;
  return (
    liveFrame: liveFrame,
    patchState: patchState,
    afTrackingUpdate: afTrackingUpdate,
  );
}

/// Develops an in-memory TIFF/DNG or unheadered 16-bit RGGB Bayer buffer via [bridge].
InMemoryRawCaptureOutput developInMemoryRawOrDngSync(
  FilmicBridgeService bridge, {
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
}) {
  if (isTiff) {
    final metadata = bridge.inspectDngMetadata(bytes);
    final developed = bridge.developDngFileBytes(
      dngBytes: bytes,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: quality,
      cropFactor: cropFactor,
      format: format,
    );
    return (developed: developed, metadata: metadata);
  }
  final developed = bridge.developBayerRaw(
    rawBytes: bytes,
    width: sensorWidth,
    height: sensorHeight,
    recipe: recipe,
    stockId: stockId,
    includeDng: includeDng,
    jpegQuality: quality,
    cropFactor: cropFactor,
    format: format,
  );
  final metadata = rust_api.RawMetadataInfo(
    make: deviceMake,
    model: deviceModel,
    width: sensorWidth,
    height: sensorHeight,
    cfaPattern: AppConstants.defaultBayerCfaPattern,
    wbCoeffs: Float32List.fromList(const <double>[1.0, 1.0, 1.0, 1.0]),
    blackLevels: Uint16List.fromList(const <int>[
      AppConstants.default10BitBlackLevel,
      AppConstants.default10BitBlackLevel,
      AppConstants.default10BitBlackLevel,
      AppConstants.default10BitBlackLevel,
    ]),
    whiteLevels: Uint16List.fromList(const <int>[
      AppConstants.default10BitWhiteLevel,
      AppConstants.default10BitWhiteLevel,
      AppConstants.default10BitWhiteLevel,
      AppConstants.default10BitWhiteLevel,
    ]),
  );
  return (developed: developed, metadata: metadata);
}

/// Synchronous helper executing external photo import + optional DNG metadata inspection.
SyntheticBurstCaptureOutput developImportedPhotoSync(
  FilmicBridgeService bridge, {
  required Uint8List bytes,
  required bool isRaw,
  required FilmRecipe recipe,
  required FilmStockId? stockId,
  PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  int quality = AppConstants.defaultJpegQuality,
}) {
  rust_api.RawMetadataInfo? metadata;
  if (isRaw) {
    try {
      metadata = bridge.inspectDngMetadata(bytes);
    } on Object catch (err) {
      debugPrint(
        'FilmicCaptureWorker: inspectDngMetadata fallback during photo import: $err',
      );
    }
  }
  final developed = isRaw
      ? bridge.developDngFileBytes(
          dngBytes: bytes,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: quality,
          format: format,
        )
      : bridge.developEncodedPhoto(
          encodedBytes: bytes,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: quality,
          format: format,
        );
  return (developed: developed, metadata: metadata);
}
