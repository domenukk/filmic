import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace_panels.dart';
import 'package:filmic/src/features/scopes/histogram_painter.dart';
import 'package:filmic/src/features/scopes/rgb_parade_painter.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/scopes/vectorscope_painter.dart';
import 'package:filmic/src/features/scopes/waveform_painter.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _expectedHistogramBins = 256;
const int _expectedWaveformColumns = 64;
const int _expectedVectorscopeBins = 4096;
const int _expectedRgbParadeBins = 12288;
const int _totalSeededFrames = 6;
const int _thirdNewestIndex = 2;
const int _singleReadCount = 1;
const int _zeroReadCount = 0;
const int _rgbaStride = 4;
const int _litChannelThreshold = 20;
const int _minLitPixels = 40;
const double _unitDpr = 1.0;
const double _rasterWidth = 320.0;
const double _flingUpOffsetPx = -190.0;
const double _flingVelocityPxPerS = 980.0;
const double _floatTolerance = 1e-5;
const Duration _pumpSettleStep = Duration(milliseconds: 200);
const Size _studioViewport = Size(1024.0, 768.0);
const Key _loupeKey = Key('darkroom_loupe_gesture_detector');

const String _frame1Id = 'FRM-0001';
const String _frame2Id = 'FRM-0002';
const String _frame4Id = 'FRM-0004';
const String _frame5Id = 'FRM-0005';
const String _frame6Id = 'FRM-0006';
const String _preservedCaption = 'Cold-boot unhydrated caption edit';
const String _corruptMalformedJson = '{ malformed manifest json';
const String _corruptUnsupportedVersionJson = '{"format_version": 999}';
const String _jsonScopesKey = 'scopes';
const String _jsonVectorscopeBinsKey = 'vectorscope_bins';
const String _jsonRgbParadeBinsKey = 'rgb_parade_bins';
const String _jsonWaveformColumnsKey = 'waveform_columns';
const String _jsonLumaHistogramKey = 'luma_histogram';

File _rollFrameFile(StorageLocations locations, String frameId, String name) =>
    File(<String>[frameId, name].fold(locations.rollDir, joinStoragePath));

String _manifestBlobKey(String frameId) =>
    '$frameId${StorageConstants.rollKeySeparator}'
    '${StorageConstants.rollManifestFileName}';

final class _CountingRollBlobs implements CaptureRollBlobs {
  _CountingRollBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<String> readKeys = <String>[];

  void clearReads() => readKeys.clear();

  int countReadsFor(String key) => readKeys.where((k) => k == key).length;

  @override
  Future<Uint8List?> read(String key) {
    readKeys.add(key);
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) => _inner.write(key, bytes);

  @override
  Future<void> move(String fromKey, String toKey) =>
      _inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) => _inner.delete(key);

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

void _assertScopesPopulatedAndEqual(
  FrameScopes actual,
  FrameScopes expected, {
  required String reasonPrefix,
}) {
  expect(
    FilmicStudioController.hasHydratedScopes(actual),
    isTrue,
    reason: '$reasonPrefix: hasHydratedScopes must be true',
  );
  expect(actual.lumaHistogram, hasLength(_expectedHistogramBins));
  expect(actual.redHistogram, hasLength(_expectedHistogramBins));
  expect(actual.greenHistogram, hasLength(_expectedHistogramBins));
  expect(actual.blueHistogram, hasLength(_expectedHistogramBins));
  expect(actual.lumaHistogram.any((v) => v > 0), isTrue);
  expect(actual.redHistogram.any((v) => v > 0), isTrue);
  expect(actual.greenHistogram.any((v) => v > 0), isTrue);
  expect(actual.blueHistogram.any((v) => v > 0), isTrue);
  expect(actual.lumaHistogram, orderedEquals(expected.lumaHistogram));
  expect(actual.redHistogram, orderedEquals(expected.redHistogram));
  expect(actual.greenHistogram, orderedEquals(expected.greenHistogram));
  expect(actual.blueHistogram, orderedEquals(expected.blueHistogram));

  expect(actual.waveformColumns, hasLength(_expectedWaveformColumns));
  for (var i = 0; i < _expectedWaveformColumns; i++) {
    expect(
      actual.waveformColumns[i].medianIre,
      closeTo(expected.waveformColumns[i].medianIre, _floatTolerance),
    );
    expect(
      actual.waveformColumns[i].maxIre,
      closeTo(expected.waveformColumns[i].maxIre, _floatTolerance),
    );
  }

  expect(actual.vectorscopeBins, hasLength(_expectedVectorscopeBins));
  expect(actual.vectorscopeBins.any((v) => v > 0.0), isTrue);
  for (var i = 0; i < _expectedVectorscopeBins; i++) {
    expect(
      actual.vectorscopeBins[i],
      closeTo(expected.vectorscopeBins[i], _floatTolerance),
    );
  }

  expect(actual.rgbParadeBins, hasLength(_expectedRgbParadeBins));
  expect(actual.rgbParadeBins.any((v) => v > 0.0), isTrue);
  for (var i = 0; i < _expectedRgbParadeBins; i++) {
    expect(
      actual.rgbParadeBins[i],
      closeTo(expected.rgbParadeBins[i], _floatTolerance),
    );
  }

  expect(
    actual.shadowClippingRatio,
    closeTo(expected.shadowClippingRatio, _floatTolerance),
  );
  expect(
    actual.highlightClippingRatio,
    closeTo(expected.highlightClippingRatio, _floatTolerance),
  );
  expect(actual.meanLumaIre, closeTo(expected.meanLumaIre, _floatTolerance));
  expect(
    actual.dynamicRangeStops,
    closeTo(expected.dynamicRangeStops, _floatTolerance),
  );
  expect(
    actual.focusSharpnessScore,
    closeTo(expected.focusSharpnessScore, _floatTolerance),
  );
  expect(
    actual.estimatedTemperatureK,
    closeTo(expected.estimatedTemperatureK, _floatTolerance),
  );
  expect(
    actual.estimatedTint,
    closeTo(expected.estimatedTint, _floatTolerance),
  );
}

Future<int> _rasterizeAndCountLitPixels(
  WidgetTester tester,
  Widget scopePanel,
) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(width: _rasterWidth, child: scopePanel),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  final boundary =
      boundaryKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  late final Uint8List rgba;
  await tester.runAsync(() async {
    final image = await boundary.toImage(pixelRatio: _unitDpr);
    final byteData = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    image.dispose();
    rgba = byteData!.buffer.asUint8List();
  });
  var litPixels = 0;
  for (var i = 0; i < rgba.length; i += _rgbaStride) {
    if (rgba[i] > _litChannelThreshold ||
        rgba[i + 1] > _litChannelThreshold ||
        rgba[i + 2] > _litChannelThreshold) {
      litPixels += 1;
    }
  }
  return litPixels;
}

Future<Map<String, FrameScopes>> _seedSixFrameRollOnDisk(
  StorageLocations locations,
) async {
  final writer = createTestContainer(
    locations: locations,
    extraOverrides: <Override>[
      gpsLocationOverride(DeterministicGpsLocationService()),
    ],
  );
  try {
    await selectCalibrationBench(writer);
    final ctrl = writer.read(filmicStudioControllerProvider.notifier);
    const scenes = <SyntheticScenePreset>[
      SyntheticScenePreset.colorCheckerStudio,
      SyntheticScenePreset.neonNightStreet,
      SyntheticScenePreset.goldenHourPortrait,
      SyntheticScenePreset.highContrastArchitecture,
      SyntheticScenePreset.colorCheckerStudio,
      SyntheticScenePreset.neonNightStreet,
    ];
    for (var i = 0; i < _totalSeededFrames; i++) {
      ctrl.selectScenePreset(scenes[i]);
      ctrl.selectCaptureMode(
        i.isEven ? CaptureMode.singleRawDng : CaptureMode.singleFilmJpeg,
      );
      await ctrl.triggerShutterCapture();
    }
    await ctrl.waitForPendingCaptureFlushes();
    final state = writer.read(filmicStudioControllerProvider);
    expect(state.capturedRoll, hasLength(_totalSeededFrames));
    return <String, FrameScopes>{
      for (final frame in state.capturedRoll) frame.id: frame.summary.scopes,
    };
  } finally {
    writer.dispose();
  }
}

ProviderContainer _createCountingRestartContainer(
  StorageLocations locations,
  _CountingRollBlobs countingBlobs,
) => createTestContainer(
  locations: locations,
  extraOverrides: <Override>[
    gpsLocationOverride(DeterministicGpsLocationService()),
    captureRollStoreProvider.overrideWith(
      (ref) => CaptureRollStore(
        blobs: countingBlobs,
        bridge: ref.watch(filmicBridgeServiceProvider),
      ),
    ),
  ],
);

void _copyRollDirectory(String sourceRollDir, String destRollDir) {
  final srcDir = Directory(sourceRollDir);
  for (final entity in srcDir.listSync(recursive: true)) {
    final relativePath = entity.path.substring(sourceRollDir.length + 1);
    final targetPath = joinStoragePath(destRollDir, relativePath);
    if (entity is Directory) {
      Directory(targetPath).createSync(recursive: true);
    } else if (entity is File) {
      File(targetPath)
        ..parent.createSync(recursive: true)
        ..writeAsBytesSync(entity.readAsBytesSync());
    }
  }
}

void main() {
  late final Directory templateRootDir;
  late final String templateRollDir;
  late final Map<String, FrameScopes> seededScopesByFrame;

  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel(onlyIfUnset: true);
    templateRootDir = Directory.systemTemp.createTempSync(
      testStorageRootPrefix,
    );
    final templateLocations = StorageLocations(
      recipesDir: joinStoragePath(
        templateRootDir.path,
        StorageConstants.recipesLocationName,
      ),
      rollDir: joinStoragePath(
        templateRootDir.path,
        StorageConstants.rollLocationName,
      ),
      exportsDir: joinStoragePath(
        templateRootDir.path,
        StorageConstants.exportsLocationName,
      ),
    );
    Directory(templateLocations.recipesDir).createSync(recursive: true);
    Directory(templateLocations.rollDir).createSync(recursive: true);
    Directory(templateLocations.exportsDir).createSync(recursive: true);
    templateRollDir = templateLocations.rollDir;
    seededScopesByFrame = await _seedSixFrameRollOnDisk(templateLocations);
  });

  tearDownAll(() {
    if (templateRootDir.existsSync()) {
      templateRootDir.deleteSync(recursive: true);
    }
  });

  group('S58.1c — Cold-Boot Lazy Manifest Scopes Hydration (D-7)', () {
    test(
      '1. Persists full 1D/waveform/4,096-bin OKab vectorscope/12,288-bin RGB parade in manifest.json, keeps cold-boot O(1) index-only, and lazily hydrates once via ensureCapturePreviewLoaded & metadata/prune round-trips',
      () async {
        final locations = createTestStorageLocations();
        _copyRollDirectory(templateRollDir, locations.rollDir);
        final expectedByFrame = seededScopesByFrame;

        final manifestFile = _rollFrameFile(
          locations,
          _frame1Id,
          StorageConstants.rollManifestFileName,
        );
        expect(manifestFile.existsSync(), isTrue);
        final decodedManifest =
            jsonDecode(manifestFile.readAsStringSync()) as Map<String, Object?>;
        final rawScopes =
            decodedManifest[_jsonScopesKey]! as Map<String, Object?>;
        expect(
          rawScopes[_jsonLumaHistogramKey]! as List<Object?>,
          hasLength(_expectedHistogramBins),
        );
        expect(
          rawScopes[_jsonWaveformColumnsKey]! as List<Object?>,
          hasLength(_expectedWaveformColumns),
        );
        expect(
          rawScopes[_jsonVectorscopeBinsKey]! as List<Object?>,
          hasLength(_expectedVectorscopeBins),
        );
        expect(
          rawScopes[_jsonRgbParadeBinsKey]! as List<Object?>,
          hasLength(_expectedRgbParadeBins),
        );

        final countingBlobs = _CountingRollBlobs(
          openCaptureRollBlobs(locations),
        );
        final restarted = _createCountingRestartContainer(
          locations,
          countingBlobs,
        );
        addTearDown(restarted.dispose);

        final coldState = restarted.read(filmicStudioControllerProvider);
        expect(coldState.rollRestore, isA<RollRestored>());
        expect(coldState.capturedRoll, hasLength(_totalSeededFrames));

        // Cold boot stays 100% fast: zero manifest.json reads on startup!
        expect(
          countingBlobs.readKeys,
          isNot(anyElement(endsWith(StorageConstants.rollManifestFileName))),
        );
        for (final restoredFrame in coldState.capturedRoll) {
          expect(
            FilmicStudioController.hasHydratedScopes(
              restoredFrame.summary.scopes,
            ),
            isFalse,
            reason:
                '${restoredFrame.id} starts unhydrated from roll_index.json',
          );
        }

        // Non-eager frame FRM-0001 (> eagerPreviewLimit = 4) hydrates preview + all 4 scopes together.
        countingBlobs.clearReads();
        final ctrl = restarted.read(filmicStudioControllerProvider.notifier);
        await ctrl.ensureCapturePreviewLoaded(_frame1Id);
        final hydratedFrame1 = restarted
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .firstWhere((r) => r.id == _frame1Id);
        expect(hydratedFrame1.hasLoadedPreview, isTrue);
        _assertScopesPopulatedAndEqual(
          hydratedFrame1.summary.scopes,
          expectedByFrame[_frame1Id]!,
          reasonPrefix: _frame1Id,
        );
        expect(
          countingBlobs.countReadsFor(_manifestBlobKey(_frame1Id)),
          equals(_singleReadCount),
        );

        // Calling ensureCapturePreviewLoaded again is a zero-I/O cache hit.
        countingBlobs.clearReads();
        await ctrl.ensureCapturePreviewLoaded(_frame1Id);
        expect(
          countingBlobs.countReadsFor(_manifestBlobKey(_frame1Id)),
          equals(_zeroReadCount),
        );

        // Metadata edit & RAW negative prune on an unhydrated frame preserve on-disk manifest scopes!
        ctrl.selectCapturedFrame(_totalSeededFrames - 2); // FRM-0002
        final store = restarted.read(captureRollStoreProvider);
        final unhydratedFrame5 = restarted
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .firstWhere((r) => r.id == _frame5Id);
        expect(
          FilmicStudioController.hasHydratedScopes(
            unhydratedFrame5.summary.scopes,
          ),
          isFalse,
        );
        await store.updateFrameEditableMetadata(
          unhydratedFrame5.copyWith(userCaption: _preservedCaption),
        );
        await store.softPruneFrameNegatives(<CapturedFrameRecord>[
          unhydratedFrame5,
        ]);
        final preservedScopes5 = await store.loadFrameScopesFromManifest(
          _frame5Id,
        );
        expect(preservedScopes5, isNotNull);
        _assertScopesPopulatedAndEqual(
          preservedScopes5!,
          expectedByFrame[_frame5Id]!,
          reasonPrefix: '$_frame5Id after unhydrated metadata/prune',
        );
      },
    );

    testWidgets(
      '2. Selecting restored captures in Darkroom & opening DarkroomOverviewInfoSheet hydrates and renders all 4 scope modes',
      (tester) async {
        tester.view.physicalSize = _studioViewport;
        tester.view.devicePixelRatio = _unitDpr;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final locations = createTestStorageLocations();
        _copyRollDirectory(templateRollDir, locations.rollDir);
        final expectedByFrame = seededScopesByFrame;
        late final _CountingRollBlobs countingBlobs;
        late final ProviderContainer restarted;
        await tester.runAsync(() async {
          countingBlobs = _CountingRollBlobs(openCaptureRollBlobs(locations));
          restarted = _createCountingRestartContainer(locations, countingBlobs);
        });
        addTearDown(restarted.dispose);

        // Confirm zero manifest reads prior to entering Darkroom.
        expect(
          countingBlobs.readKeys,
          isNot(anyElement(endsWith(StorageConstants.rollManifestFileName))),
        );

        final ctrl = restarted.read(filmicStudioControllerProvider.notifier);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: restarted,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_pumpSettleStep);

        // Enter Darkroom: eager-preview frame #0 (FRM-0006) lazily hydrates its scopes!
        await tester.runAsync(() async {
          ctrl.selectWorkspace(WorkspaceTab.darkroom);
          await ctrl.ensureCaptureScopesHydrated(_frame6Id);
        });
        await tester.pumpAndSettle();

        final selected6 = restarted
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(selected6.id, equals(_frame6Id));
        _assertScopesPopulatedAndEqual(
          selected6.summary.scopes,
          expectedByFrame[_frame6Id]!,
          reasonPrefix: 'Darkroom initial $_frame6Id',
        );

        // Swipe up to open DarkroomOverviewInfoSheet and verify ScopesHudPanel binding!
        await tester.fling(
          find.byKey(_loupeKey),
          const Offset(0.0, _flingUpOffsetPx),
          _flingVelocityPxPerS,
        );
        await tester.pumpAndSettle();
        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byType(ScopesHudPanel), findsOneWidget);

        // Switch to another restored capture (FRM-0004) in Darkroom and verify live hydration!
        await tester.runAsync(() async {
          ctrl.selectCapturedFrame(_thirdNewestIndex);
          await ctrl.ensureCaptureScopesHydrated(_frame4Id);
        });
        await tester.pumpAndSettle();

        final selected4 = restarted
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(selected4.id, equals(_frame4Id));
        _assertScopesPopulatedAndEqual(
          selected4.summary.scopes,
          expectedByFrame[_frame4Id]!,
          reasonPrefix: 'Darkroom selected $_frame4Id',
        );

        // Verify all 4 scope modes in DarkroomOverviewInfoSheet bind hydrated data!
        ctrl.selectScopeDisplayMode(ScopeDisplayMode.rgbParadeHistogram);
        await tester.pumpAndSettle();
        final histPaint = tester.widget<CustomPaint>(
          find.descendant(
            of: find.byType(DarkroomOverviewInfoSheet),
            matching: find.byWidgetPredicate(
              (w) => w is CustomPaint && w.painter is HistogramPainter,
            ),
          ),
        );
        expect(
          (histPaint.painter! as HistogramPainter).scopes.lumaHistogram.any(
            (v) => v > 0,
          ),
          isTrue,
        );

        ctrl.selectScopeDisplayMode(ScopeDisplayMode.lumaWaveformIre);
        await tester.pumpAndSettle();
        final wavePaint = tester.widget<CustomPaint>(
          find.descendant(
            of: find.byType(DarkroomOverviewInfoSheet),
            matching: find.byWidgetPredicate(
              (w) => w is CustomPaint && w.painter is WaveformPainter,
            ),
          ),
        );
        expect(
          (wavePaint.painter! as WaveformPainter).columns,
          hasLength(_expectedWaveformColumns),
        );

        ctrl.selectScopeDisplayMode(ScopeDisplayMode.rgbParade);
        await tester.pumpAndSettle();
        final paradePaint = tester.widget<CustomPaint>(
          find.descendant(
            of: find.byType(DarkroomOverviewInfoSheet),
            matching: find.byWidgetPredicate(
              (w) => w is CustomPaint && w.painter is RgbParadePainter,
            ),
          ),
        );
        final paradeBins =
            (paradePaint.painter! as RgbParadePainter).densityBins;
        expect(paradeBins, isNotNull);
        expect(paradeBins, hasLength(_expectedRgbParadeBins));

        ctrl.selectScopeDisplayMode(ScopeDisplayMode.vectorscope);
        await tester.pumpAndSettle();
        final vectorPaint = tester.widget<CustomPaint>(
          find.descendant(
            of: find.byType(DarkroomOverviewInfoSheet),
            matching: find.byWidgetPredicate(
              (w) => w is CustomPaint && w.painter is VectorscopePainter,
            ),
          ),
        );
        final vectorBins =
            (vectorPaint.painter! as VectorscopePainter).densityBins;
        expect(vectorBins, isNotNull);
        expect(vectorBins, hasLength(_expectedVectorscopeBins));

        // Rasterize all 4 scope modes on hydrated scopes to prove non-blank rendering!
        for (final mode in const <ScopeDisplayMode>[
          ScopeDisplayMode.rgbParadeHistogram,
          ScopeDisplayMode.lumaWaveformIre,
          ScopeDisplayMode.rgbParade,
          ScopeDisplayMode.vectorscope,
        ]) {
          final lit = await _rasterizeAndCountLitPixels(
            tester,
            ScopesHudPanel(
              scopes: selected4.summary.scopes,
              displayMode: mode,
              onSelectDisplayMode: (_) {},
              onCalibrateOneShotAwb: null,
              compact: true,
            ),
          );
          expect(
            lit,
            greaterThan(_minLitPixels),
            reason: 'Hydrated $mode must render visible scope traces',
          );
        }
      },
    );

    testWidgets(
      '3. Missing or malformed manifest.json degrades cleanly with explicit debug logging and zero retry loops',
      (tester) async {
        tester.view.physicalSize = _studioViewport;
        tester.view.devicePixelRatio = _unitDpr;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final locations = createTestStorageLocations();
        _copyRollDirectory(templateRollDir, locations.rollDir);
        late final _CountingRollBlobs countingBlobs;
        late final ProviderContainer restarted;
        late final FilmicStudioController ctrl;
        final loggedMessages = <String>[];
        final originalDebugPrint = debugPrint;
        debugPrint = (String? message, {int? wrapWidth}) {
          if (message != null) {
            loggedMessages.add(message);
          }
        };
        try {
          await tester.runAsync(() async {
            // Delete FRM-0006/manifest.json, corrupt FRM-0005/manifest.json & FRM-0002/manifest.json.
            _rollFrameFile(
              locations,
              _frame6Id,
              StorageConstants.rollManifestFileName,
            ).deleteSync();
            _rollFrameFile(
              locations,
              _frame5Id,
              StorageConstants.rollManifestFileName,
            ).writeAsStringSync(_corruptMalformedJson);
            _rollFrameFile(
              locations,
              _frame2Id,
              StorageConstants.rollManifestFileName,
            ).writeAsStringSync(_corruptUnsupportedVersionJson);

            countingBlobs = _CountingRollBlobs(openCaptureRollBlobs(locations));
            restarted = _createCountingRestartContainer(
              locations,
              countingBlobs,
            );
          });
          addTearDown(restarted.dispose);

          ctrl = restarted.read(filmicStudioControllerProvider.notifier);
          countingBlobs.clearReads();

          // Repeated calls on missing/corrupt manifests must read disk at most once per frame!
          await tester.runAsync(() async {
            await ctrl.ensureCapturePreviewLoaded(_frame6Id);
            await ctrl.ensureCapturePreviewLoaded(_frame6Id);
            await ctrl.ensureCaptureScopesHydrated(_frame6Id);

            await ctrl.ensureCapturePreviewLoaded(_frame5Id);
            await ctrl.ensureCapturePreviewLoaded(_frame5Id);
            await ctrl.ensureCaptureScopesHydrated(_frame5Id);

            await ctrl.ensureCapturePreviewLoaded(_frame2Id);
            await ctrl.ensureCapturePreviewLoaded(_frame2Id);
            await ctrl.ensureCaptureScopesHydrated(_frame2Id);
          });
        } finally {
          debugPrint = originalDebugPrint;
        }

        expect(
          countingBlobs.countReadsFor(_manifestBlobKey(_frame6Id)),
          equals(_singleReadCount),
        );
        expect(
          countingBlobs.countReadsFor(_manifestBlobKey(_frame5Id)),
          equals(_singleReadCount),
        );
        expect(
          countingBlobs.countReadsFor(_manifestBlobKey(_frame2Id)),
          equals(_singleReadCount),
        );
        expect(
          loggedMessages.any((m) => m.contains(_manifestBlobKey(_frame6Id))),
          isTrue,
        );
        expect(
          loggedMessages.any((m) => m.contains(_manifestBlobKey(_frame5Id))),
          isTrue,
        );
        expect(
          loggedMessages.any((m) => m.contains(_manifestBlobKey(_frame2Id))),
          isTrue,
        );

        // Mounting DarkroomOverviewInfoSheet on missing-manifest FRM-0006 must not crash or re-read!
        final scrollCtrl = ScrollController();
        addTearDown(scrollCtrl.dispose);
        countingBlobs.clearReads();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: restarted,
            child: MaterialApp(
              home: Scaffold(
                body: Consumer(
                  builder: (context, ref, _) {
                    final st = ref.watch(filmicStudioControllerProvider);
                    return DarkroomOverviewInfoSheet(
                      scrollController: scrollCtrl,
                      studioState: st,
                      controller: ctrl,
                      selectedCapture: st.capturedRoll.first,
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(
          countingBlobs.countReadsFor(_manifestBlobKey(_frame6Id)),
          equals(_zeroReadCount),
        );
      },
    );
  });
}
