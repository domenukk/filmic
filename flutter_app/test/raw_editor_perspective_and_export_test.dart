import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/features/film_lab/optics_perspective_and_format_widgets.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/photo_import_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _syntheticWidth = 96;
const int _syntheticHeight = 64;
const int _bmpWidthOffset = 18;
const int _bmpHeightOffset = 22;
const int _iso100 = 100;
const int _iso200 = 200;
const double _shutter125 = 1.0 / 125.0;
const double _shutter200 = 1.0 / 200.0;
const double _shutter250 = 1.0 / 250.0;
const double _focus1p5m = 1.5;
const double _focus2p0m = 2.0;
const int _jpegQuality90 = 90;
const int _jpegQuality92 = 92;
const double _cropFactor2x = 2.0;
const double _cropFactor1p5x = 1.5;
const double _cropFactor1x = 1.0;
const double _horizonRoll5p5Deg = 5.5;
const double _vendorHorizonRollDeg = 1.8;
const double _vendorKeystonePitch = -0.10;
const double _vendorExposureEv = 0.25;
const double _vendorShadowLift = 0.15;
const int _minExportedPhotoBytes = 1024;
const int _vendorPreviewMaxLongEdgePx = 640;
const double _vendorFrameFocalMm = 35.0;
const double _vendorFrameApertureF = 2.0;
const double _fineTolerance = 1e-4;
const double _recipeRoundTripTolerance = 1e-3;
const Duration _previewSettleDelay = Duration(milliseconds: 50);
const Timeout _vendorRawTestTimeout = Timeout(Duration(seconds: 90));
const String _rawCorpusDirPath = '../captures/raw_corpus';
const String _vendorExportDirPrefix = 'filmic_vendor_raw_';
const String _syntheticExportDirPrefix = 'filmic_synth_raw_';
const String _syntheticRawFileNamePrefix = 'synthetic_vendor_';
const String _vendorCaptionLabel = 'VENDOR RAW';

typedef _VendorRawCase = ({
  String file,
  String rawExt,
  FilmStockId stock,
  PhotoFileFormat format,
  PhotoFramePreset frame,
});

const List<_VendorRawCase> _vendorRawCases = <_VendorRawCase>[
  // Largest 24.3 MP sensor first so peak decode executes on an unfragmented heap.
  (
    file: 'playraw_birthday_lowlight.nef',
    rawExt: '.nef',
    stock: FilmStockId.classicBw,
    format: PhotoFileFormat.jpeg,
    frame: PhotoFramePreset.off,
  ),
  (
    file: 'canon_eos_6d.cr2',
    rawExt: '.cr2',
    stock: FilmStockId.golden200,
    format: PhotoFileFormat.jpeg,
    frame: PhotoFramePreset.galleryWhite,
  ),
  (
    file: 'playraw_sunset_portrait_rw2.rw2',
    rawExt: '.rw2',
    stock: FilmStockId.nostalgicSun,
    format: PhotoFileFormat.jxl,
    frame: PhotoFramePreset.off,
  ),
  (
    file: 'olympus_em10.orf',
    rawExt: '.orf',
    stock: FilmStockId.chrome64,
    format: PhotoFileFormat.webp,
    frame: PhotoFramePreset.off,
  ),
  (
    file: 'sony_a7s.arw',
    rawExt: '.arw',
    stock: FilmStockId.streetNeg,
    format: PhotoFileFormat.jpeg,
    frame: PhotoFramePreset.filmRebate35mm,
  ),
];

(int, int) _readBmpDimensions(List<int> bmpBytes) {
  final bd = ByteData.sublistView(Uint8List.fromList(bmpBytes));
  final w = bd.getInt32(_bmpWidthOffset, Endian.little);
  final h = bd.getInt32(_bmpHeightOffset, Endian.little).abs();
  return (w, h);
}

BigInt _openAndVerifyVendorRawSession({
  required FilmicBridgeService bridge,
  required File rawFile,
  required _VendorRawCase vendorCase,
  required FilmRecipe baseRecipe,
}) {
  final rawBytes = rawFile.readAsBytesSync();
  expect(
    PhotoImportService.isRawPhoto(fileName: vendorCase.file, bytes: rawBytes),
    isTrue,
    reason: 'Failed sniffing RAW header for ${vendorCase.file}',
  );
  expect(
    FilmicRecipeIoService.sniffRawNegativeContainer(rawBytes).ext,
    equals(vendorCase.rawExt),
    reason: 'Expected ${vendorCase.rawExt} container for ${vendorCase.file}',
  );
  final metadata = bridge.inspectDngMetadata(rawBytes);
  expect(metadata.width, greaterThan(0));
  expect(metadata.height, greaterThan(0));

  final session = bridge.openDngPreviewSession(
    dngBytes: rawBytes,
    recipe: baseRecipe,
    maxLongEdge: _vendorPreviewMaxLongEdgePx,
  );
  expect(session.width, greaterThan(0));
  expect(session.height, greaterThan(0));
  return session.sessionId;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel();
  });

  group('Multi-RAW Import, Presets, Perspective, Compare & Export', () {
    for (final vendorCase in _vendorRawCases) {
      test(
        'Loads and exports real vendor RAW ${vendorCase.file} (${vendorCase.rawExt}) with ${vendorCase.format.extension.toUpperCase()} export',
        () async {
          final corpusDir = Directory(_rawCorpusDirPath);
          if (!corpusDir.existsSync()) {
            return;
          }
          final rawFile = File('${corpusDir.path}/${vendorCase.file}');
          if (!rawFile.existsSync()) {
            return;
          }
          const bridge = FilmicBridgeService();
          final locations = createTestStorageLocations();
          final recipeIo = FilmicRecipeIoService(locations: locations);
          final exportDir = Directory.systemTemp.createTempSync(
            _vendorExportDirPrefix,
          );
          BigInt? sessionId;
          try {
            final stockPreset = bridge.presetForStock(vendorCase.stock);
            final editedRecipe = stockPreset.recipe
                .withHorizonRollDeg(_vendorHorizonRollDeg)
                .withKeystonePitch(_vendorKeystonePitch)
                .copyWith(
                  exposureCompensation: _vendorExposureEv,
                  shadowLift: _vendorShadowLift,
                  filmStock: vendorCase.stock,
                );

            sessionId = _openAndVerifyVendorRawSession(
              bridge: bridge,
              rawFile: rawFile,
              vendorCase: vendorCase,
              baseRecipe: stockPreset.recipe,
            );
            final gradedPreview = bridge.gradeDngPreviewSession(
              sessionId: sessionId,
              recipe: editedRecipe,
              stockId: vendorCase.stock,
              jpegQuality: _jpegQuality90,
            );
            bridge.closeDngPreviewSession(sessionId);
            sessionId = null;

            expect(gradedPreview.width, greaterThan(0));
            expect(gradedPreview.height, greaterThan(0));
            expect(gradedPreview.previewBmpBytes, isNotEmpty);
            expect(gradedPreview.ungradedBmpBytes, isNotEmpty);

            final encodedPhoto =
                vendorCase.format == PhotoFileFormat.jpeg &&
                    gradedPreview.jpegBytes.isNotEmpty
                ? gradedPreview.jpegBytes
                : bridge
                      .developEncodedPhoto(
                        encodedBytes: gradedPreview.jpegBytes.isNotEmpty
                            ? gradedPreview.jpegBytes
                            : gradedPreview.previewBmpBytes,
                        recipe: bridge
                            .presetForStock(FilmStockId.standard)
                            .recipe,
                        stockId: null,
                        jpegQuality: _jpegQuality90,
                        format: vendorCase.format.toRust,
                      )
                      .jpegBytes;
            final finalPhotoBytes = vendorCase.frame == PhotoFramePreset.off
                ? encodedPhoto
                : bridge.renderFramedPhoto(
                    photoBytes: encodedPhoto,
                    spec: PhotoFrameSpec(
                      style: vendorCase.frame.rustStyle,
                      filmSimulation: stockPreset.name,
                      stockCode: stockPreset.code,
                      focalLengthMm: _vendorFrameFocalMm,
                      apertureFNumber: _vendorFrameApertureF,
                      shutterSpeedS: _shutter125,
                      iso: editedRecipe.iso,
                      captionLabel: _vendorCaptionLabel,
                      showFilmSimulation: true,
                      showExposureMetadata: true,
                      showCaptionLabel: true,
                    ),
                    recipe: editedRecipe,
                    stockId: vendorCase.stock,
                    format: vendorCase.format.toRust,
                    quality: _jpegQuality90,
                  );

            final frameStem = vendorCase.file.split('.').first;
            final rawBytesForExport = rawFile.readAsBytesSync();
            final bundle = recipeIo.exportCaptureBundle(
              frameId: frameStem,
              jpegBytes: finalPhotoBytes,
              serializedFilmicJson: bridge.toJson(editedRecipe),
              dngBytes: rawBytesForExport,
              exportDirOverride: exportDir.path,
            );
            expect(
              File(bundle.jpgPath).lengthSync(),
              greaterThan(_minExportedPhotoBytes),
            );
            expect(File(bundle.filmicSidecarPath).existsSync(), isTrue);
            expect(bundle.dngPath, isNotNull);
            expect(
              bundle.dngPath!.toLowerCase().endsWith(vendorCase.rawExt),
              isTrue,
              reason:
                  'Expected ${vendorCase.rawExt} negative extension for ${vendorCase.file}, got ${bundle.dngPath}',
            );

            final standaloneNeg = recipeIo.exportRawNegative(
              frameId: frameStem,
              dngBytes: rawBytesForExport,
              exportDirOverride: exportDir.path,
            );
            expect(
              standaloneNeg.toLowerCase().endsWith(vendorCase.rawExt),
              isTrue,
            );

            final outPhotoBytes = File(bundle.jpgPath).readAsBytesSync();
            final sniffedOut = FilmicRecipeIoService.sniffEncodedImageContainer(
              outPhotoBytes,
            );
            expect(sniffedOut.ext, '.${vendorCase.format.extension}');
          } finally {
            if (sessionId != null) {
              bridge.closeDngPreviewSession(sessionId);
            }
            PaintingBinding.instance.imageCache.clear();
            PaintingBinding.instance.imageCache.clearLiveImages();
            if (exportDir.existsSync()) {
              exportDir.deleteSync(recursive: true);
            }
          }
        },
        timeout: _vendorRawTestTimeout,
      );
    }

    test(
      'Header-sniffed RAW import strips live camera overlays/EV overrides and recovers embedded DNG XMP recipe',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final bridge = container.read(filmicBridgeServiceProvider);

        final rawDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _syntheticWidth,
          height: _syntheticHeight,
          iso: 200,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.5,
        );
        expect(
          PhotoImportService.isRawPhoto(
            fileName: 'opaque_uri_photo.jpg',
            bytes: rawDng,
          ),
          isTrue,
        );

        // Simulate live camera monitoring overlays + manual EV override active on viewfinder.
        controller
          ..selectFilmStock(FilmStockId.golden200)
          ..setExposureCompensation(-2.0);
        final pollutedLive = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(
              peakingSensitivity: 0.85,
              zebraStripesEnabled: true,
              falseColorEnabled: true,
            );
        controller.updateRecipe(pollutedLive);
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isTrue,
        );

        // Import RAW bytes even when given a fallback `.jpg` filename.
        final ok = controller.importExternalPhotoBytes(
          bytes: rawDng,
          fileName: 'opaque_uri_photo.jpg',
          openInFilmLab: true,
        );
        expect(ok, isTrue);
        await controller.waitForPendingCaptureFlushes();

        final importedState = container.read(filmicStudioControllerProvider);
        final imported = importedState.selectedCapture!;
        expect(imported.captureMode, CaptureMode.singleRawDng);
        expect(imported.summary.hasNegative, isTrue);
        expect(imported.recipeSnapshot.peakingSensitivity, equals(0.0));
        expect(imported.recipeSnapshot.zebraStripesEnabled, isFalse);
        expect(imported.recipeSnapshot.falseColorEnabled, isFalse);
        expect(
          imported.recipeSnapshot.exposureCompensation,
          closeTo(
            importedState.activeStockPreset.recipe.exposureCompensation,
            1e-4,
          ),
        );

        // Edit in Film Lab with perspective + tone + Chrome 64 preset, commit, export bundle, and re-import DNG.
        controller.selectFilmStock(FilmStockId.chrome64);
        final currentLook = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        controller.updateRecipe(
          currentLook
              .withHorizonRollDeg(3.2)
              .withKeystonePitch(-0.18)
              .withKeystoneYaw(0.12)
              .copyWith(
                exposureCompensation: 0.35,
                shadowLift: 0.22,
                highlightRolloff: 0.25,
                filmStock: FilmStockId.chrome64,
              ),
        );
        controller.finishPhotoEdit(keepChanges: true);
        await controller.waitForPendingCaptureFlushes();

        final exportDir = Directory.systemTemp.createTempSync('filmic_raw_rt_');
        addTearDown(() => exportDir.deleteSync(recursive: true));
        final bundle = await controller.exportSelectedCaptureBundle(
          exportDirOverride: exportDir.path,
        );
        expect(bundle, isNotNull);
        expect(bundle!.dngPath, isNotNull);
        expect(bundle.dngPath!.endsWith('.dng'), isTrue);

        // Switch camera to Classic B&W, then re-import the exported DNG -> must recover Chrome 64 + perspective!
        controller.selectFilmStock(FilmStockId.classicBw);
        final reimportedOk = controller.importExternalPhotoFile(
          bundle.dngPath!,
        );
        expect(reimportedOk, isTrue);
        await controller.waitForPendingCaptureFlushes();

        final reimported = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(reimported.stockPreset.id, FilmStockId.chrome64);
        expect(reimported.recipeSnapshot.horizonRollDeg, closeTo(3.2, 1e-3));
        expect(reimported.recipeSnapshot.keystonePitch, closeTo(-0.18, 1e-3));
        expect(reimported.recipeSnapshot.keystoneYaw, closeTo(0.12, 1e-3));
        expect(
          reimported.recipeSnapshot.exposureCompensation,
          closeTo(0.35, 1e-3),
        );
      },
    );

    test(
      'Cropped & aspect-masked RAW preview in Film Lab keeps Before/After ungradedBmpBytes pixel-aligned',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final bridge = container.read(filmicBridgeServiceProvider);

        final rawDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.highContrastArchitecture,
          width: _syntheticWidth,
          height: _syntheticHeight,
          iso: _iso100,
          shutterSpeedS: _shutter250,
          focusDistanceM: _focus2p0m,
        );
        expect(
          controller.importExternalPhotoBytes(
            bytes: rawDng,
            fileName: 'architecture.dng',
            openInFilmLab: true,
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();

        // Apply 1:1 square aspect mask + 1.5x crop + horizon + vertical tilt in Film Lab.
        controller.setFramingCropFactor(_cropFactor1p5x);
        final base = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        controller.updateRecipe(
          base
              .copyWith(framingMask: FramingAspectRatio.ratio1x1.toRust())
              .withHorizonRollDeg(-2.5)
              .withKeystonePitch(0.20),
        );
        await Future<void>.delayed(_previewSettleDelay);

        final edited = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final (gradedW, gradedH) = _readBmpDimensions(
          edited.summary.previewBmpBytes,
        );
        expect(gradedW, equals(gradedH));
        expect(edited.summary.ungradedBmpBytes, isNotEmpty);
        final (ungradedW, ungradedH) = _readBmpDimensions(
          edited.summary.ungradedBmpBytes,
        );
        expect(ungradedW, equals(gradedW));
        expect(ungradedH, equals(gradedH));
      },
    );

    test(
      'Controller imports, edits perspective, frames, and exports RAW bundles across JPEG, WebP, and JXL',
      () async {
        for (final vendorCase in _vendorRawCases) {
          final container = createTestContainer();
          final exportDir = Directory.systemTemp.createTempSync(
            _syntheticExportDirPrefix,
          );
          try {
            final controller = container.read(
              filmicStudioControllerProvider.notifier,
            );
            final bridge = container.read(filmicBridgeServiceProvider);
            final rawDng = bridge.exportSyntheticDng(
              scene: SyntheticScenePreset.colorCheckerStudio,
              width: _syntheticWidth,
              height: _syntheticHeight,
              iso: _iso200,
              shutterSpeedS: _shutter125,
              focusDistanceM: _focus1p5m,
            );
            final tempRawPath =
                '${exportDir.path}/$_syntheticRawFileNamePrefix${vendorCase.stock.name}.dng';
            File(tempRawPath).writeAsBytesSync(rawDng);

            controller
              ..setPhotoFileFormat(vendorCase.format)
              ..selectFilmStock(vendorCase.stock);
            expect(
              controller.importExternalPhotoFile(
                tempRawPath,
                openInFilmLab: true,
              ),
              isTrue,
            );
            await controller.waitForPendingCaptureFlushes();

            final active = container
                .read(filmicStudioControllerProvider)
                .activeRecipe;
            controller.updateRecipe(
              active
                  .withHorizonRollDeg(_vendorHorizonRollDeg)
                  .withKeystonePitch(_vendorKeystonePitch)
                  .copyWith(
                    exposureCompensation: _vendorExposureEv,
                    shadowLift: _vendorShadowLift,
                  ),
            );
            controller.finishPhotoEdit(keepChanges: true);
            await controller.waitForPendingCaptureFlushes();

            controller.setPhotoFramePreset(vendorCase.frame);
            final bundle = await controller.exportSelectedCaptureBundle(
              exportDirOverride: exportDir.path,
            );
            expect(bundle, isNotNull);
            expect(
              File(bundle!.jpgPath).lengthSync(),
              greaterThan(_minExportedPhotoBytes),
            );
            expect(bundle.dngPath, isNotNull);
            expect(
              bundle.dngPath!.toLowerCase().endsWith(
                AppConstants.dngFileExtension,
              ),
              isTrue,
            );
            final standaloneNeg = await controller.exportSelectedRawNegative(
              exportDirOverride: exportDir.path,
            );
            expect(standaloneNeg, isNotNull);
            expect(
              standaloneNeg!.toLowerCase().endsWith(
                AppConstants.dngFileExtension,
              ),
              isTrue,
            );
            final outPhotoBytes = File(bundle.jpgPath).readAsBytesSync();
            final sniffedOut = FilmicRecipeIoService.sniffEncodedImageContainer(
              outPhotoBytes,
            );
            expect(sniffedOut.ext, '.${vendorCase.format.extension}');
          } finally {
            container.dispose();
            PaintingBinding.instance.imageCache.clear();
            PaintingBinding.instance.imageCache.clearLiveImages();
            if (exportDir.existsSync()) {
              exportDir.deleteSync(recursive: true);
            }
          }
        }
      },
      timeout: _vendorRawTestTimeout,
    );

    testWidgets(
      'Scrubbing Horizon / Perspective dials projects architectural alignment grid, and Darkroom filmstrip keeps 1-tap Import visible',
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
        final bridge = container.read(filmicBridgeServiceProvider);

        final rawDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: _syntheticWidth,
          height: _syntheticHeight,
          iso: 200,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.5,
        );
        controller.importExternalPhotoBytes(
          bytes: rawDng,
          fileName: 'portrait.dng',
          openInFilmLab: true,
        );
        await tester.pumpAndSettle();

        expect(find.byType(PerspectiveAlignmentGridOverlay), findsNothing);

        // Open Grain & Optics section and drag the Horizon dial.
        controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pumpAndSettle();

        final horizonDial = find.byKey(FilmicFilmLabKeys.opticDialHorizonRoll);
        await tester.scrollUntilVisible(
          horizonDial,
          180.0,
          scrollable: find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
            matching: find.byWidgetPredicate(
              (w) => w is Scrollable && w.axisDirection == AxisDirection.down,
            ),
          ),
        );
        await tester.pumpAndSettle();

        final gesture = await tester.startGesture(
          tester.getCenter(horizonDial),
        );
        await gesture.moveBy(const Offset(40.0, 0.0));
        await tester.pump();
        expect(find.byType(PerspectiveAlignmentGridOverlay), findsOneWidget);
        // Must reuse the single StudioStagePositionedFrame without painting a second opaque ColoredBox over the photo!
        expect(find.byType(StudioStagePositionedFrame), findsOneWidget);
        final gridRect = tester.getRect(
          find.byType(PerspectiveAlignmentGridOverlay),
        );
        expect(
          gridRect.width / gridRect.height,
          closeTo(_syntheticWidth / _syntheticHeight, 0.02),
        );

        await gesture.up();
        await tester.pumpAndSettle();
        expect(find.byType(PerspectiveAlignmentGridOverlay), findsNothing);

        // Commit photo edit -> returns to non-empty Darkroom with 1-tap Contact Sheet Import visible!
        controller.finishPhotoEdit(keepChanges: true);
        await tester.pumpAndSettle();

        expect(
          find.byKey(FilmicDarkroomKeys.contactSheetImportButton),
          findsOneWidget,
        );
      },
    );

    test(
      'Non-RAW JPEG edit preserves uncropped baseline across Aspect (1:1 -> 16:9 -> Off) and Crop (2x -> 1x) round-trips',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final bridge = container.read(filmicBridgeServiceProvider);

        final rawDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _syntheticWidth,
          height: _syntheticHeight,
          iso: _iso100,
          shutterSpeedS: _shutter125,
          focusDistanceM: _focus1p5m,
        );
        final baseJpeg = bridge
            .developDngFileBytes(
              dngBytes: rawDng,
              recipe: container
                  .read(filmicStudioControllerProvider)
                  .activeStockPreset
                  .recipe,
              stockId: FilmStockId.standard,
              jpegQuality: _jpegQuality92,
            )
            .jpegBytes;

        expect(
          controller.importExternalPhotoBytes(
            bytes: baseJpeg,
            fileName: 'non_raw_3x2.jpg',
            openInFilmLab: true,
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();

        final initial = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(initial.summary.hasNegative, isFalse);
        final origW = initial.summary.width;
        final origH = initial.summary.height;
        expect(origW, equals(_syntheticWidth));
        expect(origH, equals(_syntheticHeight));

        // 1:1 square -> 16:9 -> 2.0x crop -> reset back to 1.0x + Off inside Session 1.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(framingMask: FramingAspectRatio.ratio1x1.toRust()),
        );
        await Future<void>.delayed(_previewSettleDelay);
        final square = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final (sqW, sqH) = _readBmpDimensions(square.summary.previewBmpBytes);
        expect(sqW, equals(origH));
        expect(sqH, equals(origH));

        controller
          ..setFramingCropFactor(_cropFactor2x)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(framingMask: FramingAspectRatio.ratio16x9.toRust()),
          );
        await Future<void>.delayed(_previewSettleDelay);
        final wide = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final (wideW, wideH) = _readBmpDimensions(wide.summary.previewBmpBytes);
        expect(wideW, greaterThan(wideH));

        controller
          ..setFramingCropFactor(_cropFactor1x)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(framingMask: FramingAspectRatio.openGate.toRust()),
          );
        await Future<void>.delayed(_previewSettleDelay);
        final restored = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final (restW, restH) = _readBmpDimensions(
          restored.summary.previewBmpBytes,
        );
        final (restUngradedW, restUngradedH) = _readBmpDimensions(
          restored.summary.ungradedBmpBytes,
        );
        expect(restW, equals(origW));
        expect(restH, equals(origH));
        expect(restUngradedW, equals(origW));
        expect(restUngradedH, equals(origH));

        // Commit 1:1 in Session 1, then reopen in Session 2 and reset to Off -> must recover 3:2!
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(framingMask: FramingAspectRatio.ratio1x1.toRust()),
        );
        controller.finishPhotoEdit(keepChanges: true);
        await controller.waitForPendingCaptureFlushes();

        controller.openSelectedPhotoInFilmLab();
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(framingMask: FramingAspectRatio.openGate.toRust()),
        );
        await Future<void>.delayed(_previewSettleDelay);
        final session2Restored = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final (s2W, s2H) = _readBmpDimensions(
          session2Restored.summary.previewBmpBytes,
        );
        final (s2UngradedW, s2UngradedH) = _readBmpDimensions(
          session2Restored.summary.ungradedBmpBytes,
        );
        expect(s2W, equals(origW));
        expect(s2H, equals(origH));
        expect(s2UngradedW, equals(origW));
        expect(s2UngradedH, equals(origH));
      },
    );

    test(
      'Importing a second photo with openInFilmLab while already grading Photo A uses camera baseline and resets edit session cleanly',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final bridge = container.read(filmicBridgeServiceProvider);

        // Camera baseline is Golden 200 with openGate and 0° horizon.
        controller.selectFilmStock(FilmStockId.golden200);

        final rawDngA = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.highContrastArchitecture,
          width: _syntheticWidth,
          height: _syntheticHeight,
          iso: _iso100,
          shutterSpeedS: _shutter200,
          focusDistanceM: _focus2p0m,
        );
        final jpegA = bridge
            .developDngFileBytes(
              dngBytes: rawDngA,
              recipe: bridge.presetForStock(FilmStockId.standard).recipe,
              stockId: FilmStockId.standard,
              jpegQuality: _jpegQuality90,
            )
            .jpegBytes;
        final jpegB = bridge
            .developDngFileBytes(
              dngBytes: bridge.exportSyntheticDng(
                scene: SyntheticScenePreset.goldenHourPortrait,
                width: _syntheticWidth,
                height: _syntheticHeight,
                iso: _iso200,
                shutterSpeedS: _shutter125,
                focusDistanceM: _focus1p5m,
              ),
              recipe: bridge.presetForStock(FilmStockId.standard).recipe,
              stockId: FilmStockId.standard,
              jpegQuality: _jpegQuality90,
            )
            .jpegBytes;

        expect(
          controller.importExternalPhotoBytes(
            bytes: jpegA,
            fileName: 'photo_a.jpg',
            openInFilmLab: true,
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();
        final photoAId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;

        // Heavily edit Photo A in Film Lab (Classic B&W + 1:1 + +5.5° horizon).
        controller.selectFilmStock(FilmStockId.classicBw);
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                framingMask: FramingAspectRatio.ratio1x1.toRust(),
                filmStock: FilmStockId.classicBw,
              )
              .withHorizonRollDeg(_horizonRoll5p5Deg),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );

        // Drop/import Photo B with openInFilmLab: true while still grading Photo A!
        expect(
          controller.importExternalPhotoBytes(
            bytes: jpegB,
            fileName: 'photo_b.jpg',
            openInFilmLab: true,
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();

        final stateAfterB = container.read(filmicStudioControllerProvider);
        final photoB = stateAfterB.selectedCapture!;
        expect(photoB.id, isNot(equals(photoAId)));
        expect(stateAfterB.filmLabGradesSelectedPhoto, isTrue);
        // Photo B must inherit camera baseline (Golden 200, openGate, 0° horizon), NOT Photo A's edits!
        expect(photoB.stockPreset.id, equals(FilmStockId.golden200));
        expect(
          photoB.recipeSnapshot.typedFramingMask,
          equals(FramingAspectRatio.openGate),
        );
        expect(
          photoB.recipeSnapshot.horizonRollDeg,
          closeTo(0.0, _fineTolerance),
        );

        // Photo A's edits must have been cleanly committed before switching to Photo B.
        final committedA = stateAfterB.capturedRoll.firstWhere(
          (record) => record.id == photoAId,
        );
        expect(committedA.stockPreset.id, equals(FilmStockId.classicBw));
        expect(
          committedA.recipeSnapshot.horizonRollDeg,
          closeTo(_horizonRoll5p5Deg, _recipeRoundTripTolerance),
        );

        // Reverting an edit on Photo B must revert Photo B (not Photo A!).
        controller.selectFilmStock(FilmStockId.chrome64);
        controller.revertPhotoEdit();
        final revertedState = container.read(filmicStudioControllerProvider);
        expect(revertedState.selectedCapture!.id, equals(photoB.id));
        expect(
          revertedState.selectedCapture!.stockPreset.id,
          equals(FilmStockId.golden200),
        );
      },
    );
  });
}
