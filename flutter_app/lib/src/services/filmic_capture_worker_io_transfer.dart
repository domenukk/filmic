part of 'filmic_capture_worker_io.dart';

TransferableTypedData? _packBytesForTransfer(Uint8List? bytes) =>
    (bytes == null || bytes.isEmpty)
        ? null
        : TransferableTypedData.fromList(<Uint8List>[bytes]);

Uint8List _unpackBytesFromTransfer(TransferableTypedData? data) =>
    data?.materialize().asUint8List() ?? Uint8List(0);

List<TransferableTypedData?> _packFrameListForTransfer(
  List<Uint8List> frames,
) =>
    <TransferableTypedData?>[
      for (final frame in frames) _packBytesForTransfer(frame),
    ];

List<Uint8List> _unpackFrameListFromTransfer(
  List<TransferableTypedData?> frames,
) =>
    <Uint8List>[
      for (final frame in frames) _unpackBytesFromTransfer(frame),
    ];

final class _TransferredSingleBufferJob {
  const _TransferredSingleBufferJob({
    required this.jobTemplate,
    required this.payload,
  });

  final _WorkerJob jobTemplate;
  final TransferableTypedData? payload;
}

final class _TransferredFrameListJob {
  const _TransferredFrameListJob({
    required this.jobTemplate,
    required this.frames,
  });

  final _WorkerJob jobTemplate;
  final List<TransferableTypedData?> frames;
}

/// Wraps byte-heavy [_WorkerJob] inputs into zero-copy [TransferableTypedData]
/// before crossing Dart isolate boundaries so 24–96 MB DNGs and live frames
/// avoid heap deep-copies on `SendPort.send`.
Object _wrapWorkerJobForTransfer(_WorkerJob job) {
  final empty = Uint8List(0);
  return switch (job) {
    _DevelopLiveFrameJob() => _TransferredSingleBufferJob(
        jobTemplate: _DevelopLiveFrameJob(
          rgbBytes: empty,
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
          coalesceWithLivePreview: job.coalesceWithLivePreview,
        ),
        payload: _packBytesForTransfer(job.rgbBytes),
      ),
    _InMemoryRawOrDngJob() => _TransferredSingleBufferJob(
        jobTemplate: _InMemoryRawOrDngJob(
          bytes: empty,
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
        ),
        payload: _packBytesForTransfer(job.bytes),
      ),
    _DevelopEncodedPhotoJob() => _TransferredSingleBufferJob(
        jobTemplate: _DevelopEncodedPhotoJob(
          encodedBytes: empty,
          recipe: job.recipe,
          stockId: job.stockId,
          jpegQuality: job.jpegQuality,
          cropFactor: job.cropFactor,
          format: job.format,
        ),
        payload: _packBytesForTransfer(job.encodedBytes),
      ),
    _DevelopDngBytesJob() => _TransferredSingleBufferJob(
        jobTemplate: _DevelopDngBytesJob(
          dngBytes: empty,
          recipe: job.recipe,
          stockId: job.stockId,
          jpegQuality: job.jpegQuality,
          cropFactor: job.cropFactor,
          format: job.format,
        ),
        payload: _packBytesForTransfer(job.dngBytes),
      ),
    _DevelopImportedPhotoJob() => _TransferredSingleBufferJob(
        jobTemplate: _DevelopImportedPhotoJob(
          bytes: empty,
          isRaw: job.isRaw,
          recipe: job.recipe,
          stockId: job.stockId,
          format: job.format,
          quality: job.quality,
        ),
        payload: _packBytesForTransfer(job.bytes),
      ),
    _MergeBurstFramesJob() => _TransferredFrameListJob(
        jobTemplate: _MergeBurstFramesJob(
          frames: const <Uint8List>[],
          width: job.width,
          height: job.height,
          recipe: job.recipe,
          stockId: job.stockId,
          cropFactor: job.cropFactor,
          format: job.format,
          quality: job.quality,
        ),
        frames: _packFrameListForTransfer(job.frames),
      ),
    _CompositeFramesJob() => _TransferredFrameListJob(
        jobTemplate: _CompositeFramesJob(
          frames: const <Uint8List>[],
          blendMode: job.blendMode,
          autoEv: job.autoEv,
          recipe: job.recipe,
          stockId: job.stockId,
          format: job.format,
          quality: job.quality,
          cropFactor: job.cropFactor,
        ),
        frames: _packFrameListForTransfer(job.frames),
      ),
    _RenderFramedPhotoJob() => _TransferredSingleBufferJob(
        jobTemplate: _RenderFramedPhotoJob(
          photoBytes: empty,
          spec: job.spec,
          recipe: job.recipe,
          stockId: job.stockId,
          format: job.format,
          quality: job.quality,
        ),
        payload: _packBytesForTransfer(job.photoBytes),
      ),
    _EvaluateAfSubjectTrackingJob() => _TransferredSingleBufferJob(
        jobTemplate: _EvaluateAfSubjectTrackingJob(
          rgbBytes: empty,
          request: job.request,
        ),
        payload: _packBytesForTransfer(job.rgbBytes),
      ),
    _OpenDngPreviewSessionJob() => _TransferredSingleBufferJob(
        jobTemplate: _OpenDngPreviewSessionJob(
          dngBytes: empty,
          recipe: job.recipe,
          maxLongEdge: job.maxLongEdge,
        ),
        payload: _packBytesForTransfer(job.dngBytes),
      ),
    _RenderEncodedPhotoRoiCropJob() => _TransferredSingleBufferJob(
        jobTemplate: _RenderEncodedPhotoRoiCropJob(
          encodedBytes: empty,
          normX: job.normX,
          normY: job.normY,
          outWidth: job.outWidth,
          outHeight: job.outHeight,
        ),
        payload: _packBytesForTransfer(job.encodedBytes),
      ),
    _RenderDngFullResRoiCropJob() => _TransferredSingleBufferJob(
        jobTemplate: _RenderDngFullResRoiCropJob(
          dngBytes: empty,
          recipe: job.recipe,
          stockId: job.stockId,
          normX: job.normX,
          normY: job.normY,
          outWidth: job.outWidth,
          outHeight: job.outHeight,
        ),
        payload: _packBytesForTransfer(job.dngBytes),
      ),
    _DevelopLogVideoPreviewJob() => _TransferredSingleBufferJob(
        jobTemplate: _DevelopLogVideoPreviewJob(
          sourcePosterBmp: empty,
          recipe: job.recipe,
          source: job.source,
          stockId: job.stockId,
          awbAlgorithm: job.awbAlgorithm,
          includeNeutralBaseline: job.includeNeutralBaseline,
        ),
        payload: _packBytesForTransfer(job.sourcePosterBmp),
      ),
    _ComputePreviewScopesJob() => _TransferredSingleBufferJob(
        jobTemplate: _ComputePreviewScopesJob(
          encodedBytes: empty,
          awbAlgorithm: job.awbAlgorithm,
        ),
        payload: _packBytesForTransfer(job.encodedBytes),
      ),
    _SyntheticRawDngJob() ||
    _SyntheticFilmJpegJob() ||
    _SyntheticBurstStackJob() ||
    _SyntheticBracketHdrJob() ||
    _SyntheticMultiExposurePass2Job() ||
    _RenderSimulatedFrameJob() ||
    _ParseCustomCubeLutJob() ||
    _GradeDngPreviewSessionJob() ||
    _CloseDngPreviewSessionJob() =>
      job,
  };
}

_WorkerJob _unwrapTransferredWorkerJob(Object rawJob) {
  if (rawJob is _WorkerJob) {
    return rawJob;
  }
  if (rawJob is _TransferredSingleBufferJob) {
    final bytes = _unpackBytesFromTransfer(rawJob.payload);
    final tpl = rawJob.jobTemplate;
    return switch (tpl) {
      _DevelopLiveFrameJob() => _DevelopLiveFrameJob(
          rgbBytes: bytes,
          width: tpl.width,
          height: tpl.height,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          jpegQuality: tpl.jpegQuality,
          computeRangefinder: tpl.computeRangefinder,
          prevPeakSharpness: tpl.prevPeakSharpness,
          prevSharpness: tpl.prevSharpness,
          dialDeltaM: tpl.dialDeltaM,
          afTrackingRequest: tpl.afTrackingRequest,
          coalesceWithLivePreview: tpl.coalesceWithLivePreview,
        ),
      _InMemoryRawOrDngJob() => _InMemoryRawOrDngJob(
          bytes: bytes,
          isTiff: tpl.isTiff,
          sensorWidth: tpl.sensorWidth,
          sensorHeight: tpl.sensorHeight,
          deviceMake: tpl.deviceMake,
          deviceModel: tpl.deviceModel,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          includeDng: tpl.includeDng,
          cropFactor: tpl.cropFactor,
          format: tpl.format,
          quality: tpl.quality,
        ),
      _DevelopEncodedPhotoJob() => _DevelopEncodedPhotoJob(
          encodedBytes: bytes,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          jpegQuality: tpl.jpegQuality,
          cropFactor: tpl.cropFactor,
          format: tpl.format,
        ),
      _DevelopDngBytesJob() => _DevelopDngBytesJob(
          dngBytes: bytes,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          jpegQuality: tpl.jpegQuality,
          cropFactor: tpl.cropFactor,
          format: tpl.format,
        ),
      _DevelopImportedPhotoJob() => _DevelopImportedPhotoJob(
          bytes: bytes,
          isRaw: tpl.isRaw,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          format: tpl.format,
          quality: tpl.quality,
        ),
      _RenderFramedPhotoJob() => _RenderFramedPhotoJob(
          photoBytes: bytes,
          spec: tpl.spec,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          format: tpl.format,
          quality: tpl.quality,
        ),
      _EvaluateAfSubjectTrackingJob() => _EvaluateAfSubjectTrackingJob(
          rgbBytes: bytes,
          request: tpl.request,
        ),
      _OpenDngPreviewSessionJob() => _OpenDngPreviewSessionJob(
          dngBytes: bytes,
          recipe: tpl.recipe,
          maxLongEdge: tpl.maxLongEdge,
        ),
      _RenderEncodedPhotoRoiCropJob() => _RenderEncodedPhotoRoiCropJob(
          encodedBytes: bytes,
          normX: tpl.normX,
          normY: tpl.normY,
          outWidth: tpl.outWidth,
          outHeight: tpl.outHeight,
        ),
      _RenderDngFullResRoiCropJob() => _RenderDngFullResRoiCropJob(
          dngBytes: bytes,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          normX: tpl.normX,
          normY: tpl.normY,
          outWidth: tpl.outWidth,
          outHeight: tpl.outHeight,
        ),
      _DevelopLogVideoPreviewJob() => _DevelopLogVideoPreviewJob(
          sourcePosterBmp: bytes,
          recipe: tpl.recipe,
          source: tpl.source,
          stockId: tpl.stockId,
          awbAlgorithm: tpl.awbAlgorithm,
          includeNeutralBaseline: tpl.includeNeutralBaseline,
        ),
      _ComputePreviewScopesJob() => _ComputePreviewScopesJob(
          encodedBytes: bytes,
          awbAlgorithm: tpl.awbAlgorithm,
        ),
      _ => throw StateError('Unexpected single-buffer template: $tpl'),
    };
  }
  if (rawJob is _TransferredFrameListJob) {
    final frames = _unpackFrameListFromTransfer(rawJob.frames);
    final tpl = rawJob.jobTemplate;
    return switch (tpl) {
      _MergeBurstFramesJob() => _MergeBurstFramesJob(
          frames: frames,
          width: tpl.width,
          height: tpl.height,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          cropFactor: tpl.cropFactor,
          format: tpl.format,
          quality: tpl.quality,
        ),
      _CompositeFramesJob() => _CompositeFramesJob(
          frames: frames,
          blendMode: tpl.blendMode,
          autoEv: tpl.autoEv,
          recipe: tpl.recipe,
          stockId: tpl.stockId,
          format: tpl.format,
          quality: tpl.quality,
          cropFactor: tpl.cropFactor,
        ),
      _ => throw StateError('Unexpected frame-list template: $tpl'),
    };
  }
  throw StateError('Unexpected worker job payload: $rawJob');
}

final class _TransferableDevelopedPhoto {
  const _TransferableDevelopedPhoto({
    required this.width,
    required this.height,
    required this.previewBmp,
    required this.ungradedBmp,
    required this.jpeg,
    required this.dng,
    required this.scopes,
    required this.executionBackend,
    required this.processingTimeMs,
  });

  factory _TransferableDevelopedPhoto.fromResult(
    rust_api.DevelopedPhotoResult r,
  ) {
    return _TransferableDevelopedPhoto(
      width: r.width,
      height: r.height,
      previewBmp: _packBytesForTransfer(r.previewBmpBytes),
      ungradedBmp: _packBytesForTransfer(r.ungradedBmpBytes),
      jpeg: _packBytesForTransfer(r.jpegBytes),
      dng: _packBytesForTransfer(r.dngBytes),
      scopes: r.scopes,
      executionBackend: r.executionBackend,
      processingTimeMs: r.processingTimeMs,
    );
  }

  final int width;
  final int height;
  final TransferableTypedData? previewBmp;
  final TransferableTypedData? ungradedBmp;
  final TransferableTypedData? jpeg;
  final TransferableTypedData? dng;
  final FrameScopes scopes;
  final String executionBackend;
  final double processingTimeMs;

  rust_api.DevelopedPhotoResult materialize() {
    return rust_api.DevelopedPhotoResult(
      width: width,
      height: height,
      previewBmpBytes: _unpackBytesFromTransfer(previewBmp),
      ungradedBmpBytes: _unpackBytesFromTransfer(ungradedBmp),
      jpegBytes: _unpackBytesFromTransfer(jpeg),
      dngBytes: dng?.materialize().asUint8List(),
      scopes: scopes,
      executionBackend: executionBackend,
      processingTimeMs: processingTimeMs,
    );
  }
}

final class _TransferableLiveViewfinderFrame {
  const _TransferableLiveViewfinderFrame({
    required this.width,
    required this.height,
    required this.gradedBmp,
    required this.ungradedBmp,
    required this.scopes,
    required this.executionBackend,
    required this.processingTimeMs,
  });

  factory _TransferableLiveViewfinderFrame.fromFrame(
    rust_api.LiveViewfinderFrame f,
  ) {
    return _TransferableLiveViewfinderFrame(
      width: f.width,
      height: f.height,
      gradedBmp: _packBytesForTransfer(f.gradedBmpBytes),
      ungradedBmp: _packBytesForTransfer(f.ungradedBmpBytes),
      scopes: f.scopes,
      executionBackend: f.executionBackend,
      processingTimeMs: f.processingTimeMs,
    );
  }

  final int width;
  final int height;
  final TransferableTypedData? gradedBmp;
  final TransferableTypedData? ungradedBmp;
  final FrameScopes scopes;
  final String executionBackend;
  final double processingTimeMs;

  rust_api.LiveViewfinderFrame materialize() {
    return rust_api.LiveViewfinderFrame(
      width: width,
      height: height,
      gradedBmpBytes: _unpackBytesFromTransfer(gradedBmp),
      ungradedBmpBytes: _unpackBytesFromTransfer(ungradedBmp),
      scopes: scopes,
      executionBackend: executionBackend,
      processingTimeMs: processingTimeMs,
    );
  }
}

final class _TransferableLoupeRoiCrop {
  const _TransferableLoupeRoiCrop({
    required this.width,
    required this.height,
    required this.fullWidth,
    required this.fullHeight,
    required this.bmp,
  });

  factory _TransferableLoupeRoiCrop.fromResult(LoupeRoiCropResult r) {
    return _TransferableLoupeRoiCrop(
      width: r.width,
      height: r.height,
      fullWidth: r.fullWidth,
      fullHeight: r.fullHeight,
      bmp: _packBytesForTransfer(r.bmpBytes),
    );
  }

  final int width;
  final int height;
  final int fullWidth;
  final int fullHeight;
  final TransferableTypedData? bmp;

  LoupeRoiCropResult materialize() {
    return LoupeRoiCropResult(
      width: width,
      height: height,
      fullWidth: fullWidth,
      fullHeight: fullHeight,
      bmpBytes: _unpackBytesFromTransfer(bmp),
    );
  }
}

Object _wrapWorkerResultForTransfer(Object result) {
  if (result is Uint8List) {
    return TransferableTypedData.fromList(<Uint8List>[result]);
  }
  if (result is LoupeRoiCropResult) {
    return _TransferableLoupeRoiCrop.fromResult(result);
  }
  if (result is LogVideoPreviewOutput) {
    return (
      gradedBmp: _packBytesForTransfer(result.gradedBmpBytes),
      neutralBmp: _packBytesForTransfer(result.neutralBmpBytes),
      scopes: result.scopes,
    );
  }
  if (result is rust_api.DevelopedPhotoResult) {
    return _TransferableDevelopedPhoto.fromResult(result);
  }
  if (result is LiveFrameDevelopOutput) {
    return (
      developed: _TransferableDevelopedPhoto.fromResult(result.developed),
      computedPatch: result.computedPatch,
      afTrackingUpdate: result.afTrackingUpdate,
    );
  }
  if (result is SimulatedFrameDevelopOutput) {
    return (
      liveFrame: _TransferableLiveViewfinderFrame.fromFrame(result.liveFrame),
      patchState: result.patchState,
      afTrackingUpdate: result.afTrackingUpdate,
    );
  }
  if (result is SyntheticBurstCaptureOutput) {
    return (
      developed: _TransferableDevelopedPhoto.fromResult(result.developed),
      metadata: result.metadata,
    );
  }
  if (result is SyntheticRawCaptureOutput) {
    return (
      dng: TransferableTypedData.fromList(<Uint8List>[result.dngBytes]),
      metadata: result.metadata,
      developed: _TransferableDevelopedPhoto.fromResult(result.developed),
    );
  }
  return result;
}

Object _unwrapTransferredWorkerResult(Object result) {
  if (result is TransferableTypedData) {
    return result.materialize().asUint8List();
  }
  if (result is _TransferableLoupeRoiCrop) {
    return result.materialize();
  }
  if (result is ({
    TransferableTypedData? gradedBmp,
    TransferableTypedData? neutralBmp,
    FrameScopes? scopes,
  })) {
    return (
      gradedBmpBytes: _unpackBytesFromTransfer(result.gradedBmp),
      neutralBmpBytes: result.neutralBmp?.materialize().asUint8List(),
      scopes: result.scopes,
    );
  }
  if (result is _TransferableDevelopedPhoto) {
    return result.materialize();
  }
  if (result is ({
    _TransferableDevelopedPhoto developed,
    RangefinderPatchState? computedPatch,
    AfTrackingUpdate? afTrackingUpdate,
  })) {
    return (
      developed: result.developed.materialize(),
      computedPatch: result.computedPatch,
      afTrackingUpdate: result.afTrackingUpdate,
    );
  }
  if (result is ({
    _TransferableLiveViewfinderFrame liveFrame,
    RangefinderPatchState patchState,
    AfTrackingUpdate? afTrackingUpdate,
  })) {
    return (
      liveFrame: result.liveFrame.materialize(),
      patchState: result.patchState,
      afTrackingUpdate: result.afTrackingUpdate,
    );
  }
  if (result is ({
    _TransferableDevelopedPhoto developed,
    rust_api.RawMetadataInfo? metadata,
  })) {
    return (
      developed: result.developed.materialize(),
      metadata: result.metadata,
    );
  }
  if (result is ({
    TransferableTypedData dng,
    rust_api.RawMetadataInfo metadata,
    _TransferableDevelopedPhoto developed,
  })) {
    return (
      dngBytes: result.dng.materialize().asUint8List(),
      metadata: result.metadata,
      developed: result.developed.materialize(),
    );
  }
  return result;
}
