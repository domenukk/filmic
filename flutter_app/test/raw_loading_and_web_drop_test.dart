import 'dart:convert';

import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/photo_import_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _testDngWidth = 80;
const int _testDngHeight = 60;
const int _testIso = 400;
const double _testShutterSpeedS = 1.0 / 125.0;
const double _testFocusDistanceM = 1.5;
const double _contrastTweak = 1.35;
const double _halationTweak = 0.40;
const String _testDngName = 'SYNTHETIC_SL2_SAMPLE.DNG';
const int _tiffHeaderBytes = 8;
const int _tiffLeByteOrderI = 0x49;
const int _tiffMagic42 = 0x2A;
const int _ifd0FirstOffsetPos = 4;
const int _ifdEntryCountBytes = 2;
const int _ifdEntryByteSize = 12;
const int _ifdValueOffset = 8;
const int _tagCompression = 0x0103;
const int _dngCompressionDeflate = 8;
const int _bytesPerU16Sample = 2;

int _readDngIfd0Compression(Uint8List dngBytes) {
  final bd = ByteData.sublistView(dngBytes);
  final ifd0Offset = bd.getUint32(_ifd0FirstOffsetPos, Endian.little);
  final entryCount = bd.getUint16(ifd0Offset, Endian.little);
  for (var i = 0; i < entryCount; i++) {
    final entryOffset =
        ifd0Offset + _ifdEntryCountBytes + i * _ifdEntryByteSize;
    if (bd.getUint16(entryOffset, Endian.little) == _tagCompression) {
      return bd.getUint16(entryOffset + _ifdValueOffset, Endian.little);
    }
  }
  return 0;
}

void _simulateShellDrop({
  required FilmicStudioController controller,
  required FilmicStudioState Function() readState,
  required Uint8List bytes,
  required String fileName,
  List<String>? fallbackLog,
}) {
  final studioState = readState();
  final lower = fileName.toLowerCase();
  if (lower.endsWith(AppConstants.filmicFileExtension) ||
      (lower.endsWith('.json') && !lower.endsWith('roll_index.json'))) {
    try {
      final jsonText = utf8.decode(bytes);
      final success = controller.importRecipeDeepLinkOrJson(
        jsonText,
        saveToLibrary: true,
      );
      if (success) {
        controller.selectWorkspace(WorkspaceTab.filmLab);
        return;
      }
    } on Object catch (err) {
      final message =
          'FilmicStudioShell: dropped recipe import fallback for $fileName: $err';
      fallbackLog?.add(message);
      debugPrint(message);
    }
  } else if (lower.endsWith('.cube')) {
    try {
      final cubeText = utf8.decode(bytes);
      final summary = controller.importCustomCubeLut(cubeText);
      if (summary != null) {
        controller.selectWorkspace(WorkspaceTab.filmLab);
        return;
      }
    } on Object catch (err) {
      final message =
          'FilmicStudioShell: dropped .cube LUT decode fallback for $fileName: $err';
      fallbackLog?.add(message);
      debugPrint(message);
    }
  }
  final openInFilmLab = studioState.activeWorkspace == WorkspaceTab.filmLab;
  final imported = controller.importExternalPhotoBytes(
    bytes: bytes,
    fileName: fileName,
    openInFilmLab: openInFilmLab,
  );
  if (imported &&
      !openInFilmLab &&
      studioState.activeWorkspace != WorkspaceTab.darkroom) {
    controller.selectWorkspace(WorkspaceTab.darkroom);
  }
}

void _registerRawImportTests() {
  test(
    'PhotoImportService accurately identifies RAW extensions and formats',
    () {
      expect(PhotoImportService.isRawFileName('photo.dng'), isTrue);
      expect(PhotoImportService.isRawFileName('PHOTO.DNG'), isTrue);
      expect(PhotoImportService.isRawFileName('img.cr2'), isTrue);
      expect(PhotoImportService.isRawFileName('frame.nef'), isTrue);
      expect(PhotoImportService.isRawFileName('sony.arw'), isTrue);
      expect(PhotoImportService.isRawFileName('sample.raf'), isTrue);
      expect(PhotoImportService.isRawFileName('photo.jpg'), isFalse);
      expect(PhotoImportService.isRawFileName('photo.jpeg'), isFalse);
      expect(PhotoImportService.isRawFileName('image.png'), isFalse);
      expect(PhotoImportService.isRawFileName('graphic.bmp'), isFalse);
    },
  );

  test(
    'Loads 16-bit DNG, extracts metadata, stores negative, and opens in Film Lab',
    () async {
      final container = createTestContainer();
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final bridge = container.read(filmicBridgeServiceProvider);

      final dngBytes = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.goldenHourPortrait,
        width: _testDngWidth,
        height: _testDngHeight,
        iso: _testIso,
        shutterSpeedS: _testShutterSpeedS,
        focusDistanceM: _testFocusDistanceM,
      );
      const uncompressedRawBytes =
          _testDngWidth * _testDngHeight * _bytesPerU16Sample;
      expect(
        dngBytes.sublist(0, _ifd0FirstOffsetPos),
        equals(<int>[_tiffLeByteOrderI, _tiffLeByteOrderI, _tiffMagic42, 0]),
      );
      expect(_readDngIfd0Compression(dngBytes), equals(_dngCompressionDeflate));
      expect(dngBytes.length, greaterThan(_tiffHeaderBytes));
      expect(dngBytes.length, lessThan(uncompressedRawBytes));

      // 1. Import external DNG bytes directly into Darkroom and open in Film Lab.
      final imported = controller.importExternalPhotoBytes(
        bytes: dngBytes,
        fileName: _testDngName,
        openInFilmLab: true,
      );
      expect(imported, isTrue);

      final state = container.read(filmicStudioControllerProvider);
      expect(state.capturedRoll, hasLength(1));
      final record = state.selectedCapture;
      expect(record, isNotNull);
      expect(record!.captureMode, equals(CaptureMode.singleRawDng));
      expect(record.summary.hasNegative, isTrue);
      expect(record.developed.width, equals(_testDngWidth));
      expect(record.developed.height, equals(_testDngHeight));

      // Verify metadata inspection.
      expect(state.inspectedDngMetadata, isNotNull);
      expect(state.inspectedDngMetadata!.width, equals(_testDngWidth));
      expect(state.inspectedDngMetadata!.height, equals(_testDngHeight));
      expect(state.inspectedDngMetadata!.cfaPattern, equals('RGGB'));

      // 2. Verify archival 16-bit DNG negative is persisted in roll store with lossless
      // zero-pixel-move strip preservation and embedded XMP recipe + explanation round-trip.
      final loadedNegative = await controller.loadNegative(record.id);
      expect(loadedNegative, isNotNull);
      expect(loadedNegative!.length, greaterThan(dngBytes.length));
      expect(
        loadedNegative.sublist(_tiffHeaderBytes, dngBytes.length),
        equals(dngBytes.sublist(_tiffHeaderBytes)),
      );
      final extractedRecipe = const FilmicBridgeService()
          .extractRecipeFromPhotoBytes(loadedNegative);
      expect(extractedRecipe.name, equals(record.recipeSnapshot.name));
      expect(
        extractedRecipe.explanation,
        equals(record.recipeSnapshot.explanation),
      );
      expect(extractedRecipe.explanation, isNotEmpty);

      // 3. Verify developed JPEG is persisted and contains valid JPEG header.
      final developedJpeg = await controller.loadDevelopedJpeg(record.id);
      expect(developedJpeg, isNotEmpty);
      expect(developedJpeg[0], equals(0xFF));
      expect(developedJpeg[1], equals(0xD8));

      // 4. Verify on-demand ungraded preview is compact JPEG (0xFF, 0xD8).
      final ungradedPreview = await controller.loadUngradedPreview(record.id);
      expect(ungradedPreview.length, greaterThan(2));
      expect(ungradedPreview[0], equals(0xFF));
      expect(ungradedPreview[1], equals(0xD8));
    },
  );
}

void _registerRawRedevelopAndExportTests() {
  test(
    'Non-destructive RAW negative re-development applies updated FilmRecipe and stock',
    () async {
      final container = createTestContainer();
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final bridge = container.read(filmicBridgeServiceProvider);

      final dngBytes = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.monochromeStillLife,
        width: _testDngWidth,
        height: _testDngHeight,
        iso: _testIso,
        shutterSpeedS: _testShutterSpeedS,
        focusDistanceM: _testFocusDistanceM,
      );

      controller.importExternalPhotoBytes(
        bytes: dngBytes,
        fileName: _testDngName,
        openInFilmLab: true,
      );

      final initialCapture = container
          .read(filmicStudioControllerProvider)
          .selectedCapture!;
      final initialJpeg = await controller.loadDevelopedJpeg(initialCapture.id);

      // Switch stock to CineStill 800T and customize contrast/halation.
      controller.selectFilmStock(FilmStockId.tungsten800T);
      final currentRecipe = container
          .read(filmicStudioControllerProvider)
          .activeRecipe;
      controller.updateRecipe(
        currentRecipe.copyWith(
          contrast: _contrastTweak,
          halationAmount: _halationTweak,
        ),
      );

      // Trigger re-development of the 16-bit DNG negative.
      await controller.redevelopSelectedCaptureWithActiveRecipe();

      final updatedState = container.read(filmicStudioControllerProvider);
      final updatedCapture = updatedState.selectedCapture!;
      expect(updatedCapture.stockPreset.id, equals(FilmStockId.tungsten800T));
      expect(
        updatedCapture.recipeSnapshot.contrast,
        closeTo(_contrastTweak, 1e-4),
      );
      expect(
        updatedCapture.recipeSnapshot.halationAmount,
        closeTo(_halationTweak, 1e-4),
      );

      final redevelopedJpeg = await controller.loadDevelopedJpeg(
        updatedCapture.id,
      );
      expect(redevelopedJpeg, isNotEmpty);
      expect(redevelopedJpeg[0], equals(0xFF));
      expect(redevelopedJpeg[1], equals(0xD8));
      // Re-developed JPEG differs from initial development because new look was applied.
      expect(redevelopedJpeg, isNot(equals(initialJpeg)));
    },
  );

  test(
    'Export selected capture bundle generates .jpg, .dng negative, and .filmic sidecar',
    () async {
      final container = createTestContainer();
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final bridge = container.read(filmicBridgeServiceProvider);

      final dngBytes = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.goldenHourPortrait,
        width: _testDngWidth,
        height: _testDngHeight,
        iso: _testIso,
        shutterSpeedS: _testShutterSpeedS,
        focusDistanceM: _testFocusDistanceM,
      );

      controller.importExternalPhotoBytes(
        bytes: dngBytes,
        fileName: _testDngName,
      );

      final bundle = await controller.exportSelectedCaptureBundle();
      expect(bundle, isNotNull);
      expect(bundle!.jpgPath.endsWith('.jpg'), isTrue);
      expect(
        bundle.filmicSidecarPath.endsWith(AppConstants.filmicFileExtension),
        isTrue,
      );
      expect(bundle.dngPath, isNotNull);
      expect(bundle.dngPath!.endsWith('.dng'), isTrue);

      final status = container
          .read(filmicStudioControllerProvider)
          .captureStatus;
      expect(status, isA<CaptureStatusSucceeded>());
    },
  );
}

void _registerFileDropTests() {
  test(
    'File drop listener integration imports dropped RAW and navigates to Darkroom',
    () async {
      final container = createTestContainer();
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final bridge = container.read(filmicBridgeServiceProvider);

      final dngBytes = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: _testDngWidth,
        height: _testDngHeight,
        iso: _testIso,
        shutterSpeedS: _testShutterSpeedS,
        focusDistanceM: _testFocusDistanceM,
      );

      // Initial workspace is viewfinder.
      expect(
        container.read(filmicStudioControllerProvider).activeWorkspace,
        equals(WorkspaceTab.viewfinder),
      );

      // Drop RAW file.
      _simulateShellDrop(
        controller: controller,
        readState: () => container.read(filmicStudioControllerProvider),
        bytes: dngBytes,
        fileName: _testDngName,
      );

      final stateAfterDrop = container.read(filmicStudioControllerProvider);
      expect(stateAfterDrop.activeWorkspace, equals(WorkspaceTab.darkroom));
      expect(stateAfterDrop.capturedRoll, hasLength(1));
      expect(
        stateAfterDrop.selectedCapture!.captureMode,
        equals(CaptureMode.singleRawDng),
      );
    },
  );

  test(
    'File drop listener imports .filmic recipe and navigates to Film Lab',
    () {
      final container = createTestContainer();
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final bridge = container.read(filmicBridgeServiceProvider);

      final recipe = bridge
          .presetForStock(FilmStockId.golden200)
          .recipe
          .copyWith(name: 'Cinema Teal Orange', halationAmount: 0.65);
      final filmicJson = bridge.toJson(recipe);
      final filmicBytes = Uint8List.fromList(utf8.encode(filmicJson));
      final fallbackLog = <String>[];

      _simulateShellDrop(
        controller: controller,
        readState: () => container.read(filmicStudioControllerProvider),
        bytes: filmicBytes,
        fileName: 'cinema_look.filmic',
        fallbackLog: fallbackLog,
      );

      final state = container.read(filmicStudioControllerProvider);
      expect(fallbackLog, isEmpty);
      expect(state.activeWorkspace, equals(WorkspaceTab.filmLab));
      expect(state.activeRecipe.name, equals('Cinema Teal Orange'));
      expect(state.activeRecipe.halationAmount, closeTo(0.65, 0.001));
    },
  );

  test('File drop listener imports .cube 3D LUT and navigates to Film Lab', () {
    final container = createTestContainer();
    final controller = container.read(filmicStudioControllerProvider.notifier);

    const cubeLutText = '''
TITLE "Test 2x2 LUT"
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
''';
    final cubeBytes = Uint8List.fromList(utf8.encode(cubeLutText));
    final fallbackLog = <String>[];

    _simulateShellDrop(
      controller: controller,
      readState: () => container.read(filmicStudioControllerProvider),
      bytes: cubeBytes,
      fileName: 'creative.cube',
      fallbackLog: fallbackLog,
    );

    final state = container.read(filmicStudioControllerProvider);
    expect(fallbackLog, isEmpty);
    expect(state.activeWorkspace, equals(WorkspaceTab.filmLab));
    expect(state.customLutSummary, isNotNull);
    expect(state.customLutSummary!.dimension, equals(2));
  });
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('RAW DNG loading, editing, storage, and web drag & drop', () {
    _registerRawImportTests();
    _registerRawRedevelopAndExportTests();
    _registerFileDropTests();
  });
}
