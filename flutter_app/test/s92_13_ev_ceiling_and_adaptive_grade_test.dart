import 'dart:async';
import 'dart:math' as math;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/io_camera/engine_frame_stream_pump.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _evTolerance = 1e-4;
const double _sampleMeasuredGradeMs = 34.5;
const double _secondMeasuredGradeMs = 25.5;
const double _expectedMeanGradeMs = 30.0;
const String _testPumpChannelName = 'filmic/s92_13_test_engine_pump';
const Duration _testPumpInterval = Duration(milliseconds: 5);
const Duration _testPumpTimeout = Duration(seconds: 2);
const int _iphoneMaxIso = 12096;
const int _iphoneMinIso = 50;
const int _minShutterNs = 125000; // 1/8000 s
const int _maxShutterNs = 1000000000; // 1.0 s
const int _slowestShutterNs = 66666667; // ~1/15 s
const double _aeSlowestShutterS = 1.0 / 15.0;
const double _minShutterS = 1.0 / 8000.0;

const IsoRange _iphoneIsoRange = IsoRange(
  minIso: _iphoneMinIso,
  maxIso: _iphoneMaxIso,
);
const ExposureTimeRange _iphoneShutterRange = ExposureTimeRange(
  minNs: _minShutterNs,
  maxNs: _maxShutterNs,
);
const ExposureCompensationRange _iphoneEvRange = ExposureCompensationRange(
  minEv: -8.0,
  maxEv: 8.0,
  stepEv: 0.1,
);

double _spill({
  required double hwBiasEv,
  double? offsetEv,
  bool locked = false,
  int iso = 400,
  double shutterS = 1.0 / 60.0,
  bool hasSample = true,
}) =>
    FilmicStudioStateProjectionsX.resolveAutoExposureSaturatedSpillEv(
      hwTargetBiasEv: hwBiasEv,
      aeExposureTargetOffsetEv: offsetEv,
      isExposureLocked: locked,
      meteredIso: iso,
      meteredShutterS: shutterS,
      isoRange: _iphoneIsoRange,
      exposureTimeRangeNs: _iphoneShutterRange,
      hasLiveMeteredSample: hasSample,
    );

void main() {
  const bridge = FilmicBridgeService();
  final defaultRecipe = bridge.defaultRecipe();

  group('S92.13 EV sensor ceiling spill & adaptive grade telemetry', () {
    test(
      'resolveAutoExposureSaturatedSpillEv requires physical sensor saturation, unlocked AE, finite offset, and deadband clearance',
      () {
        // Normal lit room (not at physical ISO ceiling): 0 spill even if AE hysteresis offset > 0.08 EV.
        expect(
            _spill(hwBiasEv: 1.0, offsetEv: 0.0), closeTo(0.0, _evTolerance));
        expect(
          _spill(hwBiasEv: 1.0, offsetEv: -0.25, iso: 200),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(hwBiasEv: 1.0, offsetEv: -1.0, iso: 400),
          closeTo(0.0, _evTolerance),
        );
        // Sub-ceiling user Max ISO guardrail (e.g. 3200 < 12096) does not trigger slew strobe.
        expect(
          _spill(hwBiasEv: 1.0, offsetEv: -1.5, iso: 3200),
          closeTo(0.0, _evTolerance),
        );

        // Near-black room at 0 EV: stays naturally dark (no auto noise boost).
        expect(
          _spill(
            hwBiasEv: 0.0,
            offsetEv: -1.74,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Near-black room pegged at physical max ISO 12096: spills exact unmet deficit.
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -2.74,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(1.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -0.6,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.6, _evTolerance),
        );
        // Missing live sample suppresses spill even if cached ISO equals max.
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -2.0,
            iso: _iphoneMaxIso,
            hasSample: false,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Explicit AE/AF lock disables spill in both directions.
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -2.0,
            locked: true,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.4,
            locked: true,
            iso: _iphoneMinIso,
            shutterS: _minShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Dark room -1.0 EV swipe darkens natively -> 0 software spill.
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: -0.74,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Deadband (|offsetEv| <= 0.08 EV): zero micro-jitter spill.
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -0.05,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 0.05,
            iso: _iphoneMinIso,
            shutterS: _minShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Bright sun floor requires BOTH positive min ISO and min shutter at physical floor.
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.4,
            iso: _iphoneMinIso,
            shutterS: _minShutterS,
          ),
          closeTo(-1.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.4,
            iso: 0,
            shutterS: _minShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.4,
            iso: _iphoneMinIso,
            shutterS: 1.0 / 500.0,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Exact deadband boundary (±0.08 EV) and sensor ceiling/floor thresholds.
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -0.08,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: -0.081,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.081, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 0.08,
            iso: _iphoneMinIso,
            shutterS: _minShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 0.081,
            iso: _iphoneMinIso,
            shutterS: _minShutterS,
          ),
          closeTo(-0.081, _evTolerance),
        );
        // 0.98 * 12096 rounds to 11854; 1.02 * 50 rounds to 51.
        expect(
          _spill(hwBiasEv: 1.0, offsetEv: -1.5, iso: 11853),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(hwBiasEv: 1.0, offsetEv: -1.5, iso: 11854),
          closeTo(1.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.5,
            iso: 51,
            shutterS: _minShutterS,
          ),
          closeTo(-1.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.5,
            iso: 52,
            shutterS: _minShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Non-finite shutter durations must never bypass the negative-EV floor guard.
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.4,
            iso: _iphoneMinIso,
            shutterS: double.nan,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: 1.4,
            iso: _iphoneMinIso,
            shutterS: double.infinity,
          ),
          closeTo(0.0, _evTolerance),
        );

        // Absent or non-finite offset / bias always returns 0.0.
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: null,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: -1.0,
            offsetEv: null,
            iso: _iphoneMinIso,
            shutterS: _minShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: double.nan,
            offsetEv: -2.0,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
        expect(
          _spill(
            hwBiasEv: 1.0,
            offsetEv: double.negativeInfinity,
            iso: _iphoneMaxIso,
            shutterS: _aeSlowestShutterS,
          ),
          closeTo(0.0, _evTolerance),
        );
      },
    );

    test(
      'effectiveLivePreviewGradingRecipeForFrame eliminates 1-frame +2 EV lag and copyWith clears stale telemetry',
      () {
        final decoded = decodePreviewFrame(<Object?, Object?>{
          HardwareCameraKey.width: 4,
          HardwareCameraKey.height: 4,
          HardwareCameraKey.rgbBytes: Uint8List(48),
          HardwareCameraArg.iso: _iphoneMaxIso,
          HardwareCameraArg.exposureTimeNs: _slowestShutterNs,
          HardwareCameraKey.aeExposureTargetOffsetEv: -2.25,
          HardwareCameraKey.isAdjustingExposure: true,
        });
        expect(decoded.aeExposureTargetOffsetEv, closeTo(-2.25, _evTolerance));
        expect(decoded.isAdjustingExposure, isTrue);

        // Absent `isAdjustingExposure` wire key defaults cleanly to `false`.
        final settledFrame = decodePreviewFrame(<Object?, Object?>{
          HardwareCameraKey.width: 4,
          HardwareCameraKey.height: 4,
          HardwareCameraKey.rgbBytes: Uint8List(48),
          HardwareCameraArg.iso: 400,
          HardwareCameraArg.exposureTimeNs: _slowestShutterNs,
          HardwareCameraKey.aeExposureTargetOffsetEv: 0.0,
        });
        expect(settledFrame.isAdjustingExposure, isFalse);

        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(container.dispose);

        final baseState = container.read(filmicStudioControllerProvider);
        final saturatedState = baseState.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          liveCameraStatus: const LiveCameraStreaming(),
          isAutoExposure: true,
          shutterSpeedS: _aeSlowestShutterS,
          displayedAutoIso: _iphoneMaxIso,
          aeExposureTargetOffsetEv: decoded.aeExposureTargetOffsetEv,
          isHardwareAdjustingExposure: decoded.isAdjustingExposure,
          activeRecipe: defaultRecipe.copyWith(
            iso: _iphoneMaxIso,
            exposureCompensation: 1.0,
          ),
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            deviceMake: 'Generic',
            deviceModel: 'SensorLimitRig',
            cfaPattern: 'RGGB',
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode: RawResolutionMode.standard,
            isoRange: _iphoneIsoRange,
            exposureTimeRangeNs: _iphoneShutterRange,
            exposureCompensationRangeStops: _iphoneEvRange,
          ),
        );
        expect(saturatedState.isAutoExposureAtPhysicalIsoCeiling, isTrue);
        expect(
          saturatedState.autoExposureSaturatedSpillEv(),
          closeTo(1.0, _evTolerance),
        );
        expect(
          saturatedState.effectiveLivePreviewGradingRecipe.exposureCompensation,
          closeTo(1.0, _evTolerance),
        );

        // Frame N settled to ISO 400 / offset 0.0: evaluates 0.0 EV immediately with zero 1-frame flash.
        expect(
          saturatedState
              .effectiveLivePreviewGradingRecipeForFrame(settledFrame)
              .exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Frame N omitting aeExposureTargetOffsetEv (e.g. .locked/.custom) clears spill immediately.
        final nullOffsetFrame = CapturedRgbCameraFrame(
          width: 4,
          height: 4,
          rgbBytes: Uint8List(48),
          sensorIso: _iphoneMaxIso,
          sensorExposureTimeNs: _slowestShutterNs,
        );
        expect(
          saturatedState
              .effectiveLivePreviewGradingRecipeForFrame(nullOffsetFrame)
              .exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Very first frame (before displayedAutoIso persists) still spills from Frame N telemetry.
        final firstFrameState = saturatedState.copyWith(
          clearDisplayedAutoExposure: true,
          isAutoExposureIsoBounded: false,
        );
        expect(firstFrameState.isAutoExposureAtPhysicalIsoCeiling, isFalse);
        expect(
          firstFrameState
              .effectiveLivePreviewGradingRecipeForFrame(decoded)
              .exposureCompensation,
          closeTo(1.0, _evTolerance),
        );
        // Non-positive sensorIso on Frame N never fabricates a valid live sample.
        final zeroIsoFrame = CapturedRgbCameraFrame(
          width: 4,
          height: 4,
          rgbBytes: Uint8List(48),
          sensorIso: 0,
          sensorExposureTimeNs: _slowestShutterNs,
          aeExposureTargetOffsetEv: -2.0,
        );
        expect(
          firstFrameState
              .effectiveLivePreviewGradingRecipeForFrame(zeroIsoFrame)
              .exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Bright-sun negative-EV Frame N requires both min ISO and min shutter at physical floor.
        final negBiasState = saturatedState.copyWith(
          activeRecipe: defaultRecipe.copyWith(
            iso: _iphoneMinIso,
            exposureCompensation: -1.0,
          ),
        );
        final sunFloorFrame = CapturedRgbCameraFrame(
          width: 4,
          height: 4,
          rgbBytes: Uint8List(48),
          sensorIso: _iphoneMinIso,
          sensorExposureTimeNs: _minShutterNs,
          aeExposureTargetOffsetEv: 1.4,
        );
        final sunHeadroomFrame = CapturedRgbCameraFrame(
          width: 4,
          height: 4,
          rgbBytes: Uint8List(48),
          sensorIso: _iphoneMinIso,
          sensorExposureTimeNs: 2000000, // 1/500 s
          aeExposureTargetOffsetEv: 1.4,
        );
        expect(
          negBiasState
              .effectiveLivePreviewGradingRecipeForFrame(sunFloorFrame)
              .exposureCompensation,
          closeTo(-1.0, _evTolerance),
        );
        expect(
          negBiasState
              .effectiveLivePreviewGradingRecipeForFrame(sunHeadroomFrame)
              .exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Manual mode reports false ceiling and 0.0 spill both with and without Frame N telemetry.
        final manualState = saturatedState.copyWith(isAutoExposure: false);
        expect(manualState.isAutoExposureAtPhysicalIsoCeiling, isFalse);
        expect(
          manualState.autoExposureSaturatedSpillEv(),
          closeTo(0.0, _evTolerance),
        );
        expect(
          manualState.autoExposureSaturatedSpillEv(liveFrameTelemetry: decoded),
          closeTo(0.0, _evTolerance),
        );

        // Bias exceeding narrow hardware EV range (-2..+2): combines residual + unmet physical spill.
        final narrowHwState = saturatedState.copyWith(
          activeRecipe: defaultRecipe.copyWith(
            iso: _iphoneMaxIso,
            exposureCompensation: 3.0,
          ),
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            deviceMake: 'Generic',
            deviceModel: 'NarrowEvRig',
            cfaPattern: 'RGGB',
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode: RawResolutionMode.standard,
            isoRange: _iphoneIsoRange,
            exposureTimeRangeNs: _iphoneShutterRange,
            exposureCompensationRangeStops: ExposureCompensationRange(
              minEv: -2.0,
              maxEv: 2.0,
              stepEv: 0.1,
            ),
          ),
        );
        expect(
          narrowHwState
              .effectiveLivePreviewGradingRecipeForFrame(decoded)
              .exposureCompensation,
          closeTo(3.0, _evTolerance),
        );
        expect(
          narrowHwState
              .effectiveLivePreviewGradingRecipeForFrame(settledFrame)
              .exposureCompensation,
          closeTo(1.0, _evTolerance),
        );

        // FrameLines view mode keeps linesOnly mask while applying Frame N exposure spill.
        final frameLinesRecipe = saturatedState
            .copyWith(
              framingViewMode: FramingViewMode.frameLines,
              activeRecipe: saturatedState.activeRecipe.copyWith(
                framingMask: FramingAspectRatio.ratio16x9.toRust(),
                framingMaskMode: FramingMaskOpacity.solid100.toRust(),
              ),
            )
            .effectiveLivePreviewGradingRecipeForFrame(decoded);
        expect(
            frameLinesRecipe.exposureCompensation, closeTo(1.0, _evTolerance));
        expect(
          frameLinesRecipe.typedFramingMaskMode,
          equals(FramingMaskOpacity.linesOnly),
        );

        // AE/AF lock disables spill immediately.
        final lockedState = saturatedState.copyWith(
          focusExposureHud:
              saturatedState.focusExposureHud.copyWith(aeAfLocked: true),
        );
        expect(
          lockedState.effectiveLivePreviewGradingRecipe.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // clearAeExposureTargetOffsetEv resets both offset and isHardwareAdjustingExposure.
        final offsetCleared = saturatedState.copyWith(
          clearAeExposureTargetOffsetEv: true,
        );
        expect(offsetCleared.aeExposureTargetOffsetEv, isNull);
        expect(offsetCleared.isHardwareAdjustingExposure, isFalse);
        expect(offsetCleared.displayedAutoIso, _iphoneMaxIso);
        expect(
          offsetCleared.effectiveLivePreviewGradingRecipe.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // clearDisplayedAutoExposure clears stale offset & adjusting state.
        final cleared = saturatedState.copyWith(
          clearDisplayedAutoExposure: true,
        );
        expect(cleared.aeExposureTargetOffsetEv, isNull);
        expect(cleared.isHardwareAdjustingExposure, isFalse);
        expect(
          cleared.effectiveLivePreviewGradingRecipe.exposureCompensation,
          closeTo(0.0, _evTolerance),
        );
      },
    );

    test(
      'EngineFrameStreamPump averages multi-grade completions, reuses const poll args, and drops stale samples across stop/pause',
      () async {
        TestWidgetsFlutterBinding.ensureInitialized();
        const channel = MethodChannel(_testPumpChannelName);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        final recordedArgs = <Map<Object?, Object?>>[];
        var pollWaiter = Completer<void>();
        var targetPollCount = 2;

        messenger.setMockMethodCallHandler(channel, (MethodCall call) async {
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            final args = call.arguments as Map<Object?, Object?>;
            recordedArgs.add(Map<Object?, Object?>.from(args));
            if (recordedArgs.length >= targetPollCount &&
                !pollWaiter.isCompleted) {
              pollWaiter.complete();
            }
          }
          return null;
        });

        final sink = StreamController<CapturedRgbCameraFrame>.broadcast();
        final sub = sink.stream.listen((_) {});
        final pump = EngineFrameStreamPump(
          channel: channel,
          previewFramesSink: sink,
          pollInterval: _testPumpInterval,
          decodeFrame: decodePreviewFrame,
          onFramePolled: (_) {},
        );
        addTearDown(() async {
          EngineFrameStreamPump.setPausedOffscreen(false);
          pump.stop();
          await sub.cancel();
          await sink.close();
          messenger.setMockMethodCallHandler(channel, null);
        });

        // Two valid completions between polls average cleanly; invalid values are ignored.
        EngineFrameStreamPump.reportCompletedLiveGradeMs(
          _sampleMeasuredGradeMs,
        );
        EngineFrameStreamPump.reportCompletedLiveGradeMs(
          _secondMeasuredGradeMs,
        );
        EngineFrameStreamPump.reportCompletedLiveGradeMs(0.0);
        EngineFrameStreamPump.reportCompletedLiveGradeMs(-5.0);
        EngineFrameStreamPump.reportCompletedLiveGradeMs(double.nan);
        EngineFrameStreamPump.reportCompletedLiveGradeMs(double.infinity);

        pump.schedulePump(
          usesNativeChannel: true,
          isStreaming: () => true,
        );
        await pollWaiter.future.timeout(_testPumpTimeout);
        pump.stop();

        expect(recordedArgs.length, greaterThanOrEqualTo(2));
        expect(
          recordedArgs.first[HardwareCameraKey.measuredFrameMs],
          closeTo(_expectedMeanGradeMs, _evTolerance),
        );
        expect(
          recordedArgs[1].containsKey(HardwareCameraKey.measuredFrameMs),
          isFalse,
        );

        // stop() clears queued grade latency before the next session.
        EngineFrameStreamPump.reportCompletedLiveGradeMs(
          _sampleMeasuredGradeMs,
        );
        pump.stop();
        final afterStopIndex = recordedArgs.length;
        targetPollCount = afterStopIndex + 1;
        pollWaiter = Completer<void>();
        pump.schedulePump(
          usesNativeChannel: true,
          isStreaming: () => true,
        );
        await pollWaiter.future.timeout(_testPumpTimeout);
        pump.stop();
        expect(
          recordedArgs[afterStopIndex]
              .containsKey(HardwareCameraKey.measuredFrameMs),
          isFalse,
        );

        // Late in-flight grade completing while pausedOffscreen == true is ignored.
        EngineFrameStreamPump.setPausedOffscreen(true);
        EngineFrameStreamPump.reportCompletedLiveGradeMs(
          _sampleMeasuredGradeMs,
        );
        EngineFrameStreamPump.setPausedOffscreen(false);
        final afterPauseIndex = recordedArgs.length;
        targetPollCount = afterPauseIndex + 1;
        pollWaiter = Completer<void>();
        pump.schedulePump(
          usesNativeChannel: true,
          isStreaming: () => true,
        );
        await pollWaiter.future.timeout(_testPumpTimeout);
        pump.stop();
        expect(
          recordedArgs[afterPauseIndex]
              .containsKey(HardwareCameraKey.measuredFrameMs),
          isFalse,
        );
      },
    );

    test(
      'end-to-end live camera stream + Rust worker grades +EV spill, eliminates 1-frame shortfall flash, honors tap-hold shortfall & locks, and clears on camera loss',
      () async {
        TestWidgetsFlutterBinding.ensureInitialized();
        await FilmicBridgeService.ensureInitialized();

        const channel = MethodChannel('${_testPumpChannelName}_live_e2e');
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        final polledGradeSamples = <double>[];
        messenger.setMockMethodCallHandler(channel, (MethodCall call) async {
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            final args = call.arguments as Map<Object?, Object?>;
            final measured = args[HardwareCameraKey.measuredFrameMs];
            if (measured is double) {
              polledGradeSamples.add(measured);
            }
          }
          return null;
        });

        final locations = createTestStorageLocations();
        final cam = _StreamingSensorLimitCameraService();
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
          ],
        );
        final pumpSink = StreamController<CapturedRgbCameraFrame>.broadcast();
        final pumpSub = pumpSink.stream.listen((_) {});
        final pump = EngineFrameStreamPump(
          channel: channel,
          previewFramesSink: pumpSink,
          pollInterval: _testPumpInterval,
          decodeFrame: decodePreviewFrame,
          onFramePolled: (_) {},
        );
        addTearDown(() async {
          EngineFrameStreamPump.setPausedOffscreen(false);
          pump.stop();
          await pumpSub.cancel();
          await pumpSink.close();
          await cam.disposeStream();
          container.dispose();
          messenger.setMockMethodCallHandler(channel, null);
        });

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);

        // 1. Dark room at 0.0 EV (ISO 12096, offset -1.74 EV): stays naturally dark.
        ctrl.setExposureCompensation(0.0);
        final baselineLuma = await _pushFrameAndAwaitRustDevelop(
          container: container,
          cam: cam,
          frame: _buildMidDarkFrame(
            iso: _iphoneMaxIso,
            offsetEv: -1.74,
            shortfallEv: 1.74,
          ),
        );

        // 2. User dials +1.0 EV at physical ISO ceiling -> Rust worker grades +1.0 EV brighter
        //    and reports positive measuredFrameMs to EngineFrameStreamPump.
        EngineFrameStreamPump.setPausedOffscreen(true);
        EngineFrameStreamPump.setPausedOffscreen(false);
        ctrl.setExposureCompensation(1.0);
        final boostedLuma = await _pushFrameAndAwaitRustDevelop(
          container: container,
          cam: cam,
          frame: _buildMidDarkFrame(
            iso: _iphoneMaxIso,
            offsetEv: -2.74,
            shortfallEv: 1.5,
          ),
        );
        expect(
          boostedLuma,
          greaterThan(baselineLuma + 4.0),
          reason:
              'Expected +1.0 EV spill at sensor ceiling to brighten Rust-developed BMP ($baselineLuma -> $boostedLuma IRE)',
        );
        final stateAfterBoost = container.read(filmicStudioControllerProvider);
        expect(
          stateAfterBoost.aeExposureTargetOffsetEv,
          closeTo(-2.74, _evTolerance),
        );
        expect(
          stateAfterBoost.autoExposureShortfallEv,
          closeTo(1.5, _evTolerance),
        );
        expect(
          stateAfterBoost.effectiveLiveOrCaptureRecipe.exposureCompensation,
          closeTo(1.0, _evTolerance),
        );

        // Drain the pump once and confirm the real Rust worker reported > 0 ms grade latency.
        pump.schedulePump(usesNativeChannel: true, isStreaming: () => true);
        await Future<void>.delayed(const Duration(milliseconds: 25));
        pump.stop();
        expect(polledGradeSamples, isNotEmpty);
        expect(polledGradeSamples.first, greaterThan(0.0));

        // 3. Camera pans to lit scene (Frame N arrives with ISO 400, offset 0.0, shortfall 0.0
        //    while state.autoExposureShortfallEv is still 1.5 from Frame N-1!):
        //    effectiveLivePreviewGradingRecipeForFrame must evaluate 0.0 EV immediately with
        //    ZERO 1-frame +2 EV flash.
        final settledLitLuma = await _pushFrameAndAwaitRustDevelop(
          container: container,
          cam: cam,
          frame: _buildMidDarkFrame(
            iso: 400,
            offsetEv: 0.0,
            shortfallEv: 0.0,
          ),
        );
        expect(
          (settledLitLuma - baselineLuma).abs(),
          lessThan(1.5),
          reason:
              'Expected zero 1-frame +2 EV flash when Frame N settles (got $settledLitLuma vs baseline $baselineLuma IRE)',
        );

        // 4. Held tap-to-meter shortfall on iOS (offset reports 0.0 while shortfall reports 1.0):
        //    delivers full +1.0 EV grade lift, and suppresses to 0.0 under AE/AF Lock or bounded AE.
        final heldTapLuma = await _pushFrameAndAwaitRustDevelop(
          container: container,
          cam: cam,
          frame: _buildMidDarkFrame(
            iso: _iphoneMaxIso,
            offsetEv: 0.0,
            shortfallEv: 1.0,
          ),
        );
        expect(
          (heldTapLuma - boostedLuma).abs(),
          lessThan(1.5),
          reason:
              'Expected held tap-to-meter shortfall (1.0 EV) to match +1.0 EV ceiling lift ($heldTapLuma vs $boostedLuma IRE)',
        );
        final heldState = container.read(filmicStudioControllerProvider);
        expect(
          heldState.effectiveAutoExposureSpillEv(),
          closeTo(1.0, _evTolerance),
        );
        expect(
          heldState
              .copyWith(
                focusExposureHud:
                    heldState.focusExposureHud.copyWith(aeAfLocked: true),
              )
              .effectiveAutoExposureSpillEv(),
          closeTo(0.0, _evTolerance),
        );
        expect(
          heldState
              .copyWith(isAutoExposureBounded: true)
              .effectiveAutoExposureSpillEv(),
          closeTo(0.0, _evTolerance),
        );

        // 5. Stream error (_markLiveCameraLost) clears all cached AE offset & shortfall state.
        cam.emitError(
          const PreviewFramePollException('simulated camera disconnect'),
        );
        await Future<void>.delayed(const Duration(milliseconds: 30));
        final lostState = container.read(filmicStudioControllerProvider);
        expect(lostState.liveCameraStatus, isA<LiveCameraUnavailable>());
        expect(lostState.aeExposureTargetOffsetEv, isNull);
        expect(lostState.isHardwareAdjustingExposure, isFalse);
        expect(lostState.autoExposureShortfallEv, closeTo(0.0, _evTolerance));
      },
    );

    test(
      '1,500-trial deterministic fuzz/property check upholds finiteness, sign, lock, guardrail, and zero-double-count invariants',
      () {
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(container.dispose);
        final base = container.read(filmicStudioControllerProvider);
        final rng = math.Random(0x59213);

        const specialDoubles = <double>[
          0.0,
          -0.0,
          0.08,
          -0.08,
          0.25,
          -0.25,
          1.0,
          -1.0,
          2.74,
          -2.74,
          8.0,
          -8.0,
          12.0,
          -12.0,
          double.nan,
          double.infinity,
          double.negativeInfinity,
        ];
        double pickDouble() => rng.nextInt(4) == 0
            ? specialDoubles[rng.nextInt(specialDoubles.length)]
            : (rng.nextDouble() * 12.0) - 6.0;
        int pickIso() {
          const specialIsos = <int>[
            -100,
            0,
            25,
            50,
            51,
            400,
            11853,
            11854,
            12096,
            25600
          ];
          return rng.nextInt(3) == 0
              ? specialIsos[rng.nextInt(specialIsos.length)]
              : rng.nextInt(14000);
        }

        final clearedBase = base.copyWith(clearDisplayedAutoExposure: true);
        for (var trial = 0; trial < 1500; trial++) {
          final isAuto = rng.nextBool();
          final isBounded = rng.nextInt(4) == 0;
          final isLocked = rng.nextInt(5) == 0;
          final hwMax = rng.nextBool() ? 8.0 : 2.0;
          final requestedEv = ((rng.nextDouble() * 16.0) - 8.0).clamp(
            AppConstants.minExposureCompEv,
            AppConstants.maxExposureCompEv,
          );
          final stateOffset = rng.nextInt(3) == 0 ? null : pickDouble();
          final stateShortfall = pickDouble();
          final stateIso = pickIso();
          final stateShutter = pickDouble().abs();
          final hasDisplayedIso = rng.nextBool();

          final state = (hasDisplayedIso ? base : clearedBase).copyWith(
            feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
            liveCameraStatus: const LiveCameraStreaming(),
            isAutoExposure: isAuto,
            isAutoExposureBounded: isBounded,
            isAutoExposureIsoBounded: rng.nextBool(),
            displayedAutoIso: hasDisplayedIso ? stateIso : null,
            shutterSpeedS: stateShutter > 0.0 && stateShutter.isFinite
                ? stateShutter
                : _aeSlowestShutterS,
            aeExposureTargetOffsetEv: stateOffset,
            clearAeExposureTargetOffsetEv: stateOffset == null,
            autoExposureShortfallEv: stateShortfall,
            focusExposureHud:
                base.focusExposureHud.copyWith(aeAfLocked: isLocked),
            activeRecipe: defaultRecipe.copyWith(
              iso: stateIso > 0 ? stateIso : 100,
              exposureCompensation: requestedEv,
            ),
            hardwareCapabilities: HardwareCameraCapabilities(
              hasCameraHardware: true,
              supportsRawSensor: true,
              deviceMake: 'Fuzz',
              deviceModel: 'Rig',
              cfaPattern: 'RGGB',
              lensFacing: CameraLensFacing.back,
              sensorOrientation: SensorMountOrientation.deg90,
              rawResolutionMode: RawResolutionMode.standard,
              isoRange: rng.nextInt(6) == 0
                  ? const IsoRange.unsupported()
                  : _iphoneIsoRange,
              exposureTimeRangeNs: rng.nextInt(6) == 0
                  ? const ExposureTimeRange.unsupported()
                  : _iphoneShutterRange,
              exposureCompensationRangeStops: ExposureCompensationRange(
                minEv: -hwMax,
                maxEv: hwMax,
                stepEv: 0.1,
              ),
            ),
          );

          final liveTelemetry = rng.nextBool()
              ? null
              : CapturedRgbCameraFrame(
                  width: 2,
                  height: 2,
                  rgbBytes: Uint8List(12),
                  sensorIso: rng.nextInt(4) == 0 ? null : pickIso(),
                  sensorExposureTimeNs:
                      rng.nextInt(4) == 0 ? null : rng.nextInt(100000000),
                  aeExposureTargetOffsetEv:
                      rng.nextInt(3) == 0 ? null : pickDouble(),
                  sensorExposureShortfallEv: pickDouble(),
                );

          final spill = state.effectiveAutoExposureSpillEv(
            liveFrameTelemetry: liveTelemetry,
          );
          final recipe = state.effectiveLivePreviewGradingRecipeForFrame(
            liveTelemetry,
          );

          // Invariant 1: Output spill and recipe EV are ALWAYS finite within [-8, +8].
          expect(spill.isFinite, isTrue, reason: 'trial=$trial spill=$spill');
          expect(
            recipe.exposureCompensation.isFinite,
            isTrue,
            reason: 'trial=$trial recipeEv=${recipe.exposureCompensation}',
          );
          expect(
            recipe.exposureCompensation,
            inInclusiveRange(
              AppConstants.minExposureCompEv,
              AppConstants.maxExposureCompEv,
            ),
          );

          // Invariant 2: Manual exposure, AE/AF lock, or bounded AE guardrail ALWAYS yields 0.0 spill.
          if (!isAuto || isLocked || isBounded) {
            expect(spill, 0.0, reason: 'trial=$trial manual/locked/bounded');
          }

          // Invariant 3 & 4: Spill sign/magnitude bounds AND exact zero-double-count algebraic parity.
          final hwApplied = requestedEv.clamp(-hwMax, hwMax);
          if (hwApplied == 0.0) {
            expect(spill, 0.0);
          } else if (hwApplied > 0.0) {
            expect(spill, inInclusiveRange(0.0, hwApplied + _evTolerance));
          } else {
            expect(spill, inInclusiveRange(hwApplied - _evTolerance, 0.0));
          }
          if (isAuto) {
            final expectedRecipeEv = (requestedEv - hwApplied + spill).clamp(
              AppConstants.minExposureCompEv,
              AppConstants.maxExposureCompEv,
            );
            expect(
              recipe.exposureCompensation,
              closeTo(expectedRecipeEv, _evTolerance),
            );
          }
        }

        // Invariant 5: Monotonic across the -0.08 EV deadband when shortfallEv is active (no -0.92 EV cliff).
        final cliffBase = base.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          liveCameraStatus: const LiveCameraStreaming(),
          isAutoExposure: true,
          displayedAutoIso: _iphoneMaxIso,
          autoExposureShortfallEv: 1.0,
          activeRecipe: defaultRecipe.copyWith(
            iso: _iphoneMaxIso,
            exposureCompensation: 1.0,
          ),
          hardwareCapabilities: _StreamingSensorLimitCameraService._caps,
        );
        final at079 = cliffBase
            .copyWith(aeExposureTargetOffsetEv: -0.079)
            .effectiveAutoExposureSpillEv();
        final at081 = cliffBase
            .copyWith(aeExposureTargetOffsetEv: -0.081)
            .effectiveAutoExposureSpillEv();
        expect(at079, closeTo(1.0, _evTolerance));
        expect(at081, closeTo(1.0, _evTolerance));
      },
    );
  });
}

const int _liveE2eEdgePx = 16;
const int _midDarkPixelByte = 48;

CapturedRgbCameraFrame _buildMidDarkFrame({
  required int iso,
  required double? offsetEv,
  required double shortfallEv,
}) =>
    CapturedRgbCameraFrame(
      width: _liveE2eEdgePx,
      height: _liveE2eEdgePx,
      rgbBytes: Uint8List(_liveE2eEdgePx * _liveE2eEdgePx * 3)
        ..fillRange(
          0,
          _liveE2eEdgePx * _liveE2eEdgePx * 3,
          _midDarkPixelByte,
        ),
      sensorIso: iso,
      sensorExposureTimeNs: _slowestShutterNs,
      aeExposureTargetOffsetEv: offsetEv,
      sensorExposureShortfallEv: shortfallEv,
    );

Future<double> _pushFrameAndAwaitRustDevelop({
  required ProviderContainer container,
  required _StreamingSensorLimitCameraService cam,
  required CapturedRgbCameraFrame frame,
}) async {
  final prevFrame = container.read(filmicStudioControllerProvider).liveFrame;
  final done = Completer<LiveViewfinderFrame>();
  final sub = container.listen<FilmicStudioState>(
    filmicStudioControllerProvider,
    (_, next) {
      final lf = next.liveFrame;
      if (lf != null && !identical(lf, prevFrame) && !done.isCompleted) {
        done.complete(lf);
      }
    },
  );
  try {
    cam.pushFrame(frame);
    final developed = await done.future.timeout(const Duration(seconds: 5));
    return developed.scopes.meanLumaIre;
  } finally {
    sub.close();
  }
}

final class _StreamingSensorLimitCameraService
    extends CrossPlatformCameraService {
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    deviceMake: 'Test',
    deviceModel: 'LiveStreamSensorLimitRig',
    cfaPattern: 'RGGB',
    sensorWidth: 4032,
    sensorHeight: 3024,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.standard,
    isoRange: _iphoneIsoRange,
    exposureTimeRangeNs: _iphoneShutterRange,
    exposureCompensationRangeStops: _iphoneEvRange,
  );

  void pushFrame(CapturedRgbCameraFrame frame) => _frames.add(frame);

  void emitError(Object error) => _frames.addError(error);

  Future<void> disposeStream() => _frames.close();

  @override
  HardwareCameraCapabilities get capabilities => _caps;

  @override
  bool get isLiveCameraStreaming => true;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
        started: true,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _frames.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      _caps;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  Future<bool> setExposureBias(double evStops) async => true;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async => true;

  @override
  Future<bool> setZoomFactor(double factor) async => true;
}
