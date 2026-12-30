import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/io_camera/engine_frame_stream_pump.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _hardwareChannel = MethodChannel(
  HardwareCameraChannelName.methods,
);
const MethodChannel _controlChannel = MethodChannel(
  HardwareCameraChannelName.control,
);

const int _sensorWidth = 4032;
const int _sensorHeight = 3024;
const int _frontSensorWidth = 3264;
const int _frontSensorHeight = 2448;
const int _sampleRgbWidth = 32;
const int _sampleRgbHeight = 24;
const int _rgbChannels = 3;
const int _backSensorMountDegrees = 90;
const int _frontSensorMountDegrees = 270;
const int _initialTextureId = 77;
const int _teleTextureId = 88;
const int _selfieTextureId = 99;
const int _initialRouteTextureId = 105;
const int _syntheticIso = 200;
const double _syntheticShutterS = 1.0 / 125.0;
const double _syntheticFocusM = 2.0;
const double _hwEvMin = -2.0;
const double _hwEvMax = 2.0;
const double _hwEvStep = 1.0 / 3.0;
const double _withinHwEv = 1.5;
const double _pushPullBaseEv = 1.2;
const double _photoDistinctContrast = 1.45;
const double _photoDistinctSaturation = 1.35;
const double _photoDistinctEv = -1.25;
const double _evTolerance = 1e-5;
const double _ultraWideFocalMm = 2.2;
const double _ultraWideSensorWMm = 4.95;
const double _ultraWideSensorHMm = 3.71;
const double _ultraWideEquivMm = 16.0;
const double _mainFocalMm = 6.8;
const double _mainSensorWMm = 10.2;
const double _mainSensorHMm = 7.65;
const double _mainEquivMm = 24.0;
const double _teleFocalMm = 18.0;
const double _teleSensorWMm = 6.23;
const double _teleSensorHMm = 4.67;
const double _teleEquivMm = 104.0;
const double _frontFocalMm = 2.7;
const double _frontSensorWMm = 3.74;
const double _frontSensorHMm = 2.81;
const double _frontEquivMm = 26.0;
const double _mainAperture = 1.7;
const double _teleAperture = 3.0;
const double _ultraWideAperture = 2.2;
const double _frontAperture = 2.0;
const double _testZoomFactor = 2.0;
const int _rgbStrideR = 7;
const int _rgbStrideG = 11;
const int _rgbStrideB = 13;
const int _rgbByteMask = 0xFF;
const int _pumpPollWaitMs = 40;
const int _pumpWakeWindowMs = 25;
const String _mainCameraId = '0';
const String _frontCameraId = '1';
const String _ultraWideCameraId = '2';
const String _teleCameraId = '4';
const String _deviceMake = 'Google';
const String _deviceModel = 'Pixel Fold';
const String _cfaRggb = 'RGGB';
const String _tempDirPrefix = 'filmic_s74_3_audit_';

Uint8List _buildPatternRgbBytes() {
  final bytes = Uint8List(_sampleRgbWidth * _sampleRgbHeight * _rgbChannels);
  for (var y = 0; y < _sampleRgbHeight; y++) {
    for (var x = 0; x < _sampleRgbWidth; x++) {
      final idx = (y * _sampleRgbWidth + x) * _rgbChannels;
      bytes[idx] = (x * _rgbStrideR) & _rgbByteMask;
      bytes[idx + 1] = (y * _rgbStrideG) & _rgbByteMask;
      bytes[idx + 2] = ((x + y) * _rgbStrideB) & _rgbByteMask;
    }
  }
  return bytes;
}

Map<String, Object?> _physicalCameraMap({
  required String cameraId,
  required CameraLensFacing facing,
  required double focalLengthMm,
  required double sensorWidthMm,
  required double sensorHeightMm,
  required double equivalentFocalMm,
  required double apertureFNumber,
  int pixelWidth = _sensorWidth,
  int pixelHeight = _sensorHeight,
}) => <String, Object?>{
  HardwareCameraKey.cameraId: cameraId,
  HardwareCameraKey.lensFacing: facing.wire,
  HardwareCameraKey.focalLengthMm: focalLengthMm,
  HardwareCameraKey.sensorWidthMm: sensorWidthMm,
  HardwareCameraKey.sensorHeightMm: sensorHeightMm,
  HardwareCameraKey.pixelWidth: pixelWidth,
  HardwareCameraKey.pixelHeight: pixelHeight,
  HardwareCameraKey.equivalentFocalMm: equivalentFocalMm,
  HardwareCameraKey.hasCalibratedFocalLength: true,
  HardwareCameraKey.apertureFNumber: apertureFNumber,
};

List<Map<String, Object?>> _rearPhysicalCameras() => <Map<String, Object?>>[
  _physicalCameraMap(
    cameraId: _ultraWideCameraId,
    facing: CameraLensFacing.back,
    focalLengthMm: _ultraWideFocalMm,
    sensorWidthMm: _ultraWideSensorWMm,
    sensorHeightMm: _ultraWideSensorHMm,
    equivalentFocalMm: _ultraWideEquivMm,
    apertureFNumber: _ultraWideAperture,
  ),
  _physicalCameraMap(
    cameraId: _mainCameraId,
    facing: CameraLensFacing.back,
    focalLengthMm: _mainFocalMm,
    sensorWidthMm: _mainSensorWMm,
    sensorHeightMm: _mainSensorHMm,
    equivalentFocalMm: _mainEquivMm,
    apertureFNumber: _mainAperture,
  ),
  _physicalCameraMap(
    cameraId: _teleCameraId,
    facing: CameraLensFacing.back,
    focalLengthMm: _teleFocalMm,
    sensorWidthMm: _teleSensorWMm,
    sensorHeightMm: _teleSensorHMm,
    equivalentFocalMm: _teleEquivMm,
    apertureFNumber: _teleAperture,
  ),
];

List<Map<String, Object?>> _frontPhysicalCameras() => <Map<String, Object?>>[
  _physicalCameraMap(
    cameraId: _frontCameraId,
    facing: CameraLensFacing.front,
    focalLengthMm: _frontFocalMm,
    sensorWidthMm: _frontSensorWMm,
    sensorHeightMm: _frontSensorHMm,
    equivalentFocalMm: _frontEquivMm,
    apertureFNumber: _frontAperture,
    pixelWidth: _frontSensorWidth,
    pixelHeight: _frontSensorHeight,
  ),
];

Map<String, Object?> _multiLensCapabilitiesMap({
  required String cameraId,
  required CameraLensFacing facing,
  PreviewRenderMode? previewRenderMode,
  int? previewTextureId,
}) {
  final isFront = facing == CameraLensFacing.front;
  return <String, Object?>{
    HardwareCameraKey.hasCameraHardware: true,
    HardwareCameraKey.supportsRawSensor: !isFront,
    HardwareCameraKey.cameraId: cameraId,
    HardwareCameraKey.activePhysicalCameraId: cameraId,
    HardwareCameraKey.deviceMake: _deviceMake,
    HardwareCameraKey.deviceModel: _deviceModel,
    HardwareCameraKey.cfaPattern: _cfaRggb,
    HardwareCameraKey.sensorWidth: isFront ? _frontSensorWidth : _sensorWidth,
    HardwareCameraKey.sensorHeight: isFront
        ? _frontSensorHeight
        : _sensorHeight,
    HardwareCameraKey.lensFacing: facing.wire,
    HardwareCameraKey.sensorOrientationDegrees: isFront
        ? _frontSensorMountDegrees
        : _backSensorMountDegrees,
    HardwareCameraKey.rawResolutionMode: RawResolutionMode.standard.wire,
    HardwareCameraKey.fallbackReason: null,
    HardwareCameraKey.supportsCameraFlip: true,
    HardwareCameraKey.physicalCameras: isFront
        ? _frontPhysicalCameras()
        : _rearPhysicalCameras(),
    HardwareCameraKey.exposureCompensationRangeStops: <String, Object?>{
      HardwareCameraKey.minEv: _hwEvMin,
      HardwareCameraKey.maxEv: _hwEvMax,
      HardwareCameraKey.stepEv: _hwEvStep,
    },
    if (previewRenderMode != null)
      HardwareCameraKey.previewRenderMode: previewRenderMode.wire,
    if (previewRenderMode != null)
      HardwareCameraKey.previewTextureId: previewTextureId,
  };
}

final class _ActiveRecipeAuditDriver implements ZslTextureCameraDriver {
  _ActiveRecipeAuditDriver({
    required this.syntheticDngBytes,
    required this.stagingDir,
  });

  final Uint8List syntheticDngBytes;
  final Directory stagingDir;
  int _captureSeq = 0;
  CapturedRgbCameraFrame? _latestFrame;
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  final StreamController<GravityVector> _gravity =
      StreamController<GravityVector>.broadcast();

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: _mainCameraId,
    deviceMake: _deviceMake,
    deviceModel: _deviceModel,
    cfaPattern: _cfaRggb,
    sensorWidth: _sensorWidth,
    sensorHeight: _sensorHeight,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
    exposureCompensationRangeStops: ExposureCompensationRange(
      minEv: _hwEvMin,
      maxEv: _hwEvMax,
      stepEv: _hwEvStep,
    ),
  );

  @override
  int? get previewTextureId => _initialTextureId;

  @override
  PreviewRenderMode get previewRenderMode => PreviewRenderMode.flutterTexture;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _caps;

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _latestFrame ??= CapturedRgbCameraFrame(
      width: _sampleRgbWidth,
      height: _sampleRgbHeight,
      rgbBytes: _buildPatternRgbBytes(),
      cameraId: _mainCameraId,
    );
    return true;
  }

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() => _frames.stream;

  @override
  Stream<GravityVector> gravityVectors() => _gravity.stream;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => _latestFrame;

  @override
  Future<HardwareCameraPhotoPayload> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    _captureSeq += 1;
    final path = '${stagingDir.path}/still_$_captureSeq.dng';
    File(path).writeAsBytesSync(syntheticDngBytes, flush: true);
    return HardwareCameraPhotoPayload(
      tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
      width: _sampleRgbWidth,
      height: _sampleRgbHeight,
      deviceMake: _deviceMake,
      deviceModel: _deviceModel,
      negatives: <CapturedNegative>[
        FileNegative(path: path, kind: NegativeKind.dng),
      ],
      sensorOrientation: SensorMountOrientation.deg90,
      lensFacing: CameraLensFacing.back,
    );
  }

  @override
  Future<bool> prepareShutterHalfPress() async => true;

  @override
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) async => null;

  @override
  void stopLiveStream() {}

  void dispose() {
    unawaited(_frames.close());
    unawaited(_gravity.close());
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  tearDown(() {
    messenger.setMockMethodCallHandler(_hardwareChannel, null);
    messenger.setMockMethodCallHandler(_controlChannel, null);
    EngineFrameStreamPump.setPausedOffscreen(false);
    EngineFrameStreamPump.setPreferFullRatePolling(false);
  });

  group('Track S74.3 Blocker 1 — Rust ACTIVE_RECIPE Non-Clobber Regressions', () {
    test(
      'Film Roll still capture, rewind develop, Darkroom photo edit, Log video develop, and live Push/Pull + Undo never clobber Rust ACTIVE_RECIPE while flutterTexture is active',
      () async {
        const bridge = FilmicBridgeService();
        final syntheticDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _sampleRgbWidth,
          height: _sampleRgbHeight,
          iso: _syntheticIso,
          shutterSpeedS: _syntheticShutterS,
          focusDistanceM: _syntheticFocusM,
        );
        final stagingDir = Directory.systemTemp.createTempSync(_tempDirPrefix);
        addTearDown(() {
          if (stagingDir.existsSync()) {
            stagingDir.deleteSync(recursive: true);
          }
        });

        final driver = _ActiveRecipeAuditDriver(
          syntheticDngBytes: syntheticDng,
          stagingDir: stagingDir,
        );
        addTearDown(driver.dispose);
        final service = CrossPlatformCameraService(driverOverride: driver);
        final locations = createTestStorageLocations();
        final container = createTestContainer(
          locations: locations,
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(service),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        // Seed a 10-bit Log video clip on Calibration Bench first so we can test
        // developSelectedLogVideoClip while flutterTexture is active.
        await selectCalibrationBench(container);
        ctrl.setCaptureMode(CaptureMode.video);
        if (!readState().logRecordingEnabled) {
          ctrl.toggleLogRecording();
        }
        await ctrl.toggleVideoCapture();
        await ctrl.toggleVideoCapture();
        final logClip = readState().capturedVideoClips.single;
        expect(logClip.is10BitLog, isTrue);

        // Connect live Android zero-copy Vulkan FlutterTexture in Photo mode.
        ctrl.setCaptureMode(CaptureMode.photo);
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
        expect(
          readState().livePreviewSurface,
          LivePreviewSurface.flutterTexture,
        );

        // (a) Film Roll still capture with active expired character & within-range HW EV.
        ctrl.selectFilmStock(FilmStockId.golden200);
        ctrl.setExposureCompensation(_withinHwEv);
        expect(bridge.activeRecipe().filmStock, FilmStockId.golden200);
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        await ctrl.loadFilmRoll(
          capacity: FilmRollCapacity.exp24,
          expiry: FilmExpiryLevel.expired15y,
          authenticLeader: true,
        );
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
        expect(readState().capturedRoll, isNotEmpty);

        // Rust ACTIVE_RECIPE must NOT be overwritten with raw +1.5 EV or expired-roll look.
        final afterRollCapture = bridge.activeRecipe();
        expect(afterRollCapture.filmStock, FilmStockId.golden200);
        expect(
          afterRollCapture.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Rewinding & developing roll with Push +2 must NOT clobber live ACTIVE_RECIPE.
        await ctrl.developRewoundRoll(pushPull: FilmPushPullStop.push2);
        await ctrl.waitForPendingCaptureFlushes();
        final afterRollDevelop = bridge.activeRecipe();
        expect(afterRollDevelop.filmStock, FilmStockId.golden200);
        expect(
          afterRollDevelop.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );
        await ctrl.unloadFilmRoll();

        // (b) Darkroom photo edit entry, edits, push/pull, undo, revert, and exit.
        // Switch live camera to Chrome 64 (+1.5 HW EV -> residual 0.0) while the
        // captured roll photo retains Golden 200.
        ctrl.selectFilmStock(FilmStockId.chrome64);
        ctrl.setExposureCompensation(_withinHwEv);
        final liveChromeBaseline = bridge.activeRecipe();
        expect(liveChromeBaseline.filmStock, FilmStockId.chrome64);
        expect(
          liveChromeBaseline.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Track every state transition during openSelectedPhotoInFilmLab to prove
        // Rust ACTIVE_RECIPE NEVER briefly sees the edited photo's recipe.
        final observedRustStocksDuringPhotoEdit = <FilmStockId?>[];
        final sub = container.listen<FilmicStudioState>(
          filmicStudioControllerProvider,
          (_, next) {
            if (next.activeWorkspace == WorkspaceTab.filmLab) {
              observedRustStocksDuringPhotoEdit.add(
                bridge.activeRecipe().filmStock,
              );
            }
          },
        );
        addTearDown(sub.close);

        ctrl.openSelectedPhotoInFilmLab();
        expect(readState().filmLabGradesSelectedPhoto, isTrue);
        expect(bridge.activeRecipe().filmStock, FilmStockId.chrome64);
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        ctrl.selectFilmStock(FilmStockId.streetNeg);
        ctrl.updateRecipe(
          readState().activeRecipe.copyWith(
            contrast: _photoDistinctContrast,
            saturation: _photoDistinctSaturation,
            exposureCompensation: _photoDistinctEv,
          ),
        );
        ctrl.selectPushPullStop(FilmPushPullStop.push2);
        ctrl.undoEdit();
        ctrl.revertPhotoEdit();
        expect(bridge.activeRecipe().filmStock, FilmStockId.chrome64);
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(0.0, _evTolerance),
        );
        expect(
          bridge.activeRecipe().contrast,
          closeTo(liveChromeBaseline.contrast, _evTolerance),
        );

        ctrl.finishPhotoEdit(
          keepChanges: false,
          returnTo: WorkspaceTab.viewfinder,
        );
        expect(readState().filmLabGradesSelectedPhoto, isFalse);
        expect(
          observedRustStocksDuringPhotoEdit,
          everyElement(FilmStockId.chrome64),
        );
        expect(bridge.activeRecipe().filmStock, FilmStockId.chrome64);
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // (c) Log video clip develop with a different stock must NOT clobber live ACTIVE_RECIPE.
        final developedClip = await ctrl.developSelectedLogVideoClip(
          clipId: logClip.id,
          targetStockId: FilmStockId.tungsten800T,
        );
        expect(developedClip, isNotNull);
        final afterLogDevelop = bridge.activeRecipe();
        expect(afterLogDevelop.filmStock, FilmStockId.chrome64);
        expect(
          afterLogDevelop.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // (d) Live Push/Pull & Undo while flutterTexture is active must NEVER push raw EV
        //     or unpushed _recipeBeforePushPull baseline to Rust ACTIVE_RECIPE.
        ctrl.selectFilmStock(FilmStockId.golden200);
        ctrl.setExposureCompensation(_pushPullBaseEv);
        final boxContrast = bridge.activeRecipe().contrast;
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Push +1 -> +1.80 EV (still within [-2, +2] HW range -> 0.0 residual EV).
        ctrl.selectPushPullStop(FilmPushPullStop.push1);
        final afterPush1 = bridge.activeRecipe();
        expect(afterPush1.exposureCompensation, closeTo(0.0, _evTolerance));
        expect(afterPush1.contrast, greaterThan(boxContrast));

        // Push +2 -> +2.35 EV (+0.35 residual EV beyond +2.0 HW ceiling).
        ctrl.selectPushPullStop(FilmPushPullStop.push2);
        final afterPush2 = bridge.activeRecipe();
        final expectedPush2Residual =
            readState().activeRecipe.exposureCompensation - _hwEvMax;
        expect(expectedPush2Residual, greaterThan(0.0));
        expect(
          afterPush2.exposureCompensation,
          closeTo(expectedPush2Residual, _evTolerance),
        );

        // Undo back to Push +1 -> residual EV returns to 0.0 (never raw +1.80 or unpushed).
        expect(ctrl.undoEdit(), isTrue);
        final afterUndoToPush1 = bridge.activeRecipe();
        expect(
          afterUndoToPush1.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );
        expect(afterUndoToPush1.contrast, greaterThan(boxContrast));

        // Undo back to Box Speed -> restores box contrast and 0.0 residual EV.
        expect(ctrl.undoEdit(), isTrue);
        final afterUndoToBox = bridge.activeRecipe();
        expect(afterUndoToBox.exposureCompensation, closeTo(0.0, _evTolerance));
        expect(afterUndoToBox.contrast, closeTo(boxContrast, _evTolerance));
      },
    );
  });

  group(
    'Track S74.3 Blocker 2 — EngineFrameStreamPump preferFullRate Forwarding',
    () {
      testWidgets(
        'forwards HardwareCameraArg.preferFullRate on pollPreviewFrame and wakes early on setPreferFullRatePolling and setZoomFactor',
        (tester) async {
          final receivedPreferFullRate = <Object?>[];
          messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
            if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
              final args = call.arguments as Map<Object?, Object?>?;
              receivedPreferFullRate.add(
                args?[HardwareCameraArg.preferFullRate],
              );
              return <String, Object?>{
                HardwareCameraKey.width: _sampleRgbWidth,
                HardwareCameraKey.height: _sampleRgbHeight,
                HardwareCameraKey.rgbBytes: _buildPatternRgbBytes(),
                HardwareCameraKey.cropFactor:
                    LayoutConstants.unscaledCropFactor,
                HardwareCameraKey.cameraId: _mainCameraId,
              };
            }
            if (call.method == HardwareCameraMethod.setZoomFactor.wire) {
              return true;
            }
            return null;
          });

          EngineFrameStreamPump.setPausedOffscreen(false);
          EngineFrameStreamPump.setPreferFullRatePolling(false);

          final sink = StreamController<CapturedRgbCameraFrame>.broadcast();
          final sub = sink.stream.listen((_) {});
          addTearDown(sub.cancel);
          addTearDown(sink.close);
          var streaming = true;

          final pump = EngineFrameStreamPump(
            channel: _hardwareChannel,
            previewFramesSink: sink,
            pollInterval: livePreviewPollInterval,
            pollIntervalResolver: () =>
                EngineFrameStreamPump.preferFullRatePolling
                ? livePreviewPollInterval
                : EngineFrameStreamPump.textureScopePollInterval,
            decodeFrame: decodePreviewFrame,
            onFramePolled: (_) {},
          );

          pump.schedulePump(
            usesNativeChannel: true,
            isStreaming: () => streaming,
          );
          await tester.pump(const Duration(milliseconds: _pumpPollWaitMs));
          expect(receivedPreferFullRate, isNotEmpty);
          expect(receivedPreferFullRate.last, isFalse);

          // Changing zoom wakes the throttled wait early before the 90ms interval expires.
          final pollsBeforeZoom = receivedPreferFullRate.length;
          final androidCam = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );
          addTearDown(androidCam.dispose);
          expect(await androidCam.setZoomFactor(_testZoomFactor), isTrue);
          await tester.pump(const Duration(milliseconds: _pumpWakeWindowMs));
          expect(receivedPreferFullRate.length, greaterThan(pollsBeforeZoom));

          // Entering overlay/compare mode switches to preferFullRate = true immediately.
          EngineFrameStreamPump.setPreferFullRatePolling(true);
          await tester.pump(const Duration(milliseconds: _pumpPollWaitMs));
          expect(receivedPreferFullRate.last, isTrue);

          streaming = false;
          pump.stop();
          await tester.pump();
        },
      );
    },
  );

  group(
    'Track S74.3 Blocker 3 — Lens Switch, Initial Route & Selfie Flip Texture Propagation',
    () {
      test(
        'routeLensLatestWins, flipCameraLensFacing, and initial lens route immediately propagate livePreviewSurface, previewTextureId, and mid-switch fallback',
        () async {
          var activeCameraId = _mainCameraId;
          var activeFacing = CameraLensFacing.back;
          var activeMode = PreviewRenderMode.flutterTexture;
          int? activeTextureId = _initialTextureId;
          var fallbackOnNextRearFlip = false;
          var fallbackOnNextUltraWideSwitch = false;
          final startLiveStreamFacings = <String?>[];

          messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
            if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
              final args = call.arguments as Map<Object?, Object?>?;
              final requestedFacingWire =
                  args?[HardwareCameraArg.lensFacing] as String?;
              final requestedFacing =
                  requestedFacingWire == CameraLensFacing.front.wire
                  ? CameraLensFacing.front
                  : CameraLensFacing.back;
              final probeCamId = requestedFacing == CameraLensFacing.front
                  ? _frontCameraId
                  : activeCameraId;
              return _multiLensCapabilitiesMap(
                cameraId: probeCamId,
                facing: requestedFacing,
                previewRenderMode: activeMode,
                previewTextureId: activeTextureId,
              );
            }
            if (call.method == HardwareCameraMethod.startLiveStream.wire) {
              final args = call.arguments as Map<Object?, Object?>?;
              startLiveStreamFacings.add(
                args?[HardwareCameraArg.lensFacing] as String?,
              );
              return <String, Object?>{
                HardwareCameraKey.started: true,
                HardwareCameraKey.previewRenderMode: activeMode.wire,
                HardwareCameraKey.previewTextureId: activeTextureId,
              };
            }
            if (call.method == HardwareCameraMethod.selectPhysicalCamera.wire) {
              final args = call.arguments as Map<Object?, Object?>;
              final targetId = args[HardwareCameraArg.cameraId] as String;
              activeCameraId = targetId;
              activeFacing = targetId == _frontCameraId
                  ? CameraLensFacing.front
                  : CameraLensFacing.back;
              if (fallbackOnNextRearFlip && targetId != _frontCameraId) {
                activeMode = PreviewRenderMode.engineFrameStream;
                activeTextureId = null;
              } else if (targetId == _ultraWideCameraId &&
                  fallbackOnNextUltraWideSwitch) {
                activeMode = PreviewRenderMode.engineFrameStream;
                activeTextureId = null;
              } else if (targetId == _teleCameraId) {
                activeMode = PreviewRenderMode.flutterTexture;
                activeTextureId = _teleTextureId;
              } else if (targetId == _frontCameraId) {
                activeMode = PreviewRenderMode.flutterTexture;
                activeTextureId = _selfieTextureId;
              }
              return _multiLensCapabilitiesMap(
                cameraId: activeCameraId,
                facing: activeFacing,
                previewRenderMode: activeMode,
                previewTextureId: activeTextureId,
              );
            }
            if (call.method == HardwareCameraMethod.setZoomFactor.wire ||
                call.method == HardwareCameraMethod.setExposureBias.wire ||
                call.method ==
                    HardwareCameraMethod.setAutoExposureLimits.wire ||
                call.method ==
                    HardwareCameraMethod.setFlashConfiguration.wire ||
                call.method == HardwareCameraMethod.stopLiveStream.wire) {
              return true;
            }
            return null;
          });

          final platformController = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );
          final service = CrossPlatformCameraService(
            controllerOverride: platformController,
          );
          final container = createTestContainer(
            installCameraMock: false,
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWithValue(service),
            ],
          );
          addTearDown(container.dispose);

          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          FilmicStudioState readState() =>
              container.read(filmicStudioControllerProvider);

          await ctrl.connectLiveCamera();
          expect(
            readState().livePreviewSurface,
            LivePreviewSurface.flutterTexture,
          );
          expect(readState().previewTextureId, _initialTextureId);
          expect(
            readState().previewRenderMode,
            PreviewRenderMode.flutterTexture,
          );

          // 1. routeLensLatestWins -> 104mm tele updates previewTextureId to 88 immediately.
          final teleStop = readState().nativeStopForCamera(_teleCameraId)!;
          await ctrl.routeLensLatestWins(teleStop);
          expect(
            readState().livePreviewSurface,
            LivePreviewSurface.flutterTexture,
          );
          expect(readState().previewTextureId, _teleTextureId);
          expect(
            readState().previewRenderMode,
            PreviewRenderMode.flutterTexture,
          );

          // 2. flipCameraLensFacing -> Selfie updates previewTextureId to 99 immediately.
          await ctrl.flipCameraLensFacing();
          expect(
            readState().hardwareCapabilities.lensFacing,
            CameraLensFacing.front,
          );
          expect(
            readState().livePreviewSurface,
            LivePreviewSurface.flutterTexture,
          );
          expect(readState().previewTextureId, _selfieTextureId);
          expect(
            readState().previewRenderMode,
            PreviewRenderMode.flutterTexture,
          );

          // 2b. Rotating / folding while on front camera keeps front lensFacing (never reverts to back).
          await ctrl.adaptViewfinderOrientation(isLandscape: true);
          expect(startLiveStreamFacings.last, CameraLensFacing.front.wire);
          expect(
            readState().hardwareCapabilities.lensFacing,
            CameraLensFacing.front,
          );
          expect(readState().previewTextureId, _selfieTextureId);

          // 3. flipCameraLensFacing -> back with native fallback switches immediately to bitmapFrames.
          fallbackOnNextRearFlip = true;
          activeCameraId = _mainCameraId;
          await ctrl.flipCameraLensFacing();
          expect(
            readState().hardwareCapabilities.lensFacing,
            CameraLensFacing.back,
          );
          expect(
            readState().livePreviewSurface,
            LivePreviewSurface.bitmapFrames,
          );
          expect(readState().previewTextureId, isNull);
          expect(
            readState().previewRenderMode,
            PreviewRenderMode.engineFrameStream,
          );
          expect(EngineFrameStreamPump.preferFullRatePolling, isTrue);

          // 4. Reconnect with texture & test mid-switch fallback on routeLensLatestWins(16mm).
          fallbackOnNextRearFlip = false;
          fallbackOnNextUltraWideSwitch = true;
          activeCameraId = _mainCameraId;
          activeMode = PreviewRenderMode.flutterTexture;
          activeTextureId = _initialTextureId;
          await ctrl.connectLiveCamera();
          expect(readState().previewTextureId, _initialTextureId);

          final ultraWideStop = readState().nativeStopForCamera(
            _ultraWideCameraId,
          )!;
          await ctrl.routeLensLatestWins(ultraWideStop);
          expect(
            readState().livePreviewSurface,
            LivePreviewSurface.bitmapFrames,
          );
          expect(readState().previewTextureId, isNull);
          expect(
            readState().previewRenderMode,
            PreviewRenderMode.engineFrameStream,
          );
          expect(EngineFrameStreamPump.preferFullRatePolling, isTrue);
        },
      );

      test(
        'initial lens route (_dispatchInitialLensRoute) propagates updated previewTextureId when boot camera differs from default main lens',
        () async {
          var selectCalls = 0;
          var expectInitialRouteReconnect = false;
          final reconnectRouteSelected = Completer<void>();
          messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
            if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
              return _multiLensCapabilitiesMap(
                cameraId: _ultraWideCameraId,
                facing: CameraLensFacing.back,
                previewRenderMode: PreviewRenderMode.flutterTexture,
                previewTextureId: _initialTextureId,
              );
            }
            if (call.method == HardwareCameraMethod.startLiveStream.wire) {
              return <String, Object?>{
                HardwareCameraKey.started: true,
                HardwareCameraKey.previewRenderMode:
                    PreviewRenderMode.flutterTexture.wire,
                HardwareCameraKey.previewTextureId: _initialTextureId,
              };
            }
            if (call.method == HardwareCameraMethod.selectPhysicalCamera.wire) {
              selectCalls += 1;
              final args = call.arguments as Map<Object?, Object?>;
              final targetId = args[HardwareCameraArg.cameraId] as String;
              final isReconnectRoute = expectInitialRouteReconnect;
              if (isReconnectRoute && !reconnectRouteSelected.isCompleted) {
                reconnectRouteSelected.complete();
              }
              return _multiLensCapabilitiesMap(
                cameraId: targetId,
                facing: CameraLensFacing.back,
                previewRenderMode: PreviewRenderMode.flutterTexture,
                previewTextureId: isReconnectRoute
                    ? _initialRouteTextureId
                    : _teleTextureId,
              );
            }
            if (call.method == HardwareCameraMethod.setZoomFactor.wire ||
                call.method == HardwareCameraMethod.setExposureBias.wire ||
                call.method ==
                    HardwareCameraMethod.setAutoExposureLimits.wire ||
                call.method ==
                    HardwareCameraMethod.setFlashConfiguration.wire ||
                call.method == HardwareCameraMethod.stopLiveStream.wire) {
              return true;
            }
            return null;
          });

          final platformController = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );
          final service = CrossPlatformCameraService(
            controllerOverride: platformController,
          );
          final container = createTestContainer(
            installCameraMock: false,
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWithValue(service),
            ],
          );
          addTearDown(container.dispose);

          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          // Settle initial session lens on 104mm tele so reconnect opens default
          // camera '2' (16mm) with texture 77 and _dispatchInitialLensRoute switches
          // back to '4' returning texture 105.
          await ctrl.connectLiveCamera();
          final teleStop = container
              .read(filmicStudioControllerProvider)
              .nativeStopForCamera(_teleCameraId)!;
          await ctrl.routeLensLatestWins(teleStop);
          expect(selectCalls, 1);

          expectInitialRouteReconnect = true;
          await ctrl.connectLiveCamera();
          await reconnectRouteSelected.future;
          await Future<void>.delayed(Duration.zero);

          final state = container.read(filmicStudioControllerProvider);
          expect(selectCalls, 2);
          expect(state.livePreviewSurface, LivePreviewSurface.flutterTexture);
          expect(state.previewTextureId, _initialRouteTextureId);
          expect(state.previewRenderMode, PreviewRenderMode.flutterTexture);
        },
      );
    },
  );
}
