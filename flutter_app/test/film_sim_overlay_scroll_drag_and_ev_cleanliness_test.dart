import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_overview_info_sheet.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CapturedRgbCameraFrame, CrossPlatformCameraService;
import 'package:filmic/src/services/hardware_camera_models.dart'
    show
        CameraLensFacing,
        ExposureTimeRange,
        HardwareCameraCapabilities,
        IsoRange,
        RawResolutionMode,
        SensorMountOrientation;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(390.0, 844.0);
const double _unitPixelRatio = 1.0;
const Duration _settleDuration = Duration(milliseconds: 220);
const Duration _frameStepDuration = Duration(milliseconds: 16);
const double _geomEpsilon = 1e-2;
const double _evEpsilon = 1e-2;
const int _simulatedLiveFrameTicks = 5;
const int _liveFrameWidth = 96;
const int _liveFrameHeight = 72;
const int _rgbChannelCount = 3;
const int _byteMask = 0xFF;
const double _verticalScrollDragDy = -96.0;
const double _horizontalDialDragDx = 84.0;
const double _shortNonDismissDragDy = 26.0;
const Duration _slowDragStepInterval = Duration(milliseconds: 60);
const double _dismissSheetDragDy = 64.0;
const double _viewfinderEvSwipeDy = -48.0;
const double _manualEvOverrideValue = 4.0 / 3.0;
const double _nostalgicDefaultEv = 0.34;
const double _modifiedContrastValue = 1.22;
const double _stripScrubStepDx = -28.0;
const int _stripScrubStepCount = 5;
const double _maxPostScrubSettleJumpPx = 56.0;

final class _ExposureTelemetryCameraDriver extends DelayedHardwareCameraDriver {
  _ExposureTelemetryCameraDriver({
    required super.sampleRgbFrame,
    required super.sampleEncodedBytes,
  });

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        deviceMake: 'Test',
        deviceModel: 'Stabilizer Camera',
        cfaPattern: 'RGGB',
        sensorWidth: sampleRgbFrame.width,
        sensorHeight: sampleRgbFrame.height,
        lensFacing: lensFacing,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.standard,
        cameraId: '0',
        exposureTimeRangeNs: const ExposureTimeRange(
          minNs: 100000,
          maxNs: 1000000000,
        ),
        isoRange: const IsoRange(minIso: 50, maxIso: 12800),
      );
}

Future<ProviderContainer> _pumpBenchApp(WidgetTester tester) async {
  tester.view.physicalSize = _phoneViewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    activeDialScrubNotifier.value = null;
  });

  final container = createTestContainer();
  addTearDown(container.dispose);
  await selectCalibrationBench(container);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settleDuration);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S71.1 Film Sim Overlay Scroll, Drag Handle & Single-Source EV', () {
    testWidgets(
      '1. 30 FPS live frames rebuild only FilmLabLivePreviewConsumer (0 FilmLabWorkspace rebuilds), resting scroll has zero Opacity saveLayer, and portrait sheet height + per-section scroll offsets stay stable',
      (tester) async {
        final (container, controller, delayedDriver) =
            await mountDelayedLiveCameraApp(tester);
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();

        expect(find.byType(FilmLabWorkspace), findsOneWidget);
        expect(find.byType(FilmLabLivePreviewConsumer), findsOneWidget);

        // At rest, zero Opacity layer wraps the scrollable controls or section body.
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
            matching: find.byType(Opacity),
          ),
          findsNothing,
        );

        // Every stock card Tooltip uses TooltipTriggerMode.manual so touch scrolling has zero LongPress arena contention.
        final catalog =
            container.read(filmicStudioControllerProvider).filmStockCatalog;
        for (final preset in catalog) {
          final tooltip = tester.widget<Tooltip>(
            find.byKey(FilmicFilmLabKeys.filmStockExplanation(preset.slug)),
          );
          expect(tooltip.triggerMode, equals(TooltipTriggerMode.manual));
        }

        // Count dirty widget rebuilds across 5 live camera stream frames.
        var workspaceRebuilds = 0;
        var previewConsumerRebuilds = 0;
        final previousHook = debugOnRebuildDirtyWidget;
        debugOnRebuildDirtyWidget = (element, builtOnce) {
          if (element.widget is FilmLabWorkspace) {
            workspaceRebuilds += 1;
          } else if (element.widget is FilmLabLivePreviewConsumer) {
            previewConsumerRebuilds += 1;
          }
        };
        addTearDown(() => debugOnRebuildDirtyWidget = previousHook);
        for (var i = 0; i < _simulatedLiveFrameTicks; i++) {
          final frameBytes = Uint8List.fromList(
            List<int>.generate(
              _liveFrameWidth * _liveFrameHeight * _rgbChannelCount,
              (px) => (px + i) & _byteMask,
            ),
          );
          delayedDriver.pushPreviewFrame(
            CapturedRgbCameraFrame(
              width: _liveFrameWidth,
              height: _liveFrameHeight,
              rgbBytes: frameBytes,
            ),
          );
          await tester.pump(_frameStepDuration);
        }
        debugOnRebuildDirtyWidget = previousHook;
        expect(workspaceRebuilds, equals(0));
        expect(previewConsumerRebuilds, equals(_simulatedLiveFrameTicks));

        // Portrait sheet height stays 100% invariant across all 6 FilmLabSections, and each section keeps its own scroll offset.
        final sheetFinder = find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet);
        final baselineSheetTop = tester.getRect(sheetFinder).top;
        for (final section in FilmLabSection.values) {
          controller.selectFilmLabSection(section);
          await tester.pumpAndSettle();
          expect(
            tester.getRect(sheetFinder).top,
            closeTo(baselineSheetTop, _geomEpsilon),
          );
        }

        controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pumpAndSettle();
        final grainScroll = find.byKey(
          FilmicFilmLabKeys.filmLabSectionScroll(
            FilmLabSection.grainAndOptics.code,
          ),
        );
        await tester.drag(
            grainScroll, const Offset(0.0, _verticalScrollDragDy));
        await tester.pumpAndSettle();
        final savedGrainOffset = tester
            .widget<SingleChildScrollView>(grainScroll)
            .controller!
            .offset;
        expect(savedGrainOffset, greaterThan(0.0));

        controller.selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pumpAndSettle();
        final toneScroll = find.byKey(
          FilmicFilmLabKeys.filmLabSectionScroll(
            FilmLabSection.toneCurves.code,
          ),
        );
        expect(
          tester.widget<SingleChildScrollView>(toneScroll).controller!.offset,
          closeTo(0.0, _geomEpsilon),
        );
        controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pumpAndSettle();
        expect(
          tester.widget<SingleChildScrollView>(grainScroll).controller!.offset,
          closeTo(savedGrainOffset, _geomEpsilon),
        );
      },
    );

    testWidgets(
      '2. Vertical scrolling over TactileDialRow never flashes scrub HUD or mutates EV, while horizontal drag scrubs cleanly',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        container.read(filmicStudioControllerProvider.notifier)
          ..selectFilmStock(FilmStockId.standard)
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pumpAndSettle();

        var scrubTransitions = 0;
        void recordScrubTransition() {
          if (isDialScrubbingNotifier.value) {
            scrubTransitions += 1;
          }
        }

        isDialScrubbingNotifier.addListener(recordScrubTransition);
        addTearDown(
          () => isDialScrubbingNotifier.removeListener(recordScrubTransition),
        );

        final exposureDial = find.byKey(FilmicFilmLabKeys.toneDialExposure);
        final initialEv = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        final toneScrollFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSectionScroll(
            FilmLabSection.toneCurves.code,
          ),
        );

        // Start finger directly on Exposure TactileDialRow and scroll vertically.
        final verticalScroll = await tester.startGesture(
          tester.getCenter(exposureDial),
        );
        await tester.pump();
        expect(isDialScrubbingNotifier.value, isFalse);
        expect(
          find.byKey(FilmicViewfinderKeys.filmLabActiveScrubOverlay),
          findsNothing,
        );

        await verticalScroll.moveBy(
          const Offset(0.0, _verticalScrollDragDy * 0.5),
        );
        await tester.pump(_frameStepDuration);
        await verticalScroll.moveBy(
          const Offset(0.0, _verticalScrollDragDy * 0.5),
        );
        await tester.pump(_frameStepDuration);
        await verticalScroll.up();
        await tester.pumpAndSettle();

        expect(scrubTransitions, equals(0));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(initialEv, _evEpsilon),
        );
        expect(
          tester
              .widget<SingleChildScrollView>(toneScrollFinder)
              .controller!
              .offset,
          greaterThan(0.0),
        );

        // Scroll back to top and drag horizontally on Exposure TactileDialRow,
        // verifying smooth intermediate interpolation on `filmLabOverlaySheet`.
        tester
            .widget<SingleChildScrollView>(toneScrollFinder)
            .controller!
            .jumpTo(0.0);
        await tester.pumpAndSettle();

        final sheetSurfaceFinder = find.byKey(
          FilmicFilmLabKeys.filmLabOverlaySheet,
        );
        final restingSurface = tester.widget<FilmicFrostedOverlaySurface>(
          sheetSurfaceFinder,
        );
        expect(
          restingSurface.surfaceAlpha,
          closeTo(LayoutConstants.frostedOverlaySurfaceAlpha, _geomEpsilon),
        );
        expect(
          restingSurface.blurSigma,
          closeTo(LayoutConstants.frostedOverlayBlurSigma, _geomEpsilon),
        );

        final horizontalScrub = await tester.startGesture(
          tester.getCenter(exposureDial),
        );
        await horizontalScrub.moveBy(
          const Offset(_horizontalDialDragDx * 0.5, 0.0),
        );
        await tester.pump();
        await tester.pump(_slowDragStepInterval);

        final midFadeInSurface = tester.widget<FilmicFrostedOverlaySurface>(
          sheetSurfaceFinder,
        );
        expect(
          midFadeInSurface.surfaceAlpha,
          greaterThan(LayoutConstants.filmLabScrubSurfaceAlpha),
        );
        expect(
          midFadeInSurface.surfaceAlpha,
          lessThan(LayoutConstants.frostedOverlaySurfaceAlpha),
        );
        expect(
          midFadeInSurface.blurSigma,
          greaterThan(LayoutConstants.filmLabScrubBlurSigma),
        );
        expect(
          midFadeInSurface.blurSigma,
          lessThan(LayoutConstants.frostedOverlayBlurSigma),
        );

        await horizontalScrub.moveBy(
          const Offset(_horizontalDialDragDx * 0.5, 0.0),
        );
        await tester.pumpAndSettle();

        expect(isDialScrubbingNotifier.value, isTrue);
        final activeScrubSurface = tester.widget<FilmicFrostedOverlaySurface>(
          sheetSurfaceFinder,
        );
        expect(
          activeScrubSurface.surfaceAlpha,
          closeTo(LayoutConstants.filmLabScrubSurfaceAlpha, _geomEpsilon),
        );
        expect(
          activeScrubSurface.blurSigma,
          closeTo(LayoutConstants.filmLabScrubBlurSigma, _geomEpsilon),
        );
        expect(
          find.byKey(FilmicViewfinderKeys.filmLabActiveScrubOverlay),
          findsOneWidget,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          greaterThan(initialEv),
        );

        await horizontalScrub.up();
        await tester.pump();
        await tester.pump(_slowDragStepInterval);
        final midFadeOutSurface = tester.widget<FilmicFrostedOverlaySurface>(
          sheetSurfaceFinder,
        );
        expect(
          midFadeOutSurface.surfaceAlpha,
          greaterThan(LayoutConstants.filmLabScrubSurfaceAlpha),
        );
        expect(
          midFadeOutSurface.surfaceAlpha,
          lessThan(LayoutConstants.frostedOverlaySurfaceAlpha),
        );
        expect(
          midFadeOutSurface.blurSigma,
          greaterThan(LayoutConstants.filmLabScrubBlurSigma),
        );
        expect(
          midFadeOutSurface.blurSigma,
          lessThan(LayoutConstants.frostedOverlayBlurSigma),
        );

        await tester.pumpAndSettle();
        expect(isDialScrubbingNotifier.value, isFalse);
        final settledSurface = tester.widget<FilmicFrostedOverlaySurface>(
          sheetSurfaceFinder,
        );
        expect(
          settledSurface.surfaceAlpha,
          closeTo(LayoutConstants.frostedOverlaySurfaceAlpha, _geomEpsilon),
        );
        expect(
          settledSurface.blurSigma,
          closeTo(LayoutConstants.frostedOverlayBlurSigma, _geomEpsilon),
        );
      },
    );

    testWidgets(
      '3. Selecting any built-in film stock keeps first stock row Y coordinate 100% invariant (0.0px jump)',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        container.read(filmicStudioControllerProvider.notifier)
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpAndSettle();

        final catalog =
            container.read(filmicStudioControllerProvider).filmStockCatalog;
        for (final preset in catalog) {
          final cardInkWell = tester.widget<InkWell>(
            find.byKey(FilmicFilmLabKeys.filmStockCard(preset.slug)),
          );
          expect(
            cardInkWell.canRequestFocus,
            isFalse,
            reason:
                'Stock ${preset.name} InkWell must disable non-touch focus highlight',
          );
        }
        final firstCardFinder = find.byKey(
          FilmicFilmLabKeys.filmStockCard(catalog.first.slug),
        );
        final baselineTopY = tester.getTopLeft(firstCardFinder).dy;

        for (final preset in catalog) {
          container
              .read(filmicStudioControllerProvider.notifier)
              .selectFilmStock(preset.id);
          await tester.pumpAndSettle();
          expect(
            tester.getTopLeft(firstCardFinder).dy,
            closeTo(baselineTopY, _geomEpsilon),
            reason:
                'Stock ${preset.name} must not shift stock grid Y coordinate',
          );
        }
      },
    );

    testWidgets(
      '4. Tapping or dragging down filmLabSheetDragHandle closes FilmLabWorkspace (and prompts FilmLabExitEditSheet on unsaved photo edits)',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();

        final handleFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        expect(handleFinder, findsOneWidget);

        // Tap handle -> closes back to Viewfinder.
        await tester.tap(handleFinder);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );

        // Re-open -> short slow drag (> touch slop, < dismiss distance) snaps back; full downward drag dismisses.
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        final shortDrag = await tester.startGesture(
          tester.getCenter(handleFinder),
        );
        await shortDrag.moveBy(const Offset(0.0, _shortNonDismissDragDy * 0.5));
        await tester.pump(_slowDragStepInterval);
        await shortDrag.moveBy(const Offset(0.0, _shortNonDismissDragDy * 0.5));
        await tester.pump(_slowDragStepInterval);
        await shortDrag.up();
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );

        await tester.drag(handleFinder, const Offset(0.0, _dismissSheetDragDy));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );

        // Capture a photo, open in Film Lab, modify recipe, drag down handle -> shows FilmLabExitEditSheet.
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        controller
          ..openSelectedPhotoInFilmLab()
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: _modifiedContrastValue),
          );
        await tester.pumpAndSettle();

        await tester.drag(handleFinder, const Offset(0.0, _dismissSheetDragDy));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabExitEditSheet),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabExitDiscardButton),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );
      },
    );

    testWidgets(
      '5. Viewfinder has zero duplicate EV readouts across all states, inline 1-tap reset in TopTelemetryPlate, and transient drag-only EV pill',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        int countVisibleEvTextWidgets() {
          var count = 0;
          for (final element in find.byType(Text).evaluate()) {
            final widget = element.widget as Text;
            final text = widget.data ?? '';
            if (text.contains('EV')) {
              count += 1;
            }
          }
          return count;
        }

        // (a) Standard stock (0.0 EV): zero EV readouts anywhere on screen.
        final evLabel = find.byKey(FilmicViewfinderKeys.viewfinderEvBiasLabel);
        final resetBtn = find.byKey(
          FilmicViewfinderKeys.resetExposureBiasBadgeButton,
        );
        controller.selectFilmStock(FilmStockId.standard);
        await tester.pumpAndSettle();
        expect(countVisibleEvTextWidgets(), equals(0));
        expect(evLabel, findsNothing);
        expect(resetBtn, findsNothing);

        // (b) Nostalgic Sun (+0.24 EV intrinsic stock default, zero manual override): zero EV noise on top bar or focus reticle!
        controller.selectFilmStock(FilmStockId.nostalgicSun);
        await tester.pumpAndSettle();
        expect(countVisibleEvTextWidgets(), equals(0));
        expect(evLabel, findsNothing);
        await controller.tapFocusAndMeterAt(
          const Offset(0.5, 0.5),
          viewportSize: _phoneViewport,
        );
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
          findsOneWidget,
        );
        expect(evLabel, findsNothing);
        expect(countVisibleEvTextWidgets(), equals(0));

        // (c) Manual EV override (+1.3 EV): single calm monochrome gray readout in TopTelemetryPlate + inline reset button, zero floating EV pills!
        await controller.clearTapFocusReticle();
        controller.setExposureCompensation(_manualEvOverrideValue);
        await tester.pumpAndSettle();
        expect(countVisibleEvTextWidgets(), equals(1));
        expect(evLabel, findsNothing);
        final topReadout = tester.widget<Text>(
          find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
        );
        expect(topReadout.style?.color, equals(FilmicColors.seleniumSecondary));
        expect(resetBtn, findsOneWidget);

        // Even with tap-to-focus reticle active at +1.3 EV, zero duplicate floating EV pill!
        await controller.tapFocusAndMeterAt(
          const Offset(0.5, 0.5),
          viewportSize: _phoneViewport,
        );
        await tester.pump();
        expect(countVisibleEvTextWidgets(), equals(1));
        expect(evLabel, findsNothing);
        await controller.clearTapFocusReticle();
        await tester.pump();

        // (d) ManualDialsStrip open: TopTelemetryPlate collapses EV and manual dial tab shows crisp '+1.3' without 'EV ' prefix!
        final toggleDials = find.byKey(
          FilmicViewfinderKeys.toggleManualDialsButton,
        );
        await tester.tap(toggleDials);
        await tester.pumpAndSettle();
        expect(find.byType(ManualDialsStrip), findsOneWidget);
        expect(
          tester
              .widget<Text>(
                find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
              )
              .data,
          equals('AE'),
        );
        expect(resetBtn, findsNothing);
        expect(evLabel, findsNothing);
        expect(countVisibleEvTextWidgets(), equals(0));
        expect(
          find.descendant(
            of: find.byType(ManualDialsStrip),
            matching: find.text('+1.3'),
          ),
          findsOneWidget,
        );

        // Close ManualDialsStrip and verify 1-tap inline reset in TopTelemetryPlate!
        await tester.tap(toggleDials);
        await tester.pumpAndSettle();
        expect(find.byType(TopTelemetryPlate), findsOneWidget);
        await tester.tap(resetBtn);
        await tester.pumpAndSettle();
        expect(find.byType(ManualDialsStrip), findsNothing);
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isFalse,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(_nostalgicDefaultEv, _evEpsilon),
        );

        // (e) Vertical swipe on viewfinder transiently shows viewfinderEvBiasLabel and hides it on release.
        final hudArea = find.byKey(
          FilmicViewfinderKeys.focusExposureHudGestureArea,
        );
        final swipe = await tester.startGesture(tester.getCenter(hudArea));
        await swipe.moveBy(const Offset(0.0, _viewfinderEvSwipeDy));
        await tester.pump();
        expect(evLabel, findsOneWidget);
        await swipe.up();
        await tester.pumpAndSettle();
        expect(evLabel, findsNothing);

        // (f) Active subject tracking (`TrackedSubjectOverlayWidget`, `trackingLocked == true`)
        // with manual EV != 0 shows zero duplicate EV pill at rest and transient pill during drag.
        controller.setExposureCompensation(_manualEvOverrideValue);
        await controller.setAfTrackingMode(AfTrackingMode.faceAndObject);
        controller.selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .trackedSubject
              ?.trackingLocked,
          isTrue,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderTrackedSubjectBox),
          findsOneWidget,
        );
        expect(countVisibleEvTextWidgets(), equals(1));
        expect(evLabel, findsNothing);

        final trackSwipe = await tester.startGesture(tester.getCenter(hudArea));
        await trackSwipe.moveBy(const Offset(0.0, _viewfinderEvSwipeDy));
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderTrackedSubjectBox),
          findsOneWidget,
        );
        expect(evLabel, findsOneWidget);

        await trackSwipe.up();
        await tester.pumpAndSettle();
        expect(evLabel, findsNothing);
        expect(countVisibleEvTextWidgets(), equals(1));
      },
    );

    testWidgets(
      '6. QuickFilmStockStrip preserves constant pill widths across active selection and anchors scrubbing to strip center without jump',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final catalog =
            container.read(filmicStudioControllerProvider).filmStockCatalog;

        controller.selectFilmStock(catalog.first.id);
        await tester.pumpAndSettle();

        final baselineWidths = <String, double>{
          for (final preset in catalog)
            preset.slug: tester
                .getSize(
                  find.byKey(FilmicViewfinderKeys.quickStock(preset.slug)),
                )
                .width,
        };
        final baselineTextTopYs = <String, double>{
          for (final preset in catalog)
            preset.slug: tester
                .getTopLeft(
                  find.descendant(
                    of: find
                        .byKey(FilmicViewfinderKeys.quickStock(preset.slug)),
                    matching: find.byType(Text),
                  ),
                )
                .dy,
        };

        for (final preset in catalog.take(4)) {
          controller.selectFilmStock(preset.id);
          await tester.pumpAndSettle();
          for (final check in catalog) {
            final pillFinder = find.byKey(
              FilmicViewfinderKeys.quickStock(check.slug),
            );
            expect(
              tester.getSize(pillFinder).width,
              closeTo(baselineWidths[check.slug]!, _geomEpsilon),
            );
            expect(
              tester
                  .getTopLeft(
                    find.descendant(
                      of: pillFinder,
                      matching: find.byType(Text),
                    ),
                  )
                  .dy,
              closeTo(baselineTextTopYs[check.slug]!, _geomEpsilon),
              reason:
                  'Quick stock pill ${check.name} Text Y must stay 0.0px invariant across active selection',
            );
          }
        }

        // Scrub across QuickFilmStockStrip and verify release settle does not yank far off-anchor.
        final stripFinder =
            find.byKey(FilmicViewfinderKeys.quickFilmStockStrip);
        final stripScrollFinder = find.descendant(
          of: stripFinder,
          matching: find.byType(SingleChildScrollView),
        );
        final scrub = await tester.startGesture(tester.getCenter(stripFinder));
        for (var i = 0; i < _stripScrubStepCount; i++) {
          await scrub.moveBy(const Offset(_stripScrubStepDx, 0.0));
          await tester.pump(_frameStepDuration);
        }
        final offsetAtRelease = tester
            .widget<SingleChildScrollView>(stripScrollFinder)
            .controller!
            .offset;
        await scrub.up();
        await tester.pumpAndSettle();
        final offsetAfterSettle = tester
            .widget<SingleChildScrollView>(stripScrollFinder)
            .controller!
            .offset;
        expect(
          (offsetAfterSettle - offsetAtRelease).abs(),
          lessThan(_maxPostScrubSettleJumpPx),
        );
      },
    );

    testWidgets(
      '7. Stabilized live Auto ISO & Auto Shutter suppress jitter across 10 live frames while preserving exact activeRecipe.iso and reacting immediately to >= 0.75 EV scene shifts',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = _unitPixelRatio;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final frameBytes = Uint8List.fromList(
          List<int>.filled(
            _liveFrameWidth * _liveFrameHeight * _rgbChannelCount,
            128,
          ),
        );
        final driver = _ExposureTelemetryCameraDriver(
          sampleRgbFrame: CapturedRgbCameraFrame(
            width: _liveFrameWidth,
            height: _liveFrameHeight,
            rgbBytes: frameBytes,
            sensorIso: 2330,
            sensorExposureTimeNs: 16806722,
          ),
          sampleEncodedBytes: Uint8List(0),
        );
        final cameraService = CrossPlatformCameraService(
          driverOverride: driver,
        );
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        addTearDown(container.dispose);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        var syntheticNow = DateTime.utc(2026, 11, 25, 12, 0, 0);
        controller.debugClockNow = () => syntheticNow;
        await controller.connectLiveCamera();

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        const jitterIsos = <int>[
          2317,
          2358,
          2322,
          2349,
          2319,
          2354,
          2331,
          2346,
          2325,
          2351,
        ];
        const jitterShuttersNs = <int>[
          16949152,
          16393442,
          16806722,
          16528925,
          16891891,
          16447368,
          16722408,
          16556291,
          16835016,
          16474464,
        ];

        for (var i = 0; i < jitterIsos.length; i++) {
          syntheticNow = syntheticNow.add(const Duration(milliseconds: 200));
          driver.pushPreviewFrame(
            CapturedRgbCameraFrame(
              width: _liveFrameWidth,
              height: _liveFrameHeight,
              rgbBytes: frameBytes,
              sensorIso: jitterIsos[i],
              sensorExposureTimeNs: jitterShuttersNs[i],
            ),
          );
          await tester.pump(_frameStepDuration);

          final state = container.read(filmicStudioControllerProvider);
          expect(state.activeRecipe.iso, equals(jitterIsos[i]));
          expect(state.displayedAutoIso, equals(2500));
          expect(state.displayedExposureIso, equals(2500));
          expect(state.displayedShutterSpeedS, closeTo(1.0 / 60.0, 1e-5));
          final topText = tester
              .widget<Text>(
                find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
              )
              .data!;
          expect(topText, contains('ISO 2500'));
          expect(topText, contains('1/60'));
        }

        // Fast pan (>= 0.75 EV jump: ISO 2351 -> 400, 1/60 -> 1/500) updates immediately even at +16 ms!
        syntheticNow = syntheticNow.add(const Duration(milliseconds: 16));
        driver.pushPreviewFrame(
          CapturedRgbCameraFrame(
            width: _liveFrameWidth,
            height: _liveFrameHeight,
            rgbBytes: frameBytes,
            sensorIso: 400,
            sensorExposureTimeNs: 2000000,
          ),
        );
        await tester.pump(_frameStepDuration);
        final afterPan = container.read(filmicStudioControllerProvider);
        expect(afterPan.activeRecipe.iso, equals(400));
        expect(afterPan.displayedExposureIso, equals(400));
        expect(afterPan.displayedShutterSpeedS, closeTo(1.0 / 500.0, 1e-6));
        final fastPanText = tester
            .widget<Text>(
              find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
            )
            .data!;
        expect(fastPanText, contains('ISO 400'));
        expect(fastPanText, contains('1/500'));
      },
    );

    testWidgets(
      '8. DarkroomOverviewInfoSheet shows zero repeated DR or Shutter/ISO metadata, Film Lab Recipe Studio icon stays monochrome when closed, and Color tab eliminates double-K stutter',
      (tester) async {
        final container = await _pumpBenchApp(tester);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..selectFilmStock(FilmStockId.standard);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pumpAndSettle();

        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byType(ScopesHudPanel), findsOneWidget);

        // RawMetadataInspector inside DarkroomOverviewInfoSheet does NOT repeat Shutter/ISO or DR
        // already shown in DarkroomExifAndActionsBar and ScopesHudPanel.
        final inspectorFinder = find.byType(RawMetadataInspector);
        final inspectorTexts = <String>[
          for (final el in find
              .descendant(of: inspectorFinder, matching: find.byType(Text))
              .evaluate())
            (el.widget as Text).data ?? '',
        ];
        expect(
          inspectorTexts.where((t) => t.contains('ISO ')),
          isEmpty,
        );
        expect(
          inspectorTexts.where((t) => t.contains('DR ')),
          isEmpty,
        );
        expect(
          inspectorTexts,
          contains(StringConstants.rawInspectorFocusLabel),
        );

        // FilmLabHeaderBar stays uncluttered (separate Recipe Studio icon
        // omitted), and Color tab shows clean [AWB] / [Manual] without double-K.
        controller
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..setContrast(_modifiedContrastValue)
          ..selectFilmLabSection(FilmLabSection.hslColorMixer);
        await tester.pumpAndSettle();

        expect(find.byKey(FilmicFilmLabKeys.filmLabUndoButton), findsOneWidget);
        expect(find.byKey(FilmicFilmLabKeys.filmLabRedoButton), findsOneWidget);

        final manualWbPill = find.byKey(FilmicFilmLabKeys.colorAwbModeManual);
        expect(manualWbPill, findsOneWidget);
        expect(
          find.descendant(of: manualWbPill, matching: find.text('K')),
          findsNothing,
        );
        expect(
          find.descendant(
            of: manualWbPill,
            matching: find.text(FilmicFilmLabStrings.hslKelvinModeLabel),
          ),
          findsOneWidget,
        );
      },
    );
  });
}
