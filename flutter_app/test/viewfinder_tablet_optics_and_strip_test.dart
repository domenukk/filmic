import 'package:filmic/main.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_rangefinder_top_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CameraLensFacing;
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('Tablet Responsive Viewport, Selfie Mirroring & Aspect Ratio Viewfinder', () {
    testWidgets(
      'expands FilmicStudioShell on tablet viewport and renders split layouts in Film Lab and Darkroom',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(960, 1100));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        // Viewfinder workspace expands beyond 480px and renders centered tablet control deck.
        final viewfinderSize = tester.getSize(find.byType(ViewfinderWorkspace));
        expect(viewfinderSize.width, equals(960.0));
        expect(
          find.byKey(const Key('viewfinder_tablet_control_deck')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('viewfinder_aspect_ratio_frame')),
          findsOneWidget,
        );

        // Film Lab workspace renders two-column split layout on wide tablet.
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pump();
        expect(
          find.byKey(const Key('film_lab_tablet_split_layout')),
          findsOneWidget,
        );

        // Capture a frame and verify Darkroom two-column split layout when Info is toggled.
        await controller.triggerShutterCapture();
        await tester.pump();
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_tablet_split_layout')),
          findsNothing,
        );
        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pump();
        expect(
          find.byKey(const Key('darkroom_tablet_split_layout')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'selfie front camera horizontally mirrors preview and tap-to-focus X coordinate while keeping HUD un-mirrored',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        final liveFrame = container
            .read(filmicStudioControllerProvider)
            .liveFrame!;

        Offset? tappedFocusPoint;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 400,
                height: 600,
                child: ViewfinderCanvas(
                  gradedBmpBytes: liveFrame.gradedBmpBytes,
                  ungradedBmpBytes: liveFrame.ungradedBmpBytes,
                  gridMode: ViewfinderGridMode.ruleOfThirds,
                  lensFacing: CameraLensFacing.front,
                  frameWidth: liveFrame.width,
                  frameHeight: liveFrame.height,
                  splitCompareEnabled: false,
                  splitCompareRatio: 0.5,
                  falseColorEnabled: false,
                  focusDistanceM: 1.5,
                  focusSharpnessScore: 42.0,
                  stockCode: 'P400',
                  stockName: 'Portra 400',
                  onUpdateSplitRatio: (_) {},
                  hudOverlayBuilder: (placement) => FocusExposureHudOverlay(
                    chromePlacement: placement,
                    hudState: const FocusExposureHudState(),
                    previewBmpBytes: liveFrame.gradedBmpBytes,
                    lensFacing: CameraLensFacing.front,
                    onTapFocusAndMeter: (pt, _) => tappedFocusPoint = pt,
                    onDragEvThirdStops: (_) {},
                    onLongPressAeAfLock: (_) {},
                    onPinchScale: (_) {},
                    onToggleLoupeMagnification: () {},
                    onSnapHyperfocal: () {},
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        // Front selfie camera wraps BMP preview in Transform.flip(flipX: true).
        final mirrorFlipFinder = find.byKey(
          const Key('viewfinder_selfie_mirror_flip'),
        );
        expect(mirrorFlipFinder, findsOneWidget);

        // Aspect ratio frame preserves exact frameWidth / frameHeight ratio.
        final aspectWidget = tester.widget<AspectRatio>(
          find.byKey(const Key('viewfinder_aspect_ratio_frame')),
        );
        expect(
          aspectWidget.aspectRatio,
          closeTo(liveFrame.width / liveFrame.height, 1e-4),
        );

        // The focus HUD owns tap-to-focus under the single-mirror screen-space
        // [0..1] contract: tapping near the left edge emits screen-space dx
        // (~0.09), and Rust mapViewPointToSensor performs the single selfie
        // sensor-space mirror downstream.
        await tester.tapAt(const Offset(40.0, 300.0));
        await tester.pump();
        expect(tappedFocusPoint, isNotNull);
        expect(tappedFocusPoint!.dx, closeTo(0.09, 0.02));
        expect(tappedFocusPoint!.dy, closeTo(0.50, 0.02));
      },
    );
  });

  group('S22.4 & S22.5 Optical vs. Crop Lens Badges & Rangefinder Top Plate', () {
    testWidgets(
      'toggles optical camera (OPT 12 / OPT 24 / OPT 113) vs digital sensor crop (1.5× / 2.1× / 3.5×) micro-badges on active pill tap or long-press',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        // Configure Pixel 9 Pro rear camera array: 12mm ultrawide, 24mm wide, 113mm 5x tele.
        controller.setAvailablePhysicalCameras(const <PhysicalCamera>[
          PhysicalCamera(
            cameraId: 'cam_uw_12',
            focalLengthMm: 3.4,
            sensorWidthMm: 9.8,
            sensorHeightMm: 7.35,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
          PhysicalCamera(
            cameraId: 'cam_wide_24',
            focalLengthMm: 6.8,
            sensorWidthMm: 9.8,
            sensorHeightMm: 7.35,
            pixelWidth: 8000,
            pixelHeight: 6000,
          ),
          PhysicalCamera(
            cameraId: 'cam_tele_113',
            focalLengthMm: 32.0,
            sensorWidthMm: 9.8,
            sensorHeightMm: 7.35,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
        ]);
        await tester.pump();

        // Default clean focal labels without optical/crop detail badges.
        expect(
          find.byKey(const Key('lens_pill_optical_crop_detail_24')),
          findsNothing,
        );
        final indicatorFinder = find.byType(LensOpticalCropIndicatorBar);
        final indicatorBars = tester
            .widgetList<LensOpticalCropIndicatorBar>(indicatorFinder)
            .toList();
        expect(indicatorBars, hasLength(5));
        expect(
          indicatorBars.where((b) => b.isPrimaryForPhysicalCamera),
          hasLength(3),
        );
        expect(
          indicatorBars.where((b) => !b.isPrimaryForPhysicalCamera),
          hasLength(2),
        );
        for (var i = 0; i < indicatorBars.length; i++) {
          final size = tester.getSize(indicatorFinder.at(i));
          expect(size.width, greaterThan(0.0));
          expect(size.height, greaterThan(0.0));
        }

        // Tap already-selected 24mm pill -> reveals OPT vs crop factor micro-badges.
        await tester.tap(find.byKey(const Key('lens_pill_24')));
        await tester.pump();

        String badgeText(int mm) => tester
            .widget<Text>(find.byKey(Key('lens_pill_optical_crop_detail_$mm')))
            .data!;
        expect(badgeText(12), equals('OPT 12'));
        expect(badgeText(24), equals('OPT 24'));
        expect(badgeText(48), equals('2.0×'));
        expect(badgeText(113), equals('OPT 113'));
        expect(badgeText(226), equals('2.0×'));

        // Tap already-selected 24mm pill again -> hides micro-badges.
        await tester.tap(find.byKey(const Key('lens_pill_24')));
        await tester.pump();
        expect(
          find.byKey(const Key('lens_pill_optical_crop_detail_24')),
          findsNothing,
        );

        // Long-press any lens pill -> toggles micro-badges back on.
        await tester.longPress(find.byKey(const Key('lens_pill_113')));
        await tester.pump();
        expect(badgeText(24), equals('OPT 24'));
        expect(badgeText(48), equals('2.0×'));
      },
    );

    testWidgets(
      'renders ViewfinderRangefinderTopPlateBand when upper band is >= 56px and toggles between Rangefinder engraving and live 64-bin histogram on tap',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        final topPlateFinder = find.byKey(
          const Key('viewfinder_rangefinder_top_plate_band'),
        );
        expect(topPlateFinder, findsOneWidget);
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_histogram_mode'),
          ),
          findsNothing,
        );
        final initialStop = container
            .read(filmicStudioControllerProvider)
            .activeFocalStop;
        final initialEngraving = lensEngravingForStop(
          initialStop,
          apertureFNumber: container
              .read(filmicStudioControllerProvider)
              .activeLensApertureF,
        );
        expect(
          find.descendant(
            of: topPlateFinder,
            matching: find.text(initialEngraving),
          ),
          findsNothing,
        );
        expect(
          find.descendant(
            of: topPlateFinder,
            matching: find.byKey(
              const Key('viewfinder_rangefinder_top_plate_hist_toggle'),
            ),
          ),
          findsOneWidget,
        );
        expect(
          tester
              .widget<Semantics>(
                find.byKey(
                  const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
                ),
              )
              .properties
              .label,
          startsWith(initialEngraving),
        );

        // Switching stops keeps the top plate clean without duplicating focal text.
        final nextStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere((s) => s != initialStop, orElse: () => initialStop!);
        controller.selectFocalStop(nextStop);
        await tester.pump();
        final nextEngraving = lensEngravingForStop(
          nextStop,
          apertureFNumber: container
              .read(filmicStudioControllerProvider)
              .activeLensApertureF,
        );
        expect(
          find.descendant(
            of: topPlateFinder,
            matching: find.text(nextEngraving),
          ),
          findsNothing,
        );
        expect(
          tester
              .widget<Semantics>(
                find.byKey(
                  const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
                ),
              )
              .properties
              .label,
          startsWith(nextEngraving),
        );

        // Tap the top plate band -> switches to live 64-bin histogram & Zone System mode.
        await tester.tap(topPlateFinder);
        await tester.pump();
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_histogram_mode'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
          ),
          findsNothing,
        );

        // Tap the HIST toggle pill -> returns to optical engraving mode.
        await tester.tap(
          find.byKey(const Key('viewfinder_rangefinder_top_plate_hist_toggle')),
        );
        await tester.pump();
        expect(
          find.byKey(
            const Key('viewfinder_rangefinder_top_plate_engraving_mode'),
          ),
          findsOneWidget,
        );
      },
    );
  });

  group('S30.1 Physics-Driven Film Simulation Flipping & Strip Scrubbing', () {
    Future<(ProviderContainer, FilmicStudioController)> pumpBenchViewfinder(
      WidgetTester tester,
    ) async {
      tester.view.physicalSize = const Size(430, 932);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
        tester.binding.setSurfaceSize(null);
      });
      await tester.binding.setSurfaceSize(const Size(430, 932));
      final locations = createTestStorageLocations();
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[storageOverride(locations)],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();
      final container = ProviderScope.containerOf(
        tester.element(find.byType(FilmicCameraApp)),
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.calibrationBench,
      );
      await tester.pump();
      return (container, controller);
    }

    testWidgets(
      'quick flick velocity, single-detent swipe clamping without runaway momentum, and viewfinder_stock_banner transition',
      (tester) async {
        final (container, controller) = await pumpBenchViewfinder(tester);
        final catalog = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog;
        controller.selectFilmStock(catalog[0].id);
        await tester.pump();
        FilmStockId activeStock() =>
            container.read(filmicStudioControllerProvider).activeStockId;
        expect(activeStock(), equals(catalog[0].id));

        final hudArea = find.byKey(
          const Key('focus_exposure_hud_gesture_area'),
        );
        final bannerFinder = find.byKey(const Key('viewfinder_stock_banner'));
        expect(bannerFinder, findsOneWidget);

        // 1. Short, fast horizontal flick (< 42px post-slop, velocity >= 220 px/s) flips by 1 preset.
        await tester.fling(hudArea, const Offset(-38.0, 0.0), 400.0);
        await tester.pump();
        expect(activeStock(), equals(catalog[1].id));
        expect(
          tester.widget<AnimatedOpacity>(bannerFinder).opacity,
          equals(1.0),
        );
        expect(
          find.descendant(
            of: bannerFinder,
            matching: find.text(catalog[1].name.toUpperCase()),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: bannerFinder,
            matching: find.byType(AnimatedSwitcher),
          ),
          findsOneWidget,
        );

        // 2. High-velocity fling on the viewfinder canvas advances strictly 1 stock detent
        // per gesture without runaway post-release momentum steps.
        await tester.fling(hudArea, const Offset(-140.0, 0.0), 2200.0);
        await tester.pump();
        expect(activeStock(), equals(catalog[2].id));

        await tester.pump(const Duration(milliseconds: 64));
        await tester.pump(const Duration(milliseconds: 400));
        expect(activeStock(), equals(catalog[2].id));

        // 3. Reverse swipe right steps cleanly back by 1 preset.
        await tester.fling(hudArea, const Offset(100.0, 0.0), 600.0);
        await tester.pump();
        expect(activeStock(), equals(catalog[1].id));
      },
    );

    testWidgets(
      'QuickFilmStockStrip scrubbing reaches and keeps the first and last stock (no bounce-back)',
      (tester) async {
        final (container, controller) = await pumpBenchViewfinder(tester);
        final catalog = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog;
        FilmStockId activeStock() =>
            container.read(filmicStudioControllerProvider).activeStockId;
        final stripFinder = find.byKey(const Key('quick_film_stock_strip'));

        // Start in the middle, then scrub all the way to the end.
        controller.selectFilmStock(catalog[catalog.length ~/ 2].id);
        await tester.pumpAndSettle();
        for (var i = 0; i < catalog.length; i++) {
          await tester.drag(stripFinder, const Offset(-160.0, 0.0));
          await tester.pumpAndSettle();
        }
        expect(activeStock(), equals(catalog.last.id));

        // ...and all the way back to the start.
        for (var i = 0; i < catalog.length; i++) {
          await tester.drag(stripFinder, const Offset(160.0, 0.0));
          await tester.pumpAndSettle();
        }
        expect(activeStock(), equals(catalog.first.id));

        // The settle animation must not bounce back to the neighbour.
        await tester.pump(const Duration(milliseconds: 600));
        await tester.pumpAndSettle();
        expect(activeStock(), equals(catalog.first.id));
      },
    );

    testWidgets(
      'interactive QuickFilmStockStrip scrubbing, zero ghost-pill banner overlap, and invariant bottom deck Y across B&W/IR stocks',
      (tester) async {
        final (container, controller) = await pumpBenchViewfinder(tester);
        final catalog = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog;
        controller.selectFilmStock(catalog[0].id);
        await tester.pumpAndSettle();

        final stripFinder = find.byKey(const Key('quick_film_stock_strip'));
        expect(stripFinder, findsOneWidget);
        await tester.drag(stripFinder, const Offset(-220.0, 0.0));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          isNot(equals(catalog[0].id)),
        );

        // S30.3: Mid-transition stock change paints only incoming banner pill (0 ghost overlap).
        controller.selectFilmStock(FilmStockId.ironAndSilver);
        await tester.pumpAndSettle();
        controller.selectFilmStock(FilmStockId.tungsten800T);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 60));
        final bannerFinder = find.byKey(const Key('viewfinder_stock_banner'));
        expect(
          find.descendant(of: bannerFinder, matching: find.byType(Text)),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: bannerFinder,
            matching: find.text('Iron & Silver'),
          ),
          findsNothing,
        );
        await tester.pumpAndSettle();

        // S30.3: TopTelemetryPlate & lens_pill_24 Y coordinates stay 100% invariant across B&W and IR stocks.
        controller.selectFilmStock(FilmStockId.chrome64);
        await tester.pumpAndSettle();
        double telemetryDy() =>
            tester.getTopLeft(find.byType(TopTelemetryPlate)).dy;
        double lens24Dy() =>
            tester.getTopLeft(find.byKey(const Key('lens_pill_24'))).dy;
        final baseTelemetryDy = telemetryDy();
        final baseLensDy = lens24Dy();
        for (final stock in const <FilmStockId>[
          FilmStockId.ironAndSilver,
          FilmStockId.classicBw,
          FilmStockId.fadedNewsprint,
        ]) {
          controller.selectFilmStock(stock);
          await tester.pumpAndSettle();
          expect(telemetryDy(), equals(baseTelemetryDy));
          expect(lens24Dy(), equals(baseLensDy));
        }
        final monoStrip = find.byKey(const Key('mono_contrast_filter_strip'));
        expect(monoStrip, findsOneWidget);
        expect(
          tester.getBottomRight(monoStrip).dy,
          lessThanOrEqualTo(baseTelemetryDy),
        );
        controller.setInfraredMode(InfraredMode.aerochromeEir);
        await tester.pumpAndSettle();
        expect(telemetryDy(), equals(baseTelemetryDy));
        expect(lens24Dy(), equals(baseLensDy));
        final irStrip = find.byKey(const Key('infrared_filter_glass_strip'));
        expect(irStrip, findsOneWidget);
        expect(
          tester.getBottomRight(irStrip).dy,
          lessThanOrEqualTo(baseTelemetryDy),
        );
      },
    );

    testWidgets(
      'preserves focusPeakingSensitivity across manual focus loupe, suppresses bottom chrome during loupe, keeps 2.35:1 horizontal, and preserves selectedCaptureIndex in batch export',
      (tester) async {
        final (container, controller) = await pumpBenchViewfinder(tester);

        // 1. Focus peaking sensitivity preservation across manual focus loupe gesture.
        controller.setFocusPeakingSensitivity(0.0);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .peakingSensitivity,
          equals(0.0),
        );

        controller.setManualFocusWithLoupe(1.2);
        await tester.pump();
        expect(
          container
                  .read(filmicStudioControllerProvider)
                  .focusExposureHud
                  .activeLoupe !=
              FocusLoupeMagnification.off,
          isTrue,
        );
        // Bottom chrome is suppressed while focus loupe is active.
        expect(
          find.byKey(const Key('viewfinder_overlay_bottom_chrome')),
          findsNothing,
        );

        controller.endManualFocusGesture();
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .peakingSensitivity,
          equals(0.0),
        );

        // Also preserves custom non-zero focusPeakingSensitivity (e.g., 0.85).
        controller.setFocusPeakingSensitivity(0.85);
        controller.setManualFocusWithLoupe(2.0);
        controller.setManualFocusWithLoupe(1.6);
        controller.endManualFocusGesture();
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .peakingSensitivity,
          closeTo(0.85, 1e-4),
        );

        // 2. CinemaScope 2.35:1 remains horizontal (> 2.0) even in portrait viewport.
        expect(
          ViewfinderCanvas.effectiveFrameAspectRatioForConstraints(
            constraints: const BoxConstraints.tightFor(width: 400, height: 600),
            framingAspectRatio: FramingAspectRatio.ratio2_35x1,
            frameWidth: 400,
            frameHeight: 300,
          ),
          closeTo(2.35, 1e-4),
        );

        // 3. Batch export preserves selectedCaptureIndex across multiple frames.
        await controller.triggerShutterCapture();
        await tester.pump();
        await controller.triggerShutterCapture();
        await tester.pump();
        controller.selectCapturedFrame(1);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).selectedCaptureIndex,
          equals(1),
        );
        final frameIds = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .map((r) => r.id)
            .toList(growable: false);
        await controller.exportBatchCaptures(frameIds);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).selectedCaptureIndex,
          equals(1),
        );
      },
    );
  });
}
