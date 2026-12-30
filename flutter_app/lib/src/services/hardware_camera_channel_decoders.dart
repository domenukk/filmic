part of 'hardware_camera_channel.dart';

/// Parses a [HardwareCameraMethod.onHardwareShutterEvent] callback argument payload.
HardwareShutterEvent? decodeHardwareShutterEvent(Object? raw) {
  if (raw is String) {
    final action = HardwareShutterAction.fromWire(raw);
    return action == null ? null : HardwareShutterEvent(action: action);
  }
  if (raw is Map<Object?, Object?>) {
    final actionWire = raw[HardwareCameraArg.shutterAction];
    if (actionWire is! String) {
      return null;
    }
    final action = HardwareShutterAction.fromWire(actionWire);
    if (action == null) {
      return null;
    }
    final double? value = switch (action) {
      HardwareShutterAction.zoomChanged =>
        (raw[HardwareCameraArg.zoomFactor] as num?)?.toDouble(),
      HardwareShutterAction.exposureBiasChanged =>
        (raw[HardwareCameraArg.evStops] as num?)?.toDouble(),
      HardwareShutterAction.filmStockSelected =>
        (raw[HardwareCameraArg.filmStockIndex] as num?)?.toDouble(),
      HardwareShutterAction.triggerShutter ||
      HardwareShutterAction.halfPressFocus ||
      HardwareShutterAction.cancelHalfPress => null,
    };
    return HardwareShutterEvent(action: action, value: value);
  }
  return null;
}

/// Parses a [HardwareCameraMethod.developVideoClip] result (`S7` & `S7b`).
DevelopedVideoClip decodeDevelopedVideoClip(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.developVideoClip.wire);
  final videoFilePath = reader.requireString(HardwareCameraKey.videoFilePath);
  if (videoFilePath.isEmpty) {
    throw const HardwareCameraProtocolException(
      'developVideoClip: videoFilePath must not be empty',
    );
  }
  final rawPoster = map[HardwareCameraKey.posterBmpBytes];
  final posterBmpBytes = rawPoster is Uint8List && rawPoster.isNotEmpty
      ? rawPoster
      : null;
  return DevelopedVideoClip(
    videoFilePath: videoFilePath,
    frames:
        reader.optionalNonNegativeInt(HardwareCameraKey.developedFrames) ?? 0,
    elapsed: Duration(
      milliseconds:
          reader.optionalNonNegativeInt(HardwareCameraKey.developElapsedMs) ??
          0,
    ),
    posterBmpBytes: posterBmpBytes,
  );
}

/// Parses a [HardwareCameraMethod.stopVideoRecording] or
/// [HardwareCameraMethod.developLogVideoClip] result (`S7` & `S7b`).
RecordedVideoClip decodeRecordedVideoClip(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.stopVideoRecording.wire);
  final videoFilePath = reader.requireString(HardwareCameraKey.videoFilePath);
  if (videoFilePath.isEmpty) {
    throw const HardwareCameraProtocolException(
      'stopVideoRecording: videoFilePath must not be empty',
    );
  }
  final width = reader.requirePositiveInt(HardwareCameraKey.width);
  final height = reader.requirePositiveInt(HardwareCameraKey.height);
  final fps = reader.requirePositiveInt(HardwareCameraKey.fps);
  final durationMs =
      reader.optionalNonNegativeInt(HardwareCameraKey.durationMs) ?? 0;
  final droppedFrames =
      reader.optionalNonNegativeInt(HardwareCameraKey.droppedFrames) ?? 0;
  final orientationDegrees =
      reader.optionalInt(HardwareCameraKey.orientationDegrees) ?? 0;
  final is10BitLog = reader.optionalBool(HardwareCameraKey.is10BitLog) ?? false;
  final logSourceWire = reader.optionalString(HardwareCameraKey.logSource);
  final logSource = logSourceWire == null
      ? HardwareLogSource.none
      : HardwareLogSource.fromWire(logSourceWire);
  if (is10BitLog && logSource == HardwareLogSource.none) {
    throw const HardwareCameraProtocolException(
      'stopVideoRecording: 10-bit Log clip must report a valid logSource',
    );
  }
  final xmpSidecarPath = reader.optionalString(
    HardwareCameraKey.xmpSidecarPath,
  );
  final rawPoster = map[HardwareCameraKey.posterBmpBytes];
  // No poster from the plugin stays empty: the controller then uses the last
  // viewfinder frame, and the UI its placeholder — never a fake black frame.
  final posterBmpBytes = rawPoster is Uint8List && rawPoster.isNotEmpty
      ? rawPoster
      : Uint8List(0);
  final rawColr = map[HardwareCameraKey.mp4ColrBoxBytes];
  final mp4ColrBoxBytes = rawColr is Uint8List
      ? rawColr
      : (is10BitLog ? buildMp4ColrBox10Bit(logSource) : null);

  return RecordedVideoClip(
    videoFilePath: videoFilePath,
    xmpSidecarPath: xmpSidecarPath,
    posterBmpBytes: posterBmpBytes,
    width: width,
    height: height,
    fps: fps,
    durationMs: durationMs,
    droppedFrames: droppedFrames,
    orientationDegrees: orientationDegrees,
    is10BitLog: is10BitLog,
    logSource: logSource,
    mp4ColrBoxBytes: mp4ColrBoxBytes,
  );
}

/// Parses a [HardwareCameraMethod.benchmarkVideoModes] result (`S7`).
List<VideoModeOption> decodeVideoBenchmarkModes(Object? raw) {
  final List<Object?> entries;
  if (raw is List<Object?>) {
    entries = raw;
  } else if (raw is Map<Object?, Object?>) {
    final reader = _MapReader(
      raw,
      HardwareCameraMethod.benchmarkVideoModes.wire,
    );
    entries = reader.requireList(HardwareCameraKey.modes);
  } else {
    throw HardwareCameraProtocolException(
      '${HardwareCameraMethod.benchmarkVideoModes.wire}: expected List or Map, got ${raw.runtimeType}',
    );
  }
  return entries.map(_decodeVideoModeOption).toList(growable: false);
}

VideoModeOption _decodeVideoModeOption(Object? entry) {
  final reader = _MapReader.fromEntry(
    entry,
    HardwareCameraMethod.benchmarkVideoModes.wire,
  );
  final width = reader.requirePositiveInt(HardwareCameraKey.width);
  final height = reader.requirePositiveInt(HardwareCameraKey.height);
  final fpsValue = reader.requirePositiveInt(HardwareCameraKey.fps);
  final measuredFrameMs =
      reader.optionalDouble(HardwareCameraKey.measuredFrameMs) ?? 0.0;
  final droppedFrames =
      reader.optionalNonNegativeInt(HardwareCameraKey.droppedFrames) ?? 0;
  final fpsPreset = VideoFrameRate.fromFps(fpsValue);
  final isSustainable =
      reader.optionalBool(HardwareCameraKey.isSustainable) ??
      (measuredFrameMs <= fpsPreset.frameBudgetMs && droppedFrames == 0);
  return VideoModeOption(
    resolution: VideoResolutionPreset.fromDimensions(width, height),
    fps: fpsPreset,
    isSustainable: isSustainable,
    measuredFrameMs: measuredFrameMs,
    droppedFrames: droppedFrames,
  );
}

List<PhysicalCameraSpec> _decodePhysicalCameras(List<Object?>? raw) {
  if (raw == null) {
    return const <PhysicalCameraSpec>[];
  }
  return raw.map(_decodePhysicalCameraSpec).toList(growable: false);
}

/// Parses a [HardwareCameraMethod.probeCapabilities] result.
HardwareCameraCapabilities decodeCapabilities(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.probeCapabilities.wire);
  if (!reader.requireBool(HardwareCameraKey.hasCameraHardware)) {
    return HardwareCameraCapabilities.noHardware(
      reason: reader.requireString(HardwareCameraKey.fallbackReason),
    );
  }
  final physicalCameras = _decodePhysicalCameras(
    reader.optionalList(HardwareCameraKey.physicalCameras),
  );
  final focusCalibration = _decodeFocusCalibration(reader);
  final logSource = _decodeSupportedLogSource(reader);
  final evRange = _decodeOptionalEvRange(reader);
  final exposureTimeRange = _decodeOptionalExposureTimeRange(reader);
  final isoRange = _decodeOptionalIsoRange(reader);

  return HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: reader.requireBool(HardwareCameraKey.supportsRawSensor),
    deviceMake: reader.requireString(HardwareCameraKey.deviceMake),
    deviceModel: reader.requireString(HardwareCameraKey.deviceModel),
    cfaPattern: reader.requireString(HardwareCameraKey.cfaPattern),
    sensorWidth: reader.requirePositiveInt(HardwareCameraKey.sensorWidth),
    sensorHeight: reader.requirePositiveInt(HardwareCameraKey.sensorHeight),
    maxSensorWidth:
        reader.optionalPositiveInt(HardwareCameraKey.maxSensorWidth) ?? 0,
    maxSensorHeight:
        reader.optionalPositiveInt(HardwareCameraKey.maxSensorHeight) ?? 0,
    lensFacing: CameraLensFacing.fromWire(
      reader.requireString(HardwareCameraKey.lensFacing),
    ),
    sensorOrientation: SensorMountOrientation.fromDegrees(
      reader.requireInt(HardwareCameraKey.sensorOrientationDegrees),
    ),
    rawResolutionMode: RawResolutionMode.fromWire(
      reader.requireString(HardwareCameraKey.rawResolutionMode),
    ),
    cameraId: reader.optionalString(HardwareCameraKey.cameraId),
    activePhysicalCameraId: reader.optionalString(
      HardwareCameraKey.activePhysicalCameraId,
    ),
    apertureFNumber: _optionalPositiveDouble(
      reader,
      HardwareCameraKey.apertureFNumber,
    ),
    fallbackReason: reader.optionalString(HardwareCameraKey.fallbackReason),
    physicalCameras: physicalCameras,
    supportsFocusRegions:
        reader.optionalBool(HardwareCameraKey.supportsFocusRegions) ?? false,
    supportsExposureRegions:
        reader.optionalBool(HardwareCameraKey.supportsExposureRegions) ?? false,
    supportsAeLock:
        reader.optionalBool(HardwareCameraKey.supportsAeLock) ?? false,
    supportsAfLock:
        reader.optionalBool(HardwareCameraKey.supportsAfLock) ?? false,
    supportsManualFocus:
        reader.optionalBool(HardwareCameraKey.supportsManualFocus) ?? false,
    supportsFaceDetection:
        reader.optionalBool(HardwareCameraKey.supportsFaceDetection) ?? false,
    focusDistanceCalibration: focusCalibration,
    minFocusDistanceDiopters:
        reader.optionalDouble(HardwareCameraKey.minFocusDistanceDiopters) ??
        0.0,
    exposureCompensationRangeStops: evRange,
    exposureTimeRangeNs: exposureTimeRange,
    isoRange: isoRange,
    supportedLogSource: logSource,
    supports10BitHdrEncode:
        reader.optionalBool(HardwareCameraKey.supports10BitHdrEncode) ?? false,
    supportsVariableAperture:
        reader.optionalBool(HardwareCameraKey.supportsVariableAperture) ??
        false,
    supportsFlash:
        reader.optionalBool(HardwareCameraKey.supportsFlash) ?? false,
    supportsTorch:
        reader.optionalBool(HardwareCameraKey.supportsTorch) ?? false,
    supportsVariableTorchStrength:
        reader.optionalBool(HardwareCameraKey.supportsVariableTorchStrength) ??
        false,
    supportsCameraFlip: reader.optionalBool(
      HardwareCameraKey.supportsCameraFlip,
    ),
    supportsCameraSwitchWhileRecording:
        reader.optionalBool(
          HardwareCameraKey.supportsCameraSwitchWhileRecording,
        ) ??
        false,
    supportsStillCaptureWhileRecording:
        reader.optionalBool(
          HardwareCameraKey.supportsStillCaptureWhileRecording,
        ) ??
        false,
    maxVideoFps:
        reader.optionalNonNegativeInt(HardwareCameraKey.maxVideoFps) ?? 0,
    supportsOpticalStabilization:
        reader.optionalBool(HardwareCameraKey.supportsOpticalStabilization) ??
        false,
    supportsVideoStabilization:
        reader.optionalBool(HardwareCameraKey.supportsVideoStabilization) ??
        false,
  );
}

FocusScaleCalibration _decodeFocusCalibration(_MapReader reader) {
  final wire = reader.optionalString(
    HardwareCameraKey.focusDistanceCalibration,
  );
  return wire == null
      ? FocusScaleCalibration.uncalibrated
      : FocusScaleCalibration.fromWire(wire);
}

HardwareLogSource _decodeSupportedLogSource(_MapReader reader) {
  final wire = reader.optionalString(HardwareCameraKey.supportedLogSource);
  return wire == null
      ? HardwareLogSource.none
      : HardwareLogSource.fromWire(wire);
}

ExposureCompensationRange _decodeOptionalEvRange(_MapReader reader) {
  final map = reader.optionalMap(
    HardwareCameraKey.exposureCompensationRangeStops,
  );
  return map == null
      ? ExposureCompensationRange.zero
      : _decodeExposureCompensationRange(map);
}

ExposureTimeRange _decodeOptionalExposureTimeRange(_MapReader reader) {
  final map = reader.optionalMap(HardwareCameraKey.exposureTimeRangeNs);
  return map == null ? ExposureTimeRange.zero : _decodeExposureTimeRange(map);
}

IsoRange _decodeOptionalIsoRange(_MapReader reader) {
  final map = reader.optionalMap(HardwareCameraKey.isoRange);
  return map == null ? IsoRange.zero : _decodeIsoRange(map);
}

PhysicalCameraSpec _decodePhysicalCameraSpec(Object? entry) {
  final reader = _MapReader.fromEntry(entry, HardwareCameraKey.physicalCameras);
  return PhysicalCameraSpec(
    cameraId: reader.requireString(HardwareCameraKey.cameraId),
    lensFacing: CameraLensFacing.fromWire(
      reader.requireString(HardwareCameraKey.lensFacing),
    ),
    focalLengthMm: reader.requireDouble(HardwareCameraKey.focalLengthMm),
    sensorWidthMm: reader.requireDouble(HardwareCameraKey.sensorWidthMm),
    sensorHeightMm: reader.requireDouble(HardwareCameraKey.sensorHeightMm),
    pixelWidth: reader.requirePositiveInt(HardwareCameraKey.pixelWidth),
    pixelHeight: reader.requirePositiveInt(HardwareCameraKey.pixelHeight),
    equivalentFocalMm: reader.requireDouble(
      HardwareCameraKey.equivalentFocalMm,
    ),
    hasCalibratedFocalLength:
        reader.optionalBool(HardwareCameraKey.hasCalibratedFocalLength) ?? true,
    apertureFNumber: reader.optionalDouble(HardwareCameraKey.apertureFNumber),
    minFocusDistanceDiopters: reader.optionalDouble(
      HardwareCameraKey.minFocusDistanceDiopters,
    ),
  );
}

ExposureCompensationRange _decodeExposureCompensationRange(
  Map<Object?, Object?> map,
) {
  final reader = _MapReader(
    map,
    HardwareCameraKey.exposureCompensationRangeStops,
  );
  return ExposureCompensationRange(
    minEv: reader.requireDouble(HardwareCameraKey.minEv),
    maxEv: reader.requireDouble(HardwareCameraKey.maxEv),
    stepEv: reader.requireDouble(HardwareCameraKey.stepEv),
  );
}

ExposureTimeRange _decodeExposureTimeRange(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraKey.exposureTimeRangeNs);
  return ExposureTimeRange(
    minNs: reader.requireInt(HardwareCameraKey.minNs),
    maxNs: reader.requireInt(HardwareCameraKey.maxNs),
  );
}

IsoRange _decodeIsoRange(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraKey.isoRange);
  return IsoRange(
    minIso: reader.requireInt(HardwareCameraKey.minIso),
    maxIso: reader.requireInt(HardwareCameraKey.maxIso),
  );
}

/// Parses a [HardwareCameraMethod.startLiveStream] result (`S1`).
///
/// Accepts a texture-state map (`{started, previewTextureId, previewRenderMode}`),
/// a direct integer texture ID, or a boolean (headless / legacy frame stream).
LiveStreamState decodeLiveStreamResult(Object? raw) {
  if (raw is Map<Object?, Object?>) {
    final reader = _MapReader(raw, HardwareCameraMethod.startLiveStream.wire);
    final textureId = reader.optionalInt(HardwareCameraKey.previewTextureId);
    final rawTexW = reader.optionalInt(HardwareCameraKey.previewTextureWidth);
    final rawTexH = reader.optionalInt(HardwareCameraKey.previewTextureHeight);
    final hasValidTexDims =
        rawTexW != null && rawTexW > 0 && rawTexH != null && rawTexH > 0;
    final started = reader.optionalBool(HardwareCameraKey.started) ?? true;
    final modeWire = reader.optionalString(HardwareCameraKey.previewRenderMode);
    final renderMode = modeWire != null
        ? PreviewRenderMode.fromWire(modeWire)
        : (textureId != null
              ? PreviewRenderMode.flutterTexture
              : PreviewRenderMode.engineFrameStream);
    return LiveStreamState(
      started: started,
      previewRenderMode: renderMode,
      previewTextureId: textureId,
      previewTextureWidth: hasValidTexDims ? rawTexW : null,
      previewTextureHeight: hasValidTexDims ? rawTexH : null,
    );
  }
  if (raw is int) {
    return LiveStreamState(
      started: true,
      previewRenderMode: PreviewRenderMode.flutterTexture,
      previewTextureId: raw,
    );
  }
  if (raw is bool) {
    return LiveStreamState(
      started: raw,
      previewRenderMode: PreviewRenderMode.engineFrameStream,
    );
  }
  throw HardwareCameraProtocolException(
    '${HardwareCameraMethod.startLiveStream.wire}: expected Map, int, or bool, got ${raw.runtimeType}',
  );
}

double? _optionalPositiveDouble(_MapReader reader, String key) {
  final value = reader.optionalDouble(key);
  if (value == null || !value.isFinite || value <= 0.0) {
    return null;
  }
  return value;
}

/// Parses a [HardwareCameraMethod.captureStillPhoto] or
/// [HardwareCameraMethod.releaseShutterFromZslRing] result and validates
/// that the negatives match the reported tier.
HardwareCameraPhotoPayload decodePhotoPayload(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.captureStillPhoto.wire);
  final tier = HardwareCameraCaptureTier.fromWire(
    reader.requireString(HardwareCameraKey.tier),
  );
  final negatives = reader
      .requireList(HardwareCameraKey.negatives)
      .map(_decodeFileNegative)
      .toList(growable: false);
  _validateNegativesForTier(tier, negatives);
  return HardwareCameraPhotoPayload(
    tier: tier,
    width: reader.requirePositiveInt(HardwareCameraKey.width),
    height: reader.requirePositiveInt(HardwareCameraKey.height),
    deviceMake: reader.requireString(HardwareCameraKey.deviceMake),
    deviceModel: reader.requireString(HardwareCameraKey.deviceModel),
    negatives: negatives,
    sensorOrientation: SensorMountOrientation.fromDegrees(
      reader.requireInt(HardwareCameraKey.sensorOrientationDegrees),
    ),
    lensFacing: CameraLensFacing.fromWire(
      reader.requireString(HardwareCameraKey.lensFacing),
    ),
    cameraId: reader.optionalString(HardwareCameraKey.cameraId),
    activePhysicalCameraId: reader.optionalString(
      HardwareCameraKey.activePhysicalCameraId,
    ),
    apertureFNumber: _optionalPositiveDouble(
      reader,
      HardwareCameraKey.apertureFNumber,
    ),
    fallbackReason: reader.optionalString(HardwareCameraKey.fallbackReason),
    exposureLatencyMs:
        reader.optionalNonNegativeInt(HardwareCameraKey.exposureLatencyMs) ?? 0,
    displayRotationDegrees: reader.optionalNonNegativeInt(
      HardwareCameraKey.displayRotationDegrees,
    ),
  );
}

/// Parses a [HardwareCameraMethod.pollPreviewFrame] result.
CapturedRgbCameraFrame decodePreviewFrame(Map<Object?, Object?> map) {
  final reader = _MapReader(map, HardwareCameraMethod.pollPreviewFrame.wire);
  return CapturedRgbCameraFrame(
    width: reader.requirePositiveInt(HardwareCameraKey.width),
    height: reader.requirePositiveInt(HardwareCameraKey.height),
    rgbBytes: reader.requireBytes(HardwareCameraKey.rgbBytes),
    cropFactor: reader.optionalDouble(HardwareCameraKey.cropFactor) ?? 1.0,
    cameraId: reader.optionalString(HardwareCameraKey.cameraId),
    activePhysicalCameraId: reader.optionalString(
      HardwareCameraKey.activePhysicalCameraId,
    ),
    apertureFNumber: _optionalPositiveDouble(
      reader,
      HardwareCameraKey.apertureFNumber,
    ),
    afSceneChanged:
        reader.optionalBool(HardwareCameraKey.afSceneChanged) ?? false,
    detectedFaces: _decodeHardwareFaces(
      reader.optionalList(HardwareCameraKey.detectedFaces),
    ),
    sensorExposureTimeNs: reader.optionalPositiveInt(
      HardwareCameraArg.exposureTimeNs,
    ),
    sensorIso: reader.optionalPositiveInt(HardwareCameraArg.iso),
    aeExposureTargetOffsetEv: reader.optionalDouble(
      HardwareCameraKey.aeExposureTargetOffsetEv,
    ),
    isAdjustingExposure:
        reader.optionalBool(HardwareCameraKey.isAdjustingExposure) ?? false,
    sensorExposureShortfallEv:
        reader.optionalDouble(HardwareCameraKey.exposureShortfallEv) ?? 0.0,
    sensorFocusDistanceDiopters: reader.optionalDouble(
      HardwareCameraArg.focusDioptersOrNorm,
    ),
    hardwareAfState: HardwareAfState.fromWire(
      reader.optionalString(HardwareCameraKey.afState),
    ),
    audioRmsLinear: reader.optionalDouble(HardwareCameraKey.audioRmsLinear),
    audioPeakLinear: reader.optionalDouble(HardwareCameraKey.audioPeakLinear),
    qrDetectionJson: reader.optionalString(HardwareCameraKey.qrDetectionJson),
  );
}

List<HardwareFaceRect> _decodeHardwareFaces(List<Object?>? raw) {
  if (raw == null || raw.isEmpty) {
    return const <HardwareFaceRect>[];
  }
  final faces = <HardwareFaceRect>[];
  for (final entry in raw) {
    if (entry is Map<Object?, Object?>) {
      final reader = _MapReader(entry, HardwareCameraKey.detectedFaces);
      faces.add(
        HardwareFaceRect(
          centerXNorm:
              reader.optionalDouble(HardwareCameraKey.centerXNorm) ?? 0.5,
          centerYNorm:
              reader.optionalDouble(HardwareCameraKey.centerYNorm) ?? 0.5,
          widthNorm: reader.optionalDouble(HardwareCameraKey.widthNorm) ?? 0.24,
          heightNorm:
              reader.optionalDouble(HardwareCameraKey.heightNorm) ?? 0.30,
          confidence:
              reader.optionalDouble(HardwareCameraKey.confidence) ?? 0.75,
        ),
      );
    }
  }
  return faces;
}

/// Parses one event of the [HardwareCameraChannelName.orientation] stream.
GravityVector decodeGravityEvent(Object? event) {
  final reader = _MapReader.fromEntry(
    event,
    HardwareCameraChannelName.orientation,
  );
  return GravityVector(
    x: reader.requireDouble(HardwareCameraKey.gravityX),
    y: reader.requireDouble(HardwareCameraKey.gravityY),
    z: reader.requireDouble(HardwareCameraKey.gravityZ),
    source: GravitySourceWireX.parseGravitySourceWire(
      reader.requireString(HardwareCameraKey.gravitySource),
    ),
  );
}

/// Parses one event of [HardwareCameraChannelName.orientation] including the
/// optional `displayRotationDegrees` (`0`/`90`/`180`/`270` CCW) when present.
///
/// Backwards-compatible with payloads containing only `(x, y, z, source)`.
GravityOrientationSample decodeGravityOrientationSample(Object? event) {
  final reader = _MapReader.fromEntry(
    event,
    HardwareCameraChannelName.orientation,
  );
  final gravity = GravityVector(
    x: reader.requireDouble(HardwareCameraKey.gravityX),
    y: reader.requireDouble(HardwareCameraKey.gravityY),
    z: reader.requireDouble(HardwareCameraKey.gravityZ),
    source: GravitySourceWireX.parseGravitySourceWire(
      reader.requireString(HardwareCameraKey.gravitySource),
    ),
  );
  final displayRotationDegrees = reader.optionalNonNegativeInt(
    HardwareCameraKey.displayRotationDegrees,
  );
  return GravityOrientationSample(
    gravity: gravity,
    displayRotationDegrees: displayRotationDegrees,
  );
}

/// Transforms raw platform-channel orientation events into typed [GravityVector]s.
Stream<GravityVector> transformNativeGravityStream(Stream<Object?> rawEvents) =>
    rawEvents.transform(
      StreamTransformer<Object?, GravityVector>.fromHandlers(
        handleData: (event, sink) {
          try {
            sink.add(decodeGravityEvent(event));
          } on Object catch (err, stack) {
            sink.addError(err, stack);
          }
        },
        handleError: (error, stack, sink) {
          sink.addError(
            error is PlatformException
                ? GravitySensorException('${error.code}: ${error.message}')
                : error,
            stack,
          );
        },
      ),
    );

/// Extracts optional live recording metadata from a native
/// [HardwareCameraMethod.startVideoRecording] response map, returning `null`
/// when `videoFilePath` was omitted (e.g. legacy mock handlers returning `true`).
StartedVideoRecordingInfo? decodeStartedVideoRecordingInfo(
  Map<Object?, Object?> map, {
  required VideoRecordingRequest fallbackRequest,
}) {
  final reader = _MapReader(map, HardwareCameraMethod.startVideoRecording.wire);
  final videoFilePath = reader
      .optionalString(HardwareCameraKey.videoFilePath)
      ?.trim();
  if (videoFilePath == null || videoFilePath.isEmpty) {
    return null;
  }
  final xmpRaw = reader
      .optionalString(HardwareCameraKey.xmpSidecarPath)
      ?.trim();
  final width =
      reader.optionalPositiveInt(HardwareCameraKey.width) ??
      fallbackRequest.width;
  final height =
      reader.optionalPositiveInt(HardwareCameraKey.height) ??
      fallbackRequest.height;
  final fps =
      reader.optionalPositiveInt(HardwareCameraKey.fps) ??
      fallbackRequest.fpsValue;
  final orientationDegrees =
      reader.optionalInt(HardwareCameraKey.orientationDegrees) ??
      fallbackRequest.orientationDegrees;
  final is10BitLog =
      reader.optionalBool(HardwareCameraKey.is10BitLog) ??
      fallbackRequest.record10BitLog;
  final logSourceWire = reader.optionalString(HardwareCameraKey.logSource);
  final logSource = logSourceWire != null
      ? HardwareLogSource.fromWire(logSourceWire)
      : (is10BitLog ? fallbackRequest.logSource : HardwareLogSource.none);
  return StartedVideoRecordingInfo(
    videoFilePath: videoFilePath,
    xmpSidecarPath: (xmpRaw != null && xmpRaw.isNotEmpty) ? xmpRaw : null,
    width: width,
    height: height,
    fps: fps,
    orientationDegrees: orientationDegrees,
    is10BitLog: is10BitLog,
    logSource: is10BitLog ? logSource : HardwareLogSource.none,
  );
}

/// Decodes a native [HardwareCameraMethod.inspectVideoClip] result map.
RecoveredVideoClipInspection decodeRecoveredVideoClipInspection(
  Map<Object?, Object?> map,
) {
  final reader = _MapReader(map, HardwareCameraMethod.inspectVideoClip.wire);
  if (reader.optionalBool(HardwareCameraKey.valid) != true) {
    return RecoveredVideoClipInspection.invalid();
  }
  final width = reader.optionalPositiveInt(HardwareCameraKey.width) ?? 0;
  final height = reader.optionalPositiveInt(HardwareCameraKey.height) ?? 0;
  final fps = reader.optionalPositiveInt(HardwareCameraKey.fps) ?? 0;
  final durationMs =
      reader.optionalPositiveInt(HardwareCameraKey.durationMs) ?? 0;
  if (width <= 0 || height <= 0 || fps <= 0 || durationMs <= 0) {
    return RecoveredVideoClipInspection.invalid();
  }
  final orientationDegrees =
      reader.optionalInt(HardwareCameraKey.orientationDegrees) ?? 0;
  final rawPoster = map[HardwareCameraKey.posterBmpBytes];
  final posterBmpBytes = rawPoster is Uint8List && rawPoster.isNotEmpty
      ? rawPoster
      : Uint8List(0);
  final rawIs10BitLog =
      reader.optionalBool(HardwareCameraKey.is10BitLog) ?? false;
  final rawLogSourceWire = reader.optionalString(HardwareCameraKey.logSource);
  final decodedLogSource = rawLogSourceWire != null
      ? HardwareLogSource.fromWire(rawLogSourceWire)
      : HardwareLogSource.none;
  final effectiveIs10BitLog =
      rawIs10BitLog || decodedLogSource != HardwareLogSource.none;
  final effectiveLogSource = effectiveIs10BitLog
      ? (decodedLogSource != HardwareLogSource.none
            ? decodedLogSource
            : HardwareLogSource.hlg10)
      : HardwareLogSource.none;
  return RecoveredVideoClipInspection(
    valid: true,
    width: width,
    height: height,
    fps: fps,
    durationMs: durationMs,
    orientationDegrees: orientationDegrees,
    posterBmpBytes: posterBmpBytes,
    is10BitLog: effectiveIs10BitLog,
    logSource: effectiveLogSource,
  );
}

/// Transforms raw platform-channel orientation events into typed
/// [GravityOrientationSample]s (carrying both gravity and optional display rotation).
Stream<GravityOrientationSample> transformNativeOrientationStream(
  Stream<Object?> rawEvents,
) => rawEvents.transform(
  StreamTransformer<Object?, GravityOrientationSample>.fromHandlers(
    handleData: (event, sink) {
      try {
        sink.add(decodeGravityOrientationSample(event));
      } on Object catch (err, stack) {
        sink.addError(err, stack);
      }
    },
    handleError: (error, stack, sink) {
      sink.addError(
        error is PlatformException
            ? GravitySensorException('${error.code}: ${error.message}')
            : error,
        stack,
      );
    },
  ),
);

FileNegative _decodeFileNegative(Object? entry) {
  final reader = _MapReader.fromEntry(entry, HardwareCameraKey.negatives);
  final path = reader.requireString(HardwareCameraKey.path);
  if (path.isEmpty) {
    throw const HardwareCameraProtocolException(
      '${HardwareCameraKey.negatives}: empty negative path',
    );
  }
  return FileNegative(
    path: path,
    kind: NegativeKind.fromWire(reader.requireString(HardwareCameraKey.kind)),
  );
}

/// A burst/bracket merges at least two frames.
const int _minimumBurstFrames = 2;

void _validateNegativesForTier(
  HardwareCameraCaptureTier tier,
  List<CapturedNegative> negatives,
) {
  final expectedKind = switch (tier) {
    HardwareCameraCaptureTier.hardwareRaw16Dng => NegativeKind.dng,
    HardwareCameraCaptureTier.hardwareBayerBurst16 => NegativeKind.dng,
    HardwareCameraCaptureTier.hardwareJpegFallback => NegativeKind.jpeg,
  };
  final countIsValid = switch (tier) {
    HardwareCameraCaptureTier.hardwareBayerBurst16 =>
      negatives.length >= _minimumBurstFrames,
    HardwareCameraCaptureTier.hardwareRaw16Dng ||
    HardwareCameraCaptureTier.hardwareJpegFallback => negatives.length == 1,
  };
  if (!countIsValid) {
    throw HardwareCameraProtocolException(
      '${tier.wire}: unexpected negative count ${negatives.length}',
    );
  }
  for (final negative in negatives) {
    if (negative.kind != expectedKind) {
      throw HardwareCameraProtocolException(
        '${tier.wire}: expected ${expectedKind.wire} negatives, got ${negative.kind.wire}',
      );
    }
  }
}

/// Strict typed accessors over a platform-channel map; every violation is a
/// [HardwareCameraProtocolException] naming the method and key.
final class _MapReader {
  const _MapReader(this._map, this._context);

  factory _MapReader.fromEntry(Object? entry, String context) {
    if (entry is! Map<Object?, Object?>) {
      throw HardwareCameraProtocolException(
        '$context: expected map entry, got ${entry.runtimeType}',
      );
    }
    return _MapReader(entry, context);
  }

  final Map<Object?, Object?> _map;
  final String _context;

  T _require<T>(String key) {
    final value = _map[key];
    if (value is T) {
      return value;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be $T, got ${value.runtimeType}',
    );
  }

  bool requireBool(String key) => _require<bool>(key);

  String requireString(String key) => _require<String>(key);

  int requireInt(String key) => _require<int>(key);

  int requirePositiveInt(String key) {
    final value = requireInt(key);
    if (value <= 0) {
      throw HardwareCameraProtocolException(
        '$_context: key "$key" must be > 0, got $value',
      );
    }
    return value;
  }

  double requireDouble(String key) => _require<num>(key).toDouble();

  Uint8List requireBytes(String key) => _require<Uint8List>(key);

  List<Object?> requireList(String key) => _require<List<Object?>>(key);

  T? _optional<T>(String key) {
    final value = _map[key];
    if (value == null || value is T) {
      return value as T?;
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be $T or null, got ${value.runtimeType}',
    );
  }

  String? optionalString(String key) => _optional<String>(key);

  bool? optionalBool(String key) => _optional<bool>(key);

  int? optionalInt(String key) => _optional<int>(key);

  int? optionalNonNegativeInt(String key) {
    final value = optionalInt(key);
    if (value != null && value < 0) {
      throw HardwareCameraProtocolException(
        '$_context: key "$key" must be >= 0, got $value',
      );
    }
    return value;
  }

  int? optionalPositiveInt(String key) {
    final value = _map[key];
    if (value == null) {
      return null;
    }
    if (value is num) {
      final asInt = value.toInt();
      return asInt > 0 ? asInt : null;
    }
    return null;
  }

  double? optionalDouble(String key) {
    final value = _map[key];
    if (value == null) {
      return null;
    }
    if (value is num) {
      return value.toDouble();
    }
    throw HardwareCameraProtocolException(
      '$_context: key "$key" must be num or null, got ${value.runtimeType}',
    );
  }

  List<Object?>? optionalList(String key) => _optional<List<Object?>>(key);

  Map<Object?, Object?>? optionalMap(String key) =>
      _optional<Map<Object?, Object?>>(key);
}
