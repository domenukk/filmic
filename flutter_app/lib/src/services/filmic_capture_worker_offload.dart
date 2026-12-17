part of 'filmic_capture_worker.dart';

/// Extension methods on [FilmicCaptureWorker] for off-thread AF subject tracking,
/// Calibration Bench simulated viewfinder rendering, crop-aware development, and burst merging.
extension FilmicCaptureWorkerOffloadX on FilmicCaptureWorker {
  Future<T> _fallbackWithCrop<T>(
    double cropFactor,
    Future<T> Function() action,
  ) async {
    if (!runsSynchronouslyInTests || cropFactor <= 1.0) {
      return action();
    }
    const bridge = FilmicBridgeService();
    bridge.setEditCropFactor(cropFactor);
    try {
      return await action();
    } finally {
      bridge.setEditCropFactor(1.0);
    }
  }

  /// Develops a live RGB preview frame with optional S5 rangefinder patch and
  /// AF subject tracking update off the UI thread.
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrameAndTrack({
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
    final self = this;
    if (afTrackingRequest != null && self is PlatformExtendedCaptureWorker) {
      return self.developLiveViewfinderFrameWithAf(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        computeRangefinder: computeRangefinder,
        prevPeakSharpness: prevPeakSharpness,
        prevSharpness: prevSharpness,
        dialDeltaM: dialDeltaM,
        afTrackingRequest: afTrackingRequest,
      );
    }
    return developLiveViewfinderFrame(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: jpegQuality,
      computeRangefinder: computeRangefinder,
      prevPeakSharpness: prevPeakSharpness,
      prevSharpness: prevSharpness,
      dialDeltaM: dialDeltaM,
    );
  }

  /// Renders a simulated Calibration Bench viewfinder frame, computes the S5
  /// rangefinder patch, and optionally evaluates S5 AF subject tracking off the UI thread.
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
  }) =>
      (this as PlatformExtendedCaptureWorker)
          .renderSimulatedViewfinderFrameAndPatch(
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
        prevPeakSharpness: prevPeakSharpness,
        prevSharpness: prevSharpness,
        dialDeltaM: dialDeltaM,
        afTrackingRequest: afTrackingRequest,
      );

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
  }) =>
      (this as PlatformExtendedCaptureWorker).mergeAndDevelopBurstFrames(
        frames: frames,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );

  /// Synthesizes and develops a 16-bit Bayer DNG with [cropFactor] and [format].
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDngCropped({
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
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.captureSyntheticRawDngWithCrop(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => captureSyntheticRawDng(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      ),
    );
  }

  /// Renders a simulated viewfinder frame and encodes a Film photo with [cropFactor] and [format].
  Future<rust_api.DevelopedPhotoResult> captureSyntheticFilmJpegCropped({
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
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.captureSyntheticFilmJpegWithCrop(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => captureSyntheticFilmJpeg(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        recipe: recipe,
        stockId: stockId,
      ),
    );
  }

  /// Synthesizes 4 Bayer RAW frames, aligns/merges them, and develops with [cropFactor].
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStackCropped({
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
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.captureSyntheticBurstStackWithCrop(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => captureSyntheticBurstStack(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      ),
    );
  }

  /// Synthesizes 3 bracketed Bayer RAW frames (`±1.5 EV`), merges HDR, and develops with [cropFactor].
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdrCropped({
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
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.captureSyntheticBracketHdrWithCrop(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: baseShutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => captureSyntheticBracketHdr(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: baseShutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
      ),
    );
  }

  /// Synthesizes and merges a 2-pass multi-exposure composite with [cropFactor].
  Future<SyntheticBurstCaptureOutput>
      captureSyntheticMultiExposurePass2Cropped({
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
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.captureSyntheticMultiExposurePass2WithCrop(
        scene: scene,
        width: width,
        height: height,
        pass1Iso: pass1Iso,
        pass1ShutterSpeedS: pass1ShutterSpeedS,
        pass2Iso: pass2Iso,
        pass2ShutterSpeedS: pass2ShutterSpeedS,
        focusDistanceM: focusDistanceM,
        compositeRecipe: compositeRecipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => captureSyntheticMultiExposurePass2(
        scene: scene,
        width: width,
        height: height,
        pass1Iso: pass1Iso,
        pass1ShutterSpeedS: pass1ShutterSpeedS,
        pass2Iso: pass2Iso,
        pass2ShutterSpeedS: pass2ShutterSpeedS,
        focusDistanceM: focusDistanceM,
        compositeRecipe: compositeRecipe,
        stockId: stockId,
      ),
    );
  }

  /// Develops an in-memory hardware RAW/DNG payload with [cropFactor].
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDngCropped({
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
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.developInMemoryRawOrDngWithCrop(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        deviceMake: deviceMake,
        deviceModel: deviceModel,
        recipe: recipe,
        stockId: stockId,
        includeDng: includeDng,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => developInMemoryRawOrDng(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        deviceMake: deviceMake,
        deviceModel: deviceModel,
        recipe: recipe,
        stockId: stockId,
        includeDng: includeDng,
      ),
    );
  }

  /// Develops an encoded JPEG/PNG/BMP/WebP buffer with [cropFactor] and [format].
  Future<rust_api.DevelopedPhotoResult> developEncodedPhotoCropped({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.developEncodedPhotoWithCrop(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
        format: format,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => developEncodedPhoto(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      ),
    );
  }

  /// Develops a 16-bit DNG byte buffer with [cropFactor] and [format].
  Future<rust_api.DevelopedPhotoResult> developDngFileBytesCropped({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.developDngFileBytesWithCrop(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
        format: format,
      );
    }
    return _fallbackWithCrop(
      cropFactor,
      () => developDngFileBytes(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      ),
    );
  }

  /// Develops an imported external RAW/DNG or JPEG/PNG/BMP/WebP buffer off the UI thread.
  Future<SyntheticBurstCaptureOutput> developImportedPhoto({
    required Uint8List bytes,
    required bool isRaw,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.developImportedPhoto(
        bytes: bytes,
        isRaw: isRaw,
        recipe: recipe,
        stockId: stockId,
        format: format,
        quality: quality,
      );
    }
    return (isRaw
            ? developDngFileBytes(
                dngBytes: bytes,
                recipe: recipe,
                stockId: stockId,
                jpegQuality: quality,
              )
            : developEncodedPhoto(
                encodedBytes: bytes,
                recipe: recipe,
                stockId: stockId,
                jpegQuality: quality,
              ))
        .then((developed) => (developed: developed, metadata: null));
  }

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
  }) {
    final self = this;
    if (self is PlatformExtendedCaptureWorker) {
      return self.compositeMultiExposureFrames(
        frames: frames,
        blendMode: blendMode,
        autoEv: autoEv,
        recipe: recipe,
        stockId: stockId,
        format: format,
        quality: quality,
        cropFactor: cropFactor,
      );
    }
    return SynchronousFuture<SyntheticBurstCaptureOutput>(
      compositeFramesAndInspectSync(
        const FilmicBridgeService(),
        frames: frames,
        blendMode: blendMode,
        autoEv: autoEv,
        recipe: recipe,
        stockId: stockId,
        format: format,
        quality: quality,
        cropFactor: cropFactor,
      ),
    );
  }

  /// Opens a cached preview-resolution linear DNG session off the UI thread.
  Future<DngPreviewSessionInfo> openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.openDngPreviewSession(
        dngBytes: dngBytes,
        recipe: recipe,
        maxLongEdge: maxLongEdge,
      );
    }
    return SynchronousFuture<DngPreviewSessionInfo>(
      const FilmicBridgeService().openDngPreviewSession(
        dngBytes: dngBytes,
        recipe: recipe,
        maxLongEdge: maxLongEdge,
      ),
    );
  }

  /// Re-grades an open cached linear DNG preview session off the UI thread.
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.gradeDngPreviewSession(
        sessionId: sessionId,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
      );
    }
    return SynchronousFuture<rust_api.DevelopedPhotoResult>(
      const FilmicBridgeService().gradeDngPreviewSession(
        sessionId: sessionId,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
      ),
    );
  }

  /// Closes and evicts a cached linear DNG preview session off the UI thread.
  Future<bool> closeDngPreviewSession(BigInt sessionId) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.closeDngPreviewSession(sessionId);
    }
    return SynchronousFuture<bool>(
      const FilmicBridgeService().closeDngPreviewSession(sessionId),
    );
  }

  /// Renders a true 1:1 native-pixel ROI crop from an encoded photo off the UI thread.
  Future<LoupeRoiCropResult> renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.renderEncodedPhotoRoiCropBmp(
        encodedBytes: encodedBytes,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      );
    }
    return SynchronousFuture<LoupeRoiCropResult>(
      const FilmicBridgeService().renderEncodedPhotoRoiCropBmp(
        encodedBytes: encodedBytes,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      ),
    );
  }

  /// Renders a true 1:1 native-pixel ROI crop from a DNG negative off the UI thread.
  Future<LoupeRoiCropResult> renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.renderDngFullResRoiCropBmp(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      );
    }
    return SynchronousFuture<LoupeRoiCropResult>(
      const FilmicBridgeService().renderDngFullResRoiCropBmp(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      ),
    );
  }

  /// Grades an interactive 10-bit Log video preview frame off the UI thread.
  Future<LogVideoPreviewOutput> developLogVideoPreview({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.developLogVideoPreview(
        sourcePosterBmp: sourcePosterBmp,
        recipe: recipe,
        source: source,
        stockId: stockId,
        awbAlgorithm: awbAlgorithm,
        includeNeutralBaseline: includeNeutralBaseline,
      );
    }
    return SynchronousFuture<LogVideoPreviewOutput>(
      const FilmicBridgeService().developLogVideoPreviewSync(
        sourcePosterBmp: sourcePosterBmp,
        recipe: recipe,
        source: source,
        stockId: stockId,
        awbAlgorithm: awbAlgorithm,
        includeNeutralBaseline: includeNeutralBaseline,
      ),
    );
  }

  /// Computes [FrameScopes] from an encoded preview/BMP buffer off the UI thread.
  Future<FrameScopes?> computePreviewScopes({
    required Uint8List encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  }) {
    final self = this;
    if (self is AuxiliaryOffThreadCaptureWorker) {
      return self.computePreviewScopes(
        encodedBytes: encodedBytes,
        awbAlgorithm: awbAlgorithm,
      );
    }
    return SynchronousFuture<FrameScopes?>(
      const FilmicBridgeService().computeScopesFromBmpBytes(
        encodedBytes,
        awbAlgorithm: awbAlgorithm,
      ),
    );
  }
}
