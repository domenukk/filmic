part of 'filmic_controller.dart';

typedef _SnapshottedOptics = ({
  double focalMm,
  double? apertureF,
  double cropFactor,
});

/// Hardware camera capture entry point, framing & exposure-match calculation,
/// and 16-bit single RAW DNG payload execution for [FilmicStudioController].
extension FilmicStudioControllerHardwareCaptureX on FilmicStudioController {
  /// Developed-photo output path for [stem]; Rust picks the encoder from the
  /// extension (`.jpg` or `.webp`) of the selected [PhotoFileFormat].
  String _developedOutputPath(String stem) =>
      '$stem${AppConstants.developedOutputStemSuffix}.${_currentState.photoFileFormat.extension}';

  static const int _quarterTurn90 = 90;
  static const int _halfTurn180 = 180;
  static const int _threeQuarterTurn270 = 270;

  CaptureOrientation _resolveEffectiveCaptureOrientation(
    CaptureOrientation gravityOrientation,
    int? displayRotationDegrees,
  ) => switch (displayRotationDegrees) {
    _quarterTurn90 => CaptureOrientation.deg270,
    _halfTurn180 => CaptureOrientation.deg180,
    _threeQuarterTurn270 => CaptureOrientation.deg90,
    _ => gravityOrientation,
  };

  rust_orientation.LensFacing _toRustLensFacing(CameraLensFacing facing) =>
      switch (facing) {
        CameraLensFacing.back => rust_orientation.LensFacing.back,
        CameraLensFacing.front => rust_orientation.LensFacing.front,
        CameraLensFacing.external => rust_orientation.LensFacing.external_,
      };

  (FilmRecipe, FilmRecipe) _resolveHardwareCaptureRecipes({
    required CaptureMode mode,
    required FilmRecipe recipe,
    required FilmRecipe? baseRecipe,
  }) {
    final baseForMode = _currentState.applySoftwareManualExposureFallback(
      recipe,
    );
    final effectiveRecipe = switch (mode) {
      CaptureMode.bracketHdr3x => baseForMode.copyWith(
        hdrIntensity: baseForMode.hdrIntensity > AppConstants.hdrMinThreshold
            ? baseForMode.hdrIntensity
            : AppConstants.hdrDefaultIntensity,
        localTonemapStrength:
            baseForMode.localTonemapStrength > AppConstants.hdrMinThreshold
            ? baseForMode.localTonemapStrength
            : AppConstants.hdrDefaultLocalTonemapStrength,
      ),
      CaptureMode.multiExposure2x => _resolveHardwareMultiExposureRecipe(
        baseForMode,
      ),
      CaptureMode.singleRawDng ||
      CaptureMode.singleFilmJpeg ||
      CaptureMode.burstStack4x ||
      CaptureMode.photo ||
      CaptureMode.video => baseForMode,
    };
    final effectiveBaseRecipe = _currentState
        .applySoftwareManualExposureFallback(baseRecipe ?? recipe);
    return (effectiveRecipe, effectiveBaseRecipe);
  }

  _SnapshottedOptics _resolvePayloadOptics({
    required HardwareCameraPhotoPayload payload,
    required _SnapshottedOptics snapshottedOptics,
    required CaptureFinishing finishing,
  }) {
    final payloadCamId = payload.activePhysicalCameraId ?? payload.cameraId;
    final payloadAperture = payload.apertureFNumber;
    return (
      focalMm: snapshottedOptics.focalMm,
      apertureF:
          (payloadAperture != null &&
                  payloadAperture.isFinite &&
                  payloadAperture > 0.0
              ? payloadAperture
              : null) ??
          (payloadCamId != null
              ? _currentState.cameraApertureFNumbers[payloadCamId]
              : null) ??
          (payload.cameraId != null
              ? _currentState.cameraApertureFNumbers[payload.cameraId!]
              : null) ??
          snapshottedOptics.apertureF,
      cropFactor: finishing.framing.cropFactor,
    );
  }

  Future<HardwareCameraPhotoPayload> _grabHardwareStillPayload({
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required TiffOrientation tiffOrientation,
    required double snapshottedCropFactor,
  }) async {
    if (_currentState.gpsTaggingMode == GpsTaggingMode.on && !kIsWeb) {
      unawaited(refreshGpsLocation());
    }
    if (_deferredNativeZoomTimer != null) {
      await _applyActiveViewfinderZoom(immediate: true);
    }
    final pendingSwitch = _activeCameraSwitchFuture;
    if (pendingSwitch != null) {
      await pendingSwitch;
    }
    final payload = await _cameraService.captureStillPhoto(
      HardwareCaptureRequest(
        mode: mode,
        iso: _currentState.isAutoExposure
            ? _currentState.activeRecipe.iso
            : effectiveRecipe.iso,
        shutterSpeedS: _currentState.shutterSpeedS,
        tiffOrientation: tiffOrientation,
        cropFactor: snapshottedCropFactor,
        preferMaxResolution: _currentState.effectiveMaxResolutionCapture,
        enforceBoundedExposure:
            _currentState.isAutoExposure && _currentState.isAutoExposureBounded,
        flashMode: _currentState.effectiveFlashMode,
      ),
    );
    if (payload == null) {
      final caps = _currentState.hardwareCapabilities;
      throw HardwareCaptureUnavailableException(
        'No full-resolution camera stack for ${caps.deviceMake} ${caps.deviceModel}',
      );
    }
    return payload;
  }

  void _completeActiveHardwareGrabForLatentPass() {
    final grabCompleter = _activeHardwareGrabCompleter;
    if (grabCompleter != null && !grabCompleter.isCompleted) {
      _activeHardwareGrabCompleter = null;
      grabCompleter.complete();
      _syncBackgroundProcessingPauseState();
    }
  }

  /// Captures a still photo or burst from the active device camera stack.
  Future<void> _captureFromActiveHardwareCamera({
    required CaptureMode mode,
    required FilmRecipe recipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    FilmRecipe? baseRecipe,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
  }) async {
    final (
      effectiveRecipe,
      effectiveBaseRecipe,
    ) = _resolveHardwareCaptureRecipes(
      mode: mode,
      recipe: recipe,
      baseRecipe: baseRecipe,
    );

    final snapshottedOrientation = _currentState.captureOrientation;
    final snapshottedIsAutoExposure = _currentState.isAutoExposure;
    final snapshottedOutputResolution = _currentState.outputResolution;
    final snapshottedAspect = _currentState.activeAspectFrame;
    final snapshottedCropFactor = _currentState.effectiveViewfinderCropFactor;
    final _SnapshottedOptics snapshottedOptics = (
      focalMm: _currentState.effectiveLensFocalMm,
      apertureF: _currentState.activeLensApertureF,
      cropFactor: snapshottedCropFactor,
    );
    final snapshottedPreviewScopes = _currentState.liveFrame?.scopes;
    final initialCaps = _currentState.hardwareCapabilities;
    final requestTiffOrientation = dngTiffOrientation(
      sensorOrientationDegrees: initialCaps.sensorOrientation.degrees,
      lensFacing: _toRustLensFacing(initialCaps.lensFacing),
      captureOrientation: snapshottedOrientation,
    );

    final payload = await _grabHardwareStillPayload(
      mode: mode,
      effectiveRecipe: effectiveRecipe,
      tiffOrientation: TiffOrientation.fromRust(requestTiffOrientation),
      snapshottedCropFactor: snapshottedCropFactor,
    );
    final effectiveOrientation = _resolveEffectiveCaptureOrientation(
      snapshottedOrientation,
      payload.displayRotationDegrees,
    );

    final isLatentMultiExposurePass =
        mode == CaptureMode.multiExposure2x &&
        _isHardwareLatentMultiExposurePass;
    if (isLatentMultiExposurePass) {
      _completeActiveHardwareGrabForLatentPass();
    }
    final stagedTempPaths = <String?>[
      for (final CapturedNegative negative in payload.negatives)
        if (negative case FileNegative(:final path)) path,
      if (mode == CaptureMode.multiExposure2x && !isLatentMultiExposurePass)
        for (final frame in _currentState.multiExposureSession.latentFrames)
          frame.rawNegativePath,
    ];
    var handoffToQueueCompleted = false;
    try {
      final finishing = _buildCaptureFinishing(
        initialCaps: initialCaps,
        payload: payload,
        snapshottedOrientation: effectiveOrientation,
        snapshottedOutputResolution: snapshottedOutputResolution,
        snapshottedAspect: snapshottedAspect,
        snapshottedCropFactor: snapshottedCropFactor,
        snapshottedFocalMm: snapshottedOptics.focalMm,
      );
      final resolvedOptics = _resolvePayloadOptics(
        payload: payload,
        snapshottedOptics: snapshottedOptics,
        finishing: finishing,
      );

      await _dispatchPayloadTier(
        payload: payload,
        mode: mode,
        effectiveRecipe: effectiveRecipe,
        baseRecipe: effectiveBaseRecipe,
        stockId: stockId,
        stockPreset: stockPreset,
        finishing: finishing,
        snapshottedOrientation: effectiveOrientation,
        snapshottedOptics: resolvedOptics,
        shutterInstant: shutterInstant,
        isAutoExposure: snapshottedIsAutoExposure,
        autoLoadedRollNumber: autoLoadedRollNumber,
        previewScopes: snapshottedPreviewScopes,
        preallocatedFrameNumber: preallocatedFrameNumber,
        onHardwareCaptured: onHardwareCaptured,
        onQueueHandoffCompleted: () {
          handoffToQueueCompleted = true;
        },
      );
    } on Object {
      if (!handoffToQueueCompleted) {
        _deleteTempCaptureFiles(stagedTempPaths);
        if (mode == CaptureMode.multiExposure2x &&
            !isLatentMultiExposurePass &&
            _currentStateOrNull != null) {
          _setState(_currentState.copyWith(clearMultiExposureSession: true));
        }
      }
      rethrow;
    }
  }

  CaptureFinishing _buildCaptureFinishing({
    required HardwareCameraCapabilities initialCaps,
    required HardwareCameraPhotoPayload payload,
    required CaptureOrientation snapshottedOrientation,
    required OutputResolution snapshottedOutputResolution,
    required AspectFrame snapshottedAspect,
    required double snapshottedCropFactor,
    required double snapshottedFocalMm,
  }) {
    final payloadTiffOrientation = dngTiffOrientation(
      sensorOrientationDegrees: payload.sensorOrientationDegrees,
      lensFacing: _toRustLensFacing(payload.lensFacing),
      captureOrientation: snapshottedOrientation,
    );

    final effectiveGps =
        _currentState.gpsTaggingMode == GpsTaggingMode.on &&
            _currentState.gpsFixStatus == GpsFixStatus.locked
        ? _currentState.lastGpsCoordinates
        : null;

    var resolvedCropFactor = snapshottedCropFactor;
    final resolvedPayloadCameraId =
        payload.activePhysicalCameraId ?? payload.cameraId;
    if (resolvedPayloadCameraId != null && snapshottedFocalMm > 0.0) {
      final payloadSensorEquivMm = _currentState.equivalentFocalMmForCamera(
        resolvedPayloadCameraId,
      );
      if (payloadSensorEquivMm != null && payloadSensorEquivMm > 0.0) {
        resolvedCropFactor = (snapshottedFocalMm / payloadSensorEquivMm).clamp(
          LayoutConstants.unscaledCropFactor,
          LayoutConstants.maxViewfinderCropScale,
        );
      }
    }

    final finishing = CaptureFinishing(
      framing: FramingSpec(
        cropFactor: resolvedCropFactor,
        aspect: snapshottedAspect,
      ),
      orientation: payloadTiffOrientation,
      output: snapshottedOutputResolution,
      gps: effectiveGps,
    );

    final effectiveSensorWidth = payload.width > 0
        ? payload.width
        : initialCaps.sensorWidth;
    final effectiveSensorHeight = payload.height > 0
        ? payload.height
        : initialCaps.sensorHeight;
    if (effectiveSensorWidth > 0 && effectiveSensorHeight > 0) {
      final framingPlan = _bridge.planCaptureFraming(
        sensorWidth: effectiveSensorWidth,
        sensorHeight: effectiveSensorHeight,
        finishing: finishing,
      );
      assert(framingPlan.storedSize.width == effectiveSensorWidth);
    }

    return finishing;
  }

  Future<void> _dispatchPayloadTier({
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required bool isAutoExposure,
    int? autoLoadedRollNumber,
    FrameScopes? previewScopes,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    switch (payload.tier) {
      case HardwareCameraCaptureTier.hardwareRaw16Dng:
        await _handleHardwareRaw16DngCapture(
          payload: payload,
          mode: mode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          isAutoExposure: isAutoExposure,
          autoLoadedRollNumber: autoLoadedRollNumber,
          previewScopes: previewScopes,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
          onQueueHandoffCompleted: onQueueHandoffCompleted,
        );
      case HardwareCameraCaptureTier.hardwareBayerBurst16:
        await _handleHardwareBayerBurst16Capture(
          payload: payload,
          mode: mode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          isAutoExposure: isAutoExposure,
          autoLoadedRollNumber: autoLoadedRollNumber,
          previewScopes: previewScopes,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
          onQueueHandoffCompleted: onQueueHandoffCompleted,
        );
      case HardwareCameraCaptureTier.hardwareJpegFallback:
        await _handleHardwareJpegFallbackCapture(
          payload: payload,
          mode: mode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
          onQueueHandoffCompleted: onQueueHandoffCompleted,
        );
    }
  }

  Future<void> _handleHardwareRaw16DngCapture({
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required bool isAutoExposure,
    int? autoLoadedRollNumber,
    FrameScopes? previewScopes,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    switch (payload.negatives.single) {
      case final FileNegative negative:
        await _handleFileNegativeRaw16DngCapture(
          negative: negative,
          payload: payload,
          mode: mode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          isAutoExposure: isAutoExposure,
          autoLoadedRollNumber: autoLoadedRollNumber,
          previewScopes: previewScopes,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
          onQueueHandoffCompleted: onQueueHandoffCompleted,
        );
      case final InMemoryNegative negative:
        await _handleInMemoryNegativeRaw16DngCapture(
          negative: negative,
          payload: payload,
          mode: mode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
        );
    }
  }

  (bool, List<String>, String) _resolveFileNegativeLatentMerge({
    required CaptureMode mode,
    required bool isLatentPass,
    required String path,
  }) {
    final latentDngPaths =
        (mode == CaptureMode.multiExposure2x && !isLatentPass)
        ? <String>[
            for (final frame in _currentState.multiExposureSession.latentFrames)
              if (frame.rawNegativePath != null) frame.rawNegativePath!,
            path,
          ]
        : const <String>[];
    final shouldMergeLatentDngs = latentDngPaths.length >= 2;
    final effectiveNegativePath = shouldMergeLatentDngs
        ? '$path.merged.dng'
        : path;
    return (shouldMergeLatentDngs, latentDngPaths, effectiveNegativePath);
  }

  Future<void> _handleFileNegativeRaw16DngCapture({
    required FileNegative negative,
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required bool isAutoExposure,
    int? autoLoadedRollNumber,
    FrameScopes? previewScopes,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    final path = negative.path;
    final photoFormat = _currentState.photoFileFormat;
    final photoQuality = _currentState.photoCompressionQuality;
    final outputPhotoPath = _developedOutputPath(path);
    final isLatentPass =
        mode == CaptureMode.multiExposure2x &&
        _isHardwareLatentMultiExposurePass;
    final (
      shouldMergeLatentDngs,
      latentDngPaths,
      effectiveNegativePath,
    ) = _resolveFileNegativeLatentMerge(
      mode: mode,
      isLatentPass: isLatentPass,
      path: path,
    );
    final frameNumber =
        preallocatedFrameNumber ??
        (isLatentPass ? _captureCounter : _allocateProvisionalFrameNumber());
    final frameId = formatRollFrameId(frameNumber);
    final matchedFinishing = _withPreviewExposureMatch(
      finishing: finishing,
      previewScopes: previewScopes,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      isAutoExposure: isAutoExposure,
    );
    await _enqueueAndFinishFileCaptureDevelopment(
      frameNumber: frameNumber,
      frameId: frameId,
      isLatentPass: isLatentPass,
      orderedInputPaths: shouldMergeLatentDngs
          ? latentDngPaths
          : <String>[path],
      mergeInputs: shouldMergeLatentDngs,
      outputJpegPath: outputPhotoPath,
      mode: mode,
      recordedMode: mode,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      stockId: stockId,
      stockPreset: stockPreset,
      finishing: matchedFinishing,
      captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
      snapshottedOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      autoLoadedRollNumber: autoLoadedRollNumber,
      previewScopes: previewScopes,
      negativePath: effectiveNegativePath,
      rawNegativePathForLatent: path,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
      onHardwareCaptured: onHardwareCaptured,
      onQueueHandoffCompleted: onQueueHandoffCompleted,
      buildSummary: (developedFile) {
        final metadata = developedFile.manifest.rawMetadata;
        return FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
          autoLoadedRollNumber,
          'Developed 16-bit Hardware RAW DNG (${payload.deviceMake} ${payload.deviceModel}, ${metadata?.cfaPattern ?? "RAW"}) in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
        );
      },
    );
  }

  (FilmRecipe, FilmRecipe) _applyExposureMatchToRecipes({
    required double matchEv,
    required double contrastMatchDelta,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
  }) {
    if (matchEv == 0.0 && contrastMatchDelta == 0.0) {
      return (effectiveRecipe, baseRecipe);
    }
    return (
      effectiveRecipe.copyWith(
        exposureCompensation: effectiveRecipe.exposureCompensation + matchEv,
        contrast: effectiveRecipe.contrast + contrastMatchDelta,
      ),
      baseRecipe.copyWith(
        exposureCompensation: baseRecipe.exposureCompensation + matchEv,
        contrast: baseRecipe.contrast + contrastMatchDelta,
      ),
    );
  }

  CaptureFinishing _withPreviewExposureMatch({
    required CaptureFinishing finishing,
    required FrameScopes? previewScopes,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required bool isAutoExposure,
  }) {
    if (!isAutoExposure || previewScopes == null) {
      return finishing;
    }
    final double? targetLumaStdIre =
        RustLib.instance.initialized && previewScopes.lumaHistogram.isNotEmpty
        ? computeHistogramLumaStdIre(lumaHistogram: previewScopes.lumaHistogram)
        : null;
    return CaptureFinishing(
      framing: finishing.framing,
      orientation: finishing.orientation,
      output: finishing.output,
      gps: finishing.gps,
      previewExposureMatch: PreviewExposureMatch(
        targetMeanLumaIre: previewScopes.meanLumaIre,
        previewRecipeOffsetEv:
            baseRecipe.exposureCompensation -
            effectiveRecipe.exposureCompensation,
        targetLumaStdIre: targetLumaStdIre,
      ),
    );
  }

  static bool _isTiffHeader(Uint8List bytes) {
    if (FilmicBridgeService.isInitialized) {
      return FilmicRecipeIoService.isTiffOrDngContainerBytes(bytes);
    }
    if (bytes.length < 4) {
      return false;
    }
    final prefix = bytes.sublist(0, 4);
    return listEquals(prefix, AppConstants.tiffHeaderLittleEndian) ||
        listEquals(prefix, AppConstants.tiffHeaderBigEndian);
  }

  Future<void> _handleInMemoryNegativeRaw16DngCapture({
    required InMemoryNegative negative,
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
  }) async {
    final session = _session;
    final bytes = negative.bytes;
    final isTiff = _isTiffHeader(bytes);
    final photoFormat = _currentState.photoFileFormat;
    final photoQuality = _currentState.photoCompressionQuality;
    final isLatentPass =
        mode == CaptureMode.multiExposure2x &&
        _isHardwareLatentMultiExposurePass;
    final frameNumber = !isLatentPass
        ? (preallocatedFrameNumber ?? _allocateProvisionalFrameNumber())
        : (preallocatedFrameNumber ?? _captureCounter);
    final latentRawBytes = <Uint8List>[
      for (final f in _currentState.multiExposureSession.latentFrames)
        if (f.rawNegativeBytes != null && f.rawNegativeBytes!.isNotEmpty)
          f.rawNegativeBytes!,
    ];
    Future<({DevelopedPhotoResult developed, RawMetadataInfo metadata})>
    developTask() async {
      final output = await _captureWorker.developInMemoryRawOrDngCropped(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: payload.width,
        sensorHeight: payload.height,
        deviceMake: payload.deviceMake,
        deviceModel: payload.deviceModel,
        recipe: effectiveRecipe,
        stockId: stockId,
        cropFactor: snapshottedOptics.cropFactor,
        includeDng:
            mode == CaptureMode.singleRawDng ||
            mode == CaptureMode.photo ||
            mode == CaptureMode.multiExposure2x,
        format: photoFormat.toRust,
        quality: photoQuality,
      );
      if (!isLatentPass &&
          mode == CaptureMode.multiExposure2x &&
          latentRawBytes.isNotEmpty) {
        final merged = await _captureWorker.mergeAndDevelopBurstFrames(
          frames: <Uint8List>[
            ...latentRawBytes,
            output.developed.dngBytes ?? bytes,
          ],
          width: payload.width,
          height: payload.height,
          recipe: effectiveRecipe,
          stockId: stockId,
          cropFactor: snapshottedOptics.cropFactor,
          format: photoFormat.toRust,
          quality: photoQuality,
        );
        return (
          developed: merged.developed,
          metadata: merged.metadata ?? output.metadata,
        );
      }
      return (developed: output.developed, metadata: output.metadata);
    }

    if (isLatentPass) {
      onHardwareCaptured?.call();
      final latentOut = await developTask();
      if (_consumeMultiExposureLatentPassOrClear(
        mode: mode,
        previewBytes: latentOut.developed.previewBmpBytes,
        recipe: effectiveRecipe,
        processingTimeMs: latentOut.developed.processingTimeMs,
        rawNegativeBytes: latentOut.developed.dngBytes ?? bytes,
      )) {
        return;
      }
    }

    final effectiveId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(effectiveId)) {
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    final isMerge =
        mode == CaptureMode.multiExposure2x && latentRawBytes.isNotEmpty;
    final pendingJobId = await _stageInMemoryCaptureIntoPendingJournal(
      frameNumber: frameNumber,
      orderedBlobs: isMerge
          ? <Uint8List>[...latentRawBytes, bytes]
          : <Uint8List>[bytes],
      mergeInputs: isMerge,
      mode: mode,
      recordedMode: mode,
      captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
      stockId: stockId,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      finishing: finishing,
      captureOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
      autoLoadedRollNumber: autoLoadedRollNumber,
      isInMemoryTiff: isTiff,
      sensorWidth: payload.width,
      sensorHeight: payload.height,
    );
    if (!identical(_session, session) || _captureQueue.isDisposed) {
      return;
    }
    final effectiveFrameId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(effectiveFrameId)) {
      await _discardPendingPhotoJob(pendingJobId, frameId: effectiveFrameId);
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveFrameId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    _pendingPhotoJobIdByFrameId[effectiveFrameId] = pendingJobId;
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
      captureOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
    );
    onHardwareCaptured?.call();

    await _runAndCommitQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      pendingPhotoJobId: pendingJobId,
      task: developTask,
      onComplete: (resolved) {
        if (mode == CaptureMode.multiExposure2x) {
          _setState(_currentState.copyWith(clearMultiExposureSession: true));
        }
        return _recordCapture(
          mode: mode,
          stockPreset: stockPreset,
          recipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          shutterInstant: shutterInstant,
          photoFormatOverride: photoFormat,
          preallocatedFrameNumber: frameNumber,
          developed: resolved.developed,
          rawMetadata: resolved.metadata,
          cameraMake: payload.deviceMake,
          cameraModel: payload.deviceModel,
          captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          captureOrientation: snapshottedOrientation,
          cropFactor: snapshottedOptics.cropFactor,
          lensFocalMm: snapshottedOptics.focalMm,
          lensApertureF: snapshottedOptics.apertureF,
          pendingPhotoJobId: pendingJobId,
          summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            autoLoadedRollNumber,
            'Developed 16-bit Hardware RAW DNG (${payload.deviceMake} ${payload.deviceModel}, ${resolved.metadata.cfaPattern}) in ${resolved.developed.processingTimeMs.toStringAsFixed(1)} ms',
          ),
        );
      },
    );
  }

  Future<void> _handleInMemoryBayerBurst16Capture({
    required List<Uint8List> inMemoryFrames,
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
  }) async {
    final session = _session;
    final photoFormat = _currentState.photoFileFormat;
    final photoQuality = _currentState.photoCompressionQuality;
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final effectiveId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(effectiveId)) {
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    final pendingJobId = await _stageInMemoryCaptureIntoPendingJournal(
      frameNumber: frameNumber,
      orderedBlobs: inMemoryFrames,
      mergeInputs: true,
      mode: mode,
      recordedMode: mode,
      captureTier: HardwareCameraCaptureTier.hardwareBayerBurst16,
      stockId: stockId,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      finishing: finishing,
      captureOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
      autoLoadedRollNumber: autoLoadedRollNumber,
      isInMemoryTiff: _isTiffHeader(inMemoryFrames.first),
      sensorWidth: payload.width,
      sensorHeight: payload.height,
    );
    if (!identical(_session, session) || _captureQueue.isDisposed) {
      return;
    }
    final effectiveFrameId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(effectiveFrameId)) {
      await _discardPendingPhotoJob(pendingJobId, frameId: effectiveFrameId);
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveFrameId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    _pendingPhotoJobIdByFrameId[effectiveFrameId] = pendingJobId;
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      captureTier: HardwareCameraCaptureTier.hardwareBayerBurst16,
      captureOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
    );
    onHardwareCaptured?.call();
    await _runAndCommitQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      pendingPhotoJobId: pendingJobId,
      task: () => _captureWorker.mergeAndDevelopBurstFrames(
        frames: inMemoryFrames,
        width: payload.width,
        height: payload.height,
        recipe: effectiveRecipe,
        stockId: stockId,
        cropFactor: snapshottedOptics.cropFactor,
        format: photoFormat.toRust,
        quality: photoQuality,
      ),
      onComplete: (mergedOutput) => _recordCapture(
        mode: mode,
        stockPreset: stockPreset,
        recipe: effectiveRecipe,
        baseRecipe: baseRecipe,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        developed: mergedOutput.developed,
        rawMetadata: mergedOutput.metadata,
        cameraMake: payload.deviceMake,
        cameraModel: payload.deviceModel,
        captureTier: HardwareCameraCaptureTier.hardwareBayerBurst16,
        captureOrientation: snapshottedOrientation,
        cropFactor: snapshottedOptics.cropFactor,
        lensFocalMm: snapshottedOptics.focalMm,
        lensApertureF: snapshottedOptics.apertureF,
        pendingPhotoJobId: pendingJobId,
        summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
          autoLoadedRollNumber,
          'Stacked & merged ${inMemoryFrames.length}× 16-bit Hardware RAW (${payload.deviceMake} ${payload.deviceModel}) in ${mergedOutput.developed.processingTimeMs.toStringAsFixed(1)} ms',
        ),
      ),
    );
  }
}
