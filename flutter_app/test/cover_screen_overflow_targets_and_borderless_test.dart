import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/features/darkroom/damaged_roll_tile.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/darkroom/darkroom_stack_switcher.dart';
import 'package:filmic/src/features/darkroom/darkroom_viewer_painters.dart';
import 'package:filmic/src/features/film_lab/targeted_color_editor_section.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _coverPortraitViewport = Size(360.0, 780.0);
const Duration _settlePump = Duration(milliseconds: 50);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Cover-screen overflow guard, >= 44dp hit targets & borderless polish', () {
    testWidgets(
      'TopTelemetryPlate lays out with 0 overflow on 360x780 cover screen when thermal, timer, flash, modifiers, frame, drive, aspect, and tools are all active simultaneously',
      (tester) async {
        tester.view.physicalSize = _coverPortraitViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl
          ..cycleSelfTimer()
          ..setFlashMode(FlashMode.torch)
          ..setPhotoFramePreset(PhotoFramePreset.filmRebate35mm)
          ..setCaptureMode(CaptureMode.video)
          ..applyInlineModifierSpec('mist:0.35')
          ..applyInlineModifierSpec('grain:0.25');

        final packedState = container.read(filmicStudioControllerProvider);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: SizedBox(
                  width: _coverPortraitViewport.width,
                  child: TopTelemetryPlate(
                    studioState: packedState,
                    showManualDials: false,
                    showToolsBar: false,
                    showLiveScopes: false,
                    thermalPressure: const CameraThermalPressure(
                      level: ThermalPressureLevel.critical,
                    ),
                    onToggleManualDials: () {},
                    onToggleToolsBar: () {},
                    onToggleLiveScopes: () {},
                    onToggleZebra: () {},
                    onToggleFocusPeaking: () {},
                    onCycleCaptureMode: () {},
                    onSelectFramingAspectRatio: (_) {},
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);

        expect(tester.takeException(), isNull);
        expect(find.byType(TopThermalPressureIndicator), findsOneWidget);
        expect(
          find.byKey(FilmicViewfinderKeys.topSelfTimerBadge),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.topFlashModeBadge),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proHudFrameBadge),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.topActiveDriveModeIndicator),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'DarkroomStackSwitcherPill chips/add button and TargetedColorEditorSection slice delete button meet >= 44dp hit target minimum',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await tester.runAsync(() async {
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        final basePhoto = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        await tester.runAsync(
          () => ctrl.duplicateCaptureAsNewRender(sourceRenderId: basePhoto.id),
        );
        final state = container.read(filmicStudioControllerProvider);
        final stackedPhoto = state.selectedRollItem! as PhotoRollItem;
        final recipeWithSlice = state.activeRecipe.copyWith(
          colorSlices: const <TargetedColorSlice>[
            TargetedColorSlice(
              targetHueDeg: 40.0,
              targetChroma: 0.14,
              targetLightness: 0.65,
              smoothnessDeg: 28.0,
              hueShiftDeg: 6.0,
              saturationDelta: 0.15,
              lightnessDelta: 0.0,
              uniformity: 0.0,
              isolateRangePreview: false,
            ),
          ],
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SingleChildScrollView(
                child: Column(
                  children: <Widget>[
                    DarkroomStackSwitcherPill(
                      item: stackedPhoto,
                      selectedCapture: stackedPhoto.photo,
                      controller: ctrl,
                    ),
                    TargetedColorEditorSection(
                      recipe: recipeWithSlice,
                      onUpdateRecipe: (_) {},
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);

        final chipSize = tester.getSize(
          find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(stackedPhoto.photo.id),
          ),
        );
        expect(
          chipSize.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          chipSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        final addSize = tester.getSize(
          find.byKey(DarkroomStackSwitcherPill.addRenderButtonKey),
        );
        expect(
          addSize.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          addSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        final deleteSize = tester.getSize(
          find.byKey(GradingToolsKeys.colorSliceDelete(0)),
        );
        expect(
          deleteSize.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          deleteSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
      },
    );

    testWidgets(
      'DarkroomRollBoundaryPill, DarkroomOneToOneLoupeOverlay badge, DamagedRollTile, and ViewfinderPlate action pill stay cleanly borderless with no ASCII brackets',
      (tester) async {
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  const DarkroomRollBoundaryPill(
                    pillKey: FilmicDarkroomKeys.darkroomRollBoundaryHint,
                    isLeftEdge: true,
                    progress: 1.0,
                    previousBoundaryLabel:
                        FilmicDarkroomStrings.darkroomFirstFrameBoundaryLabel,
                    nextBoundaryLabel:
                        FilmicDarkroomStrings.darkroomEndOfRollBoundaryLabel,
                    currentItemIndex: 0,
                    totalItemCount: 3,
                  ),
                  SizedBox(
                    width: 240.0,
                    height: 240.0,
                    child: DarkroomOneToOneLoupeOverlay(
                      normalizedPosition: const Offset(0.5, 0.5),
                      previewBmpBytes: Uint8List(0),
                    ),
                  ),
                  const DamagedRollTile(
                    entry: DamagedRollEntry(
                      id: 'FRM-BAD',
                      kind: RollDamageKind.missingFile,
                      detail: 'Truncated file',
                      location: 'roll/FRM-BAD',
                    ),
                  ),
                  Expanded(
                    child: ViewfinderPlate(
                      kind: ViewfinderPlateKind.noCamera,
                      onRetry: () {},
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);

        expect(find.textContaining('|['), findsNothing);
        expect(find.textContaining(']|'), findsNothing);
        final boundaryContainer = tester.widget<Container>(
          find.byKey(FilmicDarkroomKeys.darkroomRollBoundaryHint),
        );
        expect((boundaryContainer.decoration! as BoxDecoration).border, isNull);

        final damagedBox = tester.widget<Container>(
          find.descendant(
            of: find.byType(DamagedRollTile),
            matching: find.byType(Container),
          ),
        );
        expect((damagedBox.decoration! as BoxDecoration).border, isNull);

        final loupeBadgeContainer = tester.widget<Container>(
          find
              .ancestor(
                of: find.text(StringConstants.darkroomLoupe100PercentBadge),
                matching: find.byType(Container),
              )
              .first,
        );
        expect(
          (loupeBadgeContainer.decoration! as BoxDecoration).border,
          isNull,
        );

        final retryButton = tester.widget<TextButton>(
          find.byKey(FilmicViewfinderKeys.liveCameraRetryButton),
        );
        final shape =
            retryButton.style?.shape?.resolve(<WidgetState>{})
                as RoundedRectangleBorder?;
        expect(shape?.side, equals(BorderSide.none));
      },
    );
  });
}
