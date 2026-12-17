import 'dart:async';
import 'dart:io';
import 'dart:isolate';

import 'package:flutter/foundation.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/layout_constants.dart';
import '../core/constants/storage_constants.dart';
import '../rust/api.dart' as rust_api;
import '../rust/api/dng_preview_session.dart' show DngPreviewSessionInfo;
import '../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../rust/capture/af_tracking.dart';
import '../rust/capture/photo_frame.dart';
import '../rust/color_science/photo_encoder.dart';
import '../rust/frb_generated.dart';
import '../rust/pipeline/multi_exposure.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'capture_roll_payload_io.dart';
import 'filmic_bridge_service.dart';
import 'filmic_capture_worker.dart';
import 'library_locator_io.dart';

part 'filmic_capture_worker_io_host.dart';
part 'filmic_capture_worker_io_jobs.dart';
part 'filmic_capture_worker_io_transfer.dart';

const String _previewWorkerDebugName = 'filmic_preview_worker';
const String _workerDebugName = 'filmic_capture_worker';
const String _flutterTestEnvKey = 'FLUTTER_TEST';
const String _flutterTestTrueValue = 'true';
int _stageCopyTempSequence = 0;

/// Creates the native IO [FilmicCaptureWorker] backed by dedicated preview
/// and capture background [Isolate]s.
FilmicCaptureWorker createPlatformCaptureWorker({
  required FilmicBridgeService bridge,
  bool forceBackgroundIsolate = false,
}) =>
    PersistentIsolateFilmicCaptureWorker(
      bridge: bridge,
      forceBackgroundIsolate: forceBackgroundIsolate,
    );

/// Persistent dual-isolate IO implementation of [FilmicCaptureWorker] that
/// isolates real-time viewfinder preview frames on [_previewHost] from heavy
/// photo capture, burst stacking, and Darkroom jobs on [_captureHost].
final class PersistentIsolateFilmicCaptureWorker
    implements
        PlatformExtendedCaptureWorker,
        AuxiliaryOffThreadCaptureWorker,
        NativeRollFileCopier {
  PersistentIsolateFilmicCaptureWorker({
    required FilmicBridgeService bridge,
    required bool forceBackgroundIsolate,
  })  : _bridge = bridge,
        _forceBackgroundIsolate = forceBackgroundIsolate,
        _previewHost = _sharedPreviewHost,
        _captureHost = _sharedCaptureHost;

  static final _PersistentCaptureIsolateHost _sharedPreviewHost =
      _PersistentCaptureIsolateHost(debugName: _previewWorkerDebugName);
  static final _PersistentCaptureIsolateHost _sharedCaptureHost =
      _PersistentCaptureIsolateHost(debugName: _workerDebugName);

  final FilmicBridgeService _bridge;
  final bool _forceBackgroundIsolate;
  final _PersistentCaptureIsolateHost _previewHost;
  final _PersistentCaptureIsolateHost _captureHost;

  bool get _isFlutterTest =>
      Platform.environment[_flutterTestEnvKey] == _flutterTestTrueValue;

  bool get _shouldUseBackgroundIsolate =>
      _forceBackgroundIsolate || !_isFlutterTest;

  @override
  bool get runsSynchronouslyInTests => !_shouldUseBackgroundIsolate;

  Future<T> _dispatch<T extends Object>(_WorkerJob job) {
    if (!_shouldUseBackgroundIsolate) {
      return SynchronousFuture<T>(_executeWorkerJobSync(_bridge, job) as T);
    }
    if ((job is _DevelopEncodedPhotoJob && job.encodedBytes.isNotEmpty) ||
        (job is _DevelopImportedPhotoJob && !job.isRaw)) {
      FilmicBridgeService.noteDecodedPhotoCacheWrite();
    }
    final isInteractivePreviewJob = job is _DevelopLiveFrameJob ||
        job is _RenderSimulatedFrameJob ||
        job is _EvaluateAfSubjectTrackingJob ||
        job is _DevelopLogVideoPreviewJob ||
        job is _ComputePreviewScopesJob ||
        job is _OpenDngPreviewSessionJob ||
        job is _GradeDngPreviewSessionJob ||
        job is _CloseDngPreviewSessionJob ||
        job is _RenderEncodedPhotoRoiCropJob ||
        job is _RenderDngFullResRoiCropJob ||
        (job is _DevelopEncodedPhotoJob &&
            (job.jpegQuality == AppConstants.livePreviewGradedOnlyQuality ||
                job.jpegQuality == AppConstants.livePreviewJpegQuality));
    return isInteractivePreviewJob
        ? _previewHost.run<T>(job)
        : _captureHost.run<T>(job);
  }

  @override
  Future<void> warmUp() async {
    if (_shouldUseBackgroundIsolate) {
      await Future.wait(<Future<void>>[
        _previewHost.warmUp(),
        _captureHost.warmUp(),
      ]);
    }
  }

  @override
  Future<bool> moveFileAtomically({
    required String sourcePath,
    required String destinationPath,
  }) {
    final src = File(sourcePath.trim());
    final dst = File(destinationPath.trim());
    if (src.path == dst.path) {
      return _isFlutterTest
          ? SynchronousFuture<bool>(dst.existsSync())
          : dst.exists();
    }
    if (_isFlutterTest) {
      if (!src.existsSync()) {
        return SynchronousFuture<bool>(false);
      }
      dst.parent.createSync(recursive: true);
      try {
        if (Platform.isWindows && dst.existsSync()) {
          dst.deleteSync();
        }
        src.renameSync(dst.path);
        return SynchronousFuture<bool>(true);
      } on FileSystemException {
        return copyFileAtomically(
          sourcePath: src.path,
          destinationPath: dst.path,
        ).then((copied) {
          if (copied && src.existsSync()) {
            try {
              src.deleteSync();
            } on FileSystemException catch (delErr) {
              debugPrint('CaptureWorkerIo: sync move delete fallback: $delErr');
            }
          }
          return copied;
        });
      }
    }
    return _moveFileAtomicallyAsync(src: src, dst: dst);
  }

  @override
  Future<bool> copyFileAtomically({
    required String sourcePath,
    required String destinationPath,
  }) {
    final src = File(sourcePath.trim());
    final dst = File(destinationPath.trim());
    if (src.path == dst.path) {
      return _isFlutterTest
          ? SynchronousFuture<bool>(dst.existsSync())
          : dst.exists();
    }
    if (_isFlutterTest) {
      if (!src.existsSync()) {
        return SynchronousFuture<bool>(false);
      }
      dst.parent.createSync(recursive: true);
      final temp = _stageTempFile(dst);
      try {
        src.copySync(temp.path);
        if (Platform.isWindows && dst.existsSync()) {
          dst.deleteSync();
        }
        temp.renameSync(dst.path);
        return SynchronousFuture<bool>(true);
      } on Object catch (err) {
        debugPrint('CaptureWorkerIo: sync stage copy failed: $err');
        if (temp.existsSync()) {
          try {
            temp.deleteSync();
          } on Object catch (cleanupErr) {
            debugPrint('CaptureWorkerIo: temp cleanup failed: $cleanupErr');
          }
        }
        rethrow;
      }
    }
    return _copyFileAtomicallyAsync(src: src, dst: dst);
  }

  static File _stageTempFile(File target) => File(
        '${target.path}.$pid.${_stageCopyTempSequence++}'
        '${StorageConstants.atomicWriteTempSuffix}',
      );

  @override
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
  }) =>
      developLiveViewfinderFrameWithAf(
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

  @override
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
  }) =>
      _dispatch<LiveFrameDevelopOutput>(
        _DevelopLiveFrameJob(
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
          coalesceWithLivePreview: coalesceWithLivePreview,
        ),
      );

  @override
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
  }) =>
      _dispatch<SimulatedFrameDevelopOutput>(
        _RenderSimulatedFrameJob(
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
          coalesceWithLivePreview: coalesceWithLivePreview,
        ),
      );

  @override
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
      _dispatch<SyntheticBurstCaptureOutput>(
        _MergeBurstFramesJob(
          frames: frames,
          width: width,
          height: height,
          recipe: recipe,
          stockId: stockId,
          cropFactor: cropFactor,
          format: format,
          quality: quality,
        ),
      );

  @override
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      captureSyntheticRawDngWithCrop(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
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
  }) =>
      _dispatch<SyntheticRawCaptureOutput>(
        _SyntheticRawDngJob(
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
        ),
      );

  @override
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
  }) =>
      captureSyntheticFilmJpegWithCrop(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        recipe: recipe,
        stockId: stockId,
      );

  @override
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
  }) =>
      _dispatch<rust_api.DevelopedPhotoResult>(
        _SyntheticFilmJpegJob(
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
        ),
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStack({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      captureSyntheticBurstStackWithCrop(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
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
  }) =>
      _dispatch<SyntheticBurstCaptureOutput>(
        _SyntheticBurstStackJob(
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
        ),
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdr({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
  }) =>
      captureSyntheticBracketHdrWithCrop(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: baseShutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
      );

  @override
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
  }) =>
      _dispatch<SyntheticBurstCaptureOutput>(
        _SyntheticBracketHdrJob(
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
        ),
      );

  @override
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
  }) =>
      captureSyntheticMultiExposurePass2WithCrop(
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
      );

  @override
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
  }) =>
          _dispatch<SyntheticBurstCaptureOutput>(
            _SyntheticMultiExposurePass2Job(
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
            ),
          );

  @override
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
  }) =>
      developInMemoryRawOrDngWithCrop(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        deviceMake: deviceMake,
        deviceModel: deviceModel,
        recipe: recipe,
        stockId: stockId,
        includeDng: includeDng,
      );

  @override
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
  }) =>
      _dispatch<InMemoryRawCaptureOutput>(
        _InMemoryRawOrDngJob(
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
        ),
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      developEncodedPhotoWithCrop(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developEncodedPhotoWithCrop({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) =>
      _dispatch<rust_api.DevelopedPhotoResult>(
        _DevelopEncodedPhotoJob(
          encodedBytes: encodedBytes,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
          cropFactor: cropFactor,
          format: format,
        ),
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      developDngFileBytesWithCrop(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developDngFileBytesWithCrop({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
  }) =>
      _dispatch<rust_api.DevelopedPhotoResult>(
        _DevelopDngBytesJob(
          dngBytes: dngBytes,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
          cropFactor: cropFactor,
          format: format,
        ),
      );

  @override
  Future<SyntheticBurstCaptureOutput> developImportedPhoto({
    required Uint8List bytes,
    required bool isRaw,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  }) =>
      _dispatch<SyntheticBurstCaptureOutput>(
        _DevelopImportedPhotoJob(
          bytes: bytes,
          isRaw: isRaw,
          recipe: recipe,
          stockId: stockId,
          format: format,
          quality: quality,
        ),
      );

  @override
  Future<SyntheticBurstCaptureOutput> compositeMultiExposureFrames({
    required List<Uint8List> frames,
    required MultiExposureBlendMode blendMode,
    required bool autoEv,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
  }) =>
      _dispatch<SyntheticBurstCaptureOutput>(
        _CompositeFramesJob(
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

  @override
  Future<Uint8List> renderFramedPhoto({
    required Uint8List photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) =>
      _dispatch<Uint8List>(
        _RenderFramedPhotoJob(
          photoBytes: photoBytes,
          spec: spec,
          recipe: recipe,
          stockId: stockId,
          format: format,
          quality: quality,
        ),
      );

  @override
  Future<CustomLutSummary> parseCustomCubeLut(String cubeText) =>
      _dispatch<CustomLutSummary>(_ParseCustomCubeLutJob(cubeText: cubeText));

  @override
  Future<AfTrackingUpdate> evaluateAfSubjectTracking({
    required Uint8List rgbBytes,
    required AfTrackingRequest request,
  }) =>
      _dispatch<AfTrackingUpdate>(
        _EvaluateAfSubjectTrackingJob(
          rgbBytes: rgbBytes,
          request: request,
        ),
      );

  @override
  Future<DngPreviewSessionInfo> openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  }) =>
      _dispatch(_OpenDngPreviewSessionJob(
        dngBytes: dngBytes,
        recipe: recipe,
        maxLongEdge: maxLongEdge,
      ));

  @override
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    int scrubMaxLongEdge = 0,
  }) {
    if (scrubMaxLongEdge <= 0) {
      return _dispatch(_GradeDngPreviewSessionJob(
        sessionId: sessionId,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        cropFactor: cropFactor,
      ));
    }
    final lodPayload = _GradeDngSessionLodPayload(
      sessionId: sessionId,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: jpegQuality,
      cropFactor: cropFactor,
      scrubMaxLongEdge: scrubMaxLongEdge,
    );
    if (!_shouldUseBackgroundIsolate) {
      return SynchronousFuture<rust_api.DevelopedPhotoResult>(
        _executeGradeDngSessionLodSync(_bridge, lodPayload),
      );
    }
    return _previewHost.runCustomPayload<rust_api.DevelopedPhotoResult>(
      lodPayload,
    );
  }

  @override
  Future<bool> closeDngPreviewSession(BigInt sessionId) =>
      _dispatch(_CloseDngPreviewSessionJob(sessionId: sessionId));

  @override
  Future<LoupeRoiCropResult> renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      _dispatch(_RenderEncodedPhotoRoiCropJob(
        encodedBytes: encodedBytes,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      ));

  @override
  Future<LoupeRoiCropResult> renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      _dispatch(_RenderDngFullResRoiCropJob(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        normX: normX,
        normY: normY,
        outWidth: outWidth,
        outHeight: outHeight,
      ));

  @override
  Future<LogVideoPreviewOutput> developLogVideoPreview({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  }) =>
      _dispatch(_DevelopLogVideoPreviewJob(
        sourcePosterBmp: sourcePosterBmp,
        recipe: recipe,
        source: source,
        stockId: stockId,
        awbAlgorithm: awbAlgorithm,
        includeNeutralBaseline: includeNeutralBaseline,
      ));

  @override
  Future<FrameScopes?> computePreviewScopes({
    required Uint8List encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  }) =>
      _dispatch<({FrameScopes? scopes})>(_ComputePreviewScopesJob(
        encodedBytes: encodedBytes,
        awbAlgorithm: awbAlgorithm,
      )).then((r) => r.scopes);
}
