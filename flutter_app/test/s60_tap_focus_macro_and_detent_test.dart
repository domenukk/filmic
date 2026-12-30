import 'dart:async';
import 'dart:isolate';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector;
import 'package:filmic/src/services/filmic_capture_worker_io.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int s60Sensor4kW = 4080;

const int s60Sensor4kH = 3072;

const int s60PreviewW = 32;

const int s60PreviewH = 24;

const int s60RgbChannels = 3;

const int s60Orient90 = 90;

const int s60ByteMask = 0xFF;

const int s60RPrime = 7;

const int s60GPrime = 13;

const int s60BPrime = 19;

const double _mainFocalMm = 6.794763;

const double _mainSensorWMm = 9.8;

const double _mainSensorHMm = 7.35;

const double _mainAperture = 1.68;

const double s60MainMinDiopters = 4.5;

const double _macroFocalMm = 1.941361;

const double _macroSensorWMm = 5.6;

const double _macroSensorHMm = 4.2;

const double _macroEquivMm = 12.0;

const double _macroAperture = 2.2;

const double s60MacroCapableMinDiopters = 20.0;

const double _teleFocalMm = 18.0;

const double _teleSensorWMm = 6.4;

const double _teleSensorHMm = 4.8;

const double _teleEquivMm = 77.0;

const double _teleAperture = 2.8;

const double _teleMinDiopters = 1.5;

const double s60Eps = 1e-4;

const int _coldShaderCompileMs = 6200;

const int _fastFrameMs = 14;

const int _steadyHoldCheck1Ms = 3000;

const int _steadyHoldCheck2Ms = 7000;

const Size _portraitViewport = Size(360.0, 480.0);

const Offset _leftEdgeTap = Offset(0.15, 0.50);

const Offset _topCenterTap = Offset(0.50, 0.20);

const Offset _brightlineTap = Offset(0.20, 0.30);

const Offset _discreteSpotTap = Offset(0.28, 0.72);

const String s60CamMainId = '2';

const String _camTeleId = '4';
const int s60MacroSensorW = 4032;
const int s60MacroSensorH = 3024;
const double s60MainEquivMm = 24.0;
const String s60CamMacroId = '3';

Uint8List s60SyntheticRgb() {
  final bytes = Uint8List(s60PreviewW * s60PreviewH * s60RgbChannels);
  for (var i = 0; i < bytes.length; i += s60RgbChannels) {
    bytes[i] = (i * s60RPrime) & s60ByteMask;
    bytes[i + 1] = (i * s60GPrime) & s60ByteMask;
    bytes[i + 2] = (i * s60BPrime) & s60ByteMask;
  }
  return bytes;
}

List<Map<String, Object?>> s60BuildPixelMultiCamSpecs({
  required double macroMinDiopters,
}) => <Map<String, Object?>>[
  <String, Object?>{
    HardwareCameraKey.cameraId: s60CamMacroId,
    HardwareCameraKey.lensFacing: 'back',
    HardwareCameraKey.focalLengthMm: _macroFocalMm,
    HardwareCameraKey.sensorWidthMm: _macroSensorWMm,
    HardwareCameraKey.sensorHeightMm: _macroSensorHMm,
    HardwareCameraKey.pixelWidth: s60MacroSensorW,
    HardwareCameraKey.pixelHeight: s60MacroSensorH,
    HardwareCameraKey.equivalentFocalMm: _macroEquivMm,
    HardwareCameraKey.apertureFNumber: _macroAperture,
    HardwareCameraKey.minFocusDistanceDiopters: macroMinDiopters,
  },
  <String, Object?>{
    HardwareCameraKey.cameraId: s60CamMainId,
    HardwareCameraKey.lensFacing: 'back',
    HardwareCameraKey.focalLengthMm: _mainFocalMm,
    HardwareCameraKey.sensorWidthMm: _mainSensorWMm,
    HardwareCameraKey.sensorHeightMm: _mainSensorHMm,
    HardwareCameraKey.pixelWidth: s60Sensor4kW,
    HardwareCameraKey.pixelHeight: s60Sensor4kH,
    HardwareCameraKey.equivalentFocalMm: s60MainEquivMm,
    HardwareCameraKey.apertureFNumber: _mainAperture,
    HardwareCameraKey.minFocusDistanceDiopters: s60MainMinDiopters,
  },
  <String, Object?>{
    HardwareCameraKey.cameraId: _camTeleId,
    HardwareCameraKey.lensFacing: 'back',
    HardwareCameraKey.focalLengthMm: _teleFocalMm,
    HardwareCameraKey.sensorWidthMm: _teleSensorWMm,
    HardwareCameraKey.sensorHeightMm: _teleSensorHMm,
    HardwareCameraKey.pixelWidth: s60Sensor4kW,
    HardwareCameraKey.pixelHeight: s60Sensor4kH,
    HardwareCameraKey.equivalentFocalMm: _teleEquivMm,
    HardwareCameraKey.apertureFNumber: _teleAperture,
    HardwareCameraKey.minFocusDistanceDiopters: _teleMinDiopters,
  },
];

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel(HardwareCameraChannelName.methods);

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(installDefaultMockCameraChannel);

  group(
    '1. Bug E1: opticalAspectMaskInFullSensor Tap-to-Sensor Coordinate Invariance',
    () {
      test(
        'tapping (0.15, 0.50) and (0.50, 0.20) maps to identical sensor AF/AE regions across Open Gate, 1:1, 4:5, 16:9, and 65:24, and honors FrameLines 1.0x uncropped preview',
        () async {
          final focusCalls = <Map<String, Object?>>[];
          var activeCamId = s60CamMainId;
          final specs = s60BuildPixelMultiCamSpecs(
            macroMinDiopters: s60MacroCapableMinDiopters,
          );
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(channel, (call) async {
                if (call.method ==
                        HardwareCameraMethod.probeCapabilities.wire ||
                    call.method ==
                        HardwareCameraMethod.selectPhysicalCamera.wire) {
                  if (call.method ==
                      HardwareCameraMethod.selectPhysicalCamera.wire) {
                    final args = call.arguments as Map<Object?, Object?>;
                    activeCamId = args[HardwareCameraArg.cameraId]! as String;
                  }
                  return <String, Object?>{
                    HardwareCameraKey.hasCameraHardware: true,
                    HardwareCameraKey.supportsRawSensor: true,
                    HardwareCameraKey.cameraId: activeCamId,
                    HardwareCameraKey.activePhysicalCameraId: activeCamId,
                    HardwareCameraKey.deviceMake: 'Google',
                    HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
                    HardwareCameraKey.cfaPattern: 'RGGB',
                    HardwareCameraKey.sensorWidth: s60Sensor4kW,
                    HardwareCameraKey.sensorHeight: s60Sensor4kH,
                    HardwareCameraKey.lensFacing: 'back',
                    HardwareCameraKey.sensorOrientationDegrees: s60Orient90,
                    HardwareCameraKey.rawResolutionMode: 'standard',
                    HardwareCameraKey.supportsFocusRegions: true,
                    HardwareCameraKey.supportsExposureRegions: true,
                    HardwareCameraKey.supportsAeLock: true,
                    HardwareCameraKey.supportsAfLock: true,
                    HardwareCameraKey.supportsManualFocus: true,
                    HardwareCameraKey.minFocusDistanceDiopters:
                        s60MainMinDiopters,
                    HardwareCameraKey.physicalCameras: specs,
                  };
                }
                if (call.method == HardwareCameraMethod.startLiveStream.wire) {
                  return <String, Object?>{
                    HardwareCameraKey.started: true,
                    HardwareCameraKey.previewRenderMode: 'engineFrameStream',
                  };
                }
                if (call.method ==
                    HardwareCameraMethod.setFocusMeteringPoint.wire) {
                  final rawArgs = call.arguments as Map<Object?, Object?>;
                  focusCalls.add(<String, Object?>{
                    for (final entry in rawArgs.entries)
                      entry.key.toString(): entry.value,
                  });
                  return true;
                }
                return true;
              });

          final cam = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );
          addTearDown(cam.dispose);
          final container = createTestContainer(
            installCameraMock: false,
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWithValue(
                CrossPlatformCameraService(controllerOverride: cam),
              ),
            ],
          );
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await ctrl.connectLiveCamera();

          const aspectsToVerify = <FramingAspectRatio>[
            FramingAspectRatio.openGate,
            FramingAspectRatio.ratio1x1,
            FramingAspectRatio.ratio4x5,
            FramingAspectRatio.ratio16x9,
            FramingAspectRatio.ratio65x24,
          ];

          for (final tapPoint in const <Offset>[_leftEdgeTap, _topCenterTap]) {
            ctrl.setFramingAspectRatio(FramingAspectRatio.openGate);
            await ctrl.tapFocusAndMeterAt(
              tapPoint,
              viewportSize: _portraitViewport,
            );
            final openGateRegion = container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .lastMappedSensorRegion!;

            for (final ratio in aspectsToVerify) {
              ctrl.setFramingAspectRatio(ratio);
              focusCalls.clear();
              await ctrl.tapFocusAndMeterAt(
                tapPoint,
                viewportSize: _portraitViewport,
              );
              final mapped = container
                  .read(filmicStudioControllerProvider)
                  .focusExposureHud
                  .lastMappedSensorRegion!;
              expect(
                mapped.normX,
                closeTo(openGateRegion.normX, s60Eps),
                reason: 'normX mismatch for $tapPoint under $ratio',
              );
              expect(
                mapped.normY,
                closeTo(openGateRegion.normY, s60Eps),
                reason: 'normY mismatch for $tapPoint under $ratio',
              );
              expect(
                mapped.left,
                equals(openGateRegion.left),
                reason: 'sensorLeft mismatch for $tapPoint under $ratio',
              );
              expect(
                mapped.top,
                equals(openGateRegion.top),
                reason: 'sensorTop mismatch for $tapPoint under $ratio',
              );
              expect(
                mapped.right,
                equals(openGateRegion.right),
                reason: 'sensorRight mismatch for $tapPoint under $ratio',
              );
              expect(
                mapped.bottom,
                equals(openGateRegion.bottom),
                reason: 'sensorBottom mismatch for $tapPoint under $ratio',
              );
              expect(
                focusCalls.last[HardwareCameraArg.sensorLeft],
                mapped.left,
              );
              expect(focusCalls.last[HardwareCameraArg.sensorTop], mapped.top);
            }
          }

          // Verify `FramingViewMode.frameLines` at 2x (48mm brightlines over 1.0x uncropped preview)
          // maps taps at unscaled 1.0x sensor coordinates rather than 2x zoomed coordinates!
          ctrl.setFramingAspectRatio(FramingAspectRatio.openGate);
          final stops = container
              .read(filmicStudioControllerProvider)
              .focalStops;
          final main1x = stops.firstWhere(
            (s) => s.physicalCameraId == s60CamMainId && s.isNativeStop,
          );
          final main2x = stops.firstWhere(
            (s) => s.physicalCameraId == s60CamMainId && !s.isNativeStop,
          );
          await ctrl.selectFocalStopWithRouting(main1x);
          await ctrl.tapFocusAndMeterAt(
            _brightlineTap,
            viewportSize: _portraitViewport,
          );
          final regionAt1x = container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .lastMappedSensorRegion!;

          ctrl.setFramingViewMode(FramingViewMode.frameLines);
          await ctrl.selectFocalStopWithRouting(main2x);
          await ctrl.tapFocusAndMeterAt(
            _brightlineTap,
            viewportSize: _portraitViewport,
          );
          final regionAt2xFrameLines = container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .lastMappedSensorRegion!;
          expect(regionAt2xFrameLines.normX, closeTo(regionAt1x.normX, s60Eps));
          expect(regionAt2xFrameLines.normY, closeTo(regionAt1x.normY, s60Eps));

          ctrl.setFramingViewMode(FramingViewMode.cropView);
          await ctrl.tapFocusAndMeterAt(
            _brightlineTap,
            viewportSize: _portraitViewport,
          );
          final regionAt2xCropView = container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .lastMappedSensorRegion!;
          expect(
            (regionAt2xCropView.normX - regionAt1x.normX).abs() +
                (regionAt2xCropView.normY - regionAt1x.normY).abs(),
            greaterThan(0.05),
          );
        },
      );
    },
  );

  group('2. Bug E2: Discrete Tap-AF & Spot-AE Hold Past 1,800ms When Tracking Off', () {
    testWidgets(
      'keeps single-shot AF & spot-exposure pinned at +3,000ms and +10,000ms when AfTrackingMode.off, releasing only on scene change / pan, while transitioning at 1,800ms when tracking is enabled',
      (tester) async {
        var now = DateTime.utc(2026, 11, 20, 18, 0, 0);
        final focusCalls = <bool>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
                return <String, Object?>{
                  HardwareCameraKey.hasCameraHardware: true,
                  HardwareCameraKey.supportsRawSensor: true,
                  HardwareCameraKey.cameraId: s60CamMainId,
                  HardwareCameraKey.deviceMake: 'Google',
                  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
                  HardwareCameraKey.cfaPattern: 'RGGB',
                  HardwareCameraKey.sensorWidth: s60Sensor4kW,
                  HardwareCameraKey.sensorHeight: s60Sensor4kH,
                  HardwareCameraKey.lensFacing: 'back',
                  HardwareCameraKey.sensorOrientationDegrees: s60Orient90,
                  HardwareCameraKey.rawResolutionMode: 'standard',
                  HardwareCameraKey.supportsFocusRegions: true,
                  HardwareCameraKey.supportsExposureRegions: true,
                  HardwareCameraKey.supportsAeLock: true,
                  HardwareCameraKey.supportsAfLock: true,
                  HardwareCameraKey.minFocusDistanceDiopters:
                      s60MainMinDiopters,
                };
              }
              if (call.method == HardwareCameraMethod.startLiveStream.wire) {
                return <String, Object?>{
                  HardwareCameraKey.started: true,
                  HardwareCameraKey.previewRenderMode: 'engineFrameStream',
                };
              }
              if (call.method ==
                  HardwareCameraMethod.setFocusMeteringPoint.wire) {
                final args = call.arguments as Map<Object?, Object?>;
                focusCalls.add(
                  (args[HardwareCameraArg.continuousTracking] as bool?) ??
                      false,
                );
                return true;
              }
              return true;
            });

        final cam = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(cam.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(controllerOverride: cam),
            ),
          ],
        );
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.debugClockNow = () => now;
        await ctrl.connectLiveCamera();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .afTrackingMode,
          AfTrackingMode.off,
        );
        focusCalls.clear();
        await ctrl.tapFocusAndMeterAt(_discreteSpotTap);
        expect(focusCalls, equals(<bool>[false]));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .afLocked,
          isTrue,
        );

        // Advance +3,000ms and +10,000ms total: MUST NOT fire `continuousTracking: true`!
        await tester.pump(const Duration(milliseconds: _steadyHoldCheck1Ms));
        expect(
          focusCalls,
          equals(<bool>[false]),
          reason:
              'AfTrackingMode.off must NOT unlock single-shot AF / spot-AE at +3,000ms',
        );
        await tester.pump(const Duration(milliseconds: _steadyHoldCheck2Ms));
        expect(
          focusCalls,
          equals(<bool>[false]),
          reason:
              'AfTrackingMode.off must keep single-shot AF / spot-AE locked past +10,000ms',
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          equals(_discreteSpotTap),
        );

        // Post-grace `afSceneChanged: true` releases the discrete tap lock cleanly to CAF!
        now = now.add(
          const Duration(
            milliseconds:
                LayoutConstants.afSceneChangeReleaseGracePeriodMs + 50,
          ),
        );
        cam.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: s60PreviewW,
            height: s60PreviewH,
            rgbBytes: s60SyntheticRgb(),
            cameraId: s60CamMainId,
            afSceneChanged: true,
          ),
        );
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          isNull,
        );
        expect(focusCalls.last, isTrue);

        // When subject tracking IS enabled (`AfTrackingMode.facePriority`), the 1,800ms
        // handoff to `continuousTracking: true` DOES run as intended!
        await ctrl.setAfTrackingMode(AfTrackingMode.facePriority);
        focusCalls.clear();
        await ctrl.tapFocusAndMeterAt(_discreteSpotTap);
        expect(focusCalls, equals(<bool>[false]));
        await tester.pump(
          const Duration(
            milliseconds: LayoutConstants.afTapSingleShotHoldMs + 50,
          ),
        );
        expect(focusCalls, equals(<bool>[false, true]));
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        await tester.pump(const Duration(milliseconds: 50));
      },
    );
  });

  group('3. Problem C: LiveFrameIsolateWatchdogPolicy Cold GPU Warmup & Stall Guard', () {
    test(
      'holds 15,000ms cold warmup timeout until 3 consecutive <= 250ms frames complete, then uses 5,000ms steady timeout with transient-stall preservation',
      () {
        final watchdog = LiveFrameIsolateWatchdogPolicy();
        expect(watchdog.isWarmedUp, isFalse);
        expect(
          watchdog.currentLiveFrameTimeout.inMilliseconds,
          equals(AppConstants.liveFrameColdWarmupTimeoutMs),
        );

        // 2 fast frames followed by a 6.2s cold shader compile resets consecutive fast count:
        watchdog.recordLiveFrameCompleted(elapsedMs: _fastFrameMs);
        watchdog.recordLiveFrameCompleted(elapsedMs: _fastFrameMs);
        expect(watchdog.isWarmedUp, isFalse);
        watchdog.recordLiveFrameCompleted(elapsedMs: _coldShaderCompileMs);
        expect(watchdog.consecutiveFastLiveFrames, equals(0));
        expect(watchdog.isWarmedUp, isFalse);
        expect(
          watchdog.currentLiveFrameTimeout.inMilliseconds,
          equals(AppConstants.liveFrameColdWarmupTimeoutMs),
        );

        // 3 consecutive fast frames transition the isolate to steady-state 5,000ms timeout:
        for (
          var i = 0;
          i < AppConstants.liveFrameWarmupFastFramesRequired;
          i++
        ) {
          watchdog.recordLiveFrameCompleted(elapsedMs: _fastFrameMs);
        }
        expect(watchdog.isWarmedUp, isTrue);
        expect(
          watchdog.currentLiveFrameTimeout.inMilliseconds,
          equals(AppConstants.liveFrameSteadyJobTimeoutMs),
        );

        // First steady-state 5s stall (e.g. mid-session LUT/tonemapper compile) preserves isolate:
        expect(
          watchdog.shouldResetIsolateOnLiveFrameTimeout(inFlightHeavyJobs: 0),
          isFalse,
        );
        // Second consecutive 5s wedge triggers isolate recovery reset:
        expect(
          watchdog.shouldResetIsolateOnLiveFrameTimeout(inFlightHeavyJobs: 0),
          isTrue,
        );

        // Resetting isolate restores cold 15,000ms warmup grace:
        watchdog.reset();
        expect(watchdog.isWarmedUp, isFalse);
        expect(
          watchdog.currentLiveFrameTimeout.inMilliseconds,
          equals(AppConstants.liveFrameColdWarmupTimeoutMs),
        );
      },
    );

    test(
      'ensureStarted resolves promptly and warmUp catches bootstrap failures without uncaught zone errors before retry succeeds',
      () async {
        const fastTimeout = Duration(milliseconds: 40);
        const promptLimitMs = 5000;
        final receivePort = ReceivePort();
        addTearDown(receivePort.close);

        var attempts = 0;
        final host = CaptureWorkerIsolateHostForTesting(
          debugName: 'test_preview_worker',
          bootstrapTimeout: fastTimeout,
          spawnSendPort: () {
            attempts += 1;
            if (attempts == 1) {
              return Completer<SendPort>().future;
            }
            return Future<SendPort>.value(receivePort.sendPort);
          },
        );

        final uncaughtErrors = <Object>[];
        await runZonedGuarded<Future<void>>(
          () async {
            await host.warmUp();
          },
          (Object error, StackTrace _) {
            uncaughtErrors.add(error);
          },
        );
        expect(attempts, equals(1));
        expect(uncaughtErrors, isEmpty);

        // Next ensureStarted() retries cleanly after the reset and resolves promptly.
        final sw = Stopwatch()..start();
        final port = await host.ensureStarted();
        sw.stop();
        expect(attempts, equals(2));
        expect(port, equals(receivePort.sendPort));
        expect(sw.elapsedMilliseconds, lessThan(promptLimitMs));
      },
    );

    test(
      'real PersistentIsolateFilmicCaptureWorker warmUp returns promptly without blocking on GPU compilation',
      () async {
        const promptLimitMs = 5000;
        final worker = PersistentIsolateFilmicCaptureWorker(
          bridge: const FilmicBridgeService(),
          forceBackgroundIsolate: true,
        );
        final sw = Stopwatch()..start();
        await worker.warmUp();
        sw.stop();
        expect(sw.elapsedMilliseconds, lessThan(promptLimitMs));
      },
    );
  });
}
