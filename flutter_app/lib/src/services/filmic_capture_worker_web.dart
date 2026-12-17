import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import '../core/constants/app_constants.dart';
import '../core/constants/layout_constants.dart';
import '../rust/api.dart' as rust_api;
import '../rust/api/dng_preview_session.dart' show DngPreviewSessionInfo;
import '../rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import '../rust/capture/af_tracking.dart';
import '../rust/capture/photo_frame.dart';
import '../rust/color_science/photo_encoder.dart';
import '../rust/pipeline/multi_exposure.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'filmic_bridge_service.dart';
import 'filmic_capture_worker.dart';
import 'filmic_capture_worker_web_bridge.dart';

part 'filmic_capture_worker_web_auxiliary.dart';

const Duration _webFrameYieldDuration = Duration(milliseconds: 16);

/// Creates the Web [FilmicCaptureWorker] backed by an off-main-thread WASM
/// Web Worker (`filmic_wasm_worker.js`) with frame-yielding main-thread fallback.
FilmicCaptureWorker createPlatformCaptureWorker({
  required FilmicBridgeService bridge,
  bool forceBackgroundIsolate = false,
}) =>
    _WebFilmicCaptureWorker(bridge: bridge);

/// Lazily applies any worker-validated `.cube` LUT onto main-thread WASM only
/// when the live WebGPU camera viewfinder actively consumes a custom LUT.
void syncWebMainThreadCustomLutIfDirty() =>
    _WebFilmicCaptureWorker.syncPendingMainThreadCustomLut();

/// Active validated `.cube` LUT text cached for dedicated video-render workers.
String activeWebCustomLutCubeText() =>
    _WebFilmicCaptureWorker.activeCustomLutCubeText;

final class _WebFilmicCaptureWorker
    with _WebFilmicCaptureWorkerAuxiliaryMixin
    implements PlatformExtendedCaptureWorker, AuxiliaryOffThreadCaptureWorker {
  _WebFilmicCaptureWorker({required FilmicBridgeService bridge})
      : _bridge = bridge,
        _workerHost = _sharedWorkerHost;

  static final FilmicWebWasmWorkerHost _sharedWorkerHost =
      FilmicWebWasmWorkerHost();

  static String get activeCustomLutCubeText =>
      _sharedWorkerHost.activeCustomLutCubeText;

  /// Lazily syncs any worker-parsed `.cube` LUT into main-thread WASM right
  /// before live WebGPU viewfinder LUT pickup.
  static void syncPendingMainThreadCustomLut() {
    _sharedWorkerHost.syncMainThreadCustomLutIfDirty(
      const FilmicBridgeService(),
    );
  }

  @override
  final FilmicBridgeService _bridge;
  @override
  final FilmicWebWasmWorkerHost _workerHost;

  @override
  Future<void> _yieldFrame() => Future<void>.delayed(_webFrameYieldDuration);

  Future<Uint8List> _yieldAndExportSyntheticDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
  }) =>
      runWebWorkerWithSafeFallback<Uint8List>(
        runWorker: () async {
          final bytes = await _workerHost.dispatchBytesOp(
            op: FilmicWebWorkerOp.exportSyntheticDng,
            requestJson: jsonEncode(<String, Object?>{
              'scene': FilmicWebWasmWorkerHost.scenePresetToRustSerde(scene),
              'width': width,
              'height': height,
              'iso': iso,
              'shutter_speed_s': shutterSpeedS,
              'focus_distance_m': focusDistanceM,
            }),
            skipLutReplay: true,
          );
          return (bytes != null && bytes.isNotEmpty) ? bytes : null;
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          return _bridge.exportSyntheticDng(
            scene: scene,
            width: width,
            height: height,
            iso: iso,
            shutterSpeedS: shutterSpeedS,
            focusDistanceM: focusDistanceM,
          );
        },
      );

  Future<SyntheticBurstCaptureOutput> _yieldAndMergeBurst({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    PhotoDeliveryFormat format = PhotoDeliveryFormat.jpeg,
    int quality = AppConstants.defaultJpegQuality,
  }) =>
      runWebWorkerWithSafeFallback<SyntheticBurstCaptureOutput>(
        runWorker: () async {
          final workerOut = await _workerHost.mergeBurst(
            bridge: _bridge,
            frames: frames,
            width: width,
            height: height,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
            cropFactor: cropFactor,
          );
          if (workerOut == null) {
            return null;
          }
          return (developed: workerOut.developed, metadata: workerOut.metadata);
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return mergeBurstAndInspectSync(
            _bridge,
            frames: frames,
            width: width,
            height: height,
            recipe: recipe,
            stockId: stockId,
            cropFactor: cropFactor,
            format: format,
            quality: quality,
          );
        },
      );

  @override
  bool get runsSynchronouslyInTests => false;

  @override
  Future<void> warmUp() => _workerHost.warmUp();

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
      runWebWorkerWithSafeFallback<LiveFrameDevelopOutput>(
        runWorker: () => _workerHost.developLiveViewfinder(
          bridge: _bridge,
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
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return developLiveViewfinderFrameSync(
            _bridge,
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
        },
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
      runWebWorkerWithSafeFallback<SimulatedFrameDevelopOutput>(
        runWorker: () => _workerHost.renderSimulatedViewfinder(
          bridge: _bridge,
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
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return renderSimulatedViewfinderFrameAndPatchSync(
            _bridge,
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
        },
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
      _yieldAndMergeBurst(
        frames: frames,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        cropFactor: cropFactor,
        format: format,
        quality: quality,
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
  }) async {
    final dngBytes = await _yieldAndExportSyntheticDng(
      scene: scene,
      width: width,
      height: height,
      iso: iso,
      shutterSpeedS: shutterSpeedS,
      focusDistanceM: focusDistanceM,
    );
    final result = await developInMemoryRawOrDngWithCrop(
      bytes: dngBytes,
      isTiff: true,
      sensorWidth: width,
      sensorHeight: height,
      deviceMake: AppConstants.appTitle,
      deviceModel: 'SyntheticRAW',
      recipe: recipe,
      stockId: stockId,
      includeDng: true,
      cropFactor: cropFactor,
      format: format,
      quality: quality,
    );
    return (
      dngBytes: dngBytes,
      metadata: result.metadata,
      developed: result.developed,
    );
  }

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
  }) async {
    final simOut = await renderSimulatedViewfinderFrameAndPatch(
      scene: scene,
      width: width,
      height: height,
      recipe: recipe,
      stockId: stockId,
      iso: iso,
      shutterSpeedS: shutterSpeedS,
      focusDistanceM: focusDistanceM,
      timeSec: timeSec,
      useBayerRawPipeline: false,
      prevPeakSharpness: 0.0,
      prevSharpness: 0.0,
      dialDeltaM: 0.0,
      coalesceWithLivePreview: false,
    );
    return developEncodedPhotoWithCrop(
      encodedBytes: simOut.liveFrame.ungradedBmpBytes,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: quality,
      cropFactor: cropFactor,
      format: format,
    );
  }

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
  }) async {
    final burstFrames = <Uint8List>[];
    for (var i = 0; i < AppConstants.burstFrameCount; i++) {
      burstFrames.add(
        await _yieldAndExportSyntheticDng(
          scene: scene,
          width: width,
          height: height,
          iso: iso,
          shutterSpeedS: shutterSpeedS,
          focusDistanceM: focusDistanceM,
        ),
      );
    }
    return _yieldAndMergeBurst(
      frames: burstFrames,
      width: width,
      height: height,
      recipe: recipe,
      stockId: stockId,
      cropFactor: cropFactor,
      format: format,
      quality: quality,
    );
  }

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
  }) async {
    final bracketFrames = <Uint8List>[];
    for (final mult in hdrBracketShutterMultipliers) {
      bracketFrames.add(
        await _yieldAndExportSyntheticDng(
          scene: scene,
          width: width,
          height: height,
          iso: hdrRecipe.iso,
          shutterSpeedS: (baseShutterSpeedS * mult).clamp(
            minHdrBracketShutterSeconds,
            maxHdrBracketShutterSeconds,
          ),
          focusDistanceM: focusDistanceM,
        ),
      );
    }
    return _yieldAndMergeBurst(
      frames: bracketFrames,
      width: width,
      height: height,
      recipe: hdrRecipe,
      stockId: stockId,
      cropFactor: cropFactor,
      format: format,
      quality: quality,
    );
  }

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
  }) async {
    final pass2Dng = await _yieldAndExportSyntheticDng(
      scene: scene,
      width: width,
      height: height,
      iso: pass2Iso,
      shutterSpeedS: pass2ShutterSpeedS,
      focusDistanceM: focusDistanceM,
    );
    final pass1Dng = await _yieldAndExportSyntheticDng(
      scene: scene,
      width: width,
      height: height,
      iso: pass1Iso,
      shutterSpeedS: pass1ShutterSpeedS,
      focusDistanceM: focusDistanceM,
    );
    return _yieldAndMergeBurst(
      frames: <Uint8List>[pass1Dng, pass2Dng],
      width: width,
      height: height,
      recipe: compositeRecipe,
      stockId: stockId,
      cropFactor: cropFactor,
      format: format,
      quality: quality,
    );
  }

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

  static rust_api.RawMetadataInfo _fallbackRawMetadata({
    required String deviceMake,
    required String deviceModel,
    required int sensorWidth,
    required int sensorHeight,
  }) =>
      rust_api.RawMetadataInfo(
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
      runWebWorkerWithSafeFallback<InMemoryRawCaptureOutput>(
        runWorker: () async {
          final workerOut = isTiff
              ? await _workerHost.developSingleBuffer(
                  bridge: _bridge,
                  op: FilmicWebWorkerOp.developDng,
                  bytes: bytes,
                  recipe: recipe,
                  stockId: stockId,
                  format: format,
                  quality: quality,
                  cropFactor: cropFactor,
                  inspectMetadata: true,
                )
              : await _workerHost.developBayerRaw(
                  bridge: _bridge,
                  rawBytes: bytes,
                  width: sensorWidth,
                  height: sensorHeight,
                  recipe: recipe,
                  stockId: stockId,
                  format: format,
                  quality: quality,
                  includeDng: includeDng,
                  cropFactor: cropFactor,
                  inspectMetadata: true,
                );
          if (workerOut == null) {
            return null;
          }
          final metadata = workerOut.metadata ??
              _fallbackRawMetadata(
                deviceMake: deviceMake,
                deviceModel: deviceModel,
                sensorWidth: sensorWidth,
                sensorHeight: sensorHeight,
              );
          return (developed: workerOut.developed, metadata: metadata);
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          return developInMemoryRawOrDngSync(
            _bridge,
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
        },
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
      runWebWorkerWithSafeFallback<rust_api.DevelopedPhotoResult>(
        runWorker: () async {
          final workerOut = await _workerHost.developSingleBuffer(
            bridge: _bridge,
            op: FilmicWebWorkerOp.developEncoded,
            bytes: encodedBytes,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: jpegQuality,
            cropFactor: cropFactor,
          );
          return workerOut?.developed;
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return _bridge.developEncodedPhoto(
            encodedBytes: encodedBytes,
            recipe: recipe,
            stockId: stockId,
            jpegQuality: jpegQuality,
            cropFactor: cropFactor,
            format: format,
          );
        },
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
      runWebWorkerWithSafeFallback<rust_api.DevelopedPhotoResult>(
        runWorker: () async {
          final workerOut = await _workerHost.developSingleBuffer(
            bridge: _bridge,
            op: FilmicWebWorkerOp.developDng,
            bytes: dngBytes,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: jpegQuality,
            cropFactor: cropFactor,
          );
          return workerOut?.developed;
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return _bridge.developDngFileBytes(
            dngBytes: dngBytes,
            recipe: recipe,
            stockId: stockId,
            jpegQuality: jpegQuality,
            cropFactor: cropFactor,
            format: format,
          );
        },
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
      runWebWorkerWithSafeFallback<SyntheticBurstCaptureOutput>(
        runWorker: () async {
          final workerOut = await _workerHost.developSingleBuffer(
            bridge: _bridge,
            op: isRaw
                ? FilmicWebWorkerOp.developDng
                : FilmicWebWorkerOp.developEncoded,
            bytes: bytes,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
            cropFactor: LayoutConstants.unscaledCropFactor,
            inspectMetadata: isRaw,
          );
          if (workerOut == null) {
            return null;
          }
          return (developed: workerOut.developed, metadata: workerOut.metadata);
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return developImportedPhotoSync(
            _bridge,
            bytes: bytes,
            isRaw: isRaw,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
          );
        },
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
      runWebWorkerWithSafeFallback<SyntheticBurstCaptureOutput>(
        runWorker: () async {
          final workerOut = await _workerHost.compositeFrames(
            bridge: _bridge,
            frames: frames,
            blendMode: blendMode,
            autoEv: autoEv,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
            cropFactor: cropFactor,
          );
          if (workerOut == null) {
            return null;
          }
          return (developed: workerOut.developed, metadata: workerOut.metadata);
        },
        runMainThreadFallback: () async {
          await _yieldFrame();
          _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
          return compositeFramesAndInspectSync(
            _bridge,
            frames: frames,
            blendMode: blendMode,
            autoEv: autoEv,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
            cropFactor: cropFactor,
          );
        },
      );
}
