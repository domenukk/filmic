import 'dart:io';
import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/rust/frb_generated.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

Future<void> _loadSystemFontsForScreenshots() =>
    loadSystemFontsForScreenshots();

typedef ScreenCaptureCallback = Future<void> Function(String filename);
typedef PrewarmSettleCallback = Future<void> Function();

Future<void> _resizeViewportAndSettle(
  WidgetTester tester,
  FilmicStudioController controller,
  PrewarmSettleCallback prewarmAndSettle,
  Size physicalSize,
) async {
  tester.view.physicalSize = physicalSize;
  await controller.adaptViewfinderOrientation(
    isLandscape: physicalSize.width > physicalSize.height,
  );
  await prewarmAndSettle();
}

Future<void> _captureViewfinderGeometries(
  WidgetTester tester,
  FilmicStudioController controller,
  PrewarmSettleCallback prewarmAndSettle,
  ScreenCaptureCallback captureScreen,
) async {
  await controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  controller
    ..selectFilmStock(FilmStockId.chrome64)
    ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
  await prewarmAndSettle();

  // 01. Default Phone Window Viewfinder (480x900)
  await captureScreen('01_desktop_viewfinder_phone_window.png');

  // 02. Tablet Window Geometry (800x1280 logical @ 2.0x = 1600x2560 px)
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(1600, 2560),
  );
  controller
    ..selectFilmStock(FilmStockId.nostalgicSun)
    ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait)
    ..toggleSplitCompare();
  await prewarmAndSettle();
  await captureScreen('02_desktop_viewfinder_tablet_window.png');

  // 03. Wide Desktop Window Geometry (1440x900 logical @ 2.0x = 2880x1800 px)
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(2880, 1800),
  );
  controller
    ..toggleSplitCompare()
    ..selectFilmStock(FilmStockId.tungsten800T)
    ..selectScenePreset(SyntheticScenePreset.neonNightStreet);
  await prewarmAndSettle();
  await captureScreen('03_desktop_viewfinder_wide_desktop_window.png');

  // Reset back to Phone Window for workspace tests
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(960, 1800),
  );
}

Future<void> _captureProHudAndShutterDeck(
  WidgetTester tester,
  ProviderContainer container,
  FilmicStudioController controller,
  PrewarmSettleCallback prewarmAndSettle,
  ScreenCaptureCallback captureScreen,
) async {
  // 04. Viewfinder with Pro HUD Scopes & Manual Dials
  controller
    ..selectFilmStock(FilmStockId.sundayMorning)
    ..selectScenePreset(SyntheticScenePreset.monochromeStillLife)
    ..setExposureCompensation(0.3)
    ..selectManualDial(ManualDialParameter.shutterSpeed);
  await prewarmAndSettle();

  final toolsBtn = find.byKey(const Key('toggle_viewfinder_tools_button'));
  final scopesBtn = find.byKey(const Key('assist_toggle_scopes_hud'));
  if (toolsBtn.evaluate().isNotEmpty) {
    await tester.tap(toolsBtn);
    await tester.pumpAndSettle();
    if (scopesBtn.evaluate().isNotEmpty) {
      await Scrollable.ensureVisible(
        scopesBtn.evaluate().first,
        alignment: 0.15,
      );
      await tester.pumpAndSettle();
      await tester.tap(scopesBtn);
      await tester.pumpAndSettle();
    }
  }
  final manualDialsBtn = find.byKey(const Key('toggle_manual_dials_button'));
  if (manualDialsBtn.evaluate().isNotEmpty) {
    await tester.tap(manualDialsBtn);
    await tester.pumpAndSettle();
  }
  await captureScreen('04_desktop_viewfinder_pro_hud_scopes.png');

  // Turn OFF Scopes HUD and close HUDs before taking sample shots & aspect tour
  if (scopesBtn.evaluate().isNotEmpty) {
    await Scrollable.ensureVisible(scopesBtn.evaluate().first, alignment: 0.15);
    await tester.pumpAndSettle();
    await tester.tap(scopesBtn);
    await tester.pumpAndSettle();
  } else if (container.read(filmicStudioControllerProvider).showLiveScopes) {
    controller.toggleLiveScopes();
    await tester.pumpAndSettle();
  }
  if (manualDialsBtn.evaluate().isNotEmpty) {
    await tester.tap(manualDialsBtn);
    await tester.pumpAndSettle();
  }
  if (toolsBtn.evaluate().isNotEmpty) {
    await tester.tap(toolsBtn);
    await tester.pumpAndSettle();
  }
  await controller.triggerShutterCapture();
  await prewarmAndSettle();

  controller
    ..selectFilmStock(FilmStockId.ironAndSilver)
    ..selectScenePreset(SyntheticScenePreset.highContrastArchitecture);
  await prewarmAndSettle();
  await controller.triggerShutterCapture();
  await prewarmAndSettle();

  controller
    ..selectFilmStock(FilmStockId.tungsten800T)
    ..selectScenePreset(SyntheticScenePreset.neonNightStreet);
  await prewarmAndSettle();
  await controller.triggerShutterCapture();
  await prewarmAndSettle();

  controller
    ..selectFilmStock(FilmStockId.nostalgicSun)
    ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
  await prewarmAndSettle();
  await controller.triggerShutterCapture();
  await prewarmAndSettle();
}

Future<void> _captureFilmLabSuite(
  WidgetTester tester,
  FilmicStudioController controller,
  PrewarmSettleCallback prewarmAndSettle,
  ScreenCaptureCallback captureScreen,
) async {
  // 05. Film Lab: Stock Catalog
  controller
    ..selectWorkspace(WorkspaceTab.filmLab)
    ..selectFilmLabSection(FilmLabSection.filmStocks);
  await prewarmAndSettle();
  await captureScreen('05_desktop_film_lab_stocks_catalog.png');

  // 06. Film Lab: Tone Curves
  controller.selectFilmLabSection(FilmLabSection.toneCurves);
  await prewarmAndSettle();
  await captureScreen('06_desktop_film_lab_tone_curves.png');

  // 07. Film Lab: HSL Mixer
  controller.selectFilmLabSection(FilmLabSection.hslColorMixer);
  await prewarmAndSettle();
  await captureScreen('07_desktop_film_lab_hsl_mixer.png');

  // 08. Film Lab: Save Recipe Shelf in Stocks
  controller.selectFilmLabSection(FilmLabSection.filmStocks);
  await prewarmAndSettle();
  final saveRecipeToggle = find.byKey(
    FilmicFilmLabKeys.stocksQuickSavePresetButton,
  );
  if (saveRecipeToggle.evaluate().isNotEmpty) {
    await tester.tap(saveRecipeToggle);
    await prewarmAndSettle();
  }
  await captureScreen('08_desktop_film_lab_recipe_studio.png');
}

Future<void> _captureDarkroomAndDiagnostics(
  WidgetTester tester,
  FilmicStudioController controller,
  PrewarmSettleCallback prewarmAndSettle,
  ScreenCaptureCallback captureScreen,
) async {
  // 09. Darkroom: Film Roll Contact Sheet
  controller
    ..selectWorkspace(WorkspaceTab.darkroom)
    ..selectCapturedFrame(0);
  await prewarmAndSettle();
  final rollControlsBtn = find.byKey(
    const Key('darkroom_toggle_roll_controls_button'),
  );
  if (rollControlsBtn.evaluate().isNotEmpty) {
    await tester.tap(rollControlsBtn);
    await prewarmAndSettle();
  }
  await captureScreen('09_desktop_darkroom_contact_sheet.png');
  if (rollControlsBtn.evaluate().isNotEmpty) {
    await tester.tap(rollControlsBtn);
    await prewarmAndSettle();
  }

  // 10. Darkroom: RAW Metadata Inspector
  final infoBtn = find.byKey(const Key('darkroom_toggle_info_button'));
  if (infoBtn.evaluate().isNotEmpty) {
    await tester.tap(infoBtn);
    await prewarmAndSettle();
  }
  await captureScreen('10_desktop_darkroom_metadata_inspector.png');

  // 11. Settings & Diagnostics Workspace (Phone Window 480x900)
  controller.selectWorkspace(WorkspaceTab.diagnostics);
  await prewarmAndSettle();
  await captureScreen('11_desktop_settings_diagnostics_window.png');

  // 12. Settings & Diagnostics Workspace (Tablet Window 800x1280)
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(1600, 2560),
  );
  await captureScreen('12_desktop_settings_wide_tablet.png');

  // 13. Compact Phone Portrait (360x640 logical @ 2.0x = 720x1280 px)
  controller.selectWorkspace(WorkspaceTab.viewfinder);
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(720, 1280),
  );
  controller
    ..selectFilmStock(FilmStockId.chrome64)
    ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
  await prewarmAndSettle();
  await captureScreen('13_aspect_compact_phone_360x640.png');

  // 14. Phone Landscape (844x390 logical @ 2.0x = 1688x780 px)
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(1688, 780),
  );
  controller
    ..selectFilmStock(FilmStockId.tungsten800T)
    ..selectScenePreset(SyntheticScenePreset.neonNightStreet);
  await prewarmAndSettle();
  await captureScreen('14_aspect_phone_landscape_844x390.png');

  // 15. Inner Foldable (673x841 logical @ 2.0x = 1346x1682 px) with 1:1 Square Framing
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(1346, 1682),
  );
  controller
    ..selectFilmStock(FilmStockId.nostalgicSun)
    ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait)
    ..setFramingAspectRatio(FramingAspectRatio.ratio1x1)
    ..setFramingViewMode(FramingViewMode.cropView);
  await prewarmAndSettle();
  await captureScreen('15_aspect_foldable_673x841_square_crop.png');

  // 16. Square 1:1 Viewport (720x720 logical @ 2.0x = 1440x1440 px) with 2.35:1 Scope Framing
  await _resizeViewportAndSettle(
    tester,
    controller,
    prewarmAndSettle,
    const Size(1440, 1440),
  );
  controller
    ..selectFilmStock(FilmStockId.ironAndSilver)
    ..selectScenePreset(SyntheticScenePreset.highContrastArchitecture)
    ..setFramingAspectRatio(FramingAspectRatio.ratio2_35x1)
    ..setFramingViewMode(FramingViewMode.frameLines);
  await prewarmAndSettle();
  await captureScreen('16_aspect_square_720x720_xpan_framelines.png');

  controller
    ..setFramingAspectRatio(FramingAspectRatio.openGate)
    ..setFramingViewMode(FramingViewMode.cropView);
  await prewarmAndSettle();
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
    await _loadSystemFontsForScreenshots();
  });

  tearDownAll(() {
    RustLib.dispose();
  });

  testWidgets(
    'Captures high-DPI desktop Linux GTK screenshots across geometries and workspaces',
    (WidgetTester tester) async {
      final boundaryKey = GlobalKey();
      final outDir = Directory(
        Platform.environment['FILMIC_SCREENSHOTS_DIR'] ??
            '${Directory.systemTemp.path}/filmic_desktop_tour',
      );
      if (!outDir.existsSync()) {
        outDir.createSync(recursive: true);
      }

      final container = createTestContainer();

      // 1. Phone Window Geometry (480x900 logical @ 2.0x = 960x1800 px)
      tester.view.physicalSize = const Size(960, 1800);
      tester.view.devicePixelRatio = 2.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: RepaintBoundary(
            key: boundaryKey,
            child: const FilmicCameraApp(),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final shellContext = tester.element(find.byType(FilmicStudioShell));
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      Future<void> precacheCurrentImages({bool settle = true}) async {
        await tester.runAsync(() async {
          final state = container.read(filmicStudioControllerProvider);
          final liveFrame = state.liveFrame;
          if (liveFrame != null) {
            await GaplessBmpImage.prewarmCache(liveFrame.gradedBmpBytes);
            await GaplessBmpImage.prewarmCache(liveFrame.ungradedBmpBytes);
            await precacheImage(
              MemoryImage(liveFrame.gradedBmpBytes),
              shellContext,
            );
            await precacheImage(
              MemoryImage(liveFrame.ungradedBmpBytes),
              shellContext,
            );
          }
          for (final entry in state.capturedRoll) {
            await GaplessBmpImage.prewarmCache(entry.summary.previewBmpBytes);
            await precacheImage(
              MemoryImage(entry.summary.previewBmpBytes),
              shellContext,
            );
            await precacheImage(
              MemoryImage(entry.developedResult.previewBmpBytes),
              shellContext,
            );
            await precacheImage(
              MemoryImage(entry.developedResult.ungradedBmpBytes),
              shellContext,
            );
            await precacheImage(
              ResizeImage(
                MemoryImage(entry.summary.previewBmpBytes),
                width: LayoutConstants.contactSheetThumbCacheWidth,
              ),
              shellContext,
            );
          }
          await Future<void>.delayed(const Duration(milliseconds: 30));
        });
        if (settle) {
          await tester.pumpAndSettle();
        }
      }

      Future<void> captureScreen(String filename) async {
        await precacheCurrentImages();
        await tester.runAsync(() async {
          final boundary =
              boundaryKey.currentContext!.findRenderObject()!
                  as RenderRepaintBoundary;
          final image = await boundary.toImage(pixelRatio: 2.0);
          final byteData = await image.toByteData(
            format: ui.ImageByteFormat.png,
          );
          image.dispose();
          final pngBytes = byteData!.buffer.asUint8List();
          await File('${outDir.path}/$filename').writeAsBytes(pngBytes);
        });
      }

      Future<void> prewarmAndSettle() => precacheCurrentImages(settle: true);

      await _captureViewfinderGeometries(
        tester,
        controller,
        prewarmAndSettle,
        captureScreen,
      );
      await _captureProHudAndShutterDeck(
        tester,
        container,
        controller,
        prewarmAndSettle,
        captureScreen,
      );
      await _captureFilmLabSuite(
        tester,
        controller,
        prewarmAndSettle,
        captureScreen,
      );
      await _captureDarkroomAndDiagnostics(
        tester,
        controller,
        prewarmAndSettle,
        captureScreen,
      );
    },
    timeout: const Timeout(Duration(minutes: 3)),
  );
}
