import 'dart:async';
import 'dart:typed_data';

import 'package:filmic_flutter/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic_flutter/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic_flutter/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _frameWidth = 64;
const int _frameHeight = 48;
const int _rgbChannels = 3;
const String _unpluggedReason = 'USB camera unplugged';
const String _pollFailure = 'USB camera stopped responding';

/// Camera that can be "plugged in" between connect attempts and whose preview
/// frames and errors are pushed by the test.
final class _PluggableCameraDriver implements HardwareCameraDriver {
  _PluggableCameraDriver({required this.plugged});

  bool plugged;
  int startCalls = 0;
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  CapturedRgbCameraFrame? _lastFrame;

  static final CapturedRgbCameraFrame sampleFrame = CapturedRgbCameraFrame(
    width: _frameWidth,
    height: _frameHeight,
    rgbBytes: Uint8List.fromList(
      List<int>.generate(
        _frameWidth * _frameHeight * _rgbChannels,
        (i) => (i * 7) & 0xFF,
      ),
    ),
  );

  void pushFrame() {
    _lastFrame = sampleFrame;
    _frames.add(sampleFrame);
  }

  void pushError(String message) =>
      _frames.addError(PreviewFramePollException(message));

  Future<void> close() => _frames.close();

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      plugged
          ? HardwareCameraCapabilities(
              hasCameraHardware: true,
              supportsRawSensor: false,
              deviceMake: 'Test',
              deviceModel: 'Pluggable USB',
              cfaPattern: HardwareCameraCapabilities.noCfaPattern,
              sensorWidth: _frameWidth,
              sensorHeight: _frameHeight,
              lensFacing: lensFacing,
              sensorOrientation: SensorMountOrientation.deg0,
              rawResolutionMode: RawResolutionMode.none,
            )
          : const HardwareCameraCapabilities.noHardware(
              reason: _unpluggedReason,
            );

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    startCalls += 1;
    return plugged;
  }

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => _lastFrame;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() => _frames.stream;

  @override
  Stream<GravityVector> gravityVectors() =>
      Stream<GravityVector>.value(GravityVector.fixedUpright);

  /// Stills are not exercised here; `null` is the driver contract for
  /// "no camera stack available".
  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async =>
      null;

  @override
  void stopLiveStream() {}
}

ProviderContainer _containerWith(_PluggableCameraDriver driver) {
  final container = ProviderContainer(
    overrides: <Override>[
      storageOverride(createTestStorageLocations()),
      crossPlatformCameraServiceProvider.overrideWithValue(
        CrossPlatformCameraService(driverOverride: driver),
      ),
    ],
  );
  addTearDown(container.dispose);
  addTearDown(driver.close);
  return container;
}

Future<void> _pumpApp(WidgetTester tester, ProviderContainer container) async {
  tester.view.physicalSize = const Size(430, 932);
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pumpAndSettle();
}

FilmicStudioState _state(ProviderContainer container) =>
    container.read(filmicStudioControllerProvider);

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Live-first boot', () {
    testWidgets(
      'boots into the live camera and shows the No camera plate with Retry, '
      'an empty roll, and a disabled shutter when no camera is connected',
      (tester) async {
        final driver = _PluggableCameraDriver(plugged: false);
        final container = _containerWith(driver);
        await _pumpApp(tester, container);

        final state = _state(container);
        expect(state.feedSourceMode, CameraFeedSourceMode.webOrDeviceCamera);
        expect(
          state.liveCameraStatus,
          isA<LiveCameraUnavailable>().having(
            (status) => status.reason,
            'reason',
            _unpluggedReason,
          ),
        );
        expect(state.liveFrame, isNull);
        expect(state.capturedRoll, isEmpty);
        expect(driver.startCalls, 1);

        expect(
            find.byKey(const Key('viewfinder_plate_noCamera')), findsOneWidget);
        expect(find.text(StringConstants.plateNoCameraTitle), findsOneWidget);
        expect(find.text(_unpluggedReason), findsOneWidget);
        expect(
            find.byKey(const Key('live_camera_retry_button')), findsOneWidget);
        expect(find.byType(ViewfinderCanvas), findsNothing);

        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pumpAndSettle();
        final afterTap = _state(container);
        expect(afterTap.capturedRoll, isEmpty);
        expect(afterTap.captureStatus, isA<CaptureStatusIdle>());
      },
    );

    testWidgets(
      'Retry connects a newly plugged camera, preview frames reach the '
      'viewfinder, and a preview error brings the plate back',
      (tester) async {
        final driver = _PluggableCameraDriver(plugged: false);
        final container = _containerWith(driver);
        await _pumpApp(tester, container);

        driver.plugged = true;
        await tester.tap(find.byKey(const Key('live_camera_retry_button')));
        await tester.pumpAndSettle();
        expect(driver.startCalls, 2);
        expect(_state(container).liveCameraStatus, isA<LiveCameraStreaming>());
        expect(
          find.byKey(const Key('viewfinder_plate_waitingForFrame')),
          findsOneWidget,
        );

        driver.pushFrame();
        await tester.pumpAndSettle();
        final streaming = _state(container);
        expect(streaming.liveFrame?.width, _frameWidth);
        expect(streaming.canReleaseShutter, isTrue);
        expect(find.byType(ViewfinderCanvas), findsOneWidget);

        driver.pushError(_pollFailure);
        await tester.pumpAndSettle();
        final lost = _state(container);
        expect(lost.liveFrame, isNull);
        expect(
          lost.liveCameraStatus,
          isA<LiveCameraUnavailable>().having(
            (status) => status.reason,
            'reason',
            contains(_pollFailure),
          ),
        );
        expect(
            find.byKey(const Key('viewfinder_plate_noCamera')), findsOneWidget);
      },
    );

    testWidgets(
      'the Calibration Bench lives in Settings, is selected explicitly, and '
      'offers its reference scenes only while selected',
      (tester) async {
        final driver = _PluggableCameraDriver(plugged: false);
        final container = _containerWith(driver);
        await _pumpApp(tester, container);
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();

        const benchScene = Key('bench_scene_neonNightStreet');
        expect(find.byKey(benchScene), findsNothing);
        expect(
          find.text(CameraFeedSourceMode.calibrationBench.label),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const Key('feed_source_calibrationBench')));
        await tester.pumpAndSettle();
        final bench = _state(container);
        expect(bench.feedSourceMode, CameraFeedSourceMode.calibrationBench);
        expect(bench.liveCameraStatus, isA<LiveCameraIdle>());
        expect(bench.liveFrame, isNotNull);
        expect(bench.canReleaseShutter, isTrue);

        await tester.ensureVisible(find.byKey(benchScene));
        await tester.tap(find.byKey(benchScene));
        await tester.pumpAndSettle();
        expect(
          _state(container).scenePreset,
          SyntheticScenePreset.neonNightStreet,
        );
      },
    );
  });
}
