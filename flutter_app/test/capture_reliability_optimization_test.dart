import 'dart:async';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/utils/error_sanitizer.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/shutter_release_assembly.dart';
import 'package:filmic/src/rust/capture/orientation.dart'
    show GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _narrowPhoneWidth = 360.0;
const double _narrowPhoneHeight = 640.0;
const double _tabletWidth = 1024.0;
const double _tabletHeight = 768.0;
const double _dragOffDistancePx = 140.0;
const double _leverSlopCrossingPx = 20.0;
const double _partialLeverPullDeltaPx = 4.0;
const double _fullLeverPullDeltaPx = 26.0;
const double _scrollStepPx = 120.0;
const double _uprightGravityY = -9.81;
const double _microTiltGravityX = 0.35;
const double _microTiltGravityY = -9.78;
const double _sidewaysLeftGravityX = 9.81;
const double _zeroGravityComponent = 0.0;
const int _livePreviewW = 64;
const int _livePreviewH = 48;
const int _sensorPixelW = 4000;
const int _sensorPixelH = 3000;
const int _rgbChannelCount = 3;
const int _midGrayLumaByte = 128;
const String _customMethodChannelName =
    'co.dmnk.filmic.test/cancel_half_press_channel';
const String _bareCaptureFailedCode = 'CAPTURE_FAILED';
const String _developFailedCode = 'DEVELOP_FAILED';
const String _timeoutFailedCode = 'TIMEOUT';
const String _permissionDeniedDetail = 'Camera permission denied by system';
const String _cameraBusyDetail = 'NotReadableError: device in use';
const String _badStateDevelopDetail =
    'Bad state: DNG decode failed: truncated strip';
const String _cleanDevelopDetail = 'DNG decode failed: truncated strip';
const String _timeoutDetail = 'RAW_SENSOR: 0/1 images, 1/1 results';
const String _invalidCubeHeader = 'LUT_3D_SIZE 999';

class _HealthyLiveStreamDriver implements HardwareCameraDriver {
  final StreamController<GravityVector> _gravity =
      StreamController<GravityVector>.broadcast();

  static final CapturedRgbCameraFrame _preview = CapturedRgbCameraFrame(
    width: _livePreviewW,
    height: _livePreviewH,
    rgbBytes: Uint8List(_livePreviewW * _livePreviewH * _rgbChannelCount)
      ..fillRange(
        0,
        _livePreviewW * _livePreviewH * _rgbChannelCount,
        _midGrayLumaByte,
      ),
  );

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: 'cam_main',
    deviceMake: 'TestMake',
    deviceModel: 'TestModel',
    cfaPattern: 'RGGB',
    sensorWidth: _sensorPixelW,
    sensorHeight: _sensorPixelH,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.standard,
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _caps;

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => _preview;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi(
        (controller) => controller.add(_preview),
      );

  @override
  Stream<GravityVector> gravityVectors() => _gravity.stream;

  @override
  void stopLiveStream() {}

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async => null;

  Future<void> dispose() => _gravity.close();
}

Future<ProviderContainer> _pumpDiagnosticsViewport(
  WidgetTester tester, {
  required Size logicalSize,
  HardwareCameraDriver? driver,
}) async {
  tester.view.devicePixelRatio = 1.0;
  tester.view.physicalSize = logicalSize;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final locations = createTestStorageLocations();
  final container = ProviderContainer(
    overrides: <Override>[
      ...testStorageOverrides(locations),
      if (driver != null)
        crossPlatformCameraServiceProvider.overrideWithValue(
          CrossPlatformCameraService(driverOverride: driver),
        ),
    ],
  );
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pumpAndSettle();
  container
      .read(filmicStudioControllerProvider.notifier)
      .selectWorkspace(WorkspaceTab.diagnostics);
  await tester.pumpAndSettle();
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
    await loadSystemFontsForScreenshots();
  });

  group('ShutterReleaseAssembly half-press & abort lifecycle', () {
    testWidgets('normal tap fires half-press and shutter without cancel', (
      tester,
    ) async {
      var halfPressCount = 0;
      var cancelCount = 0;
      var pressCount = 0;

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Center(
              child: ShutterReleaseAssembly(
                onHalfPress: () => halfPressCount += 1,
                onHalfPressCancel: () => cancelCount += 1,
                onPressed: () => pressCount += 1,
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('shutter_release_button')));
      await tester.pump();

      expect(halfPressCount, 1);
      expect(pressCount, 1);
      expect(cancelCount, 0);
    });

    testWidgets(
      'pointer cancel disarms half-press and invokes cancel callback',
      (tester) async {
        var halfPressCount = 0;
        var cancelCount = 0;
        var pressCount = 0;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: ShutterReleaseAssembly(
                  onHalfPress: () => halfPressCount += 1,
                  onHalfPressCancel: () => cancelCount += 1,
                  onPressed: () => pressCount += 1,
                ),
              ),
            ),
          ),
        );

        final center = tester.getCenter(
          find.byKey(const Key('shutter_release_button')),
        );
        final gesture = await tester.startGesture(center);
        await tester.pump();
        expect(halfPressCount, 1);
        expect(cancelCount, 0);

        await gesture.cancel();
        await tester.pump();

        expect(pressCount, 0);
        expect(cancelCount, 1);
      },
    );

    testWidgets('vertical drag-off without tap invokes onHalfPressCancel', (
      tester,
    ) async {
      var halfPressCount = 0;
      var cancelCount = 0;
      var pressCount = 0;

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Center(
              child: ShutterReleaseAssembly(
                onHalfPress: () => halfPressCount += 1,
                onHalfPressCancel: () => cancelCount += 1,
                onPressed: () => pressCount += 1,
              ),
            ),
          ),
        ),
      );

      final center = tester.getCenter(
        find.byKey(const Key('shutter_release_button')),
      );
      final gesture = await tester.startGesture(center);
      await tester.pump();
      await gesture.moveBy(const Offset(0.0, _dragOffDistancePx));
      await tester.pump();
      await gesture.up();
      await tester.pump();

      expect(halfPressCount, 1);
      expect(pressCount, 0);
      expect(cancelCount, 1);
    });

    testWidgets(
      'partial lever drag abort cancels half-press while full wind fires once',
      (tester) async {
        var halfPressCount = 0;
        var cancelCount = 0;
        var pressCount = 0;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: ShutterReleaseAssembly(
                  onHalfPress: () => halfPressCount += 1,
                  onHalfPressCancel: () => cancelCount += 1,
                  onPressed: () => pressCount += 1,
                ),
              ),
            ),
          ),
        );

        final center = tester.getCenter(
          find.byKey(const Key('film_advance_lever')),
        );

        // 1. Short horizontal drag below release threshold -> cancels half-press.
        final shortDrag = await tester.startGesture(center);
        await tester.pump();
        await shortDrag.moveBy(const Offset(_leverSlopCrossingPx, 0.0));
        await tester.pump();
        await shortDrag.moveBy(const Offset(_partialLeverPullDeltaPx, 0.0));
        await tester.pump();
        await shortDrag.up();
        await tester.pump();

        expect(halfPressCount, 1);
        expect(pressCount, 0);
        expect(cancelCount, 1);

        // 2. Full horizontal wind past threshold -> fires shutter once, zero cancel.
        final fullDrag = await tester.startGesture(center);
        await tester.pump();
        await fullDrag.moveBy(const Offset(_leverSlopCrossingPx, 0.0));
        await tester.pump();
        await fullDrag.moveBy(const Offset(_fullLeverPullDeltaPx, 0.0));
        await tester.pump();
        await fullDrag.up();
        await tester.pump();

        expect(halfPressCount, 2);
        expect(pressCount, 1);
        expect(cancelCount, 1);
      },
    );
  });

  group('HardwareCameraChannel & controller cancelShutterHalfPress', () {
    test(
      'invokeCancelShutterHalfPress calls wire method and handles errors',
      () async {
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const testChannel = MethodChannel(_customMethodChannelName);
        addTearDown(
          () => messenger.setMockMethodCallHandler(testChannel, null),
        );

        // Unimplemented channel returns false cleanly.
        expect(
          await invokeCancelShutterHalfPress(channel: testChannel),
          isFalse,
        );

        var methodCalls = 0;
        messenger.setMockMethodCallHandler(testChannel, (call) async {
          expect(call.method, HardwareCameraMethod.cancelShutterHalfPress.wire);
          methodCalls += 1;
          return true;
        });
        expect(
          await invokeCancelShutterHalfPress(channel: testChannel),
          isTrue,
        );
        expect(methodCalls, 1);

        // PlatformException returns false cleanly without throwing.
        messenger.setMockMethodCallHandler(testChannel, (call) async {
          throw PlatformException(code: _bareCaptureFailedCode);
        });
        expect(
          await invokeCancelShutterHalfPress(channel: testChannel),
          isFalse,
        );
      },
    );

    test(
      'controller.cancelShutterHalfPress skips Bench and invokes on live',
      () async {
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const methodsChannel = MethodChannel(HardwareCameraChannelName.methods);
        var cancelWireCalls = 0;

        final container = createTestContainer();
        messenger.setMockMethodCallHandler(methodsChannel, (call) async {
          if (call.method == HardwareCameraMethod.cancelShutterHalfPress.wire) {
            cancelWireCalls += 1;
            return true;
          }
          return false;
        });

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Live feed mode -> dispatches cancelShutterHalfPress over channel.
        expect(await controller.cancelShutterHalfPress(), isTrue);
        expect(cancelWireCalls, 1);

        // Calibration Bench mode -> returns false without channel IPC.
        await selectCalibrationBench(container);
        expect(await controller.cancelShutterHalfPress(), isFalse);
        expect(cancelWireCalls, 1);
      },
    );
  });

  group('Landscape Calibration Bench capture aspect & W scope cycling', () {
    test(
      'Calibration Bench capture renders 480x640 portrait and 640x480 landscape',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.triggerShutterCapture();
        final portraitShot = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(portraitShot.summary.width, AppConstants.darkroomRenderWidth);
        expect(portraitShot.summary.height, AppConstants.darkroomRenderHeight);

        await controller.adaptViewfinderOrientation(isLandscape: true);
        await controller.triggerShutterCapture();
        final landscapeShot = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(landscapeShot.summary.width, AppConstants.darkroomRenderHeight);
        expect(landscapeShot.summary.height, AppConstants.darkroomRenderWidth);
      },
    );

    test(
      'cycleScopeDisplayMode toggles showLiveScopes on and cycles cleanly',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(
          container.read(filmicStudioControllerProvider).showLiveScopes,
          isFalse,
        );

        // 1st press (`W`): advances to RGB Parade Histogram (`Hist`) and enables live scopes.
        controller.cycleScopeDisplayMode();
        var state = container.read(filmicStudioControllerProvider);
        expect(state.showLiveScopes, isTrue);
        expect(state.scopeDisplayMode, ScopeDisplayMode.rgbParadeHistogram);

        // 2nd press: Luma Waveform IRE (`Wave`).
        controller.cycleScopeDisplayMode();
        state = container.read(filmicStudioControllerProvider);
        expect(state.showLiveScopes, isTrue);
        expect(state.scopeDisplayMode, ScopeDisplayMode.lumaWaveformIre);

        // 3rd press: RGB Parade (`Parade`).
        controller.cycleScopeDisplayMode();
        state = container.read(filmicStudioControllerProvider);
        expect(state.showLiveScopes, isTrue);
        expect(state.scopeDisplayMode, ScopeDisplayMode.rgbParade);

        // 4th press: Vectorscope (`Vector`).
        controller.cycleScopeDisplayMode();
        state = container.read(filmicStudioControllerProvider);
        expect(state.showLiveScopes, isTrue);
        expect(state.scopeDisplayMode, ScopeDisplayMode.vectorscope);

        // 5th press: Minimal HUD (`Off`) -> hides live scopes.
        controller.cycleScopeDisplayMode();
        state = container.read(filmicStudioControllerProvider);
        expect(state.showLiveScopes, isFalse);
        expect(state.scopeDisplayMode, ScopeDisplayMode.minimalHud);

        // 6th press: wraps around to Dual (`Both`) and re-enables live scopes.
        controller.cycleScopeDisplayMode();
        state = container.read(filmicStudioControllerProvider);
        expect(state.showLiveScopes, isTrue);
        expect(state.scopeDisplayMode, ScopeDisplayMode.dualScopes);
      },
    );
  });

  group('Off-Viewfinder 60Hz gravity rebuild gate', () {
    test(
      'skips continuous roll emissions off-viewfinder while preserving orientation transitions',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.updateGravity(
          const GravityVector(
            x: _zeroGravityComponent,
            y: _uprightGravityY,
            z: _zeroGravityComponent,
            source: GravitySource.accelerometer,
          ),
        );
        controller.selectWorkspace(WorkspaceTab.darkroom);

        var emissions = 0;
        final sub = container.listen<FilmicStudioState>(
          filmicStudioControllerProvider,
          (_, _) => emissions += 1,
        );
        addTearDown(sub.close);

        // Continuous micro-roll in Darkroom must NOT rebuild listeners.
        controller.updateGravity(
          const GravityVector(
            x: _microTiltGravityX,
            y: _microTiltGravityY,
            z: _zeroGravityComponent,
            source: GravitySource.gravity,
          ),
        );
        expect(emissions, 0);

        // Full 90-degree sideways rotation DOES emit the new CaptureOrientation.
        controller.updateGravity(
          const GravityVector(
            x: _sidewaysLeftGravityX,
            y: _zeroGravityComponent,
            z: _zeroGravityComponent,
            source: GravitySource.gravity,
          ),
        );
        expect(emissions, 1);
        expect(
          container.read(filmicStudioControllerProvider).captureOrientation,
          CaptureOrientation.deg90,
        );
      },
    );
  });

  group('FilmicErrorSanitizer HardwareCaptureFailedException polish', () {
    test(
      'collapses bare CAPTURE_FAILED and maps actionable hardware causes',
      () {
        const bareFailure = HardwareCaptureFailedException(
          code: _bareCaptureFailedCode,
          message: 'Capture failed',
        );
        expect(FilmicErrorSanitizer.sanitize(bareFailure), 'Capture failed.');
        expect(
          FilmicErrorSanitizer.sanitize(bareFailure.toString()),
          'Capture failed.',
        );

        const permissionFailure = HardwareCaptureFailedException(
          code: _bareCaptureFailedCode,
          message: _permissionDeniedDetail,
        );
        expect(
          FilmicErrorSanitizer.sanitize(permissionFailure),
          'Camera access denied.',
        );

        const busyFailure = HardwareCaptureFailedException(
          code: _bareCaptureFailedCode,
          message: _cameraBusyDetail,
        );
        expect(
          FilmicErrorSanitizer.sanitize(busyFailure),
          'Camera in use by another app.',
        );
      },
    );

    test(
      'strips Bad state prefix while preserving specific codes idempotently',
      () {
        const developFailure = HardwareCaptureFailedException(
          code: _developFailedCode,
          message: _badStateDevelopDetail,
        );
        final sanitized = FilmicErrorSanitizer.sanitize(developFailure);
        expect(sanitized, contains(_developFailedCode));
        expect(sanitized, contains(_cleanDevelopDetail));
        expect(sanitized, isNot(contains('Bad state:')));
        expect(FilmicErrorSanitizer.sanitize(sanitized), equals(sanitized));

        const timeoutFailure = HardwareCaptureFailedException(
          code: _timeoutFailedCode,
          message: _timeoutDetail,
        );
        final sanitizedTimeout = FilmicErrorSanitizer.sanitize(timeoutFailure);
        expect(sanitizedTimeout, contains(_timeoutFailedCode));
        expect(sanitizedTimeout, contains(_timeoutDetail));
        expect(
          FilmicErrorSanitizer.sanitize(sanitizedTimeout),
          equals(sanitizedTimeout),
        );
      },
    );
  });

  group('DiagnosticsWorkspace responsive polish, ordering & semantics', () {
    testWidgets(
      'hides Tablet Shutter on narrow phone, keeps Save RAW unshrunk, and exposes Sensitivity slider semantics',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          await _pumpDiagnosticsViewport(
            tester,
            logicalSize: const Size(_narrowPhoneWidth, _narrowPhoneHeight),
          );

          // Tablet Shutter is hidden on narrow portrait phones (< 600dp shortestSide).
          expect(
            find.text(StringConstants.settingsTabletShutterLabel),
            findsNothing,
          );

          // Save RAW to Library aligns to the unified 104dp portrait label column
          // (`LayoutConstants.settingsPillRowLabelWidth`) on narrow phones (`< 420dp`).
          final saveRawRow = find.byKey(
            const Key('settings_save_raw_dng_to_library_toggle'),
          );
          expect(saveRawRow, findsOneWidget);
          final saveRawTextFinder = find.descendant(
            of: saveRawRow,
            matching: find.text(StringConstants.settingsSaveRawDngLabel),
          );
          final saveRawRenderedRect = tester.getRect(saveRawTextFinder);
          expect(
            saveRawRenderedRect.width,
            lessThanOrEqualTo(LayoutConstants.settingsPillRowLabelWidth + 0.5),
            reason:
                'Save RAW label must stay within the unified portrait label column',
          );

          // Sensitivity dial stays hidden while Focus Peaking is Off, and exposes
          // an accessible slider node once a non-off peaking swatch is selected.
          expect(
            find.text(StringConstants.settingsPeakingSensitivityLabel),
            findsNothing,
          );
          final peakingRedSwatch = find.byKey(
            FilmicSettingsKeys.settingsPeakingColor(FocusPeakingColor.red.name),
          );
          await tester.scrollUntilVisible(
            peakingRedSwatch,
            _scrollStepPx,
            scrollable: find.byType(Scrollable).first,
          );
          await tester.pumpAndSettle();
          await tester.tap(peakingRedSwatch);
          await tester.pumpAndSettle();

          await tester.scrollUntilVisible(
            find.text(StringConstants.settingsPeakingSensitivityLabel),
            _scrollStepPx,
            scrollable: find.byType(Scrollable).first,
          );
          await tester.pumpAndSettle();

          final dialSemantics = tester.getSemantics(
            find.byType(DiagnosticsDialRow),
          );
          expect(
            dialSemantics.getSemanticsData().hasFlag(SemanticsFlag.isSlider),
            isTrue,
          );
          expect(
            dialSemantics.label,
            contains(StringConstants.settingsPeakingSensitivityLabel),
          );
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    testWidgets('shows Tablet Shutter on tablet/desktop viewports', (
      tester,
    ) async {
      await _pumpDiagnosticsViewport(
        tester,
        logicalSize: const Size(_tabletWidth, _tabletHeight),
      );
      expect(
        find.text(StringConstants.settingsTabletShutterLabel),
        findsOneWidget,
      );
      final saveRawRow = find.byKey(
        const Key('settings_save_raw_dng_to_library_toggle'),
      );
      final saveRawTextFinder = find.descendant(
        of: saveRawRow,
        matching: find.text(StringConstants.settingsSaveRawDngLabel),
      );
      expect(
        tester.getRect(saveRawTextFinder).width,
        moreOrLessEquals(tester.getSize(saveRawTextFinder).width, epsilon: 0.5),
        reason: 'Save RAW label renders unshrunk on >= 420dp wide rows',
      );
    });

    testWidgets(
      'clears stale offline capture error on Bench/Live switch and places Last Capture Error after Bench Scene',
      (tester) async {
        final driver = _HealthyLiveStreamDriver();
        addTearDown(driver.dispose);

        final container = await _pumpDiagnosticsViewport(
          tester,
          logicalSize: const Size(_tabletWidth, _tabletHeight),
          driver: driver,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.connectLiveCamera();
        await tester.pumpAndSettle();

        // In _HealthyLiveStreamDriver, captureStillPhoto returns null -> HardwareCaptureUnavailableException.
        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .lastCaptureFailureMessage,
          isNotNull,
        );

        // Switching to Calibration Bench clears the stale live-camera capture error!
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .lastCaptureFailureMessage,
          isNull,
        );
        expect(
          find.byKey(const Key('diagnostics_last_capture_error_row')),
          findsNothing,
        );

        // Record an error while in Calibration Bench -> Last Capture Error renders below Bench Scene
        // with a single-line non-wrapping label, and clears when reconnecting a healthy live camera.
        controller.importCustomCubeLut(_invalidCubeHeader);
        await tester.pumpAndSettle();

        await tester.scrollUntilVisible(
          find.byKey(const Key('diagnostics_last_capture_error_row')),
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();

        final labelWidget = tester.widget<Text>(
          find.text(StringConstants.settingsLastCaptureErrorLabel),
        );
        expect(labelWidget.maxLines, 1);
        expect(labelWidget.softWrap, isFalse);

        final benchTop = tester
            .getTopLeft(find.text(StringConstants.settingsBenchSceneLabel))
            .dy;
        final errorTop = tester
            .getTopLeft(
              find.byKey(const Key('diagnostics_last_capture_error_row')),
            )
            .dy;
        expect(errorTop, greaterThan(benchTop));

        // Connecting a healthy live camera clears the stale failure row too.
        await controller.connectLiveCamera();
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .lastCaptureFailureMessage,
          isNull,
        );
      },
    );
  });
}
