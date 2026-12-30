import 'dart:async';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _macWidescreenViewport = Size(1920.0, 995.0);
const Size _tabletViewport = Size(1024.0, 768.0);
const int _sampleWidth = 64;
const int _sampleHeight = 48;
const int _rgbChannels = 3;
const int _webcamWidth = 1280;
const int _webcamHeight = 720;
const double _webNativeEquivMm = 28.0;
const double _webNativeFocalMm = 5.18;
const double _webSensorWidthMm = 6.4;
const double _webSensorHeightMm = 4.8;
const double _tapNormCoord = 0.42;
const double _wheelZoomInDeltaDy = -120.0;
const double _wheelZoomOutDeltaDy = 120.0;
const double _wheelStepScrollDx = 48.0;
const Offset _hudDragVector = Offset(180.0, -220.0);
const Duration _settleDuration = Duration(milliseconds: 260);
const double _coordTolerance = 1.0;

const int _darkHalfLumaU8 = 64;
const int _brightHalfLumaU8 = 210;
const double _leftSpotNormX = 0.25;
const double _rightSpotNormX = 0.75;
const double _centerSpotNormY = 0.50;

Uint8List _splitDarkBrightRgbBytes() {
  final bytes = Uint8List(_sampleWidth * _sampleHeight * _rgbChannels);
  for (var y = 0; y < _sampleHeight; y++) {
    for (var x = 0; x < _sampleWidth; x++) {
      final v = x < _sampleWidth ~/ 2 ? _darkHalfLumaU8 : _brightHalfLumaU8;
      final idx = (y * _sampleWidth + x) * _rgbChannels;
      bytes[idx] = v;
      bytes[idx + 1] = v;
      bytes[idx + 2] = v;
    }
  }
  return bytes;
}

HardwareCameraCapabilities _macBrowserFixedWebcamCaps() =>
    const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: 'mac-web-facetime',
      deviceMake: 'WebRTC',
      deviceModel: 'FaceTime HD Camera',
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: _webcamWidth,
      sensorHeight: _webcamHeight,
      lensFacing: CameraLensFacing.front,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      physicalCameras: <PhysicalCameraSpec>[
        PhysicalCameraSpec(
          cameraId: 'mac-web-facetime',
          lensFacing: CameraLensFacing.front,
          focalLengthMm: _webNativeFocalMm,
          sensorWidthMm: _webSensorWidthMm,
          sensorHeightMm: _webSensorHeightMm,
          pixelWidth: _webcamWidth,
          pixelHeight: _webcamHeight,
          equivalentFocalMm: _webNativeEquivMm,
          hasCalibratedFocalLength: false,
        ),
      ],
    );

HardwareCameraCapabilities _androidBrowserRearAfCaps() =>
    const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: 'android-web-rear',
      deviceMake: 'WebRTC',
      deviceModel: 'camera 0, facing back',
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: _webcamWidth,
      sensorHeight: _webcamHeight,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      physicalCameras: <PhysicalCameraSpec>[
        PhysicalCameraSpec(
          cameraId: 'android-web-rear',
          lensFacing: CameraLensFacing.back,
          focalLengthMm: _webNativeFocalMm,
          sensorWidthMm: _webSensorWidthMm,
          sensorHeightMm: _webSensorHeightMm,
          pixelWidth: _webcamWidth,
          pixelHeight: _webcamHeight,
          equivalentFocalMm: _webNativeEquivMm,
        ),
        PhysicalCameraSpec(
          cameraId: 'android-web-front',
          lensFacing: CameraLensFacing.front,
          focalLengthMm: _webNativeFocalMm,
          sensorWidthMm: _webSensorWidthMm,
          sensorHeightMm: _webSensorHeightMm,
          pixelWidth: _webcamWidth,
          pixelHeight: _webcamHeight,
          equivalentFocalMm: _webNativeEquivMm,
        ),
      ],
      supportsFocusRegions: true,
      supportsExposureRegions: true,
      supportsAeLock: true,
      supportsAfLock: true,
      supportsManualFocus: true,
      focusDistanceCalibration: FocusScaleCalibration.approximate,
      minFocusDistanceDiopters: 10.0,
      exposureCompensationRangeStops: ExposureCompensationRange(
        minEv: -4.0,
        maxEv: 4.0,
        stepEv: 0.166667,
      ),
      exposureTimeRangeNs: ExposureTimeRange(minNs: 52500, maxNs: 1000000000),
      isoRange: IsoRange(minIso: 50, maxIso: 6400),
    );

HardwareCameraCapabilities _androidBrowserFrontSpotAeCaps() =>
    const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: 'android-web-front',
      deviceMake: 'WebRTC',
      deviceModel: 'camera 1, facing front',
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: _webcamWidth,
      sensorHeight: _webcamHeight,
      lensFacing: CameraLensFacing.front,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      physicalCameras: <PhysicalCameraSpec>[
        PhysicalCameraSpec(
          cameraId: 'android-web-front',
          lensFacing: CameraLensFacing.front,
          focalLengthMm: _webNativeFocalMm,
          sensorWidthMm: _webSensorWidthMm,
          sensorHeightMm: _webSensorHeightMm,
          pixelWidth: _webcamWidth,
          pixelHeight: _webcamHeight,
          equivalentFocalMm: _webNativeEquivMm,
        ),
        PhysicalCameraSpec(
          cameraId: 'android-web-rear',
          lensFacing: CameraLensFacing.back,
          focalLengthMm: _webNativeFocalMm,
          sensorWidthMm: _webSensorWidthMm,
          sensorHeightMm: _webSensorHeightMm,
          pixelWidth: _webcamWidth,
          pixelHeight: _webcamHeight,
          equivalentFocalMm: _webNativeEquivMm,
        ),
      ],
      supportsExposureRegions: true,
      supportsAeLock: true,
      exposureCompensationRangeStops: ExposureCompensationRange(
        minEv: -4.0,
        maxEv: 4.0,
        stepEv: 0.166667,
      ),
      exposureTimeRangeNs: ExposureTimeRange(minNs: 52500, maxNs: 1000000000),
      isoRange: IsoRange(minIso: 50, maxIso: 3200),
    );

final class _WebCapableFakeCameraService extends RecordingCameraService {
  _WebCapableFakeCameraService(
    HardwareCameraCapabilities caps, {
    bool portraitFrame = false,
  }) : _frameWidth = portraitFrame ? _sampleHeight : _sampleWidth,
       _frameHeight = portraitFrame ? _sampleWidth : _sampleHeight {
    capabilitiesToReturn = caps;
  }

  final int _frameWidth;
  final int _frameHeight;

  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  final Uint8List _frameBytes = _splitDarkBrightRgbBytes();

  void emitPreviewFrame() {
    if (!_frames.isClosed) {
      _frames.add(
        CapturedRgbCameraFrame(
          width: _frameWidth,
          height: _frameHeight,
          rgbBytes: _frameBytes,
        ),
      );
    }
  }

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
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => const LiveStreamState(
    started: true,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() => CapturedRgbCameraFrame(
    width: _frameWidth,
    height: _frameHeight,
    rgbBytes: _frameBytes,
  );

  @override
  void dispose() {
    unawaited(_frames.close());
    super.dispose();
  }
}

Future<(ProviderContainer, _WebCapableFakeCameraService)> _mountLiveApp(
  WidgetTester tester, {
  required HardwareCameraCapabilities caps,
  required Size viewport,
  bool portraitFrame = false,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final cameraService = _WebCapableFakeCameraService(
    caps,
    portraitFrame: portraitFrame,
  );
  final locations = createTestStorageLocations();
  final container = ProviderContainer(
    overrides: <Override>[
      ...testStorageOverrides(locations),
      crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
    ],
  );
  addTearDown(container.dispose);

  await tester.runAsync(() async {
    await container
        .read(filmicStudioControllerProvider.notifier)
        .connectLiveCamera();
    cameraService.emitPreviewFrame();
    await Future<void>.delayed(const Duration(milliseconds: 80));
  });
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settleDuration);
  await tester.pumpAndSettle();
  return (container, cameraService);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Capability-aware focus, zoom stops, mouse wheel & HUD placement', () {
    testWidgets(
      'macOS browser fixed webcam uses Rust software spot-metering on tap, hides unavailable controls/shortcuts/format-header, and both 28 & 56 zoom stops work',
      (tester) async {
        final (container, cameraService) = await _mountLiveApp(
          tester,
          caps: _macBrowserFixedWebcamCaps(),
          viewport: _macWidescreenViewport,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // 1. Unavailable controls are hidden: no AF/DoF badge, no camera flip button, no long-press recognizer.
        expect(
          find.byKey(FilmicViewfinderKeys.zoneFocusDofBadge),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.topFlipCameraButton),
          findsNothing,
        );
        final gestureDetector = tester.widget<RawGestureDetector>(
          find.byKey(FilmicViewfinderKeys.focusExposureHudGestureArea),
        );
        expect(
          gestureDetector.gestures.containsKey(
            SingleTouchLongPressGestureRecognizer,
          ),
          isFalse,
          reason:
              'Long-press AE/AF lock recognizer must not be registered when camera lacks lock capability',
        );

        // 2. Tapping the viewfinder performs REAL Rust Zone V software spot-metering (no fake '1.2 m', no silent no-op):
        // Front camera mirrors horizontally: screen-right (0.75) -> sensor-left (dark=64 -> positive EV),
        // screen-left (0.25) -> sensor-right (bright=210 -> negative EV).
        await controller.tapFocusAndMeterAt(
          const Offset(_rightSpotNormX, _centerSpotNormY),
          viewportSize: _macWidescreenViewport,
        );
        await tester.pumpAndSettle();
        final darkMeteredState = container.read(filmicStudioControllerProvider);
        expect(darkMeteredState.focusExposureHud.spotMeterOnly, isTrue);
        expect(darkMeteredState.focusExposureHud.afLocked, isFalse);
        expect(darkMeteredState.focusExposureHud.halFocusDistanceM, isNull);
        expect(
          darkMeteredState.activeRecipe.exposureCompensation,
          greaterThan(0.5),
          reason: 'Dark tapped patch must meter positive EV compensation',
        );
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
          findsOneWidget,
        );
        expect(find.text('1.2 m'), findsNothing);
        expect(cameraService.focusMeteringCalls, isEmpty);

        await controller.tapFocusAndMeterAt(
          const Offset(_leftSpotNormX, _centerSpotNormY),
          viewportSize: _macWidescreenViewport,
        );
        await tester.pumpAndSettle();
        final brightMeteredState = container.read(
          filmicStudioControllerProvider,
        );
        expect(brightMeteredState.focusExposureHud.spotMeterOnly, isTrue);
        expect(
          brightMeteredState.activeRecipe.exposureCompensation,
          lessThan(-0.5),
          reason: 'Bright tapped patch must meter negative EV compensation',
        );
        expect(find.text('1.2 m'), findsNothing);
        expect(cameraService.focusMeteringCalls, isEmpty);

        // 3. Uncalibrated browser webcam displays honest relative zoom ('1x' / '2x') instead of guessed '28' / '56' mm!
        expect(find.byKey(FilmicViewfinderKeys.lensPill('28')), findsNothing);
        expect(find.byKey(FilmicViewfinderKeys.lensPill('56')), findsNothing);
        expect(find.byKey(FilmicViewfinderKeys.lensPill('1x')), findsOneWidget);
        expect(find.byKey(FilmicViewfinderKeys.lensPill('2x')), findsOneWidget);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(1.0, 1e-3),
        );

        await tester.tap(find.byKey(FilmicViewfinderKeys.lensPill('2x')));
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(2.0, 1e-3),
        );

        await tester.tap(find.byKey(FilmicViewfinderKeys.lensPill('1x')));
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(1.0, 1e-3),
        );

        // 4. Opening Pro Tools hides unavailable Horizon Level and redundant 1-item PHOTO FORMAT section.
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('assist_toggle_level')),
          findsNothing,
          reason:
              'Horizon level button must be hidden on desktop webcam without gravity sensor',
        );
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.captureModeToggleButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicViewfinderKeys.captureFormatSheet),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.proToolFormatCaption.toUpperCase()),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuJpegOnly),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuJpegDng),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuModeHdr3x),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuModeStack4x),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuModeSingle),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuModeMulti2x),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.formatMenuModeVideo),
          findsOneWidget,
        );
        // Close format menu before continuing.
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();

        // 5. Unsupported shortcuts (F, H, 1, 3, 4, R) are unbound and omitted from FilmicShortcutsOverlay.
        final beforeKeys = container.read(filmicStudioControllerProvider);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyH);
        await tester.sendKeyEvent(LogicalKeyboardKey.digit1);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyR);
        await tester.pumpAndSettle();
        final afterKeys = container.read(filmicStudioControllerProvider);
        expect(
          afterKeys.showLevelIndicator,
          equals(beforeKeys.showLevelIndicator),
        );
        expect(afterKeys.captureMode, equals(beforeKeys.captureMode));
        expect(
          afterKeys.useBayerRawPipeline,
          equals(beforeKeys.useBayerRawPipeline),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        expect(find.text('Trigger Auto-Focus'), findsNothing);
        expect(find.text('Toggle Electronic Horizon Level'), findsNothing);
        expect(find.text('Single RAW DNG Mode'), findsNothing);
        expect(find.text('Toggle Bayer RAW Sensor Grid'), findsNothing);
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();

        // 6. Opening Manual Dials hides unsupported SS, ISO, and MF tabs, showing EV and WB/Tint.
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pumpAndSettle();
        expect(find.byType(ManualDialsStrip), findsOneWidget);
        expect(
          find.byKey(FilmicViewfinderKeys.dialTab('shutterSpeed')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.dialTab('isoSensitivity')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.dialTab('focusDistance')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.dialTab('exposureComp')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Android browser rear AF focuses without fabricating 1.2 m, and front fixed-focus selfie spot-meters AE only',
      (tester) async {
        // A) Rear AF camera without live diopter readback (`sensorFocusDistanceDiopters == null`):
        final (rearContainer, rearService) = await _mountLiveApp(
          tester,
          caps: _androidBrowserRearAfCaps(),
          viewport: _tabletViewport,
        );
        final rearController = rearContainer.read(
          filmicStudioControllerProvider.notifier,
        );

        await rearController.tapFocusAndMeterAt(
          const Offset(_tapNormCoord, _tapNormCoord),
          viewportSize: _tabletViewport,
        );
        await tester.pumpAndSettle();

        final rearHud = rearContainer
            .read(filmicStudioControllerProvider)
            .focusExposureHud;
        expect(rearHud.afLocked, isTrue);
        expect(rearHud.spotMeterOnly, isFalse);
        expect(rearHud.halFocusDistanceM, isNull);
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
          findsOneWidget,
        );
        expect(find.text('1.2 m'), findsNothing);
        expect(rearService.focusMeteringCalls, isNotEmpty);

        // Long-press AE/AF lock recognizer IS registered when camera supports AE/AF lock,
        // and keyF dispatches real live autofocus metering!
        final rearDetector = tester.widget<RawGestureDetector>(
          find.byKey(FilmicViewfinderKeys.focusExposureHudGestureArea),
        );
        expect(
          rearDetector.gestures.containsKey(
            SingleTouchLongPressGestureRecognizer,
          ),
          isTrue,
        );
        final callsBeforeKeyF = rearService.focusMeteringCalls.length;
        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.pumpAndSettle();
        expect(
          rearService.focusMeteringCalls.length,
          greaterThan(callsBeforeKeyF),
        );

        // B) Front fixed-focus selfie camera with spot exposure regions (`supportsExposureRegions && !supportsFocusRegions`):
        final (frontContainer, frontService) = await _mountLiveApp(
          tester,
          caps: _androidBrowserFrontSpotAeCaps(),
          viewport: _tabletViewport,
        );
        final frontController = frontContainer.read(
          filmicStudioControllerProvider.notifier,
        );

        await frontController.tapFocusAndMeterAt(
          const Offset(_tapNormCoord, _tapNormCoord),
          viewportSize: _tabletViewport,
        );
        await tester.pumpAndSettle();

        final frontHud = frontContainer
            .read(filmicStudioControllerProvider)
            .focusExposureHud;
        expect(frontHud.spotMeterOnly, isTrue);
        expect(frontHud.afLocked, isFalse);
        expect(frontHud.halFocusDistanceM, isNull);
        expect(find.text('1.2 m'), findsNothing);
        expect(frontService.focusMeteringCalls, isNotEmpty);
      },
    );

    testWidgets(
      'widescreen desktop places HUD in unused left gutter (draggable + double-tap reset), tablet docks next to shutter, and mouse wheel zooms & steps film sim',
      (tester) async {
        // 1. Widescreen desktop (`1920x995`): `4:3` frame sits at `x = 297..1623`, so floating HUD docks in left gutter!
        final (desktopContainer, _) = await _mountLiveApp(
          tester,
          caps: _macBrowserFixedWebcamCaps(),
          viewport: _macWidescreenViewport,
        );
        final frameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        final deckFinder = find.byKey(
          FilmicViewfinderKeys.viewfinderTabletControlDeck,
        );
        final initialDeckRect = tester.getRect(deckFinder);

        expect(
          initialDeckRect.left,
          closeTo(LayoutConstants.space12, _coordTolerance),
        );
        expect(
          initialDeckRect.center.dx,
          lessThan(frameRect.left),
          reason:
              'Floating HUD ($initialDeckRect) must sit in unused left gutter clear of main 4:3 frame ($frameRect)',
        );

        // Drag the floating HUD handle and verify it moves, then double-tap to reset!
        final dragHandle = find.byKey(
          FilmicViewfinderKeys.viewfinderFloatingHudDragHandle,
        );
        expect(dragHandle, findsOneWidget);
        await tester.drag(dragHandle, _hudDragVector);
        await tester.pumpAndSettle();

        final movedDeckRect = tester.getRect(deckFinder);
        expect(movedDeckRect.left, greaterThan(initialDeckRect.left + 80.0));
        expect(movedDeckRect.bottom, lessThan(initialDeckRect.bottom - 80.0));

        // Double-tap handle snaps back to smart home!
        await tester.tap(dragHandle);
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(dragHandle);
        await tester.pumpAndSettle();
        final resetDeckRect = tester.getRect(deckFinder);
        expect(
          resetDeckRect.left,
          closeTo(initialDeckRect.left, _coordTolerance),
        );
        expect(
          resetDeckRect.bottom,
          closeTo(initialDeckRect.bottom, _coordTolerance),
        );

        // Mouse wheel over Viewfinder zooms in and back out!
        final vfCenter = frameRect.center;
        final testPointer = TestPointer(1, PointerDeviceKind.mouse);
        await tester.sendEventToBinding(testPointer.hover(vfCenter));
        await tester.sendEventToBinding(
          testPointer.scroll(const Offset(0.0, _wheelZoomInDeltaDy)),
        );
        await tester.pumpAndSettle();
        final zoomedCrop = desktopContainer
            .read(filmicStudioControllerProvider)
            .effectiveViewfinderCropFactor;
        expect(zoomedCrop, greaterThan(1.05));

        await tester.sendEventToBinding(
          testPointer.scroll(const Offset(0.0, _wheelZoomOutDeltaDy * 2.0)),
        );
        await tester.pumpAndSettle();
        expect(
          desktopContainer
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(1.0, 0.05),
        );

        // Mouse/trackpad scroll over QuickFilmStockStrip cycles Film Sim!
        final stockBeforeWheel = desktopContainer
            .read(filmicStudioControllerProvider)
            .activeStockId;
        final stripCenter = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.quickFilmStockStrip),
        );
        await tester.sendEventToBinding(testPointer.hover(stripCenter));
        await tester.sendEventToBinding(
          testPointer.scroll(const Offset(_wheelStepScrollDx, 0.0)),
        );
        await tester.pumpAndSettle();
        expect(
          desktopContainer.read(filmicStudioControllerProvider).activeStockId,
          isNot(equals(stockBeforeWheel)),
        );

        // Arrow keys Left / Right switch Film Sim by default!
        final stockBeforeArrow = desktopContainer
            .read(filmicStudioControllerProvider)
            .activeStockId;
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
        await tester.pumpAndSettle();
        final stockAfterRight = desktopContainer
            .read(filmicStudioControllerProvider)
            .activeStockId;
        expect(stockAfterRight, isNot(equals(stockBeforeArrow)));

        await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
        await tester.pumpAndSettle();
        expect(
          desktopContainer.read(filmicStudioControllerProvider).activeStockId,
          equals(stockBeforeArrow),
        );

        // 2. Tablet (`1024x768`): no side gutter (`4:3` fills viewport), so floating HUD docks right next to shutter/zoom rail!
        await _mountLiveApp(
          tester,
          caps: _androidBrowserRearAfCaps(),
          viewport: _tabletViewport,
        );
        final tabletDeckRect = tester.getRect(deckFinder);
        final tabletZoomRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletSideZoomDock),
        );
        expect(tabletDeckRect.overlaps(tabletZoomRect), isFalse);
        expect(
          (tabletZoomRect.left - tabletDeckRect.right).abs(),
          closeTo(LayoutConstants.space8, _coordTolerance),
          reason:
              'On tablet ($tabletDeckRect vs $tabletZoomRect), imminent photo controls dock right next to the zoom/shutter rail',
        );
      },
    );

    testWidgets(
      'square foldable viewport frames open camera tools sheet inside the live preview instead of sprawling into the left letterbox gutter',
      (tester) async {
        const Size squareFoldableViewport = Size(841.0, 701.0);
        await _mountLiveApp(
          tester,
          caps: _androidBrowserRearAfCaps(),
          viewport: squareFoldableViewport,
          portraitFrame: true,
        );
        final toolsToggle = find.byKey(
          FilmicViewfinderKeys.toggleViewfinderToolsButton,
        );
        expect(toolsToggle, findsOneWidget);
        await tester.tap(toolsToggle);
        await tester.pumpAndSettle();

        final frameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        final deckRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletControlDeck),
        );
        final zoomRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletSideZoomDock),
        );
        expect(deckRect.overlaps(zoomRect), isFalse);
        expect(
          deckRect.left,
          greaterThanOrEqualTo(frameRect.left - _coordTolerance),
          reason:
              'Wide camera tools deck ($deckRect) must stay clear of left gutter outside frame ($frameRect)',
        );
        expect(
          deckRect.left,
          greaterThan(LayoutConstants.space12 + 40.0),
          reason:
              'Tools deck ($deckRect) should align inside the photo band instead of hugging the outer viewport margin',
        );
        expect(
          (deckRect.center.dx - frameRect.center.dx).abs(),
          lessThanOrEqualTo(16.0),
          reason:
              'Open tools deck ($deckRect) should stay centered horizontally over the live preview ($frameRect)',
        );
        expect(
          find.byKey(FilmicViewfinderKeys.toolsMenuCloseIcon),
          findsOneWidget,
        );
      },
    );
  });
}
