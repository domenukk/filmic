import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _frameW = 32;
const int _frameH = 24;
const int _rgbCh = 3;
const int _stepR = 7;
const int _stepG = 13;
const int _stepB = 19;
const int _mask8 = 0xFF;
const int _sensorW = 4000;
const int _sensorH = 3000;
const int _orient90 = 90;
const double _minDiopters = 10.0;
const int _preGraceDeltaMs = 50;
const int _postGraceDeltaMs = 100;
const double _eps = 1e-4;
const double _regionTol = 0.02;
const int _dngW = 64;
const int _dngH = 48;
const int _dngIso = 200;
const double _dngShutterS = 1.0 / 125.0;
const double _dngFocusM = 1.5;
const int _batchSeed = 2026;
const int _penultimateExp36 = 35;
const int _fullExp36 = 36;
const double _leaderMinDeltaLeak = 0.4;
const double _editedHalation = 0.62;
const double _editedContrast = 1.18;
const String _tokyoCaption = 'Tokyo Midnight Roll';
const String _tokyoTimestamp = '2025-10-14 21:30:45 +09:00';
const String _expectedExifDate = '2025:10:14 21:30:45';
const String _expectedExifOffset = '+09:00';
const int _jstOffsetMin = 540;
const int _expectedTokyoEpochMs = 1760445045000;
const String _tokyoGps = '35.6762, 139.6503, 44m';
const double _tokyoLat = 35.6762;
const double _tokyoLon = 139.6503;
const double _gpsTol = 1e-3;
const String _xmpCaptionAttr = 'filmic:UserCaption="Tokyo Midnight Roll"';
const String _xmpGpsAttr = 'filmic:GpsIso6709=';
const String _expectedHalMake = 'Google';
const String _expectedHalModel = 'Cuttlefish Delayed Hal';
const Size _landscapeViewport = Size(844.0, 390.0);
const Size _portraitViewport = Size(360.0, 480.0);
const Offset _offCenterTap = Offset(0.28, 0.72);
const Offset _lockPoint = Offset(0.32, 0.68);
const double _faceX = 0.25;
const double _faceY = 0.30;
const Offset _faceCenter = Offset(_faceX, _faceY);
const Offset _bgTap = Offset(0.80, 0.75);
const double _faceW = 0.18;
const double _faceH = 0.22;
const double _faceConf = 0.94;
const double _meteringHalfNorm = 0.075;

FilmicStudioState _s(ProviderContainer c) =>
    c.read(filmicStudioControllerProvider);
FocusExposureHudState _hud(ProviderContainer c) => _s(c).focusExposureHud;

Uint8List _patternRgb() {
  final rgb = Uint8List(_frameW * _frameH * _rgbCh);
  for (var i = 0; i < rgb.length; i += _rgbCh) {
    rgb[i] = (i * _stepR) & _mask8;
    rgb[i + 1] = (i * _stepG) & _mask8;
    rgb[i + 2] = (i * _stepB) & _mask8;
  }
  return rgb;
}

Map<String, Object?> _androidCapsPayload() => <String, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.cameraId: '0',
  HardwareCameraKey.deviceMake: 'Google',
  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: _sensorW,
  HardwareCameraKey.sensorHeight: _sensorH,
  HardwareCameraKey.lensFacing: 'back',
  HardwareCameraKey.sensorOrientationDegrees: _orient90,
  HardwareCameraKey.rawResolutionMode: 'standard',
  HardwareCameraKey.supportsFocusRegions: true,
  HardwareCameraKey.supportsExposureRegions: true,
  HardwareCameraKey.supportsAeLock: true,
  HardwareCameraKey.supportsAfLock: true,
  HardwareCameraKey.supportsFaceDetection: true,
  HardwareCameraKey.minFocusDistanceDiopters: _minDiopters,
};

SensorRegion _expectedFaceSensorRegion(Size viewport) => mapViewPointToSensor(
  point: const ViewPoint(xNorm: _faceX, yNorm: _faceY),
  transform: ViewTransform(
    viewportWidth: viewport.width,
    viewportHeight: viewport.height,
    sensorWidth: _sensorW,
    sensorHeight: _sensorH,
    fit: PreviewFit.cover,
    cropFactor: LayoutConstants.unscaledCropFactor,
    aspect: AspectFrame.native,
    sensorOrientationDegrees: _orient90,
    lensFacing: LensFacing.back,
    captureOrientation: CaptureOrientation.deg0,
    regionHalfSizeNorm: _meteringHalfNorm,
  ),
);

void _assertStampedPhotoOnDisk(
  StorageLocations locations,
  String frameId,
  PhotoFileFormat format, {
  String? expectedMake,
  String? expectedModel,
}) {
  const bridge = FilmicBridgeService();
  final fileName = format == PhotoFileFormat.webp
      ? StorageConstants.rollDevelopedWebpFileName
      : StorageConstants.rollDevelopedFileName;
  final path = <String>[
    frameId,
    fileName,
  ].fold(locations.rollDir, joinStoragePath);
  final bytes = File(path).readAsBytesSync();
  final ascii = latin1.decode(bytes, allowInvalid: true);
  expect(bridge.extractPhotoUserCaption(bytes), equals(_tokyoCaption));
  expect(ascii, contains(_xmpCaptionAttr));
  expect(ascii, contains(_xmpGpsAttr));
  expect(ascii, contains(_expectedExifDate));
  expect(ascii, contains(_expectedExifOffset));
  final exif = FmcExifParser.parse(bytes);
  expect(exif.utcOffsetMinutes, equals(_jstOffsetMin));
  expect(
    exif.capturedAtUtc?.millisecondsSinceEpoch,
    equals(_expectedTokyoEpochMs),
  );
  expect(exif.gps?.latitudeDeg, closeTo(_tokyoLat, _gpsTol));
  expect(exif.gps?.longitudeDeg, closeTo(_tokyoLon, _gpsTol));
  if (expectedMake != null) {
    expect(exif.make, isNot(equals(AppConstants.appTitle)));
    expect(exif.make, equals(expectedMake));
  }
  if (expectedModel != null) {
    expect(exif.model, isNot(equals(AppConstants.appTitle)));
    expect(exif.model, equals(expectedModel));
  }
}

final class _OrderedHalCameraService extends RecordingCameraService {
  int cancelHalfPressCalls = 0;

  @override
  Future<bool> setAeAfLock({required bool locked}) {
    callOrderLog.add('setAeAfLock:$locked');
    return super.setAeAfLock(locked: locked);
  }

  @override
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
    bool continuousTracking = false,
  }) {
    callOrderLog.add('setFocusMeteringPoint');
    return super.setFocusMeteringPoint(
      normX: normX,
      normY: normY,
      sensorLeft: sensorLeft,
      sensorTop: sensorTop,
      sensorRight: sensorRight,
      sensorBottom: sensorBottom,
      continuousTracking: continuousTracking,
    );
  }

  @override
  Future<bool> cancelShutterHalfPress() async {
    cancelHalfPressCalls += 1;
    return true;
  }
}

final class _RapidFileNegativeDriver extends DelayedHardwareCameraDriver {
  _RapidFileNegativeDriver({
    required super.sampleRgbFrame,
    required this.dngBytes,
    required this.stagingDir,
  }) : super(sampleEncodedBytes: dngBytes) {
    captureGate.complete();
  }

  final Uint8List dngBytes;
  final Directory stagingDir;
  int shotSeq = 0;
  bool failNext = false;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    if (failNext) {
      failNext = false;
      throw const HardwareCaptureFailedException(
        code: 'SENSOR_ERROR',
        message: 'Simulated sensor capture failure',
      );
    }
    shotSeq += 1;
    final dngPath = '${stagingDir.path}/shot_$shotSeq.dng';
    File(dngPath).writeAsBytesSync(dngBytes, flush: true);
    fileNegativeOverride = FileNegative(path: dngPath, kind: NegativeKind.dng);
    return super.captureStillPhoto(request);
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel(HardwareCameraChannelName.methods);
  setUpAll(() async => FilmicBridgeService.ensureInitialized());
  setUp(installDefaultMockCameraChannel);

  Future<
    (ProviderContainer, FilmicStudioController, PlatformWebCameraController)
  >
  mountMockAndroidLive({Completer<bool>? Function()? focusGate}) async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _androidCapsPayload();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewRenderMode: 'engineFrameStream',
            };
          }
          if (call.method == HardwareCameraMethod.setFocusMeteringPoint.wire) {
            return focusGate?.call()?.future ?? true;
          }
          return true;
        });
    final cam = PlatformWebCameraController(
      platformOverride: HostCameraPlatform.android,
    );
    addTearDown(cam.dispose);
    final c = createTestContainer(
      installCameraMock: false,
      extraOverrides: <Override>[
        crossPlatformCameraServiceProvider.overrideWithValue(
          CrossPlatformCameraService(controllerOverride: cam),
        ),
      ],
    );
    final ctrl = c.read(filmicStudioControllerProvider.notifier);
    await ctrl.connectLiveCamera();
    return (c, ctrl, cam);
  }

  test(
    'P0 Bug A: afSceneChanged grace gate protects in-flight & <600ms lock',
    () async {
      var now = DateTime.fromMillisecondsSinceEpoch(
        _expectedTokyoEpochMs,
        isUtc: true,
      );
      Completer<bool>? pendingFocusGate;
      final (c, ctrl, cam) = await mountMockAndroidLive(
        focusGate: () => pendingFocusGate,
      );
      ctrl.debugClockNow = () => now;
      final sceneFrame = CapturedRgbCameraFrame(
        width: _frameW,
        height: _frameH,
        rgbBytes: _patternRgb(),
        cameraId: '0',
        afSceneChanged: true,
      );

      pendingFocusGate = Completer<bool>();
      final tapFuture = ctrl.tapFocusAndMeterAt(_offCenterTap);
      final expectedRegion = _hud(c).lastMappedSensorRegion!;

      now = now.add(const Duration(milliseconds: 1));
      cam.notifyDesktopFrameAvailable(sceneFrame);
      await Future<void>.delayed(Duration.zero);
      expect(_hud(c).focusReticleNormalized, equals(_offCenterTap));
      expect(
        _hud(c).lastMappedSensorRegion!.normX,
        closeTo(expectedRegion.normX, _eps),
      );

      pendingFocusGate.complete(true);
      pendingFocusGate = null;
      await tapFuture;
      expect(_hud(c).afLocked, isTrue);

      now = now.add(
        const Duration(
          milliseconds:
              LayoutConstants.afSceneChangeReleaseGracePeriodMs -
              _preGraceDeltaMs,
        ),
      );
      cam.notifyDesktopFrameAvailable(sceneFrame);
      await Future<void>.delayed(Duration.zero);
      expect(_hud(c).focusReticleNormalized, equals(_offCenterTap));

      now = now.add(const Duration(milliseconds: _postGraceDeltaMs));
      final passiveScanSceneFrame = CapturedRgbCameraFrame(
        width: _frameW,
        height: _frameH,
        rgbBytes: _patternRgb(),
        cameraId: '0',
        afSceneChanged: true,
        hardwareAfState: HardwareAfState.passiveScan,
      );
      cam.notifyDesktopFrameAvailable(passiveScanSceneFrame);
      await Future<void>.delayed(Duration.zero);
      expect(_hud(c).focusReticleNormalized, isNull);
      expect(_hud(c).lastMappedSensorRegion!.normX, closeTo(0.5, _eps));
      expect(_hud(c).lastMappedSensorRegion!.normY, closeTo(0.5, _eps));
    },
  );

  test(
    'P0 Bug C & Bug 3.2: AE·AF L tap unlock order & cancelHalfPress routing',
    () async {
      final hal = _OrderedHalCameraService();
      final c = createTestContainer(
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(hal),
        ],
      );
      await selectCalibrationBench(c);
      final ctrl = c.read(filmicStudioControllerProvider.notifier);

      await ctrl.toggleAeAfLock(atPoint: _lockPoint);
      expect(_hud(c).aeAfLocked, isTrue);

      hal.callOrderLog.clear();
      await ctrl.tapFocusAndMeterAt(_offCenterTap);
      final unlockIdx = hal.callOrderLog.indexOf('setAeAfLock:false');
      final focusIdx = hal.callOrderLog.indexOf('setFocusMeteringPoint');
      expect(unlockIdx, greaterThanOrEqualTo(0));
      expect(focusIdx, greaterThan(unlockIdx));
      expect(_hud(c).aeAfLocked, isFalse);

      expect(
        decodeHardwareShutterEvent('cancelHalfPress')?.action,
        HardwareShutterAction.cancelHalfPress,
      );
      expect(
        decodeHardwareShutterEvent(<Object?, Object?>{
          HardwareCameraArg.shutterAction: 'cancelHalfPress',
        })?.action,
        HardwareShutterAction.cancelHalfPress,
      );
      hal
        ..emitHardwareShutterEventForTesting(
          const HardwareShutterEvent(
            action: HardwareShutterAction.halfPressFocus,
          ),
        )
        ..emitHardwareShutterEventForTesting(
          const HardwareShutterEvent(
            action: HardwareShutterAction.cancelHalfPress,
          ),
        );
      expect(hal.cancelHalfPressCalls, equals(1));

      ctrl.selectWorkspace(WorkspaceTab.darkroom);
      hal.emitHardwareShutterEventForTesting(
        const HardwareShutterEvent(
          action: HardwareShutterAction.cancelHalfPress,
        ),
      );
      expect(hal.cancelHalfPressCalls, equals(1));
    },
  );

  test(
    'P0 Bug D: Face Priority preserves background tap & caches viewportSize',
    () async {
      final (c, ctrl, cam) = await mountMockAndroidLive();
      await ctrl.setAfTrackingMode(AfTrackingMode.facePriority);
      const hwFace = HardwareFaceRect(
        centerXNorm: _faceX,
        centerYNorm: _faceY,
        widthNorm: _faceW,
        heightNorm: _faceH,
        confidence: _faceConf,
      );
      final faceFrame = CapturedRgbCameraFrame(
        width: _frameW,
        height: _frameH,
        rgbBytes: _patternRgb(),
        cameraId: '0',
        detectedFaces: const <HardwareFaceRect>[hwFace],
      );

      cam.notifyDesktopFrameAvailable(faceFrame);
      await Future<void>.delayed(Duration.zero);
      expect(_hud(c).trackedSubject?.trackingLocked, isTrue);

      await ctrl.tapFocusAndMeterAt(_bgTap, viewportSize: _landscapeViewport);
      final bgRegion = _hud(c).lastMappedSensorRegion!;
      for (var i = 0; i < 2; i++) {
        cam.notifyDesktopFrameAvailable(faceFrame);
        await Future<void>.delayed(Duration.zero);
      }
      expect(_hud(c).focusReticleNormalized, equals(_bgTap));
      expect(_hud(c).trackedSubject, isNull);
      expect(
        _hud(c).lastMappedSensorRegion!.normX,
        closeTo(bgRegion.normX, _eps),
      );
      expect(
        _hud(c).lastMappedSensorRegion!.normY,
        closeTo(bgRegion.normY, _eps),
      );

      await ctrl.tapFocusAndMeterAt(_faceCenter);
      cam.notifyDesktopFrameAvailable(faceFrame);
      await Future<void>.delayed(Duration.zero);
      expect(_hud(c).trackedSubject?.trackingLocked, isTrue);
      expect(_hud(c).trackedSubject?.subjectKind, TrackedSubjectKind.face);

      final landscapeFace = _expectedFaceSensorRegion(_landscapeViewport);
      final portraitFace = _expectedFaceSensorRegion(_portraitViewport);
      expect(
        (landscapeFace.normX - portraitFace.normX).abs(),
        greaterThan(_regionTol),
      );
      await ctrl.clearTapFocusReticle();
      expect(
        _hud(c).lastMappedSensorRegion!.normX,
        closeTo(landscapeFace.normX, _regionTol),
      );

      final transposedPortraitViewport = Size(
        _landscapeViewport.height,
        _landscapeViewport.width,
      );
      final transposedPortraitFace = _expectedFaceSensorRegion(
        transposedPortraitViewport,
      );
      expect(
        (landscapeFace.normX - transposedPortraitFace.normX).abs(),
        greaterThan(_regionTol),
      );
      await ctrl.adaptViewfinderOrientation(isLandscape: false);
      await ctrl.clearTapFocusReticle();
      expect(
        _hud(c).lastMappedSensorRegion!.normX,
        closeTo(transposedPortraitFace.normX, _regionTol),
      );
    },
  );

  test(
    'Bug 3.1: synchronous roll 1->2 & 36->37 reservation + failure rollback',
    () async {
      final dngBytes = const FilmicBridgeService().exportSyntheticDng(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: _dngW,
        height: _dngH,
        iso: _dngIso,
        shutterSpeedS: _dngShutterS,
        focusDistanceM: _dngFocusM,
      );
      final stagingDir = Directory.systemTemp.createTempSync(
        'filmic_rapid_roll_',
      );
      addTearDown(() {
        if (stagingDir.existsSync()) stagingDir.deleteSync(recursive: true);
      });
      final driver = _RapidFileNegativeDriver(
        sampleRgbFrame: CapturedRgbCameraFrame(
          width: _dngW,
          height: _dngH,
          rgbBytes: Uint8List(_dngW * _dngH * _rgbCh),
        ),
        dngBytes: dngBytes,
        stagingDir: stagingDir,
      );
      final c = createTestContainer(
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(
            CrossPlatformCameraService(driverOverride: driver),
          ),
        ],
      );
      final ctrl = c.read(filmicStudioControllerProvider.notifier);
      await ctrl.connectLiveCamera();
      await ctrl.loadFilmRoll(
        capacity: FilmRollCapacity.exp36,
        authenticLeader: true,
        noPeeking: true,
        batchSeed: _batchSeed,
      );

      void holdQueue(Completer<DevelopedCaptureFile?> gate) {
        ctrl.captureQueue.enqueueCaptureDevelopment(
          job: CaptureDevelopmentJob(
            frameId: 'HOLD',
            inputPath: '${stagingDir.path}/hold.dng',
            outputJpegPath: '${stagingDir.path}/hold.jpg',
          ),
          developTask: () => gate.future,
        );
      }

      final gate12 = Completer<DevelopedCaptureFile?>();
      holdQueue(gate12);
      final shot1 = ctrl.triggerShutterCapture();
      await Future<void>.delayed(Duration.zero);
      expect(_s(c).filmRollSession.exposuresTaken, equals(1));
      final shot2 = ctrl.triggerShutterCapture();
      await Future<void>.delayed(Duration.zero);
      expect(_s(c).filmRollSession.exposuresTaken, equals(2));
      gate12.complete(null);
      await Future.wait(<Future<void>>[shot1, shot2]);

      final f1 = _s(c).capturedRoll.firstWhere((r) => r.rollFrameNumber == 1);
      final f2 = _s(c).capturedRoll.firstWhere((r) => r.rollFrameNumber == 2);
      expect(
        f1.recipeSnapshot.lightLeakIntensity,
        greaterThan(f2.recipeSnapshot.lightLeakIntensity + _leaderMinDeltaLeak),
      );

      for (var i = 2; i < _penultimateExp36; i++) {
        await ctrl.triggerShutterCapture();
      }
      final gate36 = Completer<DevelopedCaptureFile?>();
      holdQueue(gate36);
      final shot36 = ctrl.triggerShutterCapture();
      await Future<void>.delayed(Duration.zero);
      expect(_s(c).filmRollSession.phase, FilmRollPhase.readyToRewind);
      await ctrl.triggerShutterCapture();
      expect(_s(c).filmRollSession.rollNumber, equals(1));
      expect(_s(c).filmRollSession.exposuresTaken, equals(_fullExp36));
      expect(_s(c).showRewindRollPromptBanner, isTrue);
      gate36.complete(null);
      await shot36;
      await ctrl.waitForPendingCaptureFlushes();

      await ctrl.rewindAndLoadNewRoll();
      await ctrl.setRollNoPeeking(false);
      final roll2Num = _s(c).filmRollSession.rollNumber;
      for (var i = 0; i < _penultimateExp36; i++) {
        await ctrl.triggerShutterCapture();
      }
      final gateAuto = Completer<DevelopedCaptureFile?>();
      holdQueue(gateAuto);
      final shot36Auto = ctrl.triggerShutterCapture();
      await Future<void>.delayed(Duration.zero);
      final shot37Auto = ctrl.triggerShutterCapture();
      await Future<void>.delayed(Duration.zero);
      expect(_s(c).filmRollSession.rollNumber, equals(roll2Num + 1));
      expect(_s(c).filmRollSession.exposuresTaken, equals(1));
      gateAuto.complete(null);
      await Future.wait(<Future<void>>[shot36Auto, shot37Auto]);
      await ctrl.waitForPendingCaptureFlushes();
      expect(_s(c).captureStatus, isNot(isA<CaptureStatusFailed>()));
      final roll2Frames = _s(c).capturedRoll
          .where((r) => r.rollNumber == roll2Num)
          .toList(growable: false);
      expect(roll2Frames.length, equals(_fullExp36));
      for (final frame in roll2Frames) {
        expect(frame.savedJpegLibraryUri, isNotNull);
        expect(frame.cameraMake, equals(_expectedHalMake));
        expect(frame.cameraModel, equals(_expectedHalModel));
      }
      expect(
        _s(c).capturedRoll.any(
          (r) => r.rollNumber == roll2Num && r.rollFrameNumber == _fullExp36,
        ),
        isTrue,
      );
      expect(
        _s(c).capturedRoll.any(
          (r) => r.rollNumber == roll2Num + 1 && r.rollFrameNumber == 1,
        ),
        isTrue,
      );

      driver.failNext = true;
      await ctrl.triggerShutterCapture();
      expect(_s(c).filmRollSession.exposuresTaken, equals(1));
      await ctrl.waitForPendingCaptureFlushes();
    },
  );

  test(
    'Bug 3.3: redevelop/finishPhotoEdit/developRewoundRoll/QuickUndo/HardwareJpeg preserve EXIF & metadata',
    () async {
      final locations = createTestStorageLocations();
      final c = createTestContainer(locations: locations);
      await selectCalibrationBench(c);
      final ctrl = c.read(filmicStudioControllerProvider.notifier);
      await ctrl.loadFilmRoll(
        capacity: FilmRollCapacity.exp24,
        expiry: FilmExpiryLevel.expired5y,
        noPeeking: false,
        batchSeed: _batchSeed,
      );

      for (final format in <PhotoFileFormat>[
        PhotoFileFormat.webp,
        PhotoFileFormat.jpeg,
      ]) {
        ctrl
          ..selectWorkspace(WorkspaceTab.viewfinder)
          ..setPhotoFileFormat(format)
          ..selectCaptureMode(
            format == PhotoFileFormat.jpeg
                ? CaptureMode.singleRawDng
                : CaptureMode.singleFilmJpeg,
          );
        await ctrl.triggerShutterCapture();
        final id = _s(c).selectedCapture!.id;
        expect(await ctrl.updateSelectedRollItemCaption(_tokyoCaption), isTrue);
        expect(
          await ctrl.updateSelectedRollItemCaptureTimestampInput(
            _tokyoTimestamp,
          ),
          isTrue,
        );
        expect(
          await ctrl.updateSelectedRollItemLocationInput(_tokyoGps),
          isTrue,
        );

        ctrl
          ..openSelectedPhotoInFilmLab()
          ..selectFilmStock(FilmStockId.tungsten800T)
          ..updateRecipe(
            _s(c).activeRecipe.copyWith(
              halationAmount: _editedHalation,
              contrast: _editedContrast,
            ),
          )
          ..finishPhotoEdit(keepChanges: true);
        await ctrl.waitForPendingCaptureFlushes();
        _assertStampedPhotoOnDisk(locations, id, format);

        await ctrl.applyQuickFilmStockToSelectedItem(FilmStockId.vivid400);
        await ctrl.waitForPendingCaptureFlushes();
        _assertStampedPhotoOnDisk(locations, id, format);

        await ctrl.undoLastQuickAction();
        await ctrl.waitForPendingCaptureFlushes();
        _assertStampedPhotoOnDisk(locations, id, format);

        await ctrl.toggleCaptureRollCharacterFresh(id);
        await ctrl.waitForPendingCaptureFlushes();
        _assertStampedPhotoOnDisk(locations, id, format);
      }

      await ctrl.developRewoundRoll(pushPull: FilmPushPullStop.push1);
      await ctrl.waitForPendingCaptureFlushes();
      for (final r in _s(c).capturedRoll) {
        _assertStampedPhotoOnDisk(locations, r.id, r.photoFormat);
      }

      // Verify HardwareJpeg (both file-backed and in-memory, WebP & JPEG) preserves non-"Filmic" Make/Model & timestamp across redevelop + Quick Undo.
      const bridge = FilmicBridgeService();
      final sampleSim = bridge.renderSimulatedViewfinderFrame(
        scene: SyntheticScenePreset.goldenHourPortrait,
        width: _dngW,
        height: _dngH,
        recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
        stockId: FilmStockId.chrome64,
        iso: _dngIso,
        shutterSpeedS: _dngShutterS,
        focusDistanceM: _dngFocusM,
        timeSec: 0.0,
        useBayerRawPipeline: false,
      );
      final hwStagingDir = Directory.systemTemp.createTempSync(
        'filmic_hw_jpeg_meta_',
      );
      addTearDown(() {
        if (hwStagingDir.existsSync()) hwStagingDir.deleteSync(recursive: true);
      });
      final hwLocations = createTestStorageLocations();
      final hwDriver = DelayedHardwareCameraDriver(
        sampleRgbFrame: CapturedRgbCameraFrame(
          width: _frameW,
          height: _frameH,
          rgbBytes: _patternRgb(),
        ),
        sampleEncodedBytes: sampleSim.ungradedBmpBytes,
      )..captureGate.complete();
      final hwContainer = createTestContainer(
        locations: hwLocations,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(
            CrossPlatformCameraService(driverOverride: hwDriver),
          ),
        ],
      );
      final hwCtrl = hwContainer.read(filmicStudioControllerProvider.notifier);
      await hwCtrl.connectLiveCamera();

      for (final (format, useFileNegative) in const <(PhotoFileFormat, bool)>[
        (PhotoFileFormat.webp, false),
        (PhotoFileFormat.jpeg, true),
      ]) {
        if (useFileNegative) {
          final srcPath = '${hwStagingDir.path}/hw_src.jpg';
          File(
            srcPath,
          ).writeAsBytesSync(sampleSim.ungradedBmpBytes, flush: true);
          hwDriver.fileNegativeOverride = FileNegative(
            path: srcPath,
            kind: NegativeKind.jpeg,
          );
        } else {
          hwDriver.fileNegativeOverride = null;
        }
        hwCtrl
          ..setPhotoFileFormat(format)
          ..selectCaptureMode(CaptureMode.singleFilmJpeg);
        await hwCtrl.triggerShutterCapture();
        await hwCtrl.waitForPendingCaptureFlushes();

        final hwRec = _s(hwContainer).selectedCapture!;
        expect(hwRec.cameraMake, equals(_expectedHalMake));
        expect(hwRec.cameraModel, equals(_expectedHalModel));

        expect(
          await hwCtrl.updateSelectedRollItemCaption(_tokyoCaption),
          isTrue,
        );
        expect(
          await hwCtrl.updateSelectedRollItemCaptureTimestampInput(
            _tokyoTimestamp,
          ),
          isTrue,
        );
        expect(
          await hwCtrl.updateSelectedRollItemLocationInput(_tokyoGps),
          isTrue,
        );

        await hwCtrl.applyQuickFilmStockToSelectedItem(
          FilmStockId.tungsten800T,
        );
        await hwCtrl.waitForPendingCaptureFlushes();
        _assertStampedPhotoOnDisk(
          hwLocations,
          hwRec.id,
          format,
          expectedMake: _expectedHalMake,
          expectedModel: _expectedHalModel,
        );

        await hwCtrl.undoLastQuickAction();
        await hwCtrl.waitForPendingCaptureFlushes();
        _assertStampedPhotoOnDisk(
          hwLocations,
          hwRec.id,
          format,
          expectedMake: _expectedHalMake,
          expectedModel: _expectedHalModel,
        );
      }
    },
  );
}
