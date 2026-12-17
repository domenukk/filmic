part of 'filmic_capture_worker_io.dart';

sealed class _WorkerJob {
  const _WorkerJob();
}

final class _SyntheticRawDngJob extends _WorkerJob {
  const _SyntheticRawDngJob({
    required this.scene,
    required this.width,
    required this.height,
    required this.iso,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.recipe,
    required this.stockId,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final SyntheticScenePreset scene;
  final int width;
  final int height;
  final int iso;
  final double shutterSpeedS;
  final double focusDistanceM;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _SyntheticFilmJpegJob extends _WorkerJob {
  const _SyntheticFilmJpegJob({
    required this.scene,
    required this.width,
    required this.height,
    required this.iso,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.timeSec,
    required this.recipe,
    required this.stockId,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final SyntheticScenePreset scene;
  final int width;
  final int height;
  final int iso;
  final double shutterSpeedS;
  final double focusDistanceM;
  final double timeSec;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _SyntheticBurstStackJob extends _WorkerJob {
  const _SyntheticBurstStackJob({
    required this.scene,
    required this.width,
    required this.height,
    required this.iso,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.recipe,
    required this.stockId,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final SyntheticScenePreset scene;
  final int width;
  final int height;
  final int iso;
  final double shutterSpeedS;
  final double focusDistanceM;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _SyntheticBracketHdrJob extends _WorkerJob {
  const _SyntheticBracketHdrJob({
    required this.scene,
    required this.width,
    required this.height,
    required this.baseShutterSpeedS,
    required this.focusDistanceM,
    required this.hdrRecipe,
    required this.stockId,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final SyntheticScenePreset scene;
  final int width;
  final int height;
  final double baseShutterSpeedS;
  final double focusDistanceM;
  final FilmRecipe hdrRecipe;
  final FilmStockId? stockId;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _SyntheticMultiExposurePass2Job extends _WorkerJob {
  const _SyntheticMultiExposurePass2Job({
    required this.scene,
    required this.width,
    required this.height,
    required this.pass1Iso,
    required this.pass1ShutterSpeedS,
    required this.pass2Iso,
    required this.pass2ShutterSpeedS,
    required this.focusDistanceM,
    required this.compositeRecipe,
    required this.stockId,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final SyntheticScenePreset scene;
  final int width;
  final int height;
  final int pass1Iso;
  final double pass1ShutterSpeedS;
  final int pass2Iso;
  final double pass2ShutterSpeedS;
  final double focusDistanceM;
  final FilmRecipe compositeRecipe;
  final FilmStockId? stockId;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _MergeBurstFramesJob extends _WorkerJob {
  const _MergeBurstFramesJob({
    required this.frames,
    required this.width,
    required this.height,
    required this.recipe,
    required this.stockId,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final List<Uint8List> frames;
  final int width;
  final int height;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _InMemoryRawOrDngJob extends _WorkerJob {
  const _InMemoryRawOrDngJob({
    required this.bytes,
    required this.isTiff,
    required this.sensorWidth,
    required this.sensorHeight,
    required this.deviceMake,
    required this.deviceModel,
    required this.recipe,
    required this.stockId,
    required this.includeDng,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final Uint8List bytes;
  final bool isTiff;
  final int sensorWidth;
  final int sensorHeight;
  final String deviceMake;
  final String deviceModel;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final bool includeDng;
  final double cropFactor;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _DevelopEncodedPhotoJob extends _WorkerJob {
  const _DevelopEncodedPhotoJob({
    required this.encodedBytes,
    required this.recipe,
    required this.stockId,
    required this.jpegQuality,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
  });

  final Uint8List encodedBytes;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final int jpegQuality;
  final double cropFactor;
  final PhotoDeliveryFormat format;
}

final class _DevelopDngBytesJob extends _WorkerJob {
  const _DevelopDngBytesJob({
    required this.dngBytes,
    required this.recipe,
    required this.stockId,
    required this.jpegQuality,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.format = PhotoDeliveryFormat.jpeg,
  });

  final Uint8List dngBytes;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final int jpegQuality;
  final double cropFactor;
  final PhotoDeliveryFormat format;
}

final class _DevelopImportedPhotoJob extends _WorkerJob {
  const _DevelopImportedPhotoJob({
    required this.bytes,
    required this.isRaw,
    required this.recipe,
    required this.stockId,
    this.format = PhotoDeliveryFormat.jpeg,
    this.quality = AppConstants.defaultJpegQuality,
  });

  final Uint8List bytes;
  final bool isRaw;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _CompositeFramesJob extends _WorkerJob {
  const _CompositeFramesJob({
    required this.frames,
    required this.blendMode,
    required this.autoEv,
    required this.recipe,
    required this.stockId,
    required this.format,
    required this.quality,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
  });

  final List<Uint8List> frames;
  final MultiExposureBlendMode blendMode;
  final bool autoEv;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final PhotoDeliveryFormat format;
  final int quality;
  final double cropFactor;
}

final class _DevelopLiveFrameJob extends _WorkerJob {
  const _DevelopLiveFrameJob({
    required this.rgbBytes,
    required this.width,
    required this.height,
    required this.recipe,
    required this.stockId,
    required this.jpegQuality,
    required this.computeRangefinder,
    required this.prevPeakSharpness,
    required this.prevSharpness,
    required this.dialDeltaM,
    this.afTrackingRequest,
    this.coalesceWithLivePreview = true,
  });

  final Uint8List rgbBytes;
  final int width;
  final int height;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final int jpegQuality;
  final bool computeRangefinder;
  final double prevPeakSharpness;
  final double prevSharpness;
  final double dialDeltaM;
  final AfTrackingRequest? afTrackingRequest;
  final bool coalesceWithLivePreview;
}

final class _RenderSimulatedFrameJob extends _WorkerJob {
  const _RenderSimulatedFrameJob({
    required this.scene,
    required this.width,
    required this.height,
    required this.recipe,
    required this.stockId,
    required this.iso,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.timeSec,
    required this.useBayerRawPipeline,
    required this.prevPeakSharpness,
    required this.prevSharpness,
    required this.dialDeltaM,
    this.afTrackingRequest,
    this.coalesceWithLivePreview = true,
  });

  final SyntheticScenePreset scene;
  final int width;
  final int height;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final int iso;
  final double shutterSpeedS;
  final double focusDistanceM;
  final double timeSec;
  final bool useBayerRawPipeline;
  final double prevPeakSharpness;
  final double prevSharpness;
  final double dialDeltaM;
  final AfTrackingRequest? afTrackingRequest;
  final bool coalesceWithLivePreview;
}

final class _RenderFramedPhotoJob extends _WorkerJob {
  const _RenderFramedPhotoJob({
    required this.photoBytes,
    required this.spec,
    required this.recipe,
    required this.stockId,
    required this.format,
    required this.quality,
  });

  final Uint8List photoBytes;
  final PhotoFrameSpec spec;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final PhotoDeliveryFormat format;
  final int quality;
}

final class _ParseCustomCubeLutJob extends _WorkerJob {
  const _ParseCustomCubeLutJob({required this.cubeText});

  final String cubeText;
}

final class _EvaluateAfSubjectTrackingJob extends _WorkerJob {
  const _EvaluateAfSubjectTrackingJob({
    required this.rgbBytes,
    required this.request,
  });

  final Uint8List rgbBytes;
  final AfTrackingRequest request;
}

final class _OpenDngPreviewSessionJob extends _WorkerJob {
  const _OpenDngPreviewSessionJob({
    required this.dngBytes,
    required this.recipe,
    required this.maxLongEdge,
  });

  final Uint8List dngBytes;
  final FilmRecipe recipe;
  final int maxLongEdge;
}

final class _GradeDngPreviewSessionJob extends _WorkerJob {
  const _GradeDngPreviewSessionJob({
    required this.sessionId,
    required this.recipe,
    required this.stockId,
    required this.jpegQuality,
    required this.cropFactor,
  });

  final BigInt sessionId;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final int jpegQuality;
  final double cropFactor;
}

final class _CloseDngPreviewSessionJob extends _WorkerJob {
  const _CloseDngPreviewSessionJob({required this.sessionId});

  final BigInt sessionId;
}

final class _RenderEncodedPhotoRoiCropJob extends _WorkerJob {
  const _RenderEncodedPhotoRoiCropJob({
    required this.encodedBytes,
    required this.normX,
    required this.normY,
    required this.outWidth,
    required this.outHeight,
  });

  final Uint8List encodedBytes;
  final double normX;
  final double normY;
  final int outWidth;
  final int outHeight;
}

final class _RenderDngFullResRoiCropJob extends _WorkerJob {
  const _RenderDngFullResRoiCropJob({
    required this.dngBytes,
    required this.recipe,
    required this.stockId,
    required this.normX,
    required this.normY,
    required this.outWidth,
    required this.outHeight,
  });

  final Uint8List dngBytes;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final double normX;
  final double normY;
  final int outWidth;
  final int outHeight;
}

final class _DevelopLogVideoPreviewJob extends _WorkerJob {
  const _DevelopLogVideoPreviewJob({
    required this.sourcePosterBmp,
    required this.recipe,
    required this.source,
    required this.stockId,
    required this.awbAlgorithm,
    required this.includeNeutralBaseline,
  });

  final Uint8List sourcePosterBmp;
  final FilmRecipe recipe;
  final rust_api.HardwareLogSource source;
  final FilmStockId? stockId;
  final AwbAlgorithm awbAlgorithm;
  final bool includeNeutralBaseline;
}

final class _ComputePreviewScopesJob extends _WorkerJob {
  const _ComputePreviewScopesJob({
    required this.encodedBytes,
    required this.awbAlgorithm,
  });

  final Uint8List encodedBytes;
  final AwbAlgorithm awbAlgorithm;
}

final class _WorkerEnvelope {
  const _WorkerEnvelope({
    required this.replyPort,
    required this.job,
  });

  final SendPort replyPort;
  final Object job;
}

sealed class _WorkerResponse {
  const _WorkerResponse();
}

final class _WorkerSuccess extends _WorkerResponse {
  const _WorkerSuccess(this.result);
  final Object result;
}

final class _WorkerFailure extends _WorkerResponse {
  const _WorkerFailure(this.message, this.stackTrace);
  final String message;
  final String stackTrace;
}

Object _executeSyntheticMultiFrameJobSync(
  FilmicBridgeService bridge,
  _WorkerJob job,
) {
  switch (job) {
    case _SyntheticBurstStackJob():
      final burstFrames = <Uint8List>[
        for (var i = 0; i < AppConstants.burstFrameCount; i++)
          bridge.exportSyntheticDng(
            scene: job.scene,
            width: job.width,
            height: job.height,
            iso: job.iso,
            shutterSpeedS: job.shutterSpeedS,
            focusDistanceM: job.focusDistanceM,
          ),
      ];
      return mergeBurstAndInspectSync(
        bridge,
        frames: burstFrames,
        width: job.width,
        height: job.height,
        recipe: job.recipe,
        stockId: job.stockId,
        cropFactor: job.cropFactor,
        format: job.format,
        quality: job.quality,
      );
    case _SyntheticBracketHdrJob():
      final bracketFrames = <Uint8List>[
        for (final mult in hdrBracketShutterMultipliers)
          bridge.exportSyntheticDng(
            scene: job.scene,
            width: job.width,
            height: job.height,
            iso: job.hdrRecipe.iso,
            shutterSpeedS: (job.baseShutterSpeedS * mult).clamp(
              minHdrBracketShutterSeconds,
              maxHdrBracketShutterSeconds,
            ),
            focusDistanceM: job.focusDistanceM,
          ),
      ];
      return mergeBurstAndInspectSync(
        bridge,
        frames: bracketFrames,
        width: job.width,
        height: job.height,
        recipe: job.hdrRecipe,
        stockId: job.stockId,
        cropFactor: job.cropFactor,
        format: job.format,
        quality: job.quality,
      );
    case _SyntheticMultiExposurePass2Job():
      final pass2Dng = bridge.exportSyntheticDng(
        scene: job.scene,
        width: job.width,
        height: job.height,
        iso: job.pass2Iso,
        shutterSpeedS: job.pass2ShutterSpeedS,
        focusDistanceM: job.focusDistanceM,
      );
      final pass1Dng = bridge.exportSyntheticDng(
        scene: job.scene,
        width: job.width,
        height: job.height,
        iso: job.pass1Iso,
        shutterSpeedS: job.pass1ShutterSpeedS,
        focusDistanceM: job.focusDistanceM,
      );
      return mergeBurstAndInspectSync(
        bridge,
        frames: <Uint8List>[pass1Dng, pass2Dng],
        width: job.width,
        height: job.height,
        recipe: job.compositeRecipe,
        stockId: job.stockId,
        cropFactor: job.cropFactor,
        format: job.format,
        quality: job.quality,
      );
    case _MergeBurstFramesJob():
      return mergeBurstAndInspectSync(
        bridge,
        frames: job.frames,
        width: job.width,
        height: job.height,
        recipe: job.recipe,
        stockId: job.stockId,
        cropFactor: job.cropFactor,
        format: job.format,
        quality: job.quality,
      );
    case _CompositeFramesJob():
      return compositeFramesAndInspectSync(
        bridge,
        frames: job.frames,
        blendMode: job.blendMode,
        autoEv: job.autoEv,
        recipe: job.recipe,
        stockId: job.stockId,
        format: job.format,
        quality: job.quality,
        cropFactor: job.cropFactor,
      );
    case _SyntheticRawDngJob():
    case _SyntheticFilmJpegJob():
    case _InMemoryRawOrDngJob():
    case _DevelopEncodedPhotoJob():
    case _DevelopDngBytesJob():
    case _DevelopImportedPhotoJob():
    case _DevelopLiveFrameJob():
    case _RenderSimulatedFrameJob():
    case _RenderFramedPhotoJob():
    case _ParseCustomCubeLutJob():
    case _EvaluateAfSubjectTrackingJob():
    case _OpenDngPreviewSessionJob():
    case _GradeDngPreviewSessionJob():
    case _CloseDngPreviewSessionJob():
    case _RenderEncodedPhotoRoiCropJob():
    case _RenderDngFullResRoiCropJob():
    case _DevelopLogVideoPreviewJob():
    case _ComputePreviewScopesJob():
      throw StateError('Unexpected multi-frame job: $job');
  }
}

Object _executeSyntheticRawDngJobSync(
  FilmicBridgeService bridge,
  _SyntheticRawDngJob job,
) {
  final dngBytes = bridge.exportSyntheticDng(
    scene: job.scene,
    width: job.width,
    height: job.height,
    iso: job.iso,
    shutterSpeedS: job.shutterSpeedS,
    focusDistanceM: job.focusDistanceM,
  );
  final metadata = bridge.inspectDngMetadata(dngBytes);
  final developed = bridge.developDngFileBytes(
    dngBytes: dngBytes,
    recipe: job.recipe,
    stockId: job.stockId,
    jpegQuality: job.quality,
    cropFactor: job.cropFactor,
    format: job.format,
  );
  return (
    dngBytes: dngBytes,
    metadata: metadata,
    developed: developed,
  );
}

Object _executeInMemoryRawOrDngJobSync(
  FilmicBridgeService bridge,
  _InMemoryRawOrDngJob job,
) =>
    developInMemoryRawOrDngSync(
      bridge,
      bytes: job.bytes,
      isTiff: job.isTiff,
      sensorWidth: job.sensorWidth,
      sensorHeight: job.sensorHeight,
      deviceMake: job.deviceMake,
      deviceModel: job.deviceModel,
      recipe: job.recipe,
      stockId: job.stockId,
      includeDng: job.includeDng,
      cropFactor: job.cropFactor,
      format: job.format,
      quality: job.quality,
    );

Object _executeDevelopLiveFrameJobSync(
  FilmicBridgeService bridge,
  _DevelopLiveFrameJob job,
) =>
    developLiveViewfinderFrameSync(
      bridge,
      rgbBytes: job.rgbBytes,
      width: job.width,
      height: job.height,
      recipe: job.recipe,
      stockId: job.stockId,
      jpegQuality: job.jpegQuality,
      computeRangefinder: job.computeRangefinder,
      prevPeakSharpness: job.prevPeakSharpness,
      prevSharpness: job.prevSharpness,
      dialDeltaM: job.dialDeltaM,
      afTrackingRequest: job.afTrackingRequest,
    );

Object _executeRenderSimulatedFrameJobSync(
  FilmicBridgeService bridge,
  _RenderSimulatedFrameJob job,
) =>
    renderSimulatedViewfinderFrameAndPatchSync(
      bridge,
      scene: job.scene,
      width: job.width,
      height: job.height,
      recipe: job.recipe,
      stockId: job.stockId,
      iso: job.iso,
      shutterSpeedS: job.shutterSpeedS,
      focusDistanceM: job.focusDistanceM,
      timeSec: job.timeSec,
      useBayerRawPipeline: job.useBayerRawPipeline,
      prevPeakSharpness: job.prevPeakSharpness,
      prevSharpness: job.prevSharpness,
      dialDeltaM: job.dialDeltaM,
      afTrackingRequest: job.afTrackingRequest,
    );

Object _executeWorkerJobSync(FilmicBridgeService bridge, _WorkerJob job) {
  switch (job) {
    case _SyntheticRawDngJob():
      return _executeSyntheticRawDngJobSync(bridge, job);
    case _SyntheticFilmJpegJob():
      final simFrame = bridge.renderSimulatedViewfinderFrame(
        scene: job.scene,
        width: job.width,
        height: job.height,
        recipe: job.recipe,
        stockId: job.stockId,
        iso: job.iso,
        shutterSpeedS: job.shutterSpeedS,
        focusDistanceM: job.focusDistanceM,
        timeSec: job.timeSec,
        useBayerRawPipeline: false,
      );
      return bridge.developEncodedPhoto(
        encodedBytes: simFrame.ungradedBmpBytes,
        recipe: job.recipe,
        stockId: job.stockId,
        jpegQuality: job.quality,
        cropFactor: job.cropFactor,
        format: job.format,
      );
    case _SyntheticBurstStackJob():
    case _SyntheticBracketHdrJob():
    case _SyntheticMultiExposurePass2Job():
    case _MergeBurstFramesJob():
    case _CompositeFramesJob():
      return _executeSyntheticMultiFrameJobSync(bridge, job);
    case _InMemoryRawOrDngJob():
      return _executeInMemoryRawOrDngJobSync(bridge, job);
    case _DevelopEncodedPhotoJob():
      return bridge.developEncodedPhoto(
        encodedBytes: job.encodedBytes,
        recipe: job.recipe,
        stockId: job.stockId,
        jpegQuality: job.jpegQuality,
        cropFactor: job.cropFactor,
        format: job.format,
      );
    case _DevelopDngBytesJob():
      return bridge.developDngFileBytes(
        dngBytes: job.dngBytes,
        recipe: job.recipe,
        stockId: job.stockId,
        jpegQuality: job.jpegQuality,
        cropFactor: job.cropFactor,
        format: job.format,
      );
    case _DevelopImportedPhotoJob():
      return developImportedPhotoSync(
        bridge,
        bytes: job.bytes,
        isRaw: job.isRaw,
        recipe: job.recipe,
        stockId: job.stockId,
        format: job.format,
        quality: job.quality,
      );
    case _DevelopLiveFrameJob():
      return _executeDevelopLiveFrameJobSync(bridge, job);
    case _RenderSimulatedFrameJob():
      return _executeRenderSimulatedFrameJobSync(bridge, job);
    case _RenderFramedPhotoJob():
      return bridge.renderFramedPhoto(
        photoBytes: job.photoBytes,
        spec: job.spec,
        recipe: job.recipe,
        stockId: job.stockId,
        format: job.format,
        quality: job.quality,
      );
    case _ParseCustomCubeLutJob():
      return bridge.parseCustomCubeLut(job.cubeText);
    case _EvaluateAfSubjectTrackingJob():
      return bridge.evaluateAfSubjectTracking(
        rgbBytes: job.rgbBytes,
        request: job.request,
      );
    case _OpenDngPreviewSessionJob():
      return bridge.openDngPreviewSession(
        dngBytes: job.dngBytes,
        recipe: job.recipe,
        maxLongEdge: job.maxLongEdge,
      );
    case _GradeDngPreviewSessionJob():
      return bridge.gradeDngPreviewSession(
        sessionId: job.sessionId,
        recipe: job.recipe,
        stockId: job.stockId,
        jpegQuality: job.jpegQuality,
        cropFactor: job.cropFactor,
      );
    case _CloseDngPreviewSessionJob():
      return bridge.closeDngPreviewSession(job.sessionId);
    case _RenderEncodedPhotoRoiCropJob():
      return bridge.renderEncodedPhotoRoiCropBmp(
        encodedBytes: job.encodedBytes,
        normX: job.normX,
        normY: job.normY,
        outWidth: job.outWidth,
        outHeight: job.outHeight,
      );
    case _RenderDngFullResRoiCropJob():
      return bridge.renderDngFullResRoiCropBmp(
        dngBytes: job.dngBytes,
        recipe: job.recipe,
        stockId: job.stockId,
        normX: job.normX,
        normY: job.normY,
        outWidth: job.outWidth,
        outHeight: job.outHeight,
      );
    case _DevelopLogVideoPreviewJob():
      return bridge.developLogVideoPreviewSync(
        sourcePosterBmp: job.sourcePosterBmp,
        recipe: job.recipe,
        source: job.source,
        stockId: job.stockId,
        awbAlgorithm: job.awbAlgorithm,
        includeNeutralBaseline: job.includeNeutralBaseline,
      );
    case _ComputePreviewScopesJob():
      return (
        scopes: bridge.computeScopesFromBmpBytes(
          job.encodedBytes,
          awbAlgorithm: job.awbAlgorithm,
        ),
      );
  }
}
