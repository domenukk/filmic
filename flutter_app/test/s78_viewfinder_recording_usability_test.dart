import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/string_constants_viewfinder.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/features/viewfinder/pro_av_hud_controls.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:filmic/src/features/viewfinder/shutter_release_assembly.dart';
import 'package:filmic/src/features/viewfinder/video_recording_hud_bar.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace_builders.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _pixelFoldUnfoldedViewport = Size(841.0, 701.0);
const Size _phoneLandscapeViewport = Size(844.0, 390.0);
const Size _iphoneLandscapeViewport = Size(874.0, 402.0);
const Size _desktopWideViewport = Size(1200.0, 820.0);
const Size _pixelFoldCoverPortraitViewport = Size(411.4, 797.0);
const Size _smallAndroidPortraitViewport = Size(360.0, 800.0);
const Size _narrowPortraitViewport = Size(320.0, 690.0);

const double _minSideDockThumbLeverRightClearanceDp = 6.0;
const double _minSideDockPillLeverClearanceDp = 4.0;
const double _minCover411StopToShutterGapDp = 15.0;
const double _minCompactStopToShutterGapDp = 8.0;
const double _minRollToStopClearanceDp = 1.0;

const Duration _bootPumpDuration = Duration(milliseconds: 250);
const Duration _morphStepDuration = Duration(milliseconds: 100);
const int _morphSettleFrames = 8;
const Duration _sampleRecordingElapsed = Duration(seconds: 2);
const String _sampleRecordingElapsedLabel = '00:02';

const double _sampleAudioRmsDbfs = -14.0;
const double _sampleAudioPeakDbfs = -6.0;
const int _sampleMaxVideoFps = 60;
const String _testDeviceMake = 'FilmicTest';
const String _testDeviceModel = 'FoldDuo';

void _noop() {}

void _configureViewport(WidgetTester tester, Size viewport) {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<ProviderContainer> _pumpLiveBenchApp(
  WidgetTester tester,
  Size viewport,
) async {
  _configureViewport(tester, viewport);
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  addTearDown(container.dispose);
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_bootPumpDuration);
  return container;
}

Future<void> _settleMorph(WidgetTester tester) async {
  for (var i = 0; i < _morphSettleFrames; i++) {
    await tester.pump(_morphStepDuration);
  }
}

HardwareCameraCapabilities _capabilities({
  required bool supportsStillWhileRecording,
  required bool supportsSwitchWhileRecording,
  bool supportsCameraFlip = true,
  CameraLensFacing lensFacing = CameraLensFacing.back,
}) =>
    HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      deviceMake: _testDeviceMake,
      deviceModel: _testDeviceModel,
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      lensFacing: lensFacing,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.standard,
      supportsCameraFlip: supportsCameraFlip,
      supportsStillCaptureWhileRecording: supportsStillWhileRecording,
      supportsCameraSwitchWhileRecording: supportsSwitchWhileRecording,
      maxVideoFps: _sampleMaxVideoFps,
      supportsOpticalStabilization: true,
      supportsVideoStabilization: true,
    );

void _expectLockedHudChip(
  WidgetTester tester, {
  required Key chipKey,
  required String expectedTooltip,
  String? expectedLabel,
}) {
  final chipFinder = find.byKey(chipKey);
  expect(chipFinder, findsOneWidget);

  final inkWell = tester.widget<InkWell>(chipFinder);
  expect(inkWell.onTap, isNull,
      reason: '$chipKey must be locked (onTap: null)');
  expect(inkWell.mouseCursor, equals(SystemMouseCursors.basic));

  final tooltip = tester.widget<Tooltip>(
    find.ancestor(of: chipFinder, matching: find.byType(Tooltip)).first,
  );
  expect(tooltip.message, equals(expectedTooltip));

  final opacity = tester.widget<Opacity>(
    find.descendant(of: chipFinder, matching: find.byType(Opacity)).first,
  );
  expect(
    opacity.opacity,
    closeTo(
      LayoutConstants.proAvHudLockedReadOnlyOpacity,
      LayoutConstants.floatComparisonEpsilon,
    ),
  );

  final tally = tester.widget<FilmicBrassTally>(
    find.descendant(of: chipFinder, matching: find.byType(FilmicBrassTally)),
  );
  expect(
    tally.isActive,
    isFalse,
    reason: 'Locked $chipKey must not display an active brass underline',
  );
  expect(
    find.descendant(
      of: chipFinder,
      matching: find.byKey(FilmicBrassTally.activeKey),
    ),
    findsNothing,
  );

  if (expectedLabel != null) {
    final text = tester.widget<Text>(
      find.descendant(of: chipFinder, matching: find.text(expectedLabel)),
    );
    expect(text.style?.color, equals(FilmicColors.seleniumSecondary));
    expect(text.style?.fontWeight, equals(FontWeight.w500));
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('S78 Viewfinder, Outer-Screen Portrait & Recording Usability', () {
    testWidgets(
      '1. Side-dock shutter and compact thumb lever stay inside capsule and clear viewport right edge across unfolded, landscape, and desktop viewports',
      (tester) async {
        const cases = <(Size, Key)>[
          (
            _pixelFoldUnfoldedViewport,
            ShutterControlDeck.tabletSideShutterDockKey,
          ),
          (
            _phoneLandscapeViewport,
            ShutterControlDeck.phoneLandscapeShutterDockKey,
          ),
          (
            _iphoneLandscapeViewport,
            ShutterControlDeck.phoneLandscapeShutterDockKey,
          ),
          (
            _desktopWideViewport,
            ShutterControlDeck.tabletSideShutterDockKey,
          ),
        ];

        for (final (viewport, dockKey) in cases) {
          await _pumpLiveBenchApp(tester, viewport);
          expect(tester.takeException(), isNull);

          final dockRect = tester.getRect(find.byKey(dockKey));
          final shutterRect = tester.getRect(
            find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
          );
          final leverTipRightX = shutterRect.center.dx +
              LayoutConstants.compactThumbLeverMaxRightReach;

          expect(
            dockRect.right,
            lessThan(viewport.width),
            reason: 'Side dock ($dockRect) must stay inside $viewport',
          );
          expect(
            dockRect.right - leverTipRightX,
            greaterThanOrEqualTo(_minSideDockPillLeverClearanceDp),
            reason:
                'Compact thumb lever tip ($leverTipRightX) must stay unclipped inside frosted side dock right edge (${dockRect.right}) on $viewport',
          );
          expect(
            viewport.width - leverTipRightX,
            greaterThanOrEqualTo(_minSideDockThumbLeverRightClearanceDp),
            reason:
                'Compact thumb lever tip ($leverTipRightX) must retain >= $_minSideDockThumbLeverRightClearanceDp dp clearance from viewport right edge (${viewport.width}) on $viewport',
          );
        }
      },
    );

    testWidgets(
      '1b. Unfolded 841x701dp with portrait 3:4 sensor stage (157.6dp pillarbox gutter) retains >= 6dp thumb-lever right-edge clearance',
      (tester) async {
        _configureViewport(tester, _pixelFoldUnfoldedViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final state = container.read(filmicStudioControllerProvider);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: ViewfinderSideDockAndBanners.buildTabletSideShutterStack(
                  constraints: BoxConstraints.tight(_pixelFoldUnfoldedViewport),
                  studioState: state,
                  liveFrame: state.liveFrame,
                  effectiveAspect: LayoutConstants.defaultSensorAspectRatio,
                  showLiveScopes: false,
                  showToolsBar: false,
                  showManualDials: false,
                  showSideZoomDock: true,
                  viewfinderBuilder: (_, __, ___) => const SizedBox.expand(),
                  sideShutter: ShutterControlDeck(
                    studioState: state,
                    axis: Axis.vertical,
                    onOpenDarkroom: _noop,
                    onTriggerShutter: _noop,
                    onOpenFilmLab: _noop,
                  ),
                  sideZoomDock:
                      ViewfinderSideDockAndBanners.buildTabletSideZoomDock(
                    studioState: state,
                    controller: controller,
                    dofBadge: null,
                  ),
                  sideControls: const SizedBox.shrink(),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(tester.takeException(), isNull);

        final dockRect = tester.getRect(
          find.byKey(ShutterControlDeck.tabletSideShutterDockKey),
        );
        final shutterRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
        );
        final leverTipRightX = shutterRect.center.dx +
            LayoutConstants.compactThumbLeverMaxRightReach;

        expect(
          dockRect.right - leverTipRightX,
          greaterThanOrEqualTo(_minSideDockPillLeverClearanceDp),
        );
        expect(
          _pixelFoldUnfoldedViewport.width - leverTipRightX,
          greaterThanOrEqualTo(_minSideDockThumbLeverRightClearanceDp),
        );
      },
    );

    testWidgets(
      '2. Outer cover portrait (411.4x797dp) keeps >= 15dp gap between Stop ring and shutter bezel (digital & loaded roll), and 360x800 / 320x690 stay >= 8dp and overflow-free',
      (tester) async {
        const cases = <(Size, double)>[
          (_pixelFoldCoverPortraitViewport, _minCover411StopToShutterGapDp),
          (_smallAndroidPortraitViewport, _minCompactStopToShutterGapDp),
          (_narrowPortraitViewport, _minCompactStopToShutterGapDp),
        ];

        for (final (viewport, minStopToShutterGap) in cases) {
          final container = await _pumpLiveBenchApp(tester, viewport);
          expect(tester.takeException(), isNull);

          await tester.tap(
            find.byKey(FilmicViewfinderKeys.quickVideoRecordButton),
          );
          await _settleMorph(tester);
          expect(
            container.read(filmicStudioControllerProvider).recordingState,
            isA<RecordingActive>(),
          );
          expect(tester.takeException(), isNull);

          final stopBodyRect = tester.getRect(
            find.byKey(FilmicViewfinderKeys.quickVideoRecordButtonBody),
          );
          final shutterRect = tester.getRect(
            find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
          );
          final thumbRect = tester.getRect(
            find.byKey(FilmicViewfinderKeys.workspaceNavDarkroom),
          );
          final stopToShutterGap = shutterRect.left - stopBodyRect.right;

          expect(
            stopBodyRect.left - thumbRect.right,
            greaterThanOrEqualTo(_minRollToStopClearanceDp),
            reason: 'Stop ring must clear roll thumbnail on $viewport',
          );
          expect(
            stopToShutterGap,
            greaterThanOrEqualTo(minStopToShutterGap),
            reason:
                'Expanded red Stop ring ($stopBodyRect) must sit >= $minStopToShutterGap dp from shutter bezel ($shutterRect) on $viewport (got $stopToShutterGap)',
          );

          await tester.tap(
            find.byKey(FilmicViewfinderKeys.quickVideoRecordButton),
          );
          await _settleMorph(tester);
          expect(tester.takeException(), isNull);
        }

        // Also verify Pixel Fold cover portrait with a loaded 24-exp film roll.
        final rollContainer = await _pumpLiveBenchApp(
          tester,
          _pixelFoldCoverPortraitViewport,
        );
        final rollController =
            rollContainer.read(filmicStudioControllerProvider.notifier);
        await rollController.loadFilmRoll(
          capacity: FilmRollCapacity.exp24,
          noPeeking: false,
        );
        await tester.pump(_bootPumpDuration);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.quickVideoRecordButton),
        );
        await _settleMorph(tester);
        expect(tester.takeException(), isNull);

        final stopBodyRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.quickVideoRecordButtonBody),
        );
        final shutterRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
        );
        final counterRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.rollRemainingCounterDrum),
        );
        expect(
          shutterRect.left - stopBodyRect.right,
          greaterThanOrEqualTo(_minCover411StopToShutterGapDp),
        );
        expect(
          stopBodyRect.left - counterRect.right,
          greaterThanOrEqualTo(_minRollToStopClearanceDp),
        );
      },
    );

    testWidgets(
      '3. ProVideoHudControlRow renders interactive brass-tallied chips when idle and calm muted read-only indicators without brass underlines when locked during recording',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller
          ..setCaptureMode(CaptureMode.video)
          ..setProVideoFrameRate(ProVideoFrameRate.fps60)
          ..setProVideoShutterAngle(ProVideoShutterAngle.deg180)
          ..setVideoStabilizationMode(VideoStabilizationMode.optical)
          ..setProAudioInputMode(ProAudioInputMode.unprocessed)
          ..updateLiveAudioTelemetry(
            const LiveAudioLevelTelemetry(
              rmsDbfs: _sampleAudioRmsDbfs,
              peakDbfs: _sampleAudioPeakDbfs,
              isClipping: false,
            ),
          );

        final idleState = container.read(filmicStudioControllerProvider);
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: ProVideoHudControlRow(
                  studioState: idleState,
                  controller: controller,
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        // Idle: FPS, Shutter Angle, Stabilization, and Mic Input are interactive with active tallies.
        for (final key in const <Key>[
          FilmicViewfinderKeys.proVideoFpsChip,
          FilmicViewfinderKeys.proVideoShutterAngleChip,
          FilmicViewfinderKeys.proVideoStabilizationChip,
          FilmicViewfinderKeys.proAudioInputModeChip,
        ]) {
          final chip = find.byKey(key);
          expect(tester.widget<InkWell>(chip).onTap, isNotNull);
          final opacity = tester.widget<Opacity>(
            find.descendant(of: chip, matching: find.byType(Opacity)).first,
          );
          expect(opacity.opacity, equals(1.0));
          expect(
            find.descendant(
              of: chip,
              matching: find.byKey(FilmicBrassTally.activeKey),
            ),
            findsOneWidget,
            reason: 'Idle active $key should render active FilmicBrassTally',
          );
        }

        // Active recording inside VideoRecordingHudBar: FPS, OIS, and Mic become read-only locked.
        final recordingState = idleState.copyWith(
          recordingState:
              const RecordingActive(elapsed: _sampleRecordingElapsed),
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: VideoRecordingHudBar(
                  studioState: recordingState,
                  controller: controller,
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        _expectLockedHudChip(
          tester,
          chipKey: FilmicViewfinderKeys.proVideoFpsChip,
          expectedTooltip: FilmicViewfinderStrings.proVideoFpsLockedTooltip,
          expectedLabel: ProVideoFrameRate.fps60.code,
        );
        _expectLockedHudChip(
          tester,
          chipKey: FilmicViewfinderKeys.proVideoStabilizationChip,
          expectedTooltip:
              FilmicViewfinderStrings.proVideoStabilizationLockedTooltip,
          expectedLabel: VideoStabilizationMode.optical.code,
        );
        _expectLockedHudChip(
          tester,
          chipKey: FilmicViewfinderKeys.proAudioInputModeChip,
          expectedTooltip:
              FilmicViewfinderStrings.proAudioInputModeLockedTooltip,
          expectedLabel: ProAudioInputMode.unprocessed.code,
        );

        // Shutter angle remains adjustable mid-recording with active tally and full brightness.
        final shutterAngleFinder = find.byKey(
          FilmicViewfinderKeys.proVideoShutterAngleChip,
        );
        expect(tester.widget<InkWell>(shutterAngleFinder).onTap, isNotNull);
        expect(
          tester
              .widget<Opacity>(
                find
                    .descendant(
                      of: shutterAngleFinder,
                      matching: find.byType(Opacity),
                    )
                    .first,
              )
              .opacity,
          equals(1.0),
        );
        expect(
          find.descendant(
            of: shutterAngleFinder,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );

        // Elapsed timer and VU meter stay crisp and visible.
        expect(find.text(_sampleRecordingElapsedLabel), findsOneWidget);
        expect(
          find.byKey(FilmicViewfinderKeys.proAudioVuMeter),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '4a. Dedicated CaptureMode.video mid-recording Take Photo button captures a real still without stopping recording (portrait deck & vertical side dock)',
      (tester) async {
        for (final viewport in const <Size>[
          _pixelFoldCoverPortraitViewport,
          _pixelFoldUnfoldedViewport,
        ]) {
          final container = await _pumpLiveBenchApp(tester, viewport);
          final controller =
              container.read(filmicStudioControllerProvider.notifier);
          controller.setCaptureMode(CaptureMode.video);
          await tester.pump();

          // Idle Video mode does not display the mid-recording Take Photo button.
          expect(
            find.byKey(FilmicViewfinderKeys.stillSnapshotWhileRecordingButton),
            findsNothing,
          );

          // Start recording via main red Video shutter.
          await tester.tap(
            find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
          );
          await _settleMorph(tester);
          expect(
            container.read(filmicStudioControllerProvider).recordingState,
            isA<RecordingActive>(),
          );
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll,
            isEmpty,
          );

          final snapshotBtn = find.byKey(
            FilmicViewfinderKeys.stillSnapshotWhileRecordingButton,
          );
          expect(snapshotBtn, findsOneWidget);
          final tooltip = tester.widget<Tooltip>(
            find
                .ancestor(of: snapshotBtn, matching: find.byType(Tooltip))
                .first,
          );
          expect(
            tooltip.message,
            equals(FilmicViewfinderStrings.shutterTakePhotoTooltip),
          );
          final icon = tester.widget<StillSnapshotVectorIcon>(
            find.descendant(
              of: snapshotBtn,
              matching: find.byType(StillSnapshotVectorIcon),
            ),
          );
          expect(icon.color, equals(FilmicColors.silverHalidePrimary));

          // Tapping Take Photo captures a still photo and keeps RecordingActive!
          await tester.tap(snapshotBtn);
          await _settleMorph(tester);

          final midState = container.read(filmicStudioControllerProvider);
          expect(midState.recordingState, isA<RecordingActive>());
          expect(midState.capturedRoll, hasLength(1));

          // Main shutter stops the recording cleanly.
          await tester.tap(
            find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
          );
          await _settleMorph(tester);
          final savedState = container.read(filmicStudioControllerProvider);
          expect(savedState.recordingState, isA<RecordingSaved>());
          expect(savedState.capturedRoll, hasLength(1));
          expect(savedState.capturedVideoClips, hasLength(1));
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      '4b. Mid-recording disabled states render honest grayed-out Take Photo and Flip Camera buttons across Photo quick-video and CaptureMode.video',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final base = container.read(filmicStudioControllerProvider);

        // Case 1: Dedicated Video mode recording with both capabilities disabled.
        var snapshotTaps = 0;
        var flipTaps = 0;
        final videoLockedState = base.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          captureMode: CaptureMode.video,
          liveCameraStatus: const LiveCameraStreaming(),
          hardwareCapabilities: _capabilities(
            supportsStillWhileRecording: false,
            supportsSwitchWhileRecording: false,
            lensFacing: CameraLensFacing.front,
          ),
          recordingState:
              const RecordingActive(elapsed: _sampleRecordingElapsed),
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: ShutterControlDeck(
                studioState: videoLockedState,
                onOpenDarkroom: _noop,
                onTriggerShutter: () => snapshotTaps += 1,
                onOpenFilmLab: _noop,
                onFlipCamera: () => flipTaps += 1,
              ),
            ),
          ),
        );
        await tester.pump();

        // Take Photo is visible, grayed out, non-interactive, with honest tooltip.
        final snapshotFinder = find.byKey(
          FilmicViewfinderKeys.stillSnapshotWhileRecordingButton,
        );
        expect(snapshotFinder, findsOneWidget);
        expect(tester.widget<InkWell>(snapshotFinder).onTap, isNull);
        final snapshotOpacity = tester.widget<Opacity>(
          find
              .ancestor(of: snapshotFinder, matching: find.byType(Opacity))
              .first,
        );
        expect(
          snapshotOpacity.opacity,
          closeTo(
            LayoutConstants.shutterDisabledOpacity,
            LayoutConstants.floatComparisonEpsilon,
          ),
        );
        final snapshotTooltip = tester.widget<Tooltip>(
          find
              .ancestor(of: snapshotFinder, matching: find.byType(Tooltip))
              .first,
        );
        expect(
          snapshotTooltip.message,
          equals(
            FilmicViewfinderStrings
                .shutterPhotoUnavailableWhileRecordingTooltip,
          ),
        );
        await tester.tap(snapshotFinder);
        await tester.pump();
        expect(snapshotTaps, equals(0));

        // Flip Camera remains visible (no layout jump), grayed out, with honest tooltip.
        final flipFinder = find.byKey(FilmicViewfinderKeys.topFlipCameraButton);
        expect(flipFinder, findsOneWidget);
        final flipVisibility = tester.widget<Visibility>(
          find
              .ancestor(
                of: find.byType(FlipCameraDeckButton),
                matching: find.byType(Visibility),
              )
              .first,
        );
        expect(flipVisibility.visible, isTrue);
        expect(tester.widget<InkWell>(flipFinder).onTap, isNull);
        final flipOpacity = tester.widget<Opacity>(
          find.ancestor(of: flipFinder, matching: find.byType(Opacity)).first,
        );
        expect(
          flipOpacity.opacity,
          closeTo(
            LayoutConstants.shutterDisabledOpacity,
            LayoutConstants.floatComparisonEpsilon,
          ),
        );
        final flipTooltip = tester.widget<Tooltip>(
          find.ancestor(of: flipFinder, matching: find.byType(Tooltip)).first,
        );
        expect(
          flipTooltip.message,
          equals(
            FilmicViewfinderStrings
                .shutterCameraSwitchUnavailableWhileRecordingTooltip,
          ),
        );
        await tester.tap(flipFinder);
        await tester.pump();
        expect(flipTaps, equals(0));

        // Case 2: Dedicated Video mode recording (isolated without ProviderScope) with both enabled.
        final videoEnabledState = videoLockedState.copyWith(
          hardwareCapabilities: _capabilities(
            supportsStillWhileRecording: true,
            supportsSwitchWhileRecording: true,
          ),
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: ShutterControlDeck(
                studioState: videoEnabledState,
                onOpenDarkroom: _noop,
                onTriggerShutter: () => snapshotTaps += 1,
                onOpenFilmLab: _noop,
                onFlipCamera: () => flipTaps += 1,
              ),
            ),
          ),
        );
        await tester.pump();

        await tester.tap(snapshotFinder);
        await tester.tap(flipFinder);
        await tester.pump();
        expect(snapshotTaps, equals(1));
        expect(flipTaps, equals(1));

        // Case 3: Photo mode quick-video recording with still capability true vs false.
        final photoStillSupportedState = videoEnabledState.copyWith(
          captureMode: CaptureMode.photo,
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: ShutterControlDeck(
                studioState: photoStillSupportedState,
                onOpenDarkroom: _noop,
                onTriggerShutter: () => snapshotTaps += 1,
                onOpenFilmLab: _noop,
                onFlipCamera: () => flipTaps += 1,
              ),
            ),
          ),
        );
        await tester.pump();

        expect(
          find.byType(QuickVideoRecordButton),
          findsOneWidget,
        );
        expect(
          tester
              .widget<QuickVideoRecordButton>(
                find.byType(QuickVideoRecordButton),
              )
              .hideAsRedundantStop,
          isFalse,
        );
        expect(
          tester
              .widget<ShutterReleaseAssembly>(
                find.byType(ShutterReleaseAssembly),
              )
              .isRecordingVideo,
          isFalse,
        );
        await tester.tap(find.byKey(FilmicViewfinderKeys.shutterReleaseButton));
        await tester.pump();
        expect(snapshotTaps, equals(2));

        final photoStillUnsupportedState = videoLockedState.copyWith(
          captureMode: CaptureMode.photo,
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: ShutterControlDeck(
                studioState: photoStillUnsupportedState,
                onOpenDarkroom: _noop,
                onTriggerShutter: () => snapshotTaps += 1,
                onOpenFilmLab: _noop,
                onFlipCamera: () => flipTaps += 1,
              ),
            ),
          ),
        );
        await tester.pump();

        expect(
          tester
              .widget<ShutterReleaseAssembly>(
                find.byType(ShutterReleaseAssembly),
              )
              .isRecordingVideo,
          isTrue,
        );
        expect(
          tester
              .widget<QuickVideoRecordButton>(
                find.byType(QuickVideoRecordButton),
              )
              .hideAsRedundantStop,
          isTrue,
        );
        // Flip camera stays visible & grayed out in Photo quick-video when switching is unsupported.
        expect(flipFinder, findsOneWidget);
        expect(tester.widget<InkWell>(flipFinder).onTap, isNull);

        // Case 4: Single-camera hardware hides Flip Camera completely.
        final singleCamState = photoStillUnsupportedState.copyWith(
          hardwareCapabilities: _capabilities(
            supportsStillWhileRecording: false,
            supportsSwitchWhileRecording: false,
            supportsCameraFlip: false,
          ),
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: ShutterControlDeck(
                studioState: singleCamState,
                onOpenDarkroom: _noop,
                onTriggerShutter: _noop,
                onOpenFilmLab: _noop,
                onFlipCamera: _noop,
              ),
            ),
          ),
        );
        await tester.pump();
        expect(flipFinder, findsNothing);
      },
    );
  });
}
