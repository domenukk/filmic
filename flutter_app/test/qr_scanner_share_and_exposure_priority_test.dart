import 'dart:convert';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/recipe_qr_share_sheet.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

Uint8List _renderQrPngViaRust(FilmicBridgeService bridge, String payload) {
  final matrix = bridge.encodeQrMatrix(payload);
  const quiet = 4;
  const scale = 8;
  final total = matrix.width + quiet * 2;
  final side = total * scale;
  final rgb = Uint8List(side * side * 3)..fillRange(0, side * side * 3, 255);
  for (var my = 0; my < matrix.width; my++) {
    for (var mx = 0; mx < matrix.width; mx++) {
      if (matrix.modules[my * matrix.width + mx] != 0) {
        final px0 = (mx + quiet) * scale;
        final py0 = (my + quiet) * scale;
        for (var dy = 0; dy < scale; dy++) {
          final row = (py0 + dy) * side * 3;
          for (var dx = 0; dx < scale; dx++) {
            final idx = row + (px0 + dx) * 3;
            rgb[idx] = 12;
            rgb[idx + 1] = 12;
            rgb[idx + 2] = 14;
          }
        }
      }
    }
  }
  final bmp = bridge.computeBmpForTestRgb(rgb: rgb, width: side, height: side);
  return bmp;
}

extension _TestBmpEncoderX on FilmicBridgeService {
  Uint8List computeBmpForTestRgb({
    required Uint8List rgb,
    required int width,
    required int height,
  }) {
    final rowStride = ((width * 3 + 3) ~/ 4) * 4;
    final pixelBytes = rowStride * height;
    const headerSize = 54;
    final fileSize = headerSize + pixelBytes;
    final out = Uint8List(fileSize);
    final bd = ByteData.sublistView(out);
    out[0] = 0x42; // 'B'
    out[1] = 0x4D; // 'M'
    bd.setUint32(2, fileSize, Endian.little);
    bd.setUint32(10, headerSize, Endian.little);
    bd.setUint32(14, 40, Endian.little);
    bd.setInt32(18, width, Endian.little);
    bd.setInt32(22, height, Endian.little);
    bd.setUint16(26, 1, Endian.little);
    bd.setUint16(28, 24, Endian.little);
    bd.setUint32(34, pixelBytes, Endian.little);
    for (var y = 0; y < height; y++) {
      final srcRow = (height - 1 - y) * width * 3;
      final dstRow = headerSize + y * rowStride;
      for (var x = 0; x < width; x++) {
        out[dstRow + x * 3] = rgb[srcRow + x * 3 + 2];
        out[dstRow + x * 3 + 1] = rgb[srcRow + x * 3 + 1];
        out[dstRow + x * 3 + 2] = rgb[srcRow + x * 3];
      }
    }
    return out;
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group(
      'Viewfinder QR scanner, QR Share Sheet, Vignette Shape & Exposure Priority',
      () {
    testWidgets(
      'Viewfinder scans Recipe QR Card, safe URL QR, and unsafe-scheme QR safely',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        var clipboardText = '';
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
          if (call.method == 'Clipboard.setData') {
            final args = call.arguments as Map<Object?, Object?>?;
            clipboardText = (args?['text'] as String?) ?? '';
          }
          if (call.method == 'Clipboard.getData') {
            return <String, dynamic>{'text': clipboardText};
          }
          return null;
        });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });

        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(createTestStorageLocations()),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(
          () =>
              ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench),
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: ViewfinderWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();

        const bridge = FilmicBridgeService();
        final customRecipe =
            bridge.presetForStock(FilmStockId.golden200).recipe.copyWith(
                  name: 'Kyoto Dusk',
                  vignetteAmount: 0.42,
                  vignetteMidpoint: 0.35,
                  vignetteFeather: 0.80,
                );
        final cardPng = await tester.runAsync(
          () => ctrl.renderRecipeQrCardBytes(
            recipeOverride: customRecipe,
            style: RecipeQrCardStyle.obsidian,
          ),
        );
        expect(cardPng, isNotNull);
        expect(cardPng!.length, greaterThan(1000));

        // 1. Scan real rendered Recipe QR Card PNG -> reticle & floating pill appear.
        final recipeDetection = await tester.runAsync(
          () => ctrl.scanViewfinderFrameForQr(encodedImageBytes: cardPng),
        );
        expect(recipeDetection, isNotNull);
        expect(recipeDetection!.kind, equals(QrPayloadKind.filmicRecipe));
        expect(recipeDetection.displayLabel, equals('Kyoto Dusk'));
        await tester.pumpAndSettle();

        expect(
          find.byKey(FilmicQrAndExposureKeys.viewfinderQrReticle),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicQrAndExposureKeys.viewfinderQrPill),
          findsOneWidget,
        );
        expect(find.textContaining('Kyoto Dusk'), findsOneWidget);

        // Tap action pill -> applies Film Sim live (including vignette shape) & saves to library.
        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.viewfinderQrActionButton),
        );
        await tester.pumpAndSettle();

        final appliedState = container.read(filmicStudioControllerProvider);
        expect(appliedState.activeRecipe.name, equals('Kyoto Dusk'));
        expect(appliedState.activeRecipe.vignetteAmount, closeTo(0.42, 1e-3));
        expect(appliedState.activeRecipe.vignetteMidpoint, closeTo(0.35, 1e-3));
        expect(appliedState.activeRecipe.vignetteFeather, closeTo(0.80, 1e-3));
        expect(appliedState.detectedViewfinderQr, isNull);
        expect(
          appliedState.savedFilmicRecipes.any(
            (e) => e.recipe.name == 'Kyoto Dusk',
          ),
          isTrue,
        );

        // 2. Scan a safe web URL QR -> tapping launches via allowlisted launcher.
        Uri? launchedUri;
        ctrl.debugQrUrlLauncherOverride = (uri) async {
          launchedUri = uri;
          return true;
        };
        final webQrBmp =
            _renderQrPngViaRust(bridge, 'https://example.com/film-guide');
        final webDetection = await tester.runAsync(
          () => ctrl.scanViewfinderFrameForQr(encodedImageBytes: webQrBmp),
        );
        expect(webDetection, isNotNull);
        expect(webDetection!.kind, equals(QrPayloadKind.webUrl));
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.viewfinderQrActionButton),
        );
        await tester.pumpAndSettle();
        expect(
          launchedUri?.toString(),
          equals('https://example.com/film-guide'),
        );

        // 3. Scan an unsafe javascript: QR -> classified as PlainText, never launched, copied safely.
        launchedUri = null;
        final unsafeBmp = _renderQrPngViaRust(bridge, 'javascript:alert(1)');
        final unsafeDetection = await tester.runAsync(
          () => ctrl.scanViewfinderFrameForQr(encodedImageBytes: unsafeBmp),
        );
        expect(unsafeDetection, isNotNull);
        expect(unsafeDetection!.kind, equals(QrPayloadKind.plainText));
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.viewfinderQrActionButton),
        );
        await tester.pumpAndSettle();
        expect(launchedUri, isNull);
        expect(clipboardText, equals('javascript:alert(1)'));

        // 4. Disabling QR Scanner clears detections and blocks scans.
        ctrl.setQrScannerEnabled(false);
        await tester.pumpAndSettle();
        final blocked = await tester.runAsync(
          () => ctrl.scanViewfinderFrameForQr(encodedImageBytes: webQrBmp),
        );
        expect(blocked, isNull);
        expect(
          container.read(filmicStudioControllerProvider).qrScannerEnabled,
          isFalse,
        );
      },
    );

    testWidgets(
      'Share Film Sim QR Sheet renders vector QR, copies clickable https link, and switches card style',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        var clipboardText = '';
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
          if (call.method == 'Clipboard.setData') {
            final args = call.arguments as Map<Object?, Object?>?;
            clipboardText = (args?['text'] as String?) ?? '';
          }
          return null;
        });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });

        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(createTestStorageLocations()),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(
          () =>
              ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench),
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: Builder(
                  builder: (context) => ElevatedButton(
                    onPressed: () => showRecipeQrShareSheet(
                      context,
                      controller: ctrl,
                    ),
                    child: const Text('Open Share'),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.text('Open Share'));
        await tester.pumpAndSettle();

        expect(
          find.byKey(FilmicQrAndExposureKeys.shareRecipeQrSheet),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicQrAndExposureKeys.shareRecipeQrCode),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.shareRecipeQrCopyLinkButton),
        );
        await tester.pumpAndSettle();
        expect(
          clipboardText,
          startsWith('https://domenukk.github.io/filmic/app/?recipe='),
        );

        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.shareRecipeQrLightCardChip),
        );
        await tester.pumpAndSettle();

        final lightCardBytes = await tester.runAsync(
          () => ctrl.renderRecipeQrCardBytes(
            style: RecipeQrCardStyle.galleryWhite,
          ),
        );
        expect(lightCardBytes, isNotNull);
        const bridge = FilmicBridgeService();
        final roundTrip = bridge.extractRecipeFromPhotoBytes(lightCardBytes!);
        expect(
          roundTrip.name,
          equals(
            container.read(filmicStudioControllerProvider).activeRecipe.name,
          ),
        );
      },
    );

    testWidgets(
      'Vignette Midpoint & Feather dials appear progressively and update FilmRecipe',
      (tester) async {
        const bridge = FilmicBridgeService();
        var recipe = bridge.defaultRecipe().copyWith(vignetteAmount: 0.0);

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => SingleChildScrollView(
                  child: GrainAndOpticsPanel(
                    recipe: recipe,
                    onUpdateRecipe: (next) => setState(() => recipe = next),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(FilmicQrAndExposureKeys.opticDialVignetteMidpoint),
          findsNothing,
        );
        expect(
          find.byKey(FilmicQrAndExposureKeys.opticDialVignetteFeather),
          findsNothing,
        );

        recipe = recipe.copyWith(vignetteAmount: 0.45);
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => SingleChildScrollView(
                  child: GrainAndOpticsPanel(
                    recipe: recipe,
                    onUpdateRecipe: (next) => setState(() => recipe = next),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(FilmicQrAndExposureKeys.opticDialVignetteMidpoint),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicQrAndExposureKeys.opticDialVignetteFeather),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Exposure Priority (AE / Tv / ISO / M), expanded guardrails, and live stock mini-thumbnails work end-to-end',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(createTestStorageLocations()),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(
          () =>
              ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench),
        );

        // 1. Live stock catalog mini-thumbnails render for all 12 built-in stocks.
        final thumbs = await tester.runAsync(
          ctrl.renderStockCatalogThumbnailsForCurrentSource,
        );
        expect(thumbs, isNotNull);
        expect(thumbs!.length, greaterThanOrEqualTo(12));
        expect(thumbs['chrome-64'], isNotNull);
        expect(thumbs['chrome-64']!.length, greaterThan(54));

        // 2. Exposure Priority modes (`Tv` Shutter Priority and `ISO` Priority).
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: ViewfinderWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pumpAndSettle();

        ctrl.selectManualDial(ManualDialParameter.shutterSpeed);
        await tester.pumpAndSettle();

        // Inline expanded MAX Shutter chip exists alongside MIN Shutter.
        expect(
          find.byKey(FilmicQrAndExposureKeys.dialsMaxShutterChip('s1_250')),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.dialsMinShutterChip('s1_15')),
          findsOneWidget,
        );

        // Tap Tv lock chip -> Shutter Priority active, shutter adjustments stay in Tv.
        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.dialExposureModeTvChip),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).exposureControlMode,
          equals(ExposureControlMode.shutterPriority),
        );
        expect(
          container.read(filmicStudioControllerProvider).isAutoExposure,
          isTrue,
        );
        final topReadoutTv = tester.widget<Text>(
          find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
        );
        expect(topReadoutTv.data, contains('Tv'));

        await tester.runAsync(
          () => ctrl.setManualSensorExposure(shutterSpeedSeconds: 1.0 / 500.0),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).exposureControlMode,
          equals(ExposureControlMode.shutterPriority),
        );
        expect(
          container.read(filmicStudioControllerProvider).shutterSpeedS,
          closeTo(1.0 / 500.0, 1e-4),
        );

        // Tap ISO priority chip -> ISO Priority active, ISO adjustments stay in ISO.
        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.dialExposureModeIsoChip),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).exposureControlMode,
          equals(ExposureControlMode.isoPriority),
        );
        expect(
          container.read(filmicStudioControllerProvider).isAutoExposure,
          isTrue,
        );
        final topReadoutIso = tester.widget<Text>(
          find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
        );
        expect(topReadoutIso.data, contains('ISO'));

        await tester.runAsync(() => ctrl.setManualSensorExposure(iso: 800));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).exposureControlMode,
          equals(ExposureControlMode.isoPriority),
        );
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.iso,
          equals(800),
        );

        // Return to AE and verify inline expanded MIN ISO chip.
        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.dialExposureModeAutoChip),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).exposureControlMode,
          equals(ExposureControlMode.auto),
        );
        ctrl.selectManualDial(ManualDialParameter.isoSensitivity);
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicQrAndExposureKeys.dialsMinIsoChip('iso800')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Native Android Y-plane QR detection JSON populates viewfinder overlay and rejects malformed JSON',
      (tester) async {
        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(createTestStorageLocations()),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(
          () =>
              ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench),
        );

        const bridge = FilmicBridgeService();
        final recipe =
            bridge.presetForStock(FilmStockId.chrome64).recipe.copyWith(
                  name: 'Android Y-Plane Chrome',
                );
        final shareUrl = bridge.preferredShareLink(recipe);

        // Malformed and NaN-bounds JSON strings are ignored safely.
        ctrl.applyNativeQrDetectionJsonForTesting('{not-json');
        ctrl.applyNativeQrDetectionJsonForTesting(
          '{"payload":"https://example.com","kind":"WebUrl",'
          '"display_label":"example.com","subtitle":"Open Link",'
          '"recipe_json":null,"bounds_norm":[0.1,0.2,1e999]}',
        );
        expect(
          container.read(filmicStudioControllerProvider).detectedViewfinderQr,
          isNull,
        );

        // Valid JSON from `scanQrFromYPlaneDirectNative` updates state & applies Film Sim.
        final validJson = jsonEncode(<String, Object?>{
          'payload': shareUrl,
          'kind': 'FilmicRecipe',
          'display_label': 'Android Y-Plane Chrome',
          'subtitle': 'Film Sim · CR-64',
          'recipe_json': bridge.toJson(recipe),
          'bounds_norm': <double>[0.18, 0.22, 0.76, 0.78],
        });
        ctrl.applyNativeQrDetectionJsonForTesting(validJson);
        final detected =
            container.read(filmicStudioControllerProvider).detectedViewfinderQr;
        expect(detected, isNotNull);
        expect(detected!.kind, equals(QrPayloadKind.filmicRecipe));
        expect(detected.displayLabel, equals('Android Y-Plane Chrome'));

        final applied = await tester.runAsync(ctrl.activateDetectedQrAction);
        expect(applied, isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          equals('Android Y-Plane Chrome'),
        );
      },
    );
  });
}
