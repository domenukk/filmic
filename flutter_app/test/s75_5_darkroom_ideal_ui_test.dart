import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_colors.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_action_pill.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/media_metadata_scrubber.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _wideDarkroomBarViewport = Size(720.0, 844.0);
const double _maxTranslucentGraticuleAlpha = 0.2;
const double _samplePanelHeight = 220.0;
const int _sampleVideoWidth = 1920;
const int _sampleVideoHeight = 1080;
const int _sampleVideoFps = 24;
const int _sampleYear = 2026;
const Duration _sampleVideoDuration = Duration(seconds: 4);
const Duration _settleStep = Duration(milliseconds: 150);
const Duration _shelfTransitionMidpoint = Duration(milliseconds: 90);
const Duration _postSettleFlush = Duration(seconds: 9);
const String _draftRecipeName = 'Silver Gelatin Draft';
const List<int> _minimalFtypBoxBytes = <int>[0, 0, 0, 8, 102, 116, 121, 112];

void _configureViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<ProviderContainer> _seedRoll(
  WidgetTester tester, {
  int count = 1,
  bool trashLast = false,
}) async {
  final container = createTestContainer();
  await tester.runAsync(() async {
    await selectCalibrationBench(container);
    final ctrl = container.read(filmicStudioControllerProvider.notifier);
    ctrl.selectCaptureMode(CaptureMode.singleRawDng);
    for (var i = 0; i < count; i++) {
      await ctrl.triggerShutterCapture();
    }
    await ctrl.waitForPendingCaptureFlushes();
    if (trashLast) await ctrl.trashSelectedRollItem();
  });
  return container;
}

T _iconIn<T extends Widget>(WidgetTester t, Key k) =>
    t.widget<T>(find.descendant(of: find.byKey(k), matching: find.byType(T)));

void _expectNoBorders(
  WidgetTester tester,
  Finder root, {
  bool forbidFill = false,
}) {
  if (forbidFill) {
    expect(
      find.descendant(of: root, matching: find.byType(ColoredBox)),
      findsNothing,
    );
  }
  final boxes = find.descendant(
    of: root,
    matching: find.byWidgetPredicate(
      (w) => w is Container || w is DecoratedBox,
    ),
  );
  for (final e in boxes.evaluate()) {
    final Decoration? dec = switch (e.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    if (dec is BoxDecoration) {
      expect(dec.border, isNull, reason: 'Unexpected border on action control');
      if (forbidFill) {
        expect(dec.shape, isNot(equals(BoxShape.circle)));
        expect(dec.color, isNull);
      }
    }
  }
}

void _expectBorderlessTrashAction(WidgetTester tester, Key key) {
  final finder = find.byKey(key);
  expect(finder, findsOneWidget);
  expect(tester.widget<InkWell>(finder).customBorder, isA<CircleBorder>());
  final sz = tester.getSize(finder);
  expect(sz.width, greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize));
  expect(sz.height, greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize));
  _expectNoBorders(tester, finder, forbidFill: true);
}

void _expectPill(WidgetTester tester, Key key, {required bool active}) {
  final finder = find.ancestor(
    of: find.byKey(key),
    matching: find.byType(DarkroomActionPill),
  );
  expect(finder, findsOneWidget, reason: '$key pill must exist');
  final pill = tester.widget<DarkroomActionPill>(finder);
  expect(pill.isActive, active, reason: '$key active mismatch');
  expect(pill.accentColor, isNull, reason: '$key must have no brass accent');
  final tally = tester.widget<FilmicBrassTally>(
    find.descendant(of: finder, matching: find.byType(FilmicBrassTally)),
  );
  expect(tally.isActive, active, reason: '$key tally mismatch');
  _expectNoBorders(tester, finder);
}

Widget _barHost(
  ProviderContainer c,
  FilmicStudioState s,
  FilmicStudioController ctrl,
  RollItem sel, {
  required bool info,
  required bool roll,
}) => UncontrolledProviderScope(
  container: c,
  child: MaterialApp(
    home: Scaffold(
      body: DarkroomExifAndActionsBar(
        studioState: s,
        controller: ctrl,
        selection: sel,
        showRollControls: roll,
        showInfoSheet: info,
        compositeModeActive: false,
        showTrashBin: false,
        onToggleRollControls: () {},
        onToggleInfoSheet: () {},
        onShareSelected: () {},
        onSaveSelected: () {},
        onTrashSelected: () {},
        onQuickUndo: () {},
        onToggleTrashBin: () {},
        onSelectExportAction: (_) {},
        onSelectMoreAction: (_) {},
      ),
    ),
  ),
);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S75.5 — Ideal Darkroom Borderless Overview & Monochrome Action Bar', () {
    test(
      'scopeGraticuleLine uses whisper-subtle translucent alpha (< 0.2)',
      () {
        expect(FilmicColors.scopeGraticuleLine.a, greaterThan(0.0));
        expect(
          FilmicColors.scopeGraticuleLine.a,
          lessThan(_maxTranslucentGraticuleAlpha),
        );
      },
    );

    testWidgets(
      'Overview, Trash, Roll Controls, Contact Rail, and Empty Roll render zero Dividers and zero hairline borders',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        final container = await _seedRoll(tester, count: 2, trashLast: true);
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..selectWorkspace(WorkspaceTab.darkroom);
        final state = container.read(filmicStudioControllerProvider);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: DarkroomWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
        );
        await tester.pumpAndSettle();
        final infoSheet = find.byType(DarkroomOverviewInfoSheet);
        expect(infoSheet, findsOneWidget);
        expect(
          find.descendant(of: infoSheet, matching: find.byType(Divider)),
          findsNothing,
        );
        final fadeMask = find.descendant(
          of: infoSheet,
          matching: find.byType(VerticalEdgeFadeMask),
        );
        expect(fadeMask, findsOneWidget);
        final maskWidget = tester.widget<VerticalEdgeFadeMask>(fadeMask);
        expect(maskWidget.child, isA<SingleChildScrollView>());
        expect(
          (maskWidget.child as SingleChildScrollView).scrollDirection,
          equals(Axis.vertical),
        );
        expect(
          find.descendant(
            of: fadeMask,
            matching: find.byKey(FilmicDarkroomKeys.darkroomInfoSheetHeader),
          ),
          findsNothing,
        );
        final stops = maskWidget.stops;
        expect(stops.first, equals(0.0));
        expect(stops.last, equals(1.0));
        expect(stops[stops.length - 2], lessThan(1.0));
        _expectPill(
          tester,
          DarkroomOverviewInfoSheet.editDateTimeButtonKey,
          active: false,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      DarkroomTrashSheet(
                        studioState: state,
                        controller: ctrl,
                        onClose: () {},
                      ),
                      FilmRollModeControls(
                        studioState: state,
                        controller: ctrl,
                      ),
                      SizedBox(
                        height: _samplePanelHeight,
                        child: FilmRollContactSheet(
                          studioState: state,
                          controller: ctrl,
                          scrollDirection: Axis.vertical,
                          transparentSurface: false,
                        ),
                      ),
                      SizedBox(
                        height: _samplePanelHeight,
                        child: DarkroomEmptyRollState(
                          onImportPhoto: () {},
                          trashedCount: 1,
                          showTrashBin: false,
                          onOpenTrash: () {},
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settleStep);

        for (final t in const <Type>[
          DarkroomTrashSheet,
          FilmRollModeControls,
        ]) {
          expect(
            find.descendant(of: find.byType(t), matching: find.byType(Divider)),
            findsNothing,
          );
        }
        final trashedId = state.trashedRollItems.first.id;
        for (final key in <Key>[
          DarkroomTrashSheet.restoreAllButtonKey,
          DarkroomTrashSheet.emptyAllButtonKey,
          DarkroomTrashSheet.closeButtonKey,
          FilmicDarkroomKeys.trashRestoreItem(trashedId),
          FilmicDarkroomKeys.trashDeletePermanentlyItem(trashedId),
        ]) {
          _expectBorderlessTrashAction(tester, key);
        }
        for (final key in <Key>[
          DarkroomTrashSheet.restoreAllButtonKey,
          FilmicDarkroomKeys.trashRestoreItem(trashedId),
        ]) {
          expect(
            _iconIn<RestoreFromTrashVectorIcon>(tester, key).color,
            equals(FilmicColors.seleniumSecondary),
          );
        }
        for (final key in <Key>[
          DarkroomTrashSheet.emptyAllButtonKey,
          FilmicDarkroomKeys.trashDeletePermanentlyItem(trashedId),
        ]) {
          expect(
            _iconIn<TrashCanVectorIcon>(tester, key).color,
            equals(FilmicColors.safelightRedAccent),
          );
        }
        final railBox = tester.widget<Container>(
          find
              .descendant(
                of: find.byType(FilmRollContactSheet),
                matching: find.byType(Container),
              )
              .first,
        );
        expect((railBox.decoration as BoxDecoration?)?.border, isNull);
        expect(
          find.descendant(
            of: find.byType(DarkroomEmptyRollState),
            matching: find.byType(OutlinedButton),
          ),
          findsNothing,
        );
        expect(
          _iconIn<TrashCanVectorIcon>(
            tester,
            DarkroomEmptyRollState.openTrashButtonKey,
          ).color,
          equals(FilmicColors.seleniumSecondary),
        );
        await tester.pump(_postSettleFlush);
      },
    );

    testWidgets(
      'DarkroomExifAndActionsBar renders uniform seleniumSecondary resting icons and brightens only open toggles',
      (tester) async {
        _configureViewport(tester, _wideDarkroomBarViewport);
        final container = await _seedRoll(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final baseState = container.read(filmicStudioControllerProvider);
        final editedPhoto = baseState.capturedRoll.first.copyWith(
          hasUnsavedEdits: true,
        );
        final undoState = baseState.copyWith(
          capturedRoll: <CapturedFrameRecord>[editedPhoto],
          quickUndoStackLabel: 'Undo Edit',
          clearQuickUndoBanner: true,
        );
        final selection = PhotoRollItem(
          photo: editedPhoto,
          capturedAt: editedPhoto.capturedAt ?? DateTime.utc(_sampleYear),
        );

        await tester.pumpWidget(
          _barHost(
            container,
            undoState,
            ctrl,
            selection,
            info: false,
            roll: false,
          ),
        );
        await tester.pump(_settleStep);

        _expectNoBorders(
          tester,
          find.byKey(FilmicWidgetKeys.workspaceNavViewfinder),
        );
        expect(
          _iconIn<BackChevronVectorIcon>(
            tester,
            FilmicWidgetKeys.workspaceNavViewfinder,
          ).color,
          equals(FilmicColors.seleniumSecondary),
        );
        for (final key in const <Key>[
          FilmicDarkroomKeys.darkroomToggleInfoButton,
          FilmicDarkroomKeys.darkroomUndoActionButton,
          FilmicDarkroomKeys.darkroomOpenInFilmLabButton,
          FilmicDarkroomKeys.darkroomShareButton,
          FilmicDarkroomKeys.darkroomSaveToLibraryButton,
          FilmicDarkroomKeys.darkroomTrashSelectedButton,
          FilmicDarkroomKeys.darkroomMoreButton,
        ]) {
          _expectPill(tester, key, active: false);
        }
        expect(
          _iconIn<HistoryArrowVectorIcon>(
            tester,
            FilmicDarkroomKeys.darkroomUndoActionButton,
          ).color,
          equals(FilmicColors.seleniumSecondary),
        );
        final saveIcon = _iconIn<SaveToLibraryVectorIcon>(
          tester,
          FilmicDarkroomKeys.darkroomSaveToLibraryButton,
        );
        expect(saveIcon.isActive, isFalse);
        expect(saveIcon.color, equals(FilmicColors.seleniumSecondary));

        final loadedState = undoState.copyWith(
          filmRollSession: const FilmRollSession(
            rollNumber: 1,
            capacity: FilmRollCapacity.exp24,
            lockedStockId: FilmStockId.golden200,
            lockedStockName: 'Golden 200',
            exposuresTaken: 1,
            phase: FilmRollPhase.active,
            character: FilmRollCharacterConfig(),
          ),
        );
        await tester.pumpWidget(
          _barHost(
            container,
            loadedState,
            ctrl,
            selection,
            info: true,
            roll: true,
          ),
        );
        await tester.pump(_settleStep);
        _expectPill(
          tester,
          FilmicDarkroomKeys.darkroomToggleInfoButton,
          active: true,
        );
        _expectPill(
          tester,
          FilmicDarkroomKeys.darkroomToggleRollControlsButton,
          active: true,
        );
        expect(
          _iconIn<ExifInfoVectorIcon>(
            tester,
            FilmicDarkroomKeys.darkroomToggleInfoButton,
          ).color,
          equals(FilmicColors.silverHalidePrimary),
        );
        expect(
          _iconIn<FilmRollCanisterVectorIcon>(
            tester,
            FilmicDarkroomKeys.darkroomToggleRollControlsButton,
          ).color,
          equals(FilmicColors.silverHalidePrimary),
        );

        final logClip = VideoRollItem(
          id: 'vid_log_only_s75_5',
          capturedAt: DateTime.utc(_sampleYear),
          videoFilePath: '/tmp/sample_log.mov',
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: Uint8List(0),
          width: _sampleVideoWidth,
          height: _sampleVideoHeight,
          fps: _sampleVideoFps,
          duration: _sampleVideoDuration,
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: 'Apple Log',
          logSource: HardwareLogSource.appleLog,
          stockId: FilmStockId.golden200,
          recipeSnapshot: baseState.activeRecipe,
        );
        await tester.pumpWidget(
          _barHost(
            container,
            undoState,
            ctrl,
            logClip,
            info: false,
            roll: false,
          ),
        );
        await tester.pump(_settleStep);
        _expectPill(
          tester,
          FilmicDarkroomKeys.darkroomDevelopLogClipButton,
          active: false,
        );
        final devIcon = _iconIn<RedevelopSparkVectorIcon>(
          tester,
          FilmicDarkroomKeys.darkroomDevelopLogClipButton,
        );
        expect(devIcon.isActive, isFalse);
        expect(devIcon.color, equals(FilmicColors.seleniumSecondary));
        await tester.pump(_postSettleFlush);
      },
    );

    test(
      'MediaMetadataScrubber strips path separators from displayFileName before staging',
      () async {
        final tempDir = Directory.systemTemp.createTempSync('filmic_scrub_');
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final srcFile = File('${tempDir.path}/sample.mp4')
          ..writeAsBytesSync(Uint8List.fromList(_minimalFtypBoxBytes));
        final staged =
            await MediaMetadataScrubber.stageScrubbedVideoFileForShare(
              sourcePath: srcFile.path,
              displayFileName: r'../../escape/nested\clip.mp4',
            );
        addTearDown(
          () => MediaMetadataScrubber.deleteStagedShareFileQuietly(staged),
        );
        final stagedFile = File(staged);
        expect(stagedFile.existsSync(), isTrue);
        expect(
          stagedFile.parent.path
              .replaceAll(r'\', '/')
              .endsWith('/filmic_share_staging'),
          isTrue,
        );
        expect(stagedFile.uri.pathSegments.last.endsWith('clip.mp4'), isTrue);
      },
    );

    testWidgets(
      'FilmStockThumbDock wires onCommitMetadata on FilmRecipeSaveShelf and SizeTransition + FadeTransition in AnimatedSwitcher',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final initialSavedCount = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .length;
        var activeShelf = FilmStockActiveShelf.none;

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) {
                    final s = container.read(filmicStudioControllerProvider);
                    return FilmStockThumbDock(
                      catalog: s.filmStockCatalog,
                      activeStockId: s.activeStockId,
                      activeRecipeExplanation: s.activeRecipe.explanation,
                      customLutSummary: s.customLutSummary,
                      activeShelf: activeShelf,
                      onActiveShelfChanged: (next) =>
                          setState(() => activeShelf = next),
                      onImportCustomCubeLut: ctrl.saveAndApplyCustomCubeLut,
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final dockFinder = find.byType(FilmStockThumbDock);
        expect(dockFinder, findsOneWidget);

        // Open Save Preset shelf and verify SizeTransition + FadeTransition mid-transition.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pump();
        await tester.pump(_shelfTransitionMidpoint);
        expect(
          find.descendant(
            of: dockFinder,
            matching: find.byType(SizeTransition),
          ),
          findsWidgets,
        );
        expect(
          find.descendant(
            of: dockFinder,
            matching: find.byType(FadeTransition),
          ),
          findsWidgets,
        );

        await tester.pumpAndSettle();
        final saveShelfFinder = find.descendant(
          of: dockFinder,
          matching: find.byType(FilmRecipeSaveShelf),
        );
        expect(saveShelfFinder, findsOneWidget);
        final saveShelf = tester.widget<FilmRecipeSaveShelf>(saveShelfFinder);
        expect(saveShelf.onCommitMetadata, isNotNull);

        // Enter a draft name and trigger onEditingComplete -> commits metadata only.
        final nameFieldFinder = find.byKey(FilmicFilmLabKeys.recipeNameInput);
        await tester.enterText(nameFieldFinder, _draftRecipeName);
        await tester.pump();
        final nameField = tester.widget<TextField>(nameFieldFinder);
        expect(nameField.onEditingComplete, isNotNull);
        nameField.onEditingComplete!();
        await tester.pump();

        final updatedState = container.read(filmicStudioControllerProvider);
        expect(updatedState.activeRecipe.name, equals(_draftRecipeName));
        expect(
          updatedState.savedFilmicRecipes.length,
          equals(initialSavedCount),
        );
        expect(activeShelf, equals(FilmStockActiveShelf.saveRecipe));

        // Verify FilmStockCatalogPanel in full mode mounts the single shared FilmStockThumbDock.
        expect(
          FilmStockCatalogDisplayMode.values,
          equals(const <FilmStockCatalogDisplayMode>[
            FilmStockCatalogDisplayMode.full,
            FilmStockCatalogDisplayMode.scrollableListOnly,
          ]),
        );
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmStockCatalogPanel(
                    catalog: updatedState.filmStockCatalog,
                    activeStockId: updatedState.activeStockId,
                    activeRecipeExplanation:
                        updatedState.activeRecipe.explanation,
                    customLutSummary: updatedState.customLutSummary,
                    onSelectStock: ctrl.selectFilmStock,
                    onImportCustomCubeLut: ctrl.saveAndApplyCustomCubeLut,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(FilmStockThumbDock), findsOneWidget);
      },
    );
  });
}
