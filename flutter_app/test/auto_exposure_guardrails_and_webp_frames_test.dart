import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_models.dart' as hw_models;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'photo_frames_and_auto_exposure_limits_test.dart' hide main;
import 'test_support.dart';

const int _boundedIso800 = 800;
const double _shutterDenominator125 = 125.0;
const double _shutterTolerance = 1e-5;
const double _fineTolerance = 1e-6;
const double _meteredSlowShutterS = 0.25;
const int _meteredHighIso = 6400;
const double _sensorFastestShutterS = 1.0 / 8000.0;
const double _sensorSlowestShutterS = 1.0;
const int _sensorMinIso50 = 50;
const int _sensorMaxIso12800 = 12800;
const Size _compactAndroidPhoneViewport = Size(360, 640);
const Size _narrowPhoneGuardrailViewport = Size(360, 780);
const int _minRiffWebpHeaderBytes = 12;
const int _webpFormOffset = 8;
const int _webpFormEnd = 12;
const double _minCompactDarkroomTitleWidth = 72.0;

Future<void> _testAutoExposureGuardrailsEndToEnd(WidgetTester tester) async {
  final locations = createTestStorageLocations();
  final (container, controller, boundaryKey, outDir) =
      await mountFilmicFrameTestApp(tester, locations);

  await controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  controller.selectScenePreset(SyntheticScenePreset.neonNightStreet);
  await tester.pumpAndSettle();

  controller.selectWorkspace(WorkspaceTab.diagnostics);
  await tester.pumpAndSettle();

  await tester.ensureVisible(find.byKey(const Key('ae_max_iso_iso800')));
  await tester.tap(find.byKey(const Key('ae_max_iso_iso800')));
  await tester.pumpAndSettle();

  await tester.ensureVisible(find.byKey(const Key('ae_min_shutter_s1_125')));
  await tester.tap(find.byKey(const Key('ae_min_shutter_s1_125')));
  await tester.pumpAndSettle();

  await tester.ensureVisible(
    find.byKey(const Key('photo_frame_preset_galleryWhite')),
  );
  await tester.tap(find.byKey(const Key('photo_frame_preset_galleryWhite')));
  await tester.pumpAndSettle();

  await maybeSaveFrameTestScreenshot(
    tester,
    boundaryKey,
    outDir,
    'settings_auto_exposure_and_frames.png',
  );

  final state = container.read(filmicStudioControllerProvider);
  expect(state.isAutoExposure, isTrue);
  expect(state.activeRecipe.iso, equals(_boundedIso800));
  expect(
    state.shutterSpeedS,
    closeTo(1.0 / _shutterDenominator125, _shutterTolerance),
  );
  expect(state.isAutoExposureBounded, isTrue);
  expect(state.isAutoExposureShutterBounded, isTrue);
  expect(state.isAutoExposureIsoBounded, isTrue);

  await _verifyInlineManualDialsAndPersistence(
    tester,
    container: container,
    controller: controller,
    boundaryKey: boundaryKey,
    outDir: outDir,
  );
}

Future<void> _verifyInlineManualDialsAndPersistence(
  WidgetTester tester, {
  required ProviderContainer container,
  required FilmicStudioController controller,
  required GlobalKey boundaryKey,
  required Directory? outDir,
}) async {
  controller.selectWorkspace(WorkspaceTab.viewfinder);
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('dial_tab_shutterSpeed')));
  await tester.pumpAndSettle();

  final ssTabCell = tester.widget<DialSelectorCell>(
    find.ancestor(
      of: find.byKey(const Key('dial_tab_shutterSpeed')),
      matching: find.byType(DialSelectorCell),
    ),
  );
  expect(ssTabCell.isBounded, isTrue);
  expect(ssTabCell.limitTag, equals('≥1/125'));
  final reciprocalChip = find.byKey(
    const Key('dials_min_shutter_chip_reciprocalFocal'),
  );
  expect(reciprocalChip, findsOneWidget);

  // 1-tap Min Shutter lock inside ManualDialsStrip while staying in AUTO (AE),
  // 2nd tap toggles back to Off, 3rd tap locks 1/f again!
  await tester.tap(reciprocalChip);
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).isAutoExposure,
    isTrue,
  );
  expect(
    container
        .read(filmicStudioControllerProvider)
        .autoExposureGuardrails
        .minShutter,
    equals(MinShutterPreset.reciprocalFocal),
  );
  await tester.tap(reciprocalChip);
  await tester.pumpAndSettle();
  expect(
    container
        .read(filmicStudioControllerProvider)
        .autoExposureGuardrails
        .minShutter,
    equals(MinShutterPreset.off),
  );
  await tester.tap(reciprocalChip);
  await tester.pumpAndSettle();
  expect(
    container
        .read(filmicStudioControllerProvider)
        .autoExposureGuardrails
        .minShutter,
    equals(MinShutterPreset.reciprocalFocal),
  );
  expect(
    tester
        .widget<DialSelectorCell>(
          find.ancestor(
            of: find.byKey(const Key('dial_tab_shutterSpeed')),
            matching: find.byType(DialSelectorCell),
          ),
        )
        .limitTag,
    equals('≥1/f'),
  );

  await maybeSaveFrameTestScreenshot(
    tester,
    boundaryKey,
    outDir,
    'viewfinder_dials_min_shutter_inline.png',
  );

  await tester.tap(find.byKey(const Key('dial_tab_isoSensitivity')));
  await tester.pumpAndSettle();
  final isoTabCell = tester.widget<DialSelectorCell>(
    find.ancestor(
      of: find.byKey(const Key('dial_tab_isoSensitivity')),
      matching: find.byType(DialSelectorCell),
    ),
  );
  expect(isoTabCell.isBounded, isTrue);
  expect(isoTabCell.limitTag, equals('≤800'));
  final maxIso1600Chip = find.byKey(const Key('dials_max_iso_chip_iso1600'));
  expect(maxIso1600Chip, findsOneWidget);

  // 1-tap Max ISO lock/unlock right inside ManualDialsStrip while staying in AUTO (AE)!
  await tester.tap(maxIso1600Chip);
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).isAutoExposure,
    isTrue,
  );
  expect(
    container
        .read(filmicStudioControllerProvider)
        .autoExposureGuardrails
        .maxIso,
    equals(MaxIsoPreset.iso1600),
  );
  await tester.tap(maxIso1600Chip);
  await tester.pumpAndSettle();
  expect(
    container
        .read(filmicStudioControllerProvider)
        .autoExposureGuardrails
        .maxIso,
    equals(MaxIsoPreset.off),
  );
  await tester.tap(maxIso1600Chip);
  await tester.pumpAndSettle();
  expect(
    container
        .read(filmicStudioControllerProvider)
        .autoExposureGuardrails
        .maxIso,
    equals(MaxIsoPreset.iso1600),
  );
  expect(
    tester
        .widget<DialSelectorCell>(
          find.ancestor(
            of: find.byKey(const Key('dial_tab_isoSensitivity')),
            matching: find.byType(DialSelectorCell),
          ),
        )
        .limitTag,
    equals('≤1600'),
  );

  await maybeSaveFrameTestScreenshot(
    tester,
    boundaryKey,
    outDir,
    'viewfinder_dials_max_iso_inline.png',
  );

  // Toggling AUTO -> M must immediately hide DialGuardrailTallyRow on both SS and ISO.
  await tester.tap(find.byKey(const Key('toggle_auto_exposure_button')));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).isAutoExposure,
    isFalse,
  );
  expect(maxIso1600Chip, findsNothing);
  expect(reciprocalChip, findsNothing);
  await tester.tap(find.byKey(const Key('dial_tab_isoSensitivity')));
  await tester.pumpAndSettle();
  expect(maxIso1600Chip, findsNothing);
  expect(reciprocalChip, findsNothing);
  await tester.tap(find.byKey(const Key('toggle_auto_exposure_button')));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).isAutoExposure,
    isTrue,
  );

  // Verify Settings stays in sync with the 1-tap ManualDialsStrip locks.
  controller.selectWorkspace(WorkspaceTab.diagnostics);
  await tester.pumpAndSettle();
  await tester.ensureVisible(
    find.byKey(const Key('ae_min_shutter_reciprocalFocal')),
  );
  await tester.ensureVisible(find.byKey(const Key('ae_max_iso_iso1600')));

  final state = container.read(filmicStudioControllerProvider);
  expect(state.autoExposureGuardrails.maxIso, equals(MaxIsoPreset.iso1600));
  expect(
    state.autoExposureGuardrails.minShutter,
    equals(MinShutterPreset.reciprocalFocal),
  );

  final encodedReq = encodeCaptureRequest(
    const hw_models.HardwareCaptureRequest(
      mode: CaptureMode.singleRawDng,
      iso: _boundedIso800,
      shutterSpeedS: 1.0 / _shutterDenominator125,
      tiffOrientation: hw_models.TiffOrientation.normal,
      enforceBoundedExposure: true,
    ),
  );
  expect(encodedReq[HardwareCameraArg.enforceBoundedExposure], isTrue);

  final sensorCeilingSolved = solveBoundedAutoExposure(
    metered: const MeteredExposureInput(
      shutterS: _meteredSlowShutterS,
      iso: _meteredHighIso,
      focalLengthMm: photoFrameTestFocalMm,
    ),
    sensor: const SensorExposureCapabilities(
      minShutterS: _sensorFastestShutterS,
      maxShutterS: _sensorSlowestShutterS,
      minIso: _sensorMinIso50,
      maxIso: _sensorMaxIso12800,
    ),
    limits: const AutoExposureLimits(maxIso: _boundedIso800),
  );
  expect(sensorCeilingSolved.iso, equals(_boundedIso800));
  expect(
    sensorCeilingSolved.shutterSpeedS,
    closeTo(_sensorSlowestShutterS, _fineTolerance),
  );
  expect(sensorCeilingSolved.clampedIso, isTrue);
  expect(sensorCeilingSolved.clampedShutter, isTrue);

  final rollStore = container.read(captureRollStoreProvider);
  final persisted = await rollStore.loadCameraSession();
  expect(persisted, isNotNull);
  expect(
    persisted!.autoExposureGuardrails.maxIso,
    equals(MaxIsoPreset.iso1600),
  );
  expect(
    persisted.autoExposureGuardrails.minShutter,
    equals(MinShutterPreset.reciprocalFocal),
  );
  expect(
    persisted.photoFrameConfig.preset,
    equals(PhotoFramePreset.galleryWhite),
  );
}

bool _isRiffWebpContainer(Uint8List bytes) =>
    bytes.length >= _minRiffWebpHeaderBytes &&
    ascii.decode(bytes.sublist(0, 4), allowInvalid: true) == 'RIFF' &&
    ascii.decode(
          bytes.sublist(_webpFormOffset, _webpFormEnd),
          allowInvalid: true,
        ) ==
        'WEBP';

Future<void> _testWebpFramesBurstImportAndCompactExifBar(
  WidgetTester tester,
) async {
  final locations = createTestStorageLocations();
  final (container, controller, _, _) = await mountFilmicFrameTestApp(
    tester,
    locations,
    surfaceSize: _compactAndroidPhoneViewport,
  );
  await controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  controller.setPhotoFileFormat(PhotoFileFormat.webp);
  controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
  controller.selectFilmStock(FilmStockId.chrome64);
  controller.setCaptureMode(CaptureMode.burstStack4x);
  await tester.pumpAndSettle();

  await controller.triggerShutterCapture();
  await tester.pumpAndSettle();
  await controller.waitForPendingCaptureFlushes();
  await tester.runAsync(() => Future<void>.delayed(photoFrameShortSettleDelay));

  final burstCapture =
      container.read(filmicStudioControllerProvider).capturedRoll.first;
  expect(burstCapture.photoFormat, equals(PhotoFileFormat.webp));
  final unframedBurstWebp = await controller.loadDevelopedJpeg(burstCapture.id);
  expect(_isRiffWebpContainer(unframedBurstWebp), isTrue);

  final autoSavedFramedWebp = File(
    '${locations.exportsDir}/${burstCapture.effectiveExportBasename}.webp',
  );
  expect(autoSavedFramedWebp.existsSync(), isTrue);
  final framedWebpBytes = autoSavedFramedWebp.readAsBytesSync();
  expect(_isRiffWebpContainer(framedWebpBytes), isTrue);

  // Bracket HDR in WebP mode must also produce RIFF/WEBP bytes.
  controller.setCaptureMode(CaptureMode.bracketHdr3x);
  await controller.triggerShutterCapture();
  await tester.pumpAndSettle();
  await controller.waitForPendingCaptureFlushes();
  final bracketCapture =
      container.read(filmicStudioControllerProvider).capturedRoll.first;
  final bracketWebp = await controller.loadDevelopedJpeg(bracketCapture.id);
  expect(_isRiffWebpContainer(bracketWebp), isTrue);

  // Switch to another stock, then import the embedded recipe from the `.webp` path.
  controller.selectFilmStock(FilmStockId.tungsten800T);
  expect(
    container.read(filmicStudioControllerProvider).activeRecipe.filmStock,
    isNot(equals(FilmStockId.chrome64)),
  );
  expect(
    controller.importRecipeDeepLinkOrJson(autoSavedFramedWebp.path),
    isTrue,
  );
  expect(
    container.read(filmicStudioControllerProvider).activeRecipe.filmStock,
    equals(FilmStockId.chrome64),
  );

  // At 360x640dp, Darkroom selection title (`FRM-0002`) renders unclipped inside >= 80dp slot.
  controller.selectWorkspace(WorkspaceTab.darkroom);
  await tester.pumpAndSettle();
  expect(tester.takeException(), isNull);
  final titleFinder = find.byKey(const Key('darkroom_selection_title'));
  final titleWidget = tester.widget<Text>(titleFinder);
  expect(titleWidget.data, equals(bracketCapture.id));
  final titleParagraph = tester.renderObject<RenderParagraph>(titleFinder);
  expect(titleParagraph.didExceedMaxLines, isFalse);
  final summarySlotBox = tester.renderObject<RenderBox>(
    find.ancestor(of: titleFinder, matching: find.byType(Column)).first,
  );
  expect(
    summarySlotBox.size.width,
    greaterThanOrEqualTo(_minCompactDarkroomTitleWidth),
  );
}

Future<void> _testNarrowPhoneGuardrailRowZeroOverflow(
  WidgetTester tester,
) async {
  final locations = createTestStorageLocations();
  final (container, controller, _, _) = await mountFilmicFrameTestApp(
    tester,
    locations,
    surfaceSize: _narrowPhoneGuardrailViewport,
  );
  await controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  await tester.pumpAndSettle();

  await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).isAutoExposure,
    isTrue,
  );

  await tester.tap(find.byKey(const Key('dial_tab_shutterSpeed')));
  await tester.pumpAndSettle();
  expect(
    find.byKey(const Key('dials_min_shutter_chip_reciprocalFocal')),
    findsOneWidget,
  );
  expect(tester.takeException(), isNull);

  await tester.tap(find.byKey(const Key('dial_tab_isoSensitivity')));
  await tester.pumpAndSettle();
  expect(
    find.byKey(const Key('dials_max_iso_chip_iso1600')),
    findsOneWidget,
  );
  expect(tester.takeException(), isNull);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    await loadSystemFontsForScreenshots();
  });

  group(
    'Auto-Exposure Guardrails (Max ISO, Min Shutter, 1/f, Min ISO, Max Shutter)',
    () {
      testWidgets(
        'configures AE guardrails in Settings and ManualDialsStrip, clamps low-light & 1/f focal exposure, and persists across restarts',
        _testAutoExposureGuardrailsEndToEnd,
      );
      testWidgets(
        'renders DialGuardrailTallyRow on 360x780 narrow phone for SS and ISO in AUTO with zero RenderFlex overflow',
        _testNarrowPhoneGuardrailRowZeroOverflow,
      );
    },
  );

  group('WebP Bordered Frames, Burst/Bracket WebP & 360dp Darkroom EXIF Bar',
      () {
    testWidgets(
      'bordered WebP saves, synthetic burst/bracket WebP captures, .webp recipe import, and 360dp Darkroom EXIF bar layout',
      _testWebpFramesBurstImportAndCompactExifBar,
    );
  });
}
