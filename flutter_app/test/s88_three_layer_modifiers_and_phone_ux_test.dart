import 'dart:typed_data';

import 'package:filmic/main.dart' show FilmicBridgeService;
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/dials/vernier_track_painter.dart';
import 'package:filmic/src/features/film_lab/color_balance_wheels_widget.dart';
import 'package:filmic/src/features/film_lab/film_lab_canvas_tool_overlay.dart';
import 'package:filmic/src/features/film_lab/film_lab_interactive_edit_scope.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/filter_stack_panel.dart';
import 'package:filmic/src/features/film_lab/hsl_color_mixer_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    FilmLabInteractiveEditTracker.resetAll();
    activeDialScrubNotifier.value = null;
    filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState();
  });

  test(
    'FilmLabInteractiveEditTracker refcounts overlapping edit kinds cleanly',
    () {
      expect(isFilmLabActivelyEditingNotifier.value, isFalse);
      FilmLabInteractiveEditTracker.begin(
        FilmLabInteractiveEditKind.colorWheel,
      );
      expect(isFilmLabActivelyEditingNotifier.value, isTrue);
      expect(
        activeFilmLabEditKindNotifier.value,
        FilmLabInteractiveEditKind.colorWheel,
      );

      FilmLabInteractiveEditTracker.begin(
        FilmLabInteractiveEditKind.videoTimeline,
      );
      expect(isFilmLabActivelyEditingNotifier.value, isTrue);
      expect(
        activeFilmLabEditKindNotifier.value,
        FilmLabInteractiveEditKind.videoTimeline,
      );

      FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.colorWheel);
      expect(isFilmLabActivelyEditingNotifier.value, isTrue);
      expect(
        activeFilmLabEditKindNotifier.value,
        FilmLabInteractiveEditKind.videoTimeline,
      );

      FilmLabInteractiveEditTracker.end(
        FilmLabInteractiveEditKind.videoTimeline,
      );
      expect(isFilmLabActivelyEditingNotifier.value, isFalse);
      expect(activeFilmLabEditKindNotifier.value, isNull);
    },
  );

  test(
    'Rust SSOT 3-layer stack preserves StripToZero grain & negativeScanInversion across stock switches',
    () {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);

      ctrl.selectFilmStock(FilmStockId.tungsten800T);
      expect(ctrl.applyInlineModifierSpec('grain:strip'), isTrue);
      expect(ctrl.applyInlineModifierSpec('mist:0.30'), isTrue);
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        closeTo(0.0, 1e-5),
      );
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .opticalMistStrength,
        closeTo(0.30, 1e-5),
      );

      ctrl.selectFilmStock(FilmStockId.golden200);
      final afterSwitch = container
          .read(filmicStudioControllerProvider)
          .activeRecipe;
      expect(afterSwitch.filmStock, equals(FilmStockId.golden200));
      expect(afterSwitch.grainAmount, closeTo(0.0, 1e-5));
      expect(afterSwitch.opticalMistStrength, closeTo(0.30, 1e-5));

      // Selective copy/paste never leaks negativeScanInversion across photos.
      final scanned = afterSwitch.copyWith(negativeScanInversion: true);
      final digital = container
          .read(filmicStudioControllerProvider)
          .activeStockPreset
          .recipe
          .copyWith(negativeScanInversion: false);
      final pasted = digital.mergeSelectiveLookFrom(
        scanned,
        RecipeCopyCategory.values.toSet(),
      );
      expect(pasted.negativeScanInversion, isFalse);
    },
  );

  test(
    'Layer-1 AutoSolveKind.denoise computes restrained editable values',
    () async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      ctrl.updateRecipe(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(iso: 3200, denoiseLuma: 0.0, denoiseChroma: 0.0),
      );
      final res = await ctrl.runLayer1AutoSolve(
        AutoSolveKind.denoise,
        explicitPhotoBytes: Uint8List(0),
      );
      expect(res, isNotNull);
      final updated = container
          .read(filmicStudioControllerProvider)
          .activeRecipe;
      expect(updated.denoiseLuma, greaterThan(0.0));
      expect(updated.denoiseChroma, greaterThan(updated.denoiseLuma));
    },
  );

  testWidgets(
    'FilterStackPanel enforces Film Roll lock, Video PrintFrame hiding, and StripToZero cycling',
    (tester) async {
      final mistMod = parseModifierCliSpec(spec: 'mist:0.25');
      final grainMod = parseModifierCliSpec(spec: 'grain:0.20');
      var cycledId = BigInt.zero;
      ModifierKind? tappedKind;

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: SingleChildScrollView(
              child: FilterStackPanel(
                modifiers: <FrbRecipeModifier>[mistMod, grainMod],
                savedStacks: const <SavedFilterStackEntry>[],
                isRollStockLocked: true,
                isEditingVideo: true,
                onToggleOrAddKind: (k) => tappedKind = k,
                onToggleModifier: (_) {},
                onChangeStrength: (_, _) {},
                onCycleBlendMode: (id) => cycledId = id,
                onUpdateModifier: (_) {},
                onRemoveModifier: (_) {},
                onClearAll: () {},
                onApplySavedStack: (_) {},
                onSaveStackPressed: () {},
              ),
            ),
          ),
        ),
      );

      // Still-only PrintFrame is auto-hidden in Video mode.
      expect(
        find.byKey(FilterStackPanel.railIconKey(ModifierKind.printFrame)),
        findsNothing,
      );
      // Lab process PushPull is locked while Film Roll is loaded.
      await tester.tap(
        find.byKey(FilterStackPanel.railIconKey(ModifierKind.pushPull)),
      );
      expect(tappedKind, isNull);
      // Lens attachment OpticalMist stays freely swappable mid-roll.
      await tester.tap(
        find.byKey(FilterStackPanel.railIconKey(ModifierKind.opticalMist)),
      );
      expect(tappedKind, equals(ModifierKind.opticalMist));

      // Blend mode cycle button fires cleanly on unlocked modifier.
      await tester.tap(
        find.byKey(
          FilterStackPanel.blendModeButtonKey(ModifierKind.opticalMist),
        ),
      );
      expect(cycledId, equals(mistMod.id));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'FilmLabWorkspace renders cleanly with 0px resting overlap across phone & desktop viewports and surfaces A+ Auto-Assist SVGs',
    (tester) async {
      addTearDown(tester.view.reset);
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      ctrl.selectWorkspace(WorkspaceTab.filmLab);
      ctrl.selectFilmLabSection(FilmLabSection.toneCurves);

      for (final size in const <Size>[
        Size(320.0, 690.0),
        Size(360.0, 800.0),
        Size(411.4, 797.0),
        Size(841.0, 701.0),
        Size(1024.0, 768.0),
        Size(1280.0, 800.0),
      ]) {
        tester.view.devicePixelRatio = 1.0;
        tester.view.physicalSize = size;
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 220));
        expect(tester.takeException(), isNull, reason: 'No overflow at $size');
      }

      // Verify A+ Auto-Assist SVGs are wired in Tone, Color, and Sensor tabs.
      expect(find.byKey(ToneCurvesPanel.autoToneButtonKey), findsOneWidget);
      ctrl.selectFilmLabSection(FilmLabSection.hslColorMixer);
      await tester.pump(const Duration(milliseconds: 120));
      expect(find.byKey(HslColorMixerPanel.autoWbButtonKey), findsOneWidget);
      expect(find.byType(ColorBalanceWheelsWidget), findsOneWidget);

      ctrl.selectFilmLabSection(FilmLabSection.splitToning);
      await tester.pump(const Duration(milliseconds: 120));
      expect(find.byKey(FilterStackPanel.panelKey), findsNothing);
      final filterDisclosure = find.byKey(
        S92UiPolishKeys.chemistryFilterStackDisclosure,
      );
      await tester.ensureVisible(filterDisclosure);
      expect(filterDisclosure, findsOneWidget);
      await tester.tap(filterDisclosure);
      await tester.pump(const Duration(milliseconds: 220));
      expect(find.byKey(FilterStackPanel.panelKey), findsOneWidget);

      ctrl.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
      await tester.pump(const Duration(milliseconds: 120));
      expect(find.byKey(RawSensorPanel.autoDenoiseButtonKey), findsOneWidget);
    },
  );

  testWidgets(
    'Dual-save dialog separates Film Recipe (with optional Point Color) from Filter Stack',
    (tester) async {
      DualSaveDialogResult? result;
      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: Builder(
              builder: (ctx) => TextButton(
                onPressed: () async {
                  result = await showDualSaveRecipeOrStackDialog(
                    ctx,
                    suggestedName: 'Street Night',
                    hasPointColorSlices: true,
                  );
                },
                child: const Text('Save'),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      await tester.tap(find.text(GradingToolsStrings.saveChoiceRecipeTitle));
      await tester.pumpAndSettle();
      await tester.tap(find.text(GradingToolsStrings.includePointColorLabel));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save').last);
      await tester.pumpAndSettle();
      expect(result?.choice, equals(DualSaveDocumentChoice.filmRecipe));
      expect(result?.includePointColor, isTrue);
      expect(result?.name, equals('Street Night'));
    },
  );

  testWidgets(
    'Shutter deck buttons expose clickable SemanticsAction.tap for Android accessibility',
    (tester) async {
      final handle = tester.ensureSemantics();
      var tappedCount = 0;

      try {
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Row(
                children: <Widget>[
                  QuickVideoRecordButton(
                    isRecording: false,
                    isVideoMode: false,
                    onTap: () => tappedCount += 1,
                  ),
                  FlipCameraDeckButton(
                    isFrontFacing: false,
                    onTap: () => tappedCount += 1,
                  ),
                  FilmLabLauncherButton(onTap: () => tappedCount += 1),
                ],
              ),
            ),
          ),
        );

        for (final label in <String>[
          StringConstants.shutterRecordVideoTooltip,
          StringConstants.shutterSwitchToSelfieCameraTooltip,
          StringConstants.shutterOpenFilmLabTooltip,
        ]) {
          final node = tester.getSemantics(find.bySemanticsLabel(label));
          expect(
            node.getSemanticsData().hasAction(SemanticsAction.tap),
            isTrue,
            reason: '"$label" must expose clickable tap semantics',
          );
          tester.binding.pipelineOwner.semanticsOwner?.performAction(
            node.id,
            SemanticsAction.tap,
          );
        }
        expect(tappedCount, equals(3));
      } finally {
        handle.dispose();
      }
    },
  );

  testWidgets(
    'HslColorMixerPanel reserves A+ micro-ticks uniquely for Auto-Assist WB button',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final shiftedAwb = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .copyWith(smartAwb: true, awbShiftKelvin: 120.0, awbShiftTint: 8.0);

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: SingleChildScrollView(
              child: HslColorMixerPanel(
                recipe: shiftedAwb,
                onUpdateRecipe: (_) {},
                onAutoSolveWb: () {},
              ),
            ),
          ),
        ),
      );

      final awbIcon = tester.widget<AwbBadgeVectorIcon>(
        find.byType(AwbBadgeVectorIcon),
      );
      expect(awbIcon.hasShift, isFalse);
      expect(find.byKey(HslColorMixerPanel.autoWbButtonKey), findsOneWidget);
    },
  );

  testWidgets(
    'FilterStackPanel retains dimmed slash cue on bypassed StripToZero modifiers',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      expect(ctrl.applyInlineModifierSpec('grain:strip'), isTrue);
      final added = container
          .read(filmicStudioControllerProvider)
          .activeModifiers
          .singleWhere((m) => m.kind == ModifierKind.filmGrain);
      ctrl.toggleModifierById(added.id);
      final bypassedStrip = container
          .read(filmicStudioControllerProvider)
          .activeModifiers
          .singleWhere((m) => m.kind == ModifierKind.filmGrain);

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: SingleChildScrollView(
              child: FilterStackPanel(
                modifiers: <FrbRecipeModifier>[bypassedStrip],
                savedStacks: const <SavedFilterStackEntry>[],
                isRollStockLocked: false,
                isEditingVideo: false,
                onToggleOrAddKind: (_) {},
                onToggleModifier: (_) {},
                onChangeStrength: (_, _) {},
                onCycleBlendMode: (_) {},
                onUpdateModifier: (_) {},
                onRemoveModifier: (_) {},
                onClearAll: () {},
                onApplySavedStack: (_) {},
                onSaveStackPressed: () {},
              ),
            ),
          ),
        ),
      );

      final railTile = find.byKey(
        FilterStackPanel.railIconKey(ModifierKind.filmGrain),
      );
      final icon = tester.widget<ModifierKindVectorIcon>(
        find.descendant(
          of: railTile,
          matching: find.byType(ModifierKindVectorIcon),
        ),
      );
      expect(icon.isStripped, isTrue);
      expect(icon.isBypassed, isTrue);

      final semHandle = tester.ensureSemantics();
      try {
        final enableNode = tester.getSemantics(
          find.bySemanticsLabel(
            '${GradingToolsStrings.filterStackEnablePrefix}${ModifierKind.filmGrain.shortLabel}',
          ),
        );
        expect(
          enableNode.getSemanticsData().hasAction(SemanticsAction.tap),
          isTrue,
        );
        final removeNode = tester.getSemantics(
          find.bySemanticsLabel(
            '${GradingToolsStrings.filterStackRemovePrefix}${ModifierKind.filmGrain.shortLabel}',
          ),
        );
        expect(
          removeNode.getSemanticsData().hasAction(SemanticsAction.tap),
          isTrue,
        );
      } finally {
        semHandle.dispose();
      }
    },
  );

  testWidgets(
    'ViewfinderPlate centers empty-camera message inside safeInsets excluding side dock',
    (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: const Scaffold(
            body: SizedBox(
              width: 800.0,
              height: 600.0,
              child: ViewfinderPlate(
                kind: ViewfinderPlateKind.noCamera,
                safeInsets: EdgeInsets.only(right: 120.0),
              ),
            ),
          ),
        ),
      );

      final titleCenter = tester.getCenter(find.text('No camera connected'));
      expect(titleCenter.dx, closeTo(340.0, 2.0));
    },
  );

  testWidgets(
    'Vertical ShutterControlDeck keeps f mirrored & shutter centered when flip-camera is absent',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final state = container
          .read(filmicStudioControllerProvider)
          .copyWith(
            feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
            liveCameraStatus: const LiveCameraUnavailable(
              reason: 'No physical camera hardware',
            ),
            hardwareCapabilities: const HardwareCameraCapabilities.noHardware(
              reason: 'No physical camera hardware',
            ),
          );
      final anim = AnimationController(
        vsync: const TestVSync(),
        duration: const Duration(milliseconds: 100),
      );
      addTearDown(anim.dispose);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: ShutterControlDeck(
                  studioState: state,
                  axis: Axis.vertical,
                  shutterAnimation: anim,
                  onTriggerShutter: () {},
                  onOpenDarkroom: () {},
                  onOpenFilmLab: () {},
                ),
              ),
            ),
          ),
        ),
      );

      expect(
        find.byKey(FilmicViewfinderKeys.topFlipCameraButton),
        findsNothing,
      );
      final labCenterY = tester
          .getCenter(find.byKey(FilmicViewfinderKeys.workspaceNavFilmLab))
          .dy;
      final shutterCenterY = tester
          .getCenter(find.byKey(FilmicViewfinderKeys.shutterReleaseButton))
          .dy;
      final rollCenterY = tester
          .getCenter(find.byKey(FilmicViewfinderKeys.workspaceNavDarkroom))
          .dy;
      final upperSpan = shutterCenterY - labCenterY;
      final lowerSpan = rollCenterY - shutterCenterY;
      expect(upperSpan, closeTo(lowerSpan, 4.0));
    },
  );

  testWidgets(
    'Film Lab SplitCompareBaseline toggles ungraded source vs Original Edit without hiding chrome',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      await tester.runAsync(ctrl.triggerShutterCapture);
      ctrl.openSelectedPhotoInFilmLab();
      ctrl.toggleSplitCompare();

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(body: FilmLabWorkspace()),
          ),
        ),
      );
      await tester.pump();

      final stateBefore = container.read(filmicStudioControllerProvider);
      final selected = stateBefore.selectedCapture!;
      final entryBytes = ctrl.entryEditCompareBytesForPhoto(selected.id);
      expect(entryBytes, isNotNull);
      expect(entryBytes, isNotEmpty);
      expect(
        stateBefore.splitCompareBaseline,
        SplitCompareBaseline.ungradedSource,
      );

      final pillFinder = find.byKey(FilmicFilmLabKeys.filmLabSplitBaselinePill);
      expect(pillFinder, findsOneWidget);
      final pillSize = tester.getSize(pillFinder);
      expect(
        pillSize.width,
        greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
      );
      expect(
        pillSize.height,
        greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
      );
      expect(
        find.descendant(
          of: pillFinder,
          matching: find.byWidgetPredicate(
            (w) =>
                w is HudAuxiliaryVectorIcon &&
                w.kind == HudAuxiliaryVectorKind.swapCycle,
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.byKey(FilmicFilmLabKeys.filmLabToggleSplitButton),
        findsOneWidget,
      );

      await tester.tap(pillFinder);
      await tester.pump();

      final stateAfter = container.read(filmicStudioControllerProvider);
      expect(
        stateAfter.splitCompareBaseline,
        SplitCompareBaseline.sessionEntryEdit,
      );
      expect(
        find.text(StringConstants.splitCompareOriginalEditBadge),
        findsOneWidget,
      );
      final canvas = tester.widget<ViewfinderCanvas>(
        find.byKey(FilmicFilmLabKeys.filmLabPhotoGradingCanvas),
      );
      expect(identical(canvas.ungradedBmpBytes, entryBytes), isTrue);
      expect(
        find.byKey(FilmicFilmLabKeys.filmLabToggleSplitButton),
        findsOneWidget,
      );

      // Exiting Film Lab resets baseline back to ungraded source.
      ctrl.finishPhotoEdit(keepChanges: false);
      expect(
        container.read(filmicStudioControllerProvider).splitCompareBaseline,
        SplitCompareBaseline.ungradedSource,
      );
    },
  );

  testWidgets(
    'Darkroom More menu enters Split Compare and borderless 1-tap exit pill leaves it cleanly',
    (tester) async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      await tester.runAsync(() => selectCalibrationBench(container));
      await tester.runAsync(() async {
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
      });
      ctrl.selectWorkspace(WorkspaceTab.darkroom);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(body: DarkroomWorkspace()),
          ),
        ),
      );
      await tester.pump(const Duration(milliseconds: 80));

      expect(
        find.byKey(FilmicDarkroomKeys.darkroomExitSplitComparePill),
        findsNothing,
      );

      await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
      await tester.pumpAndSettle();
      final splitMenuItem = find.byKey(
        FilmicDarkroomKeys.darkroomMoreSplitCompareButton,
      );
      expect(splitMenuItem, findsOneWidget);
      await tester.tap(splitMenuItem);
      await tester.pumpAndSettle();

      expect(
        container.read(filmicStudioControllerProvider).splitCompareEnabled,
        isTrue,
      );
      final exitPill = find.byKey(
        FilmicDarkroomKeys.darkroomExitSplitComparePill,
      );
      expect(exitPill, findsOneWidget);
      final exitSize = tester.getSize(exitPill);
      expect(
        exitSize.height,
        greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
      );

      await tester.tap(exitPill);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).splitCompareEnabled,
        isFalse,
      );
      expect(exitPill, findsNothing);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'Film Lab video reframe scales video image layers without scaling split-compare divider or ViewfinderCurtainPill chrome',
    (tester) async {
      const zoomedScale = 1.8;
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      await tester.runAsync(() => selectCalibrationBench(container));
      final liveBmp = container
          .read(filmicStudioControllerProvider)
          .liveFrame!
          .gradedBmpBytes;
      final baseState = container.read(filmicStudioControllerProvider);
      final video = VideoRollItem(
        id: 'VID-REFRAME-SPLIT',
        capturedAt: DateTime.utc(2026, 12, 3, 12),
        videoFilePath: 'VID-REFRAME-SPLIT.mp4',
        fileStatus: VideoClipFileStatus.placeholder,
        posterBmpBytes: liveBmp,
        ungradedPosterBmpBytes: liveBmp,
        recordedFrameBmps: <Uint8List>[liveBmp, liveBmp],
        width: 640,
        height: 480,
        fps: 30,
        duration: const Duration(seconds: 4),
        droppedFrames: 0,
        is10BitLog: true,
        logSource: HardwareLogSource.hlg10,
        logSourceLabel: 'HLG10',
        stockId: FilmStockId.golden200,
        recipeSnapshot: baseState.activeRecipe,
        cropZoom: zoomedScale,
        panX: 0.25,
        panY: -0.15,
      );
      ctrl
        ..seedVideoRollItemsForTest(<VideoRollItem>[video])
        ..selectVideoClip(video.id)
        ..openSelectedPhotoInFilmLab()
        ..toggleSplitCompare();

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(body: FilmLabWorkspace()),
          ),
        ),
      );
      await tester.pump(const Duration(milliseconds: 80));

      final canvasFinder = find.byKey(
        FilmicFilmLabKeys.filmLabPhotoGradingCanvas,
      );
      expect(canvasFinder, findsOneWidget);
      final canvasWidget = tester.widget<ViewfinderCanvas>(canvasFinder);
      expect(canvasWidget.contentScale, closeTo(zoomedScale, 1e-4));

      // No Transform ancestor of the canvas or curtain pills may apply the 1.8x video zoom.
      final curtainPills = find.byType(ViewfinderCurtainPill);
      expect(curtainPills, findsWidgets);
      for (final pillElement in curtainPills.evaluate()) {
        final ancestorTransforms = find
            .ancestor(
              of: find.byElementPredicate((e) => identical(e, pillElement)),
              matching: find.byType(Transform),
            )
            .evaluate()
            .map((e) => (e.widget as Transform).transform.getMaxScaleOnAxis())
            .where((scale) => (scale - zoomedScale).abs() < 0.05);
        expect(
          ancestorTransforms,
          isEmpty,
          reason:
              'ViewfinderCurtainPill must never be scaled by video cropZoom',
        );
      }

      // Video BMP frames inside the canvas MUST still receive the 1.8x reframe Transform.
      final scaledFrameTransforms = find
          .descendant(of: canvasFinder, matching: find.byType(Transform))
          .evaluate()
          .map((e) => (e.widget as Transform).transform.getMaxScaleOnAxis())
          .where((scale) => (scale - zoomedScale).abs() < 0.05);
      expect(
        scaledFrameTransforms,
        isNotEmpty,
        reason:
            'Video BMP frames must still be scaled by cropZoom inside canvas',
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'FilterStackPanel hides Denoise on 8-bit SDR video while showing it on photos and 10-bit Log video',
    (tester) async {
      Future<void> pumpStack({
        required bool isEditingVideo,
        bool? isEditing10BitLogVideo,
      }) async {
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 1800.0,
                child: FilterStackPanel(
                  modifiers: const <FrbRecipeModifier>[],
                  savedStacks: const <SavedFilterStackEntry>[],
                  isRollStockLocked: false,
                  isEditingVideo: isEditingVideo,
                  isEditing10BitLogVideo: isEditing10BitLogVideo,
                  onToggleOrAddKind: (_) {},
                  onToggleModifier: (_) {},
                  onChangeStrength: (_, _) {},
                  onCycleBlendMode: (_) {},
                  onUpdateModifier: (_) {},
                  onRemoveModifier: (_) {},
                  onClearAll: () {},
                  onApplySavedStack: (_) {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();
      }

      final denoiseKey = FilterStackPanel.railIconKey(ModifierKind.denoise);
      await pumpStack(isEditingVideo: false);
      expect(find.byKey(denoiseKey), findsOneWidget);

      await pumpStack(isEditingVideo: true, isEditing10BitLogVideo: false);
      expect(find.byKey(denoiseKey), findsNothing);

      await pumpStack(isEditingVideo: true, isEditing10BitLogVideo: true);
      expect(find.byKey(denoiseKey), findsOneWidget);
    },
  );

  test(
    'Switching stock or Layer-3 Filter Stack on a keyframed video clip propagates non-destructively across keyframes',
    () {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      const bridge = FilmicBridgeService();
      final stdRecipe = bridge.presetForStock(FilmStockId.standard).recipe;
      final poster = Uint8List(0);
      final kf0 = VideoGradeKeyframe(
        timeFraction: 0.0,
        stockId: FilmStockId.standard,
        recipe: stdRecipe.copyWith(
          exposureCompensation: -0.75,
          smartAwb: false,
          temperature: 4300.0,
        ),
        cropZoom: 1.35,
        panX: -0.2,
        easing: KeyframeEasing.smoothstep,
      );
      final kf1 = VideoGradeKeyframe(
        timeFraction: 1.0,
        stockId: FilmStockId.standard,
        recipe: stdRecipe.copyWith(
          exposureCompensation: 0.85,
          smartAwb: false,
          temperature: 6700.0,
        ),
        cropZoom: 1.75,
        panY: 0.25,
        easing: KeyframeEasing.easeOut,
      );
      final clip = VideoRollItem(
        id: 'VID-KF-PROP',
        capturedAt: DateTime.utc(2026, 12, 3),
        videoFilePath: '/tmp/vid_kf_prop.mp4',
        fileStatus: VideoClipFileStatus.recorded,
        posterBmpBytes: poster,
        recordedFrameBmps: <Uint8List>[poster, poster, poster],
        width: 640,
        height: 360,
        fps: 24,
        duration: const Duration(seconds: 3),
        droppedFrames: 0,
        is10BitLog: true,
        logSource: HardwareLogSource.appleLog,
        logSourceLabel: 'Apple Log',
        stockId: FilmStockId.standard,
        recipeSnapshot: kf0.recipe,
        gradeKeyframes: <VideoGradeKeyframe>[kf0, kf1],
      );
      controller
        ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
        ..selectVideoClip(clip.id)
        ..openSelectedPhotoInFilmLab()
        ..selectFilmStock(FilmStockId.chrome64);

      var kfs = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!
          .gradeKeyframes;
      expect(kfs, hasLength(2));
      expect(kfs[0].stockId, equals(FilmStockId.chrome64));
      expect(kfs[1].stockId, equals(FilmStockId.chrome64));
      expect(kfs[0].recipe.exposureCompensation, closeTo(-0.75, 1e-3));
      expect(kfs[1].recipe.exposureCompensation, closeTo(0.85, 1e-3));
      expect(kfs[0].recipe.temperature, closeTo(4300.0, 1.0));
      expect(kfs[1].recipe.temperature, closeTo(6700.0, 1.0));
      expect(kfs[0].cropZoom, closeTo(1.35, 1e-3));
      expect(kfs[1].panY, closeTo(0.25, 1e-3));
      expect(kfs[0].easing, equals(KeyframeEasing.smoothstep));
      expect(kfs[1].easing, equals(KeyframeEasing.easeOut));

      expect(controller.toggleOrAddModifierKind(ModifierKind.halation), isTrue);
      kfs = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!
          .gradeKeyframes;
      expect(kfs[0].recipe.halationAmount, greaterThan(0.05));
      expect(kfs[1].recipe.halationAmount, greaterThan(0.05));
      expect(kfs[0].recipe.exposureCompensation, closeTo(-0.75, 1e-3));
      expect(kfs[1].recipe.exposureCompensation, closeTo(0.85, 1e-3));
    },
  );
}
