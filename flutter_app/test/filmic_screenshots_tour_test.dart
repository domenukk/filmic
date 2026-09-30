import 'dart:io';
import 'dart:ui' as ui;

import 'package:filmic_flutter/src/app.dart';
import 'package:filmic_flutter/src/core/models/camera_enums.dart';
import 'package:filmic_flutter/src/core/models/film_roll_session.dart';
import 'package:filmic_flutter/src/core/models/recipe_extensions.dart';
import 'package:filmic_flutter/src/rust/frb_generated.dart';
import 'package:filmic_flutter/src/rust/presets.dart';
import 'package:filmic_flutter/src/rust/scopes.dart';
import 'package:filmic_flutter/src/services/library_locator_io.dart';
import 'package:filmic_flutter/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

Future<void> _loadSystemFontsForScreenshots() async {
  const monoRegularPath = '/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf';
  const monoBoldPath =
      '/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf';
  final homeDir = Platform.environment['HOME'] ?? '';
  final flutterRoot =
      Platform.environment['FLUTTER_ROOT'] ?? '$homeDir/.local/share/flutter';
  final materialFontsDir = '$flutterRoot/bin/cache/artifacts/material_fonts';
  final robotoRegularPath = '$materialFontsDir/Roboto-Regular.ttf';
  final robotoMediumPath = '$materialFontsDir/Roboto-Medium.ttf';
  final robotoBoldPath = '$materialFontsDir/Roboto-Bold.ttf';
  final materialIconsPath = '$materialFontsDir/MaterialIcons-Regular.otf';

  Future<ByteData> readFontBytes(String path) async {
    final bytes = await File(path).readAsBytes();
    return ByteData.sublistView(Uint8List.fromList(bytes));
  }

  for (final family in <String>[
    'monospace',
    'JetBrains Mono',
    'Roboto Mono',
  ]) {
    final loader = FontLoader(family);
    if (File(monoRegularPath).existsSync()) {
      loader.addFont(readFontBytes(monoRegularPath));
    }
    if (File(monoBoldPath).existsSync()) {
      loader.addFont(readFontBytes(monoBoldPath));
    }
    await loader.load();
  }

  if (File(robotoRegularPath).existsSync()) {
    final robotoLoader = FontLoader('Roboto')
      ..addFont(readFontBytes(robotoRegularPath));
    if (File(robotoMediumPath).existsSync()) {
      robotoLoader.addFont(readFontBytes(robotoMediumPath));
    }
    if (File(robotoBoldPath).existsSync()) {
      robotoLoader.addFont(readFontBytes(robotoBoldPath));
    }
    await robotoLoader.load();
  }

  if (File(materialIconsPath).existsSync()) {
    final iconLoader = FontLoader('MaterialIcons')
      ..addFont(readFontBytes(materialIconsPath));
    await iconLoader.load();
  }
}

void main() {
  setUpAll(() async {
    final externalLibrary = resolveNativeExternalLibrary();
    if (externalLibrary != null) {
      await RustLib.init(externalLibrary: externalLibrary);
    } else {
      await RustLib.init();
    }
  });

  tearDownAll(() {
    RustLib.dispose();
  });

  testWidgets('Captures high-DPI phone portrait screenshots and video walkthrough frames across all Filmic views',
      (WidgetTester tester) async {
    final boundaryKey = GlobalKey();
    final outDir = Directory('/tmp/jetski/filmic_screenshots');
    final videoFramesDir = Directory('/tmp/jetski/filmic_video_frames');
    final snapFramesDir = Directory('/tmp/jetski/filmic_snapped_photo_frames');
    await tester.runAsync(() async {
      if (!outDir.existsSync()) {
        await outDir.create(recursive: true);
      }
      if (videoFramesDir.existsSync()) {
        await videoFramesDir.delete(recursive: true);
      }
      await videoFramesDir.create(recursive: true);
      if (snapFramesDir.existsSync()) {
        await snapFramesDir.delete(recursive: true);
      }
      await snapFramesDir.create(recursive: true);
      await _loadSystemFontsForScreenshots();
    });

    // Phone portrait viewport: 430x932 logical @ 2.0x Retina = 860x1864 px
    tester.view.physicalSize = const Size(860, 1864);
    tester.view.devicePixelRatio = 2.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    final container = createTestContainer();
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
    final controller = container.read(filmicStudioControllerProvider.notifier);

    int videoFrameIndex = 0;
    int snapFrameIndex = 0;

    Future<void> precacheCurrentImages({bool settle = true}) async {
      await tester.runAsync(() async {
        final state = container.read(filmicStudioControllerProvider);
        final liveFrame = state.liveFrame;
        if (liveFrame != null) {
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
          await precacheImage(
            MemoryImage(entry.developedResult.previewBmpBytes),
            shellContext,
          );
          await precacheImage(
            MemoryImage(entry.developedResult.ungradedBmpBytes),
            shellContext,
          );
        }
      });
      if (settle) {
        await tester.pumpAndSettle();
      }
    }

    Future<Uint8List> renderBoundaryPng({double pixelRatio = 2.0}) async {
      final boundary = boundaryKey.currentContext!.findRenderObject()!
          as RenderRepaintBoundary;
      final image = await boundary.toImage(pixelRatio: pixelRatio);
      final byteData =
          await image.toByteData(format: ui.ImageByteFormat.png);
      image.dispose();
      return byteData!.buffer.asUint8List();
    }

    Future<void> writeSnapAndTourFrame(
      Uint8List pngBytes, {
      int snapCount = 1,
      int tourCount = 1,
    }) async {
      await tester.runAsync(() async {
        for (int i = 0; i < snapCount; i++) {
          snapFrameIndex += 1;
          final name = 'snap_${snapFrameIndex.toString().padLeft(4, '0')}.png';
          await File('${snapFramesDir.path}/$name').writeAsBytes(pngBytes);
        }
        for (int i = 0; i < tourCount; i++) {
          videoFrameIndex += 1;
          final name =
              'frame_${videoFrameIndex.toString().padLeft(4, '0')}.png';
          await File('${videoFramesDir.path}/$name').writeAsBytes(pngBytes);
        }
      });
    }

    Future<void> captureVideoFrames({int holdFrames = 3}) async {
      await precacheCurrentImages();
      await tester.runAsync(() async {
        final pngBytes = await renderBoundaryPng(pixelRatio: 1.5);
        for (int i = 0; i < holdFrames; i++) {
          videoFrameIndex += 1;
          final frameName =
              'frame_${videoFrameIndex.toString().padLeft(4, '0')}.png';
          await File('${videoFramesDir.path}/$frameName')
              .writeAsBytes(pngBytes);
        }
      });
    }

    Future<void> captureScreen(String filename, {int videoHoldFrames = 6}) async {
      await precacheCurrentImages();
      await tester.runAsync(() async {
        final pngBytes = await renderBoundaryPng(pixelRatio: 2.0);
        await File('${outDir.path}/$filename').writeAsBytes(pngBytes);
      });
      await captureVideoFrames(holdFrames: videoHoldFrames);
    }

    Future<void> captureShutterSnapSequence({
      String? curtainKeyframeFilename,
      String? flightKeyframeFilename,
      String? landingKeyframeFilename,
    }) async {
      await precacheCurrentImages();
      // Pre-roll frames before shutter press
      final preRollPng = await tester.runAsync(
        () => renderBoundaryPng(pixelRatio: 1.5),
      );
      await writeSnapAndTourFrame(preRollPng!, snapCount: 8, tourCount: 2);

      // Tap physical shutter release button
      await tester.tap(find.byKey(const Key('shutter_release_button')));
      // Precache the newly developed photo without settling the animation clock
      await precacheCurrentImages(settle: false);
      await tester.pump();

      // Step through 32 frames at 16ms (~60fps) covering the full 480ms animation
      for (int step = 1; step <= 32; step++) {
        await tester.pump(const Duration(milliseconds: 16));
        final stepPng = await tester.runAsync(
          () => renderBoundaryPng(pixelRatio: 1.5),
        );
        // Include every frame in the dedicated snap video, and every 2nd frame in the full walkthrough
        await writeSnapAndTourFrame(
          stepPng!,
          snapCount: 1,
          tourCount: step.isEven ? 1 : 0,
        );

        if (step == 4 && curtainKeyframeFilename != null) {
          await tester.runAsync(() async {
            final hiRes = await renderBoundaryPng(pixelRatio: 2.0);
            await File('${outDir.path}/$curtainKeyframeFilename')
                .writeAsBytes(hiRes);
          });
        }
        if (step == 11 && flightKeyframeFilename != null) {
          await tester.runAsync(() async {
            final hiRes = await renderBoundaryPng(pixelRatio: 2.0);
            await File('${outDir.path}/$flightKeyframeFilename')
                .writeAsBytes(hiRes);
          });
        }
        if (step == 25 && landingKeyframeFilename != null) {
          await tester.runAsync(() async {
            final hiRes = await renderBoundaryPng(pixelRatio: 2.0);
            await File('${outDir.path}/$landingKeyframeFilename')
                .writeAsBytes(hiRes);
          });
        }
      }

      await tester.pumpAndSettle();
      final postRollPng = await tester.runAsync(
        () => renderBoundaryPng(pixelRatio: 1.5),
      );
      await writeSnapAndTourFrame(postRollPng!, snapCount: 10, tourCount: 2);
    }

    // 0. Boot: the app opens on the live camera; this host has none, so the
    // viewfinder shows the "No camera connected" plate with Retry.
    expect(find.byKey(const Key('viewfinder_plate_noCamera')), findsOneWidget);
    await captureScreen('00_viewfinder_no_camera_plate.png');

    // The rest of the tour renders reference scenes from the Calibration
    // Bench, selected explicitly.
    await controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);

    // 1. Viewfinder: Default clean phone camera (Chrome 64, 35mm, 3x3 grid)
    await captureScreen('01_viewfinder_studio_chrome64.png');

    // 1a. Viewfinder: Snapped Photo Shutter Animation (Curtain Flash -> Flying Print -> Roll Bounce)
    await captureShutterSnapSequence(
      curtainKeyframeFilename: '01c_viewfinder_shutter_curtain_flash.png',
      flightKeyframeFilename: '01d_viewfinder_snapped_photo_flight.png',
      landingKeyframeFilename: '01e_viewfinder_snapped_photo_landing.png',
    );

    // 1b. Viewfinder: Precision Digital Horizon Level HUD (Roll reticle, pitch ticks, green lock)
    final toolsBtnFinder =
        find.byKey(const Key('toggle_viewfinder_tools_button'));
    await tester.ensureVisible(toolsBtnFinder);
    await tester.tap(toolsBtnFinder);
    await captureVideoFrames(holdFrames: 3);
    final levelBtnFinder = find.byKey(const Key('assist_toggle_level'));
    await tester.ensureVisible(levelBtnFinder);
    await tester.tap(levelBtnFinder);
    await captureVideoFrames(holdFrames: 3);
    await tester.ensureVisible(toolsBtnFinder);
    await tester.tap(toolsBtnFinder);
    await captureScreen('01b_viewfinder_digital_horizon_level.png');

    // Turn level back off for standard shots
    await tester.ensureVisible(toolsBtnFinder);
    await tester.tap(toolsBtnFinder);
    await tester.pumpAndSettle();
    await tester.ensureVisible(levelBtnFinder);
    await tester.tap(levelBtnFinder);
    await tester.pumpAndSettle();
    await tester.ensureVisible(toolsBtnFinder);
    await tester.tap(toolsBtnFinder);
    await tester.pumpAndSettle();

    // 2. Viewfinder: Golden Hour Portrait + Nostalgic Sun + A/B Split + Focus Peaking + 85mm
    controller
      ..selectFilmStock(FilmStockId.nostalgicSun)
      ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait)
      ..selectLensPreset(FocalLensPreset.portrait85mm)
      ..cycleGridMode()
      ..toggleSplitCompare()
      ..setFocusPeakingSensitivity(0.78);
    // Smooth A/B split wipe animation for video
    for (final ratio in const <double>[0.25, 0.40, 0.60, 0.75, 0.50]) {
      controller.setSplitCompareRatio(ratio);
      await captureVideoFrames(holdFrames: 2);
    }
    await captureScreen('02_viewfinder_portrait_split_peaking.png');

    // 3. Viewfinder: Tungsten 800T + Neon Night Street + Red Halation + 2.35:1 Cinema Mask
    controller
      ..toggleSplitCompare()
      ..setFocusPeakingSensitivity(0.0)
      ..selectLensPreset(FocalLensPreset.standard50mm)
      ..cycleGridMode()
      ..cycleGridMode()
      ..selectFilmStock(FilmStockId.cinestill800T)
      ..selectScenePreset(SyntheticScenePreset.neonNightStreet);
    await captureScreen('03_viewfinder_neon_cinestill800t.png');

    // 4. Viewfinder: False Color IRE Exposure Zone Overlay
    controller
      ..cycleGridMode()
      ..cycleGridMode()
      ..selectFilmStock(FilmStockId.kodachrome64)
      ..selectScenePreset(SyntheticScenePreset.colorCheckerStudio)
      ..toggleFalseColor();
    await captureScreen('04_viewfinder_false_color_ire.png');
    controller.toggleFalseColor();

    // 5. Viewfinder: Iron & Silver 400 + Architecture + Zebra 95% + Manual Exposure & Grain Dials
    controller
      ..selectFilmStock(FilmStockId.ironAndSilver)
      ..selectScenePreset(SyntheticScenePreset.highContrastArchitecture)
      ..selectLensPreset(FocalLensPreset.street28mm)
      ..cycleGridMode()
      ..cycleGridMode()
      ..setIso(400)
      ..selectManualDial(ManualDialParameter.exposureComp)
      ..toggleZebraStripes();
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
    for (final ev in const <double>[0.2, 0.5, 0.7]) {
      controller.setExposureCompensation(ev);
      await captureVideoFrames(holdFrames: 2);
    }
    controller.selectManualDial(ManualDialParameter.grainAmount);
    for (final grain in const <double>[0.35, 0.55, 0.42]) {
      controller.setGrainAmount(grain);
      await captureVideoFrames(holdFrames: 2);
    }
    await captureScreen('05_viewfinder_zebra_arch_silver.png');

    // 6. Viewfinder: Full On-Demand Pro Camera HUD (Expandable Assist Bar + Live RGB/IRE Waveform Scopes + Manual Focus Dial)
    controller
      ..toggleZebraStripes()
      ..setExposureCompensation(0.0)
      ..selectFilmStock(FilmStockId.sundayMorning)
      ..selectScenePreset(SyntheticScenePreset.monochromeStillLife)
      ..selectLensPreset(FocalLensPreset.tele135mm)
      ..selectManualDial(ManualDialParameter.focusDistance)
      ..selectAwbAlgorithm(AwbAlgorithm.whitePatch);
    await tester.pumpAndSettle();
    final toolsBtnFinder2 =
        find.byKey(const Key('toggle_viewfinder_tools_button'));
    await tester.ensureVisible(toolsBtnFinder2);
    await tester.tap(toolsBtnFinder2);
    await tester.pumpAndSettle();
    final scopesHudFinder = find.byKey(const Key('assist_toggle_scopes_hud'));
    await tester.ensureVisible(scopesHudFinder);
    await tester.tap(scopesHudFinder);
    await tester.pumpAndSettle();
    final histFinder = find.byKey(const Key('assist_toggle_histogram'));
    await tester.ensureVisible(histFinder);
    await tester.tap(histFinder);
    for (final focusM in const <double>[1.20, 2.50, 4.20]) {
      controller.setFocusDistance(focusM);
      await captureVideoFrames(holdFrames: 2);
    }
    await captureScreen('06_viewfinder_defocus_mono_still_life.png');

    // Close Pro HUD & manual dial bar, then capture 4x Burst Stack and 3x HDR Bracket frames for Darkroom
    await tester.ensureVisible(histFinder);
    await tester.tap(histFinder);
    await tester.pumpAndSettle();
    await tester.ensureVisible(scopesHudFinder);
    await tester.tap(scopesHudFinder);
    await tester.pumpAndSettle();
    await tester.ensureVisible(toolsBtnFinder2);
    await tester.tap(toolsBtnFinder2);
    await tester.pumpAndSettle();
    final manualDialsBtnFinder =
        find.byKey(const Key('toggle_manual_dials_button'));
    await tester.ensureVisible(manualDialsBtnFinder);
    await tester.tap(manualDialsBtnFinder);
    controller
      ..setFocusDistance(1.20)
      ..endManualFocusGesture()
      ..selectLensPreset(FocalLensPreset.reportage35mm)
      ..selectAwbAlgorithm(AwbAlgorithm.weightedGrayWorld)
      ..selectFilmStock(FilmStockId.kodachrome64)
      ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait)
      ..selectCaptureMode(CaptureMode.burstStack4x);
    await captureShutterSnapSequence();
    controller
      ..selectFilmStock(FilmStockId.cinestill800T)
      ..selectScenePreset(SyntheticScenePreset.neonNightStreet)
      ..selectCaptureMode(CaptureMode.bracketHdr3x);
    await captureShutterSnapSequence();

    // 7. Film Lab (Stocks): 10-Stock List, .filmic Recipe Studio & Custom .cube 3D LUT Parser
    controller
      ..selectFilmStock(FilmStockId.cinestill800T)
      ..saveActiveRecipeAsFilmicFile()
      ..selectFilmStock(FilmStockId.kodachrome64)
      ..saveActiveRecipeAsFilmicFile()
      ..refreshSavedFilmicRecipes()
      ..selectScenePreset(SyntheticScenePreset.colorCheckerStudio)
      ..selectWorkspace(WorkspaceTab.filmLab)
      ..selectFilmLabSection(FilmLabSection.filmStocks);
    await captureVideoFrames(holdFrames: 4);

    final recipeStudioBtn =
        find.byKey(const Key('toggle_filmic_recipe_studio_button'));
    await tester.ensureVisible(recipeStudioBtn);
    await tester.tap(recipeStudioBtn);
    await tester.pumpAndSettle();
    await captureScreen('07a_film_lab_filmic_recipe_studio.png');
    await tester.tap(recipeStudioBtn);
    await captureVideoFrames(holdFrames: 3);

    final cubeBtn = find.byKey(const Key('toggle_custom_lut_editor_button'));
    await tester.ensureVisible(cubeBtn);
    await tester.tap(cubeBtn);
    await captureVideoFrames(holdFrames: 3);
    final applyLutBtn =
        find.byKey(const Key('validate_and_apply_cube_lut_button'));
    await tester.ensureVisible(applyLutBtn);
    await tester.tap(applyLutBtn);
    await tester.ensureVisible(cubeBtn);
    await tester.tap(cubeBtn);
    await tester.pumpAndSettle();
    await captureScreen('07_film_lab_emulsions_custom_lut.png');

    // 8. Film Lab (Tone): 64-Point Transfer Curve & Toe/Shoulder
    controller
      ..selectFilmStock(FilmStockId.vivid400)
      ..selectFilmLabSection(FilmLabSection.toneCurves);
    await captureScreen('08_film_lab_tone_curves.png');

    // 9. Film Lab (Color): 8-Band Selective HSL Color Mixer
    controller.selectFilmLabSection(FilmLabSection.hslColorMixer);
    await captureScreen('09_film_lab_hsl_mixer.png');

    // 10. Film Lab (Split): Shadow / Highlight Split Toning
    final currentRecipe =
        container.read(filmicStudioControllerProvider).activeRecipe;
    controller.selectFilmLabSection(FilmLabSection.splitToning);
    await captureVideoFrames(holdFrames: 2);
    controller.updateRecipe(
      currentRecipe.copyWith(
        splitShadowHue: 215.0,
        splitShadowSaturation: 0.32,
        splitHighlightHue: 42.0,
        splitHighlightSaturation: 0.36,
        splitBalance: 0.15,
      ),
    );
    await captureScreen('10_film_lab_split_toning.png');

    // 11. Film Lab (Grain): Silver-Halide Emulsion Grain, Halation & Optics
    controller
      ..selectFilmStock(FilmStockId.cinestill800T)
      ..selectScenePreset(SyntheticScenePreset.neonNightStreet)
      ..selectFilmLabSection(FilmLabSection.grainAndOptics);
    for (final grain in const <double>[0.0, 0.08, 0.24, 0.45, 0.32]) {
      controller.setGrainAmount(grain);
      await captureVideoFrames(holdFrames: 2);
    }
    controller.setGrainRoughness(0.65);
    await captureScreen('11_film_lab_optics_grain.png');

    // 12. Film Lab (Sensor): Pre-Demosaic Bayer RAW Conditioning & Tonemappers
    controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
    await captureScreen('12_film_lab_raw_sensor.png');

    // 13. Darkroom: Full-screen Photo Roll Viewer
    controller
      ..selectWorkspace(WorkspaceTab.darkroom)
      ..selectCapturedFrame(1);
    await captureScreen('13_raw_darkroom_dng_inspector.png');

    // 14. Darkroom: Non-Destructive Re-Develop + A/B Curtain + Info Drawer
    controller
      ..selectFilmStock(FilmStockId.nostalgicSun)
      ..redevelopSelectedCaptureWithActiveRecipe()
      ..toggleSplitCompare();
    for (final ratio in const <double>[0.25, 0.65, 0.46]) {
      controller.setSplitCompareRatio(ratio);
      await captureVideoFrames(holdFrames: 2);
    }
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
    await captureScreen('14_raw_darkroom_split_deeplink.png');
    controller.toggleSplitCompare();

    // 15. Engine & Pipeline Settings Sheet
    controller.selectWorkspace(WorkspaceTab.diagnostics);
    await captureScreen('15_pipeline_diagnostics.png');

    // 16. Viewfinder: Black & White Emulsion with Colored Glass Contrast Chips (Classic B&W + Red Filter)
    controller
      ..selectWorkspace(WorkspaceTab.viewfinder)
      ..selectFilmStock(FilmStockId.classicBw)
      ..setMonoContrastFilter(MonoContrastGlassFilter.red);
    await tester.pumpAndSettle();
    await captureScreen('16_viewfinder_mono_glass_chips_classic_bw.png');

    // 17. Viewfinder: Frame Lines Brightline Overlay + Focus Reticle
    controller
      ..selectFilmStock(FilmStockId.kodachrome64)
      ..selectLensPreset(FocalLensPreset.standard50mm)
      ..setFramingViewMode(FramingViewMode.frameLines);
    await controller.tapFocusAndMeterAt(const Offset(0.5, 0.45));
    await tester.pumpAndSettle();
    await captureScreen('17_viewfinder_framelines_and_focus_reticle.png');

    // 18. Viewfinder: Cinema Video Mode with Red Shutter & 10-Bit Log REC Badge
    controller
      ..setFramingViewMode(FramingViewMode.cropView)
      ..setCaptureMode(CaptureMode.video)
      ..setLogRecordingCapability(available: true)
      ..toggleLogRecording();
    controller.advanceRecordingElapsed(
      const Duration(seconds: 18),
      droppedFrames: 0,
    );
    await tester.pumpAndSettle();
    await captureScreen('18_viewfinder_video_mode_log_recording.png');

    // 19. Darkroom: Film Roll Mode Contact Sheet with DX Edge Print & Develop Controls
    controller
      ..setCaptureMode(CaptureMode.photo)
      ..selectWorkspace(WorkspaceTab.darkroom);
    await controller.loadFilmRoll(capacity: FilmRollCapacity.exp24);
    await controller.rewindFilmRoll();
    await controller.developRewoundRoll(pushPull: FilmPushPullStop.push1);
    await tester.pumpAndSettle();
    await captureScreen('19_darkroom_film_roll_contact_sheet.png');
  });
}
