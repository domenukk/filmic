import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:filmic/src/core/utils/fmc_media_naming.dart';
import 'package:filmic/src/core/widgets/filmic_photo_frame_vector_icons.dart';
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewportSize = Size(430, 932);
const double _screenshotPixelRatio = 2.0;
const int _minExportedJpegBytes = 1000;
const Duration photoFrameShortSettleDelay = Duration(milliseconds: 40);
const Duration _recipeEditDelay = Duration(milliseconds: 50);
const double photoFrameTestFocalMm = 35.0;
const double _testApertureF = 1.4;
const int _testUtcYear = 2026;
const int _testUtcMonth = 11;
const int _testUtcDay = 4;
const int _testRollFrameNumber = 4;
const int _testDefaultRollNumber = 7;
const double _editedExposureComp = 1.15;
const double _editedContrast = 1.35;
const double _redevelopExposureComp = -0.85;
const double _redevelopSaturation = 1.45;

Future<void> maybeSaveFrameTestScreenshot(
  WidgetTester tester,
  GlobalKey boundaryKey,
  Directory? outDir,
  String filename,
) async {
  if (outDir == null) {
    return;
  }
  final shellFinder = find.byType(FilmicStudioShell);
  if (shellFinder.evaluate().isNotEmpty) {
    final shellContext = tester.element(shellFinder);
    final container = ProviderScope.containerOf(shellContext, listen: false);
    final controller = container.read(filmicStudioControllerProvider.notifier);
    final state = container.read(filmicStudioControllerProvider);
    await tester.runAsync(() async {
      final liveFrame = state.liveFrame;
      if (liveFrame != null) {
        if (liveFrame.gradedBmpBytes.isNotEmpty) {
          await GaplessBmpImage.prewarmCache(liveFrame.gradedBmpBytes);
          await precacheImage(
            MemoryImage(liveFrame.gradedBmpBytes),
            shellContext,
          );
        }
        if (liveFrame.ungradedBmpBytes.isNotEmpty) {
          await GaplessBmpImage.prewarmCache(liveFrame.ungradedBmpBytes);
          await precacheImage(
            MemoryImage(liveFrame.ungradedBmpBytes),
            shellContext,
          );
        }
      }
      final selectedCapture = state.selectedCapture;
      if (selectedCapture != null) {
        final displayPreview = controller.resolveDarkroomDisplayPreviewBytes(
          selectedCapture,
        );
        if (displayPreview.isNotEmpty) {
          await GaplessBmpImage.prewarmCache(displayPreview);
          await precacheImage(MemoryImage(displayPreview), shellContext);
        }
        if (selectedCapture.summary.previewBmpBytes.isNotEmpty) {
          await GaplessBmpImage.prewarmCache(
            selectedCapture.summary.previewBmpBytes,
          );
          await precacheImage(
            MemoryImage(selectedCapture.summary.previewBmpBytes),
            shellContext,
          );
        }
      }
      for (final entry in state.capturedRoll) {
        if (entry.summary.previewBmpBytes.isNotEmpty) {
          await precacheImage(
            ResizeImage(
              MemoryImage(entry.summary.previewBmpBytes),
              width: LayoutConstants.contactSheetThumbCacheWidth,
            ),
            shellContext,
          );
        }
      }
    });
    await tester.pumpAndSettle();
  }
  final boundary =
      boundaryKey.currentContext?.findRenderObject() as RenderRepaintBoundary?;
  if (boundary == null) {
    return;
  }
  await tester.runAsync(() async {
    final image = await boundary.toImage(pixelRatio: _screenshotPixelRatio);
    final byteData = await image.toByteData(format: ui.ImageByteFormat.png);
    image.dispose();
    if (byteData != null) {
      if (!outDir.existsSync()) {
        outDir.createSync(recursive: true);
      }
      File(
        '${outDir.path}/$filename',
      ).writeAsBytesSync(byteData.buffer.asUint8List());
    }
  });
}

Future<(ProviderContainer, FilmicStudioController, GlobalKey, Directory?)>
mountFilmicFrameTestApp(
  WidgetTester tester,
  StorageLocations locations, {
  Size surfaceSize = _phoneViewportSize,
}) async {
  installDefaultMockCameraChannel();
  await tester.binding.setSurfaceSize(surfaceSize);
  addTearDown(() => tester.binding.setSurfaceSize(null));

  final screenshotEnv = Platform.environment['FILMIC_VERIFY_FRAMES_DIR'];
  final outDir = screenshotEnv != null ? Directory(screenshotEnv) : null;
  final boundaryKey = GlobalKey();

  await tester.pumpWidget(
    ProviderScope(
      overrides: <Override>[storageOverride(locations)],
      child: RepaintBoundary(key: boundaryKey, child: const FilmicCameraApp()),
    ),
  );
  await tester.pump();

  final container = ProviderScope.containerOf(
    tester.element(find.byType(FilmicCameraApp)),
  );
  final controller = container.read(filmicStudioControllerProvider.notifier);
  return (container, controller, boundaryKey, outDir);
}

Future<void> _verifyDarkroomPresetLoop(
  WidgetTester tester, {
  required ProviderContainer container,
  required FilmicStudioController controller,
  required StorageLocations locations,
  required GlobalKey boundaryKey,
  required Directory? outDir,
  required int unframedPreviewLen,
}) async {
  await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
  await tester.pumpAndSettle();
  final toggleFrameBtn = find.byKey(
    const Key('darkroom_toggle_photo_frame_button'),
  );
  await tester.ensureVisible(toggleFrameBtn);
  await tester.pump();
  await tester.tap(toggleFrameBtn);
  await tester.pumpAndSettle();
  final frameBarFinder = find.byKey(const Key('darkroom_frame_style_bar'));
  await tester.ensureVisible(frameBarFinder);
  await tester.pumpAndSettle();
  expect(frameBarFinder, findsOneWidget);

  for (final preset in <PhotoFramePreset>[
    PhotoFramePreset.galleryWhite,
    PhotoFramePreset.obsidianMatte,
    PhotoFramePreset.instantCaption,
    PhotoFramePreset.filmRebate35mm,
  ]) {
    final presetFinder = find.byKey(
      Key('darkroom_frame_preset_${preset.name}'),
    );
    await tester.ensureVisible(presetFinder);
    await tester.pumpAndSettle();
    await tester.tap(presetFinder);
    await tester.pumpAndSettle();

    final state = container.read(filmicStudioControllerProvider);
    expect(controller.effectivePhotoFrameConfig.preset, equals(preset));
    expect(state.selectedCapture?.frameConfigOverride?.preset, equals(preset));
    // Darkroom per-photo frame edit leaves global camera default untouched.
    expect(state.photoFrameConfig.preset, equals(PhotoFramePreset.off));
    expect(state.filmRollSession.printWithBorders, isFalse);

    final framedPreview = controller.resolveDarkroomDisplayPreviewBytes(
      state.selectedCapture!,
    );
    expect(framedPreview.length, greaterThan(unframedPreviewLen));
    await tester.runAsync(
      () => Future<void>.delayed(photoFrameShortSettleDelay),
    );
    await tester.pump();

    final exportDir = Directory('${locations.exportsDir}/${preset.name}')
      ..createSync(recursive: true);
    final bundle = await controller.exportSelectedCaptureBundle(
      exportDirOverride: exportDir.path,
    );
    expect(bundle, isNotNull);
    final exportedBytes = File(bundle!.jpgPath).readAsBytesSync();
    expect(exportedBytes.length, greaterThan(_minExportedJpegBytes));
    expect(
      utf8.decode(exportedBytes, allowMalformed: true),
      contains('FILMIC-BORDER:Chrome 64|'),
    );

    if (outDir != null) {
      if (!outDir.existsSync()) {
        outDir.createSync(recursive: true);
      }
      File(
        '${outDir.path}/exported_${preset.name}.jpg',
      ).writeAsBytesSync(exportedBytes);
    }
    await maybeSaveFrameTestScreenshot(
      tester,
      boundaryKey,
      outDir,
      'darkroom_frame_${preset.name}.png',
    );
  }
}

Future<void> _verifyRecipeInvalidationAndFramedCameraRollAutoSave(
  WidgetTester tester, {
  required ProviderContainer container,
  required FilmicStudioController controller,
  required StorageLocations locations,
  required CapturedFrameRecord unframedCapture,
}) async {
  final recordWithoutRoll = CapturedFrameRecord(
    id: unframedCapture.id,
    timestampIso: unframedCapture.timestampIso,
    captureMode: unframedCapture.captureMode,
    stockPreset: unframedCapture.stockPreset,
    recipeSnapshot: unframedCapture.recipeSnapshot,
    developed: unframedCapture.developed,
    shutterSpeedS: unframedCapture.shutterSpeedS,
    focusDistanceM: unframedCapture.focusDistanceM,
    lensFocalMm: photoFrameTestFocalMm,
    lensApertureF: _testApertureF,
    capturedAt: DateTime.utc(_testUtcYear, _testUtcMonth, _testUtcDay),
    rollFrameNumber: _testRollFrameNumber,
  );
  final fallbackSpec =
      const PhotoFrameConfig(
        preset: PhotoFramePreset.galleryWhite,
        showCaptionLabel: true,
      ).buildSpecForCapture(
        recordWithoutRoll,
        defaultRollNumber: _testDefaultRollNumber,
      );
  expect(fallbackSpec.captionLabel, equals('ROLL #7 · 4A'));

  controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
  await tester.pumpAndSettle();

  final beforeEditCapture = container
      .read(filmicStudioControllerProvider)
      .selectedCapture!;
  final framedBeforeEdit = Uint8List.fromList(
    controller.resolveDarkroomDisplayPreviewBytes(beforeEditCapture),
  );
  controller.openSelectedPhotoInFilmLab();
  controller.updateRecipe(
    container
        .read(filmicStudioControllerProvider)
        .activeRecipe
        .copyWith(
          exposureCompensation: _editedExposureComp,
          contrast: _editedContrast,
        ),
  );
  await tester.runAsync(() => Future<void>.delayed(_recipeEditDelay));
  await tester.pumpAndSettle();

  final afterEditCapture = container
      .read(filmicStudioControllerProvider)
      .selectedCapture!;
  final framedAfterEdit = Uint8List.fromList(
    controller.resolveDarkroomDisplayPreviewBytes(afterEditCapture),
  );
  expect(framedAfterEdit, isNot(equals(framedBeforeEdit)));

  // Full-resolution Darkroom redevelopment (`_redevelopCapture`) also invalidates cached framed BMP.
  controller.finishPhotoEdit(keepChanges: true);
  await tester.pumpAndSettle();
  controller.updateRecipe(
    container
        .read(filmicStudioControllerProvider)
        .activeRecipe
        .copyWith(
          exposureCompensation: _redevelopExposureComp,
          saturation: _redevelopSaturation,
        ),
  );
  await tester.runAsync(() async {
    await controller.redevelopSelectedCaptureWithActiveRecipe();
    await controller.waitForPendingCaptureFlushes();
  });
  await tester.pumpAndSettle();
  final afterRedevelopCapture = container
      .read(filmicStudioControllerProvider)
      .selectedCapture!;
  final framedAfterRedevelop = controller.resolveDarkroomDisplayPreviewBytes(
    afterRedevelopCapture,
  );
  expect(framedAfterRedevelop, isNot(equals(framedAfterEdit)));

  await _verifySecondCaptureFramedCameraRollAutoSave(
    tester,
    container: container,
    controller: controller,
    locations: locations,
  );
}

Future<void> _verifySecondCaptureFramedCameraRollAutoSave(
  WidgetTester tester, {
  required ProviderContainer container,
  required FilmicStudioController controller,
  required StorageLocations locations,
}) async {
  controller.selectWorkspace(WorkspaceTab.viewfinder);
  await tester.pumpAndSettle();
  // Darkroom frame edit stayed isolated to FRM-0001; enable global camera default for FRM-0002.
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.off),
  );
  controller.setGlobalPhotoFramePreset(PhotoFramePreset.galleryWhite);
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.galleryWhite),
  );
  expect(
    container
        .read(filmicStudioControllerProvider)
        .filmRollSession
        .printWithBorders,
    isTrue,
  );
  await tester.pumpAndSettle();
  await controller.triggerShutterCapture();
  await tester.pumpAndSettle();
  await controller.waitForPendingCaptureFlushes();
  await tester.runAsync(() => Future<void>.delayed(photoFrameShortSettleDelay));

  final secondCapture = container
      .read(filmicStudioControllerProvider)
      .capturedRoll
      .first;
  expect(secondCapture.id, equals('FRM-0002'));
  expect(
    secondCapture.effectiveExportBasename,
    startsWith('${FmcMediaNaming.prefix}_'),
  );
  final internalUnframedJpeg = await controller.loadDevelopedJpeg('FRM-0002');
  expect(
    utf8.decode(internalUnframedJpeg, allowMalformed: true),
    isNot(contains('FILMIC-BORDER:')),
  );

  final rollFramedCopy = File(
    '${locations.rollDir}/FRM-0002/framed_camera_roll.jpg',
  );
  expect(rollFramedCopy.existsSync(), isFalse);

  final autoSavedFramedFile = File(
    '${locations.exportsDir}/${secondCapture.effectiveExportBasename}.jpg',
  );
  expect(autoSavedFramedFile.existsSync(), isTrue);
  final autoSavedFramedBytes = autoSavedFramedFile.readAsBytesSync();
  expect(
    utf8.decode(autoSavedFramedBytes, allowMalformed: true),
    contains('FILMIC-BORDER:Chrome 64|'),
  );
  expect(
    autoSavedFramedBytes.length,
    isNot(equals(internalUnframedJpeg.length)),
  );
}

Future<void> _testViewfinderAndFilmLabFrameBadges(WidgetTester tester) async {
  final locations = createTestStorageLocations();
  final (container, controller, _, _) = await mountFilmicFrameTestApp(
    tester,
    locations,
  );

  await controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  await tester.pumpAndSettle();

  // Open ProToolsHudBar in Viewfinder; badge is hidden while PhotoFramePreset.off.
  await tester.tap(find.byKey(const Key('toggle_viewfinder_tools_button')));
  await tester.pumpAndSettle();
  const proHudBadgeKey = Key(StringConstants.proHudFrameBadgeKey);
  expect(find.byKey(proHudBadgeKey), findsNothing);

  // Enable GalleryWhite -> pro_hud_frame_badge renders icon-only PhotoFramePresetVectorIcon and cycles on tap.
  controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
  await tester.pumpAndSettle();
  expect(find.byKey(proHudBadgeKey), findsOneWidget);
  expect(find.text('FRM · GAL'), findsNothing);
  expect(
    tester
        .widget<PhotoFramePresetVectorIcon>(
          find.descendant(
            of: find.byKey(proHudBadgeKey),
            matching: find.byType(PhotoFramePresetVectorIcon),
          ),
        )
        .preset,
    equals(PhotoFramePreset.galleryWhite),
  );

  await tester.tap(find.byKey(proHudBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.obsidianMatte),
  );
  expect(
    tester
        .widget<PhotoFramePresetVectorIcon>(
          find.descendant(
            of: find.byKey(proHudBadgeKey),
            matching: find.byType(PhotoFramePresetVectorIcon),
          ),
        )
        .preset,
    equals(PhotoFramePreset.obsidianMatte),
  );

  await tester.tap(find.byKey(proHudBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.instantCaption),
  );
  expect(
    tester
        .widget<PhotoFramePresetVectorIcon>(
          find.descendant(
            of: find.byKey(proHudBadgeKey),
            matching: find.byType(PhotoFramePresetVectorIcon),
          ),
        )
        .preset,
    equals(PhotoFramePreset.instantCaption),
  );

  await tester.tap(find.byKey(proHudBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.filmRebate35mm),
  );
  expect(
    tester
        .widget<PhotoFramePresetVectorIcon>(
          find.descendant(
            of: find.byKey(proHudBadgeKey),
            matching: find.byType(PhotoFramePresetVectorIcon),
          ),
        )
        .preset,
    equals(PhotoFramePreset.filmRebate35mm),
  );

  await tester.tap(find.byKey(proHudBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.galleryWhite),
  );

  // Long-press resets to PhotoFramePreset.off and hides pro_hud_frame_badge.
  await tester.longPress(find.byKey(proHudBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.off),
  );
  expect(find.byKey(proHudBadgeKey), findsNothing);

  await _verifyFilmLabActiveFrameBadge(
    tester,
    container: container,
    controller: controller,
  );
  await _verifyRewoundRollFramedAutoSave(
    tester,
    container: container,
    controller: controller,
    locations: locations,
  );
}

Future<void> _verifyFilmLabActiveFrameBadge(
  WidgetTester tester, {
  required ProviderContainer container,
  required FilmicStudioController controller,
}) async {
  controller.selectWorkspace(WorkspaceTab.filmLab);
  await tester.pumpAndSettle();

  const filmLabBadgeKey = Key(StringConstants.filmLabActiveFrameBadgeKey);
  expect(find.byKey(filmLabBadgeKey), findsNothing);

  controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
  await tester.pumpAndSettle();
  expect(find.byKey(filmLabBadgeKey), findsOneWidget);
  expect(find.text('FRM · GAL'), findsNothing);
  expect(
    tester
        .widget<PhotoFramePresetVectorIcon>(
          find.descendant(
            of: find.byKey(filmLabBadgeKey),
            matching: find.byType(PhotoFramePresetVectorIcon),
          ),
        )
        .preset,
    equals(PhotoFramePreset.galleryWhite),
  );

  await tester.tap(find.byKey(filmLabBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.obsidianMatte),
  );

  await tester.tap(find.byKey(filmLabBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.instantCaption),
  );

  await tester.tap(find.byKey(filmLabBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.filmRebate35mm),
  );

  await tester.tap(find.byKey(filmLabBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.galleryWhite),
  );

  await tester.longPress(find.byKey(filmLabBadgeKey));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).photoFrameConfig.preset,
    equals(PhotoFramePreset.off),
  );
  expect(find.byKey(filmLabBadgeKey), findsNothing);
}

Future<void> _verifyRewoundRollFramedAutoSave(
  WidgetTester tester, {
  required ProviderContainer container,
  required FilmicStudioController controller,
  required StorageLocations locations,
}) async {
  controller.selectWorkspace(WorkspaceTab.viewfinder);
  controller.setPhotoFramePreset(PhotoFramePreset.filmRebate35mm);
  await controller.loadFilmRoll(
    capacity: FilmRollCapacity.exp24,
    noPeeking: true,
  );
  await tester.pumpAndSettle();

  await controller.triggerShutterCapture();
  await tester.pumpAndSettle();
  await controller.waitForPendingCaptureFlushes();

  final firstRollCapture = container
      .read(filmicStudioControllerProvider)
      .capturedRoll
      .first;
  expect(firstRollCapture.id, equals('FRM-0001'));
  expect(
    firstRollCapture.effectiveExportBasename,
    startsWith('${FmcMediaNaming.prefix}_'),
  );

  // While No Peeking is active, system Camera Roll auto-save is deferred until development.
  final deferredAutoSave = File(
    '${locations.exportsDir}/${firstRollCapture.effectiveExportBasename}.jpg',
  );
  expect(deferredAutoSave.existsSync(), isFalse);

  await controller.rewindFilmRoll();
  await tester.runAsync(
    () => controller.developRewoundRoll(pushPull: FilmPushPullStop.boxSpeed),
  );
  await tester.pumpAndSettle();

  final internalJpeg = await controller.loadDevelopedJpeg('FRM-0001');
  expect(
    utf8.decode(internalJpeg, allowMalformed: true),
    isNot(contains('FILMIC-BORDER:')),
  );
  final rollFramedCopy = File(
    '${locations.rollDir}/FRM-0001/framed_camera_roll.jpg',
  );
  expect(rollFramedCopy.existsSync(), isFalse);
  expect(deferredAutoSave.existsSync(), isTrue);
  expect(
    utf8.decode(deferredAutoSave.readAsBytesSync(), allowMalformed: true),
    contains('FILMIC-BORDER:'),
  );
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    await loadSystemFontsForScreenshots();
  });

  group('Photo Frames & Film Simulation Border Imprints (Rust SSOT + UI)', () {
    testWidgets(
      'renders Gallery, Obsidian, Instant, and 35mm frames in Darkroom and exports framed JPEGs with Film Sim & EXIF',
      (tester) async {
        final locations = createTestStorageLocations();
        final (container, controller, boundaryKey, outDir) =
            await mountFilmicFrameTestApp(tester, locations);

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        controller.selectFilmStock(FilmStockId.chrome64);
        await tester.pumpAndSettle();

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();
        await controller.waitForPendingCaptureFlushes();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        final unframedCapture = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        await _verifyDarkroomPresetLoop(
          tester,
          container: container,
          controller: controller,
          locations: locations,
          boundaryKey: boundaryKey,
          outDir: outDir,
          unframedPreviewLen: unframedCapture.summary.previewBmpBytes.length,
        );

        await controller.setPrintWithBorders(false);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .photoFrameConfig
              .preset,
          equals(PhotoFramePreset.off),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmRollSession
              .printWithBorders,
          isFalse,
        );

        await _verifyRecipeInvalidationAndFramedCameraRollAutoSave(
          tester,
          container: container,
          controller: controller,
          locations: locations,
          unframedCapture: unframedCapture,
        );
      },
    );

    testWidgets(
      'surfaces active Photo Frame badges in ProToolsHudBar and FilmLabWorkspacePreviewStack with tap cycle and long-press reset',
      _testViewfinderAndFilmLabFrameBadges,
    );

    testWidgets(
      'marks selected photo hasUnsavedEdits when changing active frame preset or metadata toggles in Darkroom and Film Lab photo edit',
      (tester) async {
        final locations = createTestStorageLocations();
        final (container, controller, _, _) = await mountFilmicFrameTestApp(
          tester,
          locations,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pumpAndSettle();

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();
        await controller.waitForPendingCaptureFlushes();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        bool currentUnsaved() => container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .hasUnsavedEdits;

        expect(currentUnsaved(), isFalse);

        // Same preset (`off`) and metadata toggles while frames are disabled are no-ops on dirty state.
        controller.setPhotoFramePreset(PhotoFramePreset.off);
        expect(currentUnsaved(), isFalse);
        controller.setPhotoFrameShowCaptionLabel(false);
        expect(currentUnsaved(), isFalse);

        // Switching to a different preset in Darkroom marks `hasUnsavedEdits == true`.
        controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
        expect(currentUnsaved(), isTrue);

        // Saving clears `hasUnsavedEdits`; re-applying the same preset remains a no-op.
        await tester.runAsync(() => controller.saveSelectedCaptureToLibrary());
        await tester.pumpAndSettle();
        expect(currentUnsaved(), isFalse);
        controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
        expect(currentUnsaved(), isFalse);

        // Toggling `setPhotoFrameShowExposureMetadata` while a frame preset is active sets `hasUnsavedEdits == true`.
        controller.setPhotoFrameShowExposureMetadata(false);
        expect(currentUnsaved(), isTrue);

        // Clearing dirty state and editing the photo in Film Lab also marks frame preset & caption changes dirty.
        await tester.runAsync(() => controller.saveSelectedCaptureToLibrary());
        await tester.pumpAndSettle();
        expect(currentUnsaved(), isFalse);

        controller.openSelectedPhotoInFilmLab();
        await tester.pumpAndSettle();
        controller.setPhotoFramePreset(PhotoFramePreset.obsidianMatte);
        expect(currentUnsaved(), isTrue);

        await tester.runAsync(() => controller.saveSelectedCaptureToLibrary());
        await tester.pumpAndSettle();
        expect(currentUnsaved(), isFalse);
        controller.setPhotoFrameShowFilmSimulation(false);
        expect(currentUnsaved(), isTrue);
      },
    );
  });
}
