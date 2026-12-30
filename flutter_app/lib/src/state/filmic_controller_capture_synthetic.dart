part of 'filmic_controller.dart';

/// Calibration Bench synthetic RAW DNG, Film JPEG/WebP, 4x Bayer burst stack,
/// and 3x HDR bracket capture methods for [FilmicStudioController].
extension FilmicStudioControllerCaptureSyntheticX on FilmicStudioController {
  Future<void> _dispatchSyntheticCaptureMode({
    required CaptureMode mode,
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final live = _currentState.liveFrame;
    final effectiveIsLandscape =
        _currentState.isLandscape || (live != null && live.width > live.height);
    final effectiveWidth = effectiveIsLandscape && width < height
        ? height
        : width;
    final effectiveHeight = effectiveIsLandscape && width < height
        ? width
        : height;
    switch (mode) {
      case CaptureMode.singleRawDng:
      case CaptureMode.photo:
        await _captureSyntheticRawDng(
          mode: mode,
          scene: scene,
          width: effectiveWidth,
          height: effectiveHeight,
          recipe: recipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onInputSnapshotted: onInputSnapshotted,
        );
      case CaptureMode.singleFilmJpeg:
      case CaptureMode.video:
        await _captureSyntheticFilmJpeg(
          mode: mode,
          scene: scene,
          width: effectiveWidth,
          height: effectiveHeight,
          recipe: recipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onInputSnapshotted: onInputSnapshotted,
        );
      case CaptureMode.burstStack4x:
        await _captureSyntheticBurstStack(
          mode: mode,
          scene: scene,
          width: effectiveWidth,
          height: effectiveHeight,
          recipe: recipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onInputSnapshotted: onInputSnapshotted,
        );
      case CaptureMode.bracketHdr3x:
        await _captureSyntheticBracketHdr(
          mode: mode,
          scene: scene,
          width: effectiveWidth,
          height: effectiveHeight,
          recipe: recipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onInputSnapshotted: onInputSnapshotted,
        );
      case CaptureMode.multiExposure2x:
        await _handleMultiExposureCapture(
          scene: scene,
          width: effectiveWidth,
          height: effectiveHeight,
          baseRecipe: baseRecipe,
          recipe: recipe,
          stockId: stockId,
          stockPreset: stockPreset,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onInputSnapshotted: onInputSnapshotted,
        );
    }
  }

  Future<void> _captureSyntheticRawDng({
    required CaptureMode mode,
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final cur = _currentState;
    final cropFactor = cur.effectiveViewfinderCropFactor;
    final lensFocalMm = cur.effectiveLensFocalMm;
    final lensApertureF = cur.activeLensApertureF;
    final shutterSpeedS = cur.shutterSpeedS;
    final focusDistanceM = cur.focusDistanceM;
    final captureOrientation = cur.captureOrientation;
    final photoFormat = cur.photoFileFormat;
    final photoQuality = cur.photoCompressionQuality;
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: recipe,
      baseRecipe: baseRecipe,
      captureOrientation: captureOrientation,
      snapshottedOptics: (
        focalMm: lensFocalMm,
        apertureF: lensApertureF,
        cropFactor: cropFactor,
      ),
      shutterInstant: shutterInstant,
      widthOverride: width,
      heightOverride: height,
    );
    onInputSnapshotted?.call();
    await _runAndCommitQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: frameId,
      task: () => _captureWorker.captureSyntheticRawDngCropped(
        scene: scene,
        width: width,
        height: height,
        iso: baseRecipe.iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: photoFormat.toRust,
        quality: photoQuality,
      ),
      onComplete: (output) => _recordCapture(
        mode: mode,
        stockPreset: stockPreset,
        recipe: recipe,
        baseRecipe: baseRecipe,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        developed: output.developed,
        rawMetadata: output.metadata,
        captureOrientation: captureOrientation,
        cropFactor: cropFactor,
        lensFocalMm: lensFocalMm,
        lensApertureF: lensApertureF,
        summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
          autoLoadedRollNumber,
          'Developed 16-bit DNG (${width}x$height, ${output.metadata.cfaPattern}) in ${output.developed.processingTimeMs.toStringAsFixed(1)} ms',
        ),
      ),
    );
  }

  Future<void> _captureSyntheticFilmJpeg({
    required CaptureMode mode,
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final cur = _currentState;
    final cropFactor = cur.effectiveViewfinderCropFactor;
    final lensFocalMm = cur.effectiveLensFocalMm;
    final lensApertureF = cur.activeLensApertureF;
    final shutterSpeedS = cur.shutterSpeedS;
    final focusDistanceM = cur.focusDistanceM;
    final simulationTimeSec = cur.simulationTimeSec;
    final captureOrientation = cur.captureOrientation;
    final photoFormat = cur.photoFileFormat;
    final photoQuality = cur.photoCompressionQuality;
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: recipe,
      baseRecipe: baseRecipe,
      captureOrientation: captureOrientation,
      snapshottedOptics: (
        focalMm: lensFocalMm,
        apertureF: lensApertureF,
        cropFactor: cropFactor,
      ),
      shutterInstant: shutterInstant,
      widthOverride: width,
      heightOverride: height,
    );
    onInputSnapshotted?.call();
    await _runAndCommitQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: frameId,
      task: () => _captureWorker.captureSyntheticFilmJpegCropped(
        scene: scene,
        width: width,
        height: height,
        iso: baseRecipe.iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: simulationTimeSec,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: photoFormat.toRust,
        quality: photoQuality,
      ),
      onComplete: (developed) => _recordCapture(
        mode: mode,
        stockPreset: stockPreset,
        recipe: recipe,
        baseRecipe: baseRecipe,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        developed: developed,
        captureOrientation: captureOrientation,
        cropFactor: cropFactor,
        lensFocalMm: lensFocalMm,
        lensApertureF: lensApertureF,
        summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
          autoLoadedRollNumber,
          'Encoded ICC-profiled Film ${photoFormat.code} (${(developed.jpegBytes.length / AppConstants.bytesPerKilobyte).toStringAsFixed(1)} KB) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
        ),
      ),
    );
  }

  Future<void> _captureSyntheticBurstStack({
    required CaptureMode mode,
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final cur = _currentState;
    final cropFactor = cur.effectiveViewfinderCropFactor;
    final lensFocalMm = cur.effectiveLensFocalMm;
    final lensApertureF = cur.activeLensApertureF;
    final shutterSpeedS = cur.shutterSpeedS;
    final focusDistanceM = cur.focusDistanceM;
    final captureOrientation = cur.captureOrientation;
    final photoFormat = cur.photoFileFormat;
    final photoQuality = cur.photoCompressionQuality;
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: recipe,
      baseRecipe: baseRecipe,
      captureOrientation: captureOrientation,
      snapshottedOptics: (
        focalMm: lensFocalMm,
        apertureF: lensApertureF,
        cropFactor: cropFactor,
      ),
      shutterInstant: shutterInstant,
      widthOverride: width,
      heightOverride: height,
    );
    onInputSnapshotted?.call();
    await _runAndCommitQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: frameId,
      task: () => _captureWorker.captureSyntheticBurstStackCropped(
        scene: scene,
        width: width,
        height: height,
        iso: baseRecipe.iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: photoFormat.toRust,
        quality: photoQuality,
      ),
      onComplete: (output) => _recordCapture(
        mode: mode,
        stockPreset: stockPreset,
        recipe: recipe,
        baseRecipe: baseRecipe,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        developed: output.developed,
        rawMetadata: output.metadata,
        captureOrientation: captureOrientation,
        cropFactor: cropFactor,
        lensFocalMm: lensFocalMm,
        lensApertureF: lensApertureF,
        summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
          autoLoadedRollNumber,
          'Stacked & merged 4× 16-bit Bayer RAW frames (+6 dB SNR) in ${output.developed.processingTimeMs.toStringAsFixed(1)} ms',
        ),
      ),
    );
  }

  Future<void> _captureSyntheticBracketHdr({
    required CaptureMode mode,
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final cur = _currentState;
    final cropFactor = cur.effectiveViewfinderCropFactor;
    final lensFocalMm = cur.effectiveLensFocalMm;
    final lensApertureF = cur.activeLensApertureF;
    final shutterSpeedS = cur.shutterSpeedS;
    final focusDistanceM = cur.focusDistanceM;
    final captureOrientation = cur.captureOrientation;
    final photoFormat = cur.photoFileFormat;
    final photoQuality = cur.photoCompressionQuality;
    final hdrRecipe = recipe.copyWith(
      hdrIntensity: recipe.hdrIntensity > AppConstants.hdrMinThreshold
          ? recipe.hdrIntensity
          : AppConstants.hdrDefaultIntensity,
      localTonemapStrength:
          recipe.localTonemapStrength > AppConstants.hdrMinThreshold
          ? recipe.localTonemapStrength
          : AppConstants.hdrDefaultLocalTonemapStrength,
    );
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: hdrRecipe,
      baseRecipe: baseRecipe,
      captureOrientation: captureOrientation,
      snapshottedOptics: (
        focalMm: lensFocalMm,
        apertureF: lensApertureF,
        cropFactor: cropFactor,
      ),
      shutterInstant: shutterInstant,
      widthOverride: width,
      heightOverride: height,
    );
    onInputSnapshotted?.call();
    await _runAndCommitQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: frameId,
      task: () => _captureWorker.captureSyntheticBracketHdrCropped(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: photoFormat.toRust,
        quality: photoQuality,
      ),
      onComplete: (output) => _recordCapture(
        mode: mode,
        stockPreset: stockPreset,
        recipe: hdrRecipe,
        baseRecipe: baseRecipe,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        developed: output.developed,
        rawMetadata: output.metadata,
        captureOrientation: captureOrientation,
        cropFactor: cropFactor,
        lensFocalMm: lensFocalMm,
        lensApertureF: lensApertureF,
        summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
          autoLoadedRollNumber,
          'Merged 3× (±1.5 EV) ${hdrRecipe.typedTonemapMode.code} HDR RAW bracket (${output.developed.scopes.dynamicRangeStops.toStringAsFixed(1)} stops DR) in ${output.developed.processingTimeMs.toStringAsFixed(1)} ms',
        ),
      ),
    );
  }
}
