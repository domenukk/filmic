import 'dart:io';
import 'dart:ui' as ui;

import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/film_roll_session.dart';
import 'package:filmic/src/core/models/focus_exposure_hud_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/rust/api.dart';
import 'package:filmic/src/rust/frb_generated.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/rust/capture/orientation.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

Future<void> _loadSystemFontsForScreenshots() =>
    loadSystemFontsForScreenshots();

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  tearDownAll(() {
    RustLib.dispose();
  });

  testWidgets(
    'Captures high-DPI phone portrait screenshots and video walkthrough frames across all Filmic views',
    (WidgetTester tester) async {
      final boundaryKey = GlobalKey();
      final outDir = Directory(
        Platform.environment['FILMIC_SCREENSHOTS_DIR'] ??
            '${Directory.systemTemp.path}/filmic_screenshots',
      );
      final videoFramesDir = Directory(
        '${Directory.systemTemp.path}/filmic_video_frames',
      );
      final snapFramesDir = Directory(
        '${Directory.systemTemp.path}/filmic_snapped_photo_frames',
      );
      final animFramesDir = Directory(
        '${Directory.systemTemp.path}/filmic_lens_video_frames',
      );
      Future<void> prepareTourDirectory(Directory dir) async {
        try {
          if (dir.existsSync()) {
            for (final entity in dir.listSync(recursive: true)) {
              try {
                if (entity is File) {
                  entity.deleteSync();
                }
              } on Object catch (error, stackTrace) {
                debugPrint(
                  '[ScreenshotTour] Clean file warning: $error\n$stackTrace',
                );
              }
            }
            try {
              dir.deleteSync(recursive: true);
            } on Object catch (error, stackTrace) {
              debugPrint(
                '[ScreenshotTour] Clean dir warning: $error\n$stackTrace',
              );
            }
          }
          if (!dir.existsSync()) {
            dir.createSync(recursive: true);
          }
        } on Object catch (error, stackTrace) {
          debugPrint(
            '[ScreenshotTour] Prepare dir warning: $error\n$stackTrace',
          );
        }
      }

      final shouldSaveVideoFrames =
          Platform.environment['FILMIC_VIDEO_FRAMES'] == '1';
      final shouldSaveScreenshots =
          Platform.environment['FILMIC_SCREENSHOTS_DIR'] != null ||
          shouldSaveVideoFrames;
      addTearDown(() {
        try {
          if (!shouldSaveVideoFrames) {
            if (animFramesDir.existsSync()) {
              animFramesDir.deleteSync(recursive: true);
            }
            if (videoFramesDir.existsSync()) {
              videoFramesDir.deleteSync(recursive: true);
            }
            if (snapFramesDir.existsSync()) {
              snapFramesDir.deleteSync(recursive: true);
            }
          }
          if (Platform.environment['FILMIC_SCREENSHOTS_DIR'] == null &&
              outDir.existsSync()) {
            outDir.deleteSync(recursive: true);
          }
        } on Object catch (error, stackTrace) {
          debugPrint('[ScreenshotTour] Cleanup warning: $error\n$stackTrace');
        }
      });

      await tester.runAsync(() async {
        if (shouldSaveScreenshots) {
          await prepareTourDirectory(outDir);
        }
        if (shouldSaveVideoFrames) {
          await prepareTourDirectory(videoFramesDir);
          await prepareTourDirectory(snapFramesDir);
          await prepareTourDirectory(animFramesDir);
        }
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
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      int videoFrameIndex = 0;
      int snapFrameIndex = 0;
      int animFrameIndex = 0;

      Future<Uint8List> renderBoundaryPng({double pixelRatio = 2.0}) async {
        final boundary =
            boundaryKey.currentContext!.findRenderObject()!
                as RenderRepaintBoundary;
        final image = await boundary.toImage(pixelRatio: pixelRatio);
        final byteData = await image.toByteData(format: ui.ImageByteFormat.png);
        image.dispose();
        return byteData!.buffer.asUint8List();
      }

      Future<void> writeAnimFrames(Uint8List pngBytes, {int count = 1}) async {
        if (!shouldSaveVideoFrames) return;
        await tester.runAsync(() async {
          if (!animFramesDir.existsSync()) {
            animFramesDir.createSync(recursive: true);
          }
          for (int i = 0; i < count; i++) {
            animFrameIndex += 1;
            final name =
                'anim_${animFrameIndex.toString().padLeft(4, '0')}.png';
            await File('${animFramesDir.path}/$name').writeAsBytes(pngBytes);
          }
        });
      }

      Future<void> stepAnimationFrames({
        int steps = 15,
        Duration stepDuration = const Duration(milliseconds: 16),
      }) async {
        for (int s = 0; s < steps; s++) {
          await tester.pump(stepDuration);
          if (shouldSaveVideoFrames) {
            final png = await tester.runAsync(
              () => renderBoundaryPng(pixelRatio: 1.5),
            );
            await writeAnimFrames(png!);
          }
        }
      }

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
            // Darkroom roll cards decode a downscaled `ResizeImage` (a separate
            // cache key), so precache that variant too or the first Darkroom
            // frame shows blank thumbnails while the async decode is pending.
            await precacheImage(
              ResizeImage(
                MemoryImage(entry.summary.previewBmpBytes),
                width: LayoutConstants.contactSheetThumbCacheWidth,
              ),
              shellContext,
            );
          }
          for (final entry in state.trashedRoll) {
            await GaplessBmpImage.prewarmCache(entry.summary.previewBmpBytes);
            await precacheImage(
              ResizeImage(
                MemoryImage(entry.summary.previewBmpBytes),
                width: LayoutConstants.contactSheetThumbCacheWidth,
              ),
              shellContext,
            );
          }
          for (final clip in state.capturedVideoClips) {
            await precacheImage(
              ResizeImage(
                MemoryImage(clip.posterBmpBytes),
                width: LayoutConstants.contactSheetThumbCacheWidth,
              ),
              shellContext,
            );
          }
        });
        if (settle) {
          await tester.pumpAndSettle();
        }
      }

      Future<void> writeSnapAndTourFrame(
        Uint8List pngBytes, {
        int snapCount = 1,
        int tourCount = 1,
      }) async {
        if (!shouldSaveVideoFrames) return;
        await tester.runAsync(() async {
          for (int i = 0; i < snapCount; i++) {
            snapFrameIndex += 1;
            final name =
                'snap_${snapFrameIndex.toString().padLeft(4, '0')}.png';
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
        if (!shouldSaveVideoFrames) return;
        await tester.runAsync(() async {
          final pngBytes = await renderBoundaryPng(pixelRatio: 1.5);
          for (int i = 0; i < holdFrames; i++) {
            videoFrameIndex += 1;
            final frameName =
                'frame_${videoFrameIndex.toString().padLeft(4, '0')}.png';
            await File(
              '${videoFramesDir.path}/$frameName',
            ).writeAsBytes(pngBytes);
          }
        });
      }

      Future<void> captureScreen(
        String filename, {
        int videoHoldFrames = 6,
      }) async {
        await precacheCurrentImages();
        if (!shouldSaveScreenshots) return;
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
        if (shouldSaveVideoFrames) {
          final preRollPng = await tester.runAsync(
            () => renderBoundaryPng(pixelRatio: 1.5),
          );
          await writeSnapAndTourFrame(preRollPng!, snapCount: 8, tourCount: 2);
        }

        // Tap physical shutter release button
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        // Precache the newly developed photo without settling the animation clock
        await precacheCurrentImages(settle: false);
        await tester.pump();

        // Step through 32 frames at 16ms (~60fps) covering the full 480ms animation
        for (int step = 1; step <= 32; step++) {
          await tester.pump(const Duration(milliseconds: 16));
          if (shouldSaveVideoFrames) {
            final stepPng = await tester.runAsync(
              () => renderBoundaryPng(pixelRatio: 1.5),
            );
            // Include every frame in the dedicated snap video, and every 2nd frame in the full walkthrough
            await writeSnapAndTourFrame(
              stepPng!,
              snapCount: 1,
              tourCount: step.isEven ? 1 : 0,
            );
          }

          if (shouldSaveScreenshots &&
              step == 4 &&
              curtainKeyframeFilename != null) {
            await tester.runAsync(() async {
              final hiRes = await renderBoundaryPng(pixelRatio: 2.0);
              await File(
                '${outDir.path}/$curtainKeyframeFilename',
              ).writeAsBytes(hiRes);
            });
          }
          if (shouldSaveScreenshots &&
              step == 11 &&
              flightKeyframeFilename != null) {
            await tester.runAsync(() async {
              final hiRes = await renderBoundaryPng(pixelRatio: 2.0);
              await File(
                '${outDir.path}/$flightKeyframeFilename',
              ).writeAsBytes(hiRes);
            });
          }
          if (shouldSaveScreenshots &&
              step == 25 &&
              landingKeyframeFilename != null) {
            await tester.runAsync(() async {
              final hiRes = await renderBoundaryPng(pixelRatio: 2.0);
              await File(
                '${outDir.path}/$landingKeyframeFilename',
              ).writeAsBytes(hiRes);
            });
          }
        }

        await tester.pumpAndSettle();
        if (shouldSaveVideoFrames) {
          final postRollPng = await tester.runAsync(
            () => renderBoundaryPng(pixelRatio: 1.5),
          );
          await writeSnapAndTourFrame(
            postRollPng!,
            snapCount: 10,
            tourCount: 2,
          );
        }
      }

      // 0. Boot: the app opens on the live camera; this host has none, so the
      // viewfinder shows the "No camera connected" plate with Retry.
      expect(
        find.byKey(const Key('viewfinder_plate_noCamera')),
        findsOneWidget,
      );
      await captureScreen('00_viewfinder_no_camera_plate.png');

      // The rest of the tour renders reference scenes from the Calibration
      // Bench, selected explicitly.
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.calibrationBench,
      );
      await precacheCurrentImages();

      // 1. Viewfinder: Default clean phone camera (Chrome 64, 35mm, 3x3 grid)
      await captureScreen('01_viewfinder_studio_chrome64.png');

      // 1a. Viewfinder: Snapped Photo Shutter Animation (Curtain Flash -> Flying Print -> Roll Bounce)
      await captureShutterSnapSequence(
        curtainKeyframeFilename: '01c_viewfinder_shutter_curtain_flash.png',
        flightKeyframeFilename: '01d_viewfinder_snapped_photo_flight.png',
        landingKeyframeFilename: '01e_viewfinder_snapped_photo_landing.png',
      );

      // 1b. Viewfinder: Precision Digital Horizon Level HUD (on by default; inject live gravity & capture)
      expect(
        container.read(filmicStudioControllerProvider).showLevelIndicator,
        isTrue,
      );
      controller.updateGravity(
        const GravityVector(
          x: 0.0785,
          y: -0.9969,
          z: 0.0,
          source: GravitySource.gravity,
        ),
      );
      final toolsBtnFinder = find.byKey(
        const Key('toggle_viewfinder_tools_button'),
      );
      await tester.tap(toolsBtnFinder);
      await captureVideoFrames(holdFrames: 3);
      await tester.tap(toolsBtnFinder);
      await captureVideoFrames(holdFrames: 3);
      controller.updateGravity(
        const GravityVector(
          x: 0.0,
          y: -1.0,
          z: 0.0,
          source: GravitySource.gravity,
        ),
      );
      await tester.pump();
      await captureScreen('01b_viewfinder_digital_horizon_level.png');

      // Turn level off (a Camera Settings option) for subsequent split-compare /
      // cinema-mask showcase shots.
      controller.toggleHorizonLevelIndicator();
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).showLevelIndicator,
        isFalse,
      );
      await tester.pumpAndSettle();

      // 2. Viewfinder: Golden Hour Portrait + Nostalgic Sun + A/B Split Compare + 35mm
      controller
        ..selectFilmStock(FilmStockId.nostalgicSun)
        ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).focalStopNearest(35)!,
      );
      controller
        ..cycleGridMode()
        ..toggleSplitCompare()
        ..setFocusPeakingSensitivity(0.0);
      // Smooth A/B split wipe animation for video
      for (final ratio in const <double>[0.25, 0.40, 0.60, 0.75, 0.50]) {
        controller.setSplitCompareRatio(ratio);
        await captureVideoFrames(holdFrames: 2);
      }
      await captureScreen('02_viewfinder_portrait_split_peaking.png');

      // 3. Viewfinder: Tungsten 800T + Neon Night Street + Red Halation + 2.35:1 Cinema Mask
      controller
        ..toggleSplitCompare()
        ..setFocusPeakingSensitivity(0.0);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).focalStopNearest(50)!,
      );
      controller
        ..cycleGridMode()
        ..cycleGridMode()
        ..selectFilmStock(FilmStockId.tungsten800T)
        ..selectScenePreset(SyntheticScenePreset.neonNightStreet);
      await captureScreen('03_viewfinder_neon_cinestill800t.png');

      // 4. Viewfinder: False Color IRE Exposure Zone Overlay
      controller
        ..cycleGridMode()
        ..cycleGridMode()
        ..selectFilmStock(FilmStockId.chrome64)
        ..selectScenePreset(SyntheticScenePreset.colorCheckerStudio)
        ..toggleFalseColor();
      await captureScreen('04_viewfinder_false_color_ire.png');
      controller.toggleFalseColor();

      // 5. Viewfinder: Iron & Silver 400 + Architecture + Zebra 95% + Manual Exposure & Grain Dials
      controller
        ..selectFilmStock(FilmStockId.ironAndSilver)
        ..selectScenePreset(SyntheticScenePreset.highContrastArchitecture);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).focalStopNearest(24)!,
      );
      controller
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
      controller.selectManualDial(ManualDialParameter.shutterSpeed);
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
        ..selectScenePreset(SyntheticScenePreset.monochromeStillLife);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).focalStops.last,
      );
      controller
        ..selectManualDial(ManualDialParameter.focusDistance)
        ..selectAwbAlgorithm(AwbAlgorithm.whitePatch);
      await tester.pumpAndSettle();
      final toolsBtnFinder2 = find.byKey(
        const Key('toggle_viewfinder_tools_button'),
      );
      await tester.tap(toolsBtnFinder2);
      await tester.pumpAndSettle();
      final scopesHudFinder = find.byKey(const Key('assist_toggle_scopes_hud'));
      await tester.tap(scopesHudFinder);
      await tester.pumpAndSettle();
      final paradeModeFinder = find.byKey(
        Key('scope_mode_pill_${ScopeDisplayMode.rgbParade.name}'),
      );
      await tester.tap(paradeModeFinder);
      for (final focusM in const <double>[1.20, 2.50, 4.20]) {
        controller.setFocusDistance(focusM);
        await captureVideoFrames(holdFrames: 2);
      }
      await captureScreen('06_viewfinder_defocus_mono_still_life.png');

      // Close Pro HUD & manual dial bar, then capture 4x Burst Stack and 3x HDR Bracket frames for Darkroom
      await tester.tap(
        find.byKey(Key('scope_mode_pill_${ScopeDisplayMode.dualScopes.name}')),
      );
      await tester.pumpAndSettle();
      // Live scopes replaced the tools sheet; close them via the panel grabber.
      await tester.tap(find.byKey(const Key('deck_panel_grabber')));
      await tester.pumpAndSettle();
      if (container.read(filmicStudioControllerProvider).showManualDials) {
        final manualDialsBtnFinder = find.byKey(
          const Key('toggle_manual_dials_button'),
        );
        await tester.ensureVisible(manualDialsBtnFinder);
        await tester.tap(manualDialsBtnFinder);
        await tester.pumpAndSettle();
      }
      controller
        ..setFocusDistance(1.20)
        ..endManualFocusGesture();
      await controller.setAutoExposure(true);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).defaultFocalStop!,
      );
      controller
        ..selectAwbAlgorithm(AwbAlgorithm.weightedGrayWorld)
        ..selectFilmStock(FilmStockId.chrome64)
        ..selectScenePreset(SyntheticScenePreset.goldenHourPortrait)
        ..selectCaptureMode(CaptureMode.burstStack4x);
      await captureShutterSnapSequence();
      controller
        ..selectFilmStock(FilmStockId.tungsten800T)
        ..selectScenePreset(SyntheticScenePreset.neonNightStreet)
        ..selectCaptureMode(CaptureMode.bracketHdr3x);
      await captureShutterSnapSequence();

      // 7. Film Lab (Stocks): 10-Stock List, .filmic Recipe Studio & Custom .cube 3D LUT Parser
      controller
        ..selectFilmStock(FilmStockId.tungsten800T)
        ..saveActiveRecipeAsFilmicFile()
        ..selectFilmStock(FilmStockId.chrome64)
        ..saveActiveRecipeAsFilmicFile()
        ..refreshSavedFilmicRecipes()
        ..selectScenePreset(SyntheticScenePreset.colorCheckerStudio)
        ..selectWorkspace(WorkspaceTab.filmLab)
        ..selectFilmLabSection(FilmLabSection.filmStocks);
      await precacheCurrentImages();
      await captureScreen('07b_film_lab_emulsions_catalog.png');

      final saveRecipeBtn = find.byKey(
        const Key('stocks_quick_save_preset_button'),
      );
      await tester.ensureVisible(saveRecipeBtn);
      await tester.tap(saveRecipeBtn);
      await tester.pumpAndSettle();
      await captureScreen('07a_film_lab_filmic_recipe_studio.png');

      final importBtn = find.byKey(const Key('stocks_quick_import_button'));
      await tester.ensureVisible(importBtn);
      await tester.tap(importBtn);
      await tester.pumpAndSettle();
      await captureVideoFrames(holdFrames: 3);
      await captureScreen('07_film_lab_emulsions_custom_lut.png');
      await tester.ensureVisible(importBtn);
      await tester.tap(importBtn);
      await tester.pumpAndSettle();

      // 8. Film Lab (Tone): 64-Point Transfer Curve & Toe/Shoulder
      controller
        ..selectFilmStock(FilmStockId.vivid400)
        ..selectFilmLabSection(FilmLabSection.toneCurves);
      await captureScreen('08_film_lab_tone_curves.png');

      // 8b. Film Lab: Undo/Redo History Panel & Hold-for-Original (Before) Compare
      controller
        ..setExposureCompensation(0.6)
        ..setGrainAmount(0.28)
        ..undoEdit();
      await tester.longPress(find.byKey(const Key('film_lab_undo_button')));
      await tester.pumpAndSettle();
      await captureScreen('08b_film_lab_history_panel.png');
      await tester.tap(find.byKey(const Key('close_film_lab_history_button')));
      await tester.pumpAndSettle();
      controller
        ..redoEdit()
        ..setHoldingOriginalCompare(true);
      await tester.pumpAndSettle();
      await captureScreen('08c_film_lab_hold_original.png');
      controller
        ..setHoldingOriginalCompare(false)
        ..setExposureCompensation(0.0);
      await tester.pumpAndSettle();

      // 9. Film Lab (Color): 8-Band Selective HSL Color Mixer
      controller.selectFilmLabSection(FilmLabSection.hslColorMixer);
      await captureScreen('09_film_lab_hsl_mixer.png');

      // 10. Film Lab (Split): Shadow / Highlight Split Toning
      final currentRecipe = container
          .read(filmicStudioControllerProvider)
          .activeRecipe;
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
        ..selectFilmStock(FilmStockId.tungsten800T)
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

      // 13. Darkroom: RAW DNG Metadata & Scopes Inspector + Export / More Menus
      controller
        ..selectWorkspace(WorkspaceTab.darkroom)
        ..selectCapturedFrame(1);
      await tester.pumpAndSettle();
      final infoButton = find.byKey(const Key('darkroom_toggle_info_button'));
      await tester.ensureVisible(infoButton);
      await tester.tap(infoButton);
      await tester.pumpAndSettle();
      await captureScreen('13_raw_darkroom_dng_inspector.png');
      await tester.ensureVisible(infoButton);
      await tester.tap(infoButton);
      await tester.pumpAndSettle();

      await tester.runAsync(controller.exportSelectedCaptureBundle);
      await tester.pumpAndSettle();

      final moreMenuPreviewBtn = find.byKey(const Key('darkroom_more_button'));
      await tester.ensureVisible(moreMenuPreviewBtn);
      await tester.tap(moreMenuPreviewBtn);
      await tester.pumpAndSettle();
      await captureScreen('13c_darkroom_more_menu_open.png');
      await tester.tapAt(const Offset(12.0, 12.0));
      await tester.pumpAndSettle();

      // 14. Darkroom: Non-Destructive Re-Develop + A/B Curtain + Overview Recipe Deep Link
      controller.selectFilmStock(FilmStockId.nostalgicSun);
      await tester.runAsync(
        () => controller.redevelopSelectedCaptureWithActiveRecipe(),
      );
      controller.toggleSplitCompare();
      for (final ratio in const <double>[0.25, 0.65, 0.46]) {
        controller.setSplitCompareRatio(ratio);
        await captureVideoFrames(holdFrames: 2);
      }
      await tester.pumpAndSettle();
      await tester.ensureVisible(infoButton);
      await tester.tap(infoButton);
      await tester.pumpAndSettle();
      if (find
          .byKey(const Key('recipe_deep_link_text_field'))
          .evaluate()
          .isEmpty) {
        final deepLinkToggle = find.byKey(
          const Key('darkroom_toggle_deeplink_button'),
        );
        await tester.ensureVisible(deepLinkToggle);
        await tester.tap(deepLinkToggle);
        await tester.pumpAndSettle();
      }
      await captureScreen('14_raw_darkroom_split_deeplink.png');
      await tester.ensureVisible(infoButton);
      await tester.tap(infoButton);
      await tester.pumpAndSettle();
      controller.toggleSplitCompare();

      // 15. Engine & Pipeline Settings Sheet (showcasing AUTO EXPOSURE + MONITORING)
      controller.selectWorkspace(WorkspaceTab.diagnostics);
      await tester.pumpAndSettle();
      final benchSceneAnchor = find.byKey(
        const Key('bench_scene_colorCheckerStudio'),
      );
      if (benchSceneAnchor.evaluate().isNotEmpty) {
        await Scrollable.ensureVisible(
          benchSceneAnchor.evaluate().first,
          alignment: 0.90,
        );
        await tester.pumpAndSettle();
      }
      await captureScreen('15_pipeline_diagnostics.png');

      // 16. Viewfinder: Black & White Emulsion with Colored Glass Contrast Chips (Classic B&W + Red Filter)
      controller
        ..selectWorkspace(WorkspaceTab.viewfinder)
        ..selectFilmStock(FilmStockId.classicBw)
        ..setMonoContrastFilter(MonoContrastGlassFilter.red);
      await tester.pumpAndSettle();
      await captureScreen('16_viewfinder_mono_glass_chips_classic_bw.png');

      // 17. Viewfinder: Frame Lines Brightline Overlay + Focus Reticle
      controller.selectFilmStock(FilmStockId.chrome64);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).focalStopNearest(50)!,
      );
      controller.setFramingViewMode(FramingViewMode.frameLines);
      await controller.tapFocusAndMeterAt(const Offset(0.5, 0.45));
      await tester.pumpAndSettle();
      await captureScreen('17_viewfinder_framelines_and_focus_reticle.png');

      // 18. Viewfinder: Cinema Video Mode with Red Shutter & 10-Bit Log REC Badge
      await controller.clearTapFocusReticle();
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
        ..selectWorkspace(WorkspaceTab.viewfinder);
      await controller.clearTapFocusReticle();
      await controller.loadFilmRoll(capacity: FilmRollCapacity.exp24);
      controller.selectScenePreset(
        SyntheticScenePreset.highContrastArchitecture,
      );
      await tester.runAsync(controller.triggerShutterCapture);
      controller.selectScenePreset(SyntheticScenePreset.colorCheckerStudio);
      await tester.runAsync(controller.triggerShutterCapture);
      controller
        ..selectCapturedFrame(0)
        ..selectWorkspace(WorkspaceTab.darkroom);
      await controller.rewindFilmRoll();
      await controller.developRewoundRoll(pushPull: FilmPushPullStop.push1);
      await precacheCurrentImages();
      await captureScreen('19_darkroom_film_roll_contact_sheet.png');

      // 19b. Darkroom: Soft-Delete Quick Undo Banner + Trash Sheet Drawer
      await controller.trashSelectedRollItem();
      await precacheCurrentImages();
      final moreTrashMenuBtn = find.byKey(const Key('darkroom_more_button'));
      await tester.ensureVisible(moreTrashMenuBtn);
      await tester.tap(moreTrashMenuBtn);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('darkroom_toggle_trash_button')));
      await tester.pumpAndSettle();
      await captureScreen('19b_darkroom_trash_sheet_open.png');
      await controller.restoreAllTrashedItems();
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('trash_close_sheet_button')));
      await tester.pumpAndSettle();

      // 20. 60fps Lens Crop Zoom, Quick Video Record Morph, Orientation Rotation & Stock Strip Scroll
      controller
        ..setLogRecordingCapability(available: false)
        ..selectScenePreset(SyntheticScenePreset.colorCheckerStudio)
        ..selectFilmStock(FilmStockId.chrome64);
      controller.selectFocalStop(
        container.read(filmicStudioControllerProvider).defaultFocalStop!,
      );
      controller.selectWorkspace(WorkspaceTab.viewfinder);
      await precacheCurrentImages();
      final availableStops = container
          .read(filmicStudioControllerProvider)
          .focalStops;
      for (final stop in availableStops) {
        final pillFinder = find.byKey(Key('lens_pill_${stop.focalLabel}'));
        if (pillFinder.evaluate().isNotEmpty) {
          await tester.tap(pillFinder);
          await stepAnimationFrames(steps: 12);
        }
      }
      // Quick Video Record Button direct start & stop without mode switch
      await tester.tap(find.byKey(const Key('quick_video_record_button')));
      await stepAnimationFrames(steps: 12);
      for (int sec = 1; sec <= 3; sec++) {
        controller.advanceRecordingElapsed(
          Duration(seconds: sec),
          droppedFrames: 0,
        );
        await stepAnimationFrames(steps: 8);
      }
      await tester.runAsync(() => controller.stopVideoCapture());
      await stepAnimationFrames(steps: 14);
      // Device Orientation counter-rotation (0 -> 90 -> 270 -> 0)
      for (final vector in const <GravityVector>[
        GravityVector(
          x: -1.0,
          y: 0.0,
          z: 0.0,
          source: GravitySource.accelerometer,
        ),
        GravityVector(
          x: 1.0,
          y: 0.0,
          z: 0.0,
          source: GravitySource.accelerometer,
        ),
        GravityVector(
          x: 0.0,
          y: -1.0,
          z: 0.0,
          source: GravitySource.accelerometer,
        ),
      ]) {
        controller.updateGravity(vector);
        await stepAnimationFrames(steps: 14);
      }
      // Viewfinder momentum swipe fling & stock strip scrubbing
      await tester.fling(
        find.byKey(const Key('focus_exposure_hud_gesture_area')),
        const Offset(-160.0, 0.0),
        1200.0,
      );
      for (int i = 0; i < 20; i++) {
        await precacheCurrentImages(settle: false);
        await stepAnimationFrames(steps: 1);
      }
      final stripGesture = await tester.startGesture(
        tester.getCenter(find.byKey(const Key('quick_film_stock_strip'))),
      );
      for (int i = 0; i < 6; i++) {
        await stripGesture.moveBy(const Offset(-36.0, 0.0));
        await precacheCurrentImages(settle: false);
        await stepAnimationFrames(steps: 2);
      }
      await stripGesture.up();
      await stepAnimationFrames(steps: 8);
      await tester.pumpAndSettle();
    },
    timeout: const Timeout(Duration(minutes: 5)),
  );
}
