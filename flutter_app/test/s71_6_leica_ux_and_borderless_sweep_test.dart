import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_composite_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_frame_style_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_more_menu.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_history_panel.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace_preview.dart';
import 'package:filmic/src/features/film_lab/film_recipe_shelves.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/multi_exposure_hud_bar.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/video_recording_hud_bar.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _foldCoverViewport = Size(411, 797);
const Size _compactPhoneViewport = Size(360, 780);
const Size _standardIphoneViewport = Size(390, 844);
const Size _proMaxPhoneViewport = Size(430, 932);
const Size _desktopStudioViewport = Size(1280, 800);
const Size _hudTestBoxSize = Size(360, 480);

const EdgeInsets _portraitSafeInsets = EdgeInsets.only(top: 49.0, bottom: 24.0);
const Duration _settlePump = Duration(milliseconds: 60);
const Duration _singleTapConfirmWait = Duration(milliseconds: 280);
const Duration _afHoldCheckElapsed = Duration(milliseconds: 1100);
const Duration _afFadeCompleteElapsed = Duration(milliseconds: 1500);
const Duration _recordingSampleElapsed = Duration(seconds: 12);
const Duration _sampleVideoDuration = Duration(seconds: 2);

const double _opacityEpsilon = 1e-2;
const double _minDaylightFrostedAlpha = 0.65;
const double _manualEvOverrideSample = 0.7;
const double _modifiedContrastSample = 1.18;
const double _sampleAudioRmsLinear = 0.22;
const double _sampleAudioPeakLinear = 0.48;
const double _tapReticleNormCoord = 0.42;
const double _sampleHalFocusDistanceM = 1.4;
const int _multiExposureTargetFrames = 2;
const int _sampleCompositeCount = 2;
const int _videoClipSampleWidth = 320;
const int _videoClipSampleHeight = 240;
const int _videoClipSampleFps = 30;
const int _sampleYear = 2026;
const int _sampleMonth = 11;
const int _sampleDay = 26;

const String _savedCustomRecipeName = 'Street Gold 400';
const String _darkroomSavedRecipeName = 'Darkroom Chrome Recipe';
const String _retiredRecipeStudioLabel = 'Film Recipe Studio';

const Key _retiredHeaderRecipeStudioKey = Key('film_lab_recipe_studio_button');
const Key _retiredImmersiveButtonKey = Key('immersive_chrome_toggle_button');

bool _isFourSidedOutline(BoxBorder? border) {
  if (border is! Border) {
    return false;
  }
  return border.top.style != BorderStyle.none &&
      border.right.style != BorderStyle.none &&
      border.bottom.style != BorderStyle.none &&
      border.left.style != BorderStyle.none;
}

void _expectZeroBorderAllInside(
  WidgetTester tester,
  Finder root, {
  required String contextLabel,
}) {
  expect(root, findsWidgets, reason: '$contextLabel root must exist');
  final candidates = find.descendant(
    of: root,
    matching: find.byWidgetPredicate(
      (widget) => widget is Container || widget is DecoratedBox,
    ),
  );
  for (final element in candidates.evaluate()) {
    final Decoration? decoration = switch (element.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    final Decoration? fgDecoration = switch (element.widget) {
      final Container c => c.foregroundDecoration,
      _ => null,
    };
    for (final dec in <Decoration?>[decoration, fgDecoration]) {
      if (dec is BoxDecoration) {
        expect(
          _isFourSidedOutline(dec.border),
          isFalse,
          reason: '$contextLabel must have zero Border.all outlines ($dec)',
        );
      }
    }
  }
}

void _expectPillFreeBrassAction(
  WidgetTester tester,
  Key buttonKey, {
  required String contextLabel,
}) {
  final buttonFinder = find.byKey(buttonKey);
  expect(buttonFinder, findsOneWidget, reason: '$contextLabel must exist');
  final decorated = find.descendant(
    of: buttonFinder,
    matching: find.byWidgetPredicate(
      (widget) => widget is Container || widget is DecoratedBox,
    ),
  );
  for (final element in decorated.evaluate()) {
    final Decoration? dec = switch (element.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    if (dec is BoxDecoration) {
      expect(
        dec.color == null || dec.color == Colors.transparent,
        isTrue,
        reason: '$contextLabel must have zero filled pill BoxDecoration ($dec)',
      );
      expect(
        dec.border,
        isNull,
        reason: '$contextLabel must have zero border outline ($dec)',
      );
    }
  }
  final checkIcon = tester.widget<HudAuxiliaryVectorIcon>(
    find.descendant(
      of: buttonFinder,
      matching: find.byType(HudAuxiliaryVectorIcon),
    ),
  );
  expect(
    checkIcon.color,
    equals(FilmicColors.brassDialAccent),
    reason: '$contextLabel icon must use FilmicColors.brassDialAccent',
  );
  expect(
    find.descendant(of: buttonFinder, matching: find.byType(Text)),
    findsNothing,
    reason: '$contextLabel stays icon-only without duplicate Save/Apply text',
  );
}

Future<ProviderContainer> _pumpFullApp(
  WidgetTester tester,
  Size viewport, {
  EdgeInsets mediaPadding = EdgeInsets.zero,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  final Widget child = mediaPadding == EdgeInsets.zero
      ? const FilmicCameraApp()
      : MediaQuery(
          data: MediaQueryData(
            size: viewport,
            padding: mediaPadding,
            viewPadding: mediaPadding,
          ),
          child: const FilmicCameraApp(),
        );
  await tester.pumpWidget(
    UncontrolledProviderScope(container: container, child: child),
  );
  await tester.pump(_settlePump);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S71.6A — Viewfinder UX & Borderless Sweep', () {
    testWidgets(
      'Resting portrait ViewfinderBottomDeck clears 3:4 frame & brightlines on 411x797, 360x780, 390x844, and 430x932 while expanded drawers use smoked glass',
      (tester) async {
        for (final viewport in const <Size>[
          _foldCoverViewport,
          _compactPhoneViewport,
          _standardIphoneViewport,
          _proMaxPhoneViewport,
        ]) {
          await _pumpFullApp(
            tester,
            viewport,
            mediaPadding: _portraitSafeInsets,
          );
          expect(tester.takeException(), isNull);

          final frameRect = tester.getRect(
            find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
          );
          final bottomBrightlineY =
              frameRect.bottom - LayoutConstants.rangefinderBrightlineInset;
          final topPlateRect = tester.getRect(find.byType(TopTelemetryPlate));
          final deck = tester.widget<ViewfinderBottomDeck>(
            find.byType(ViewfinderBottomDeck),
          );

          expect(
            topPlateRect.top,
            greaterThanOrEqualTo(
              frameRect.bottom - LayoutConstants.deckStageOverlapEpsilon,
            ),
            reason: '$viewport resting deck must clear 3:4 sensor frame',
          );
          expect(
            topPlateRect.top,
            greaterThan(bottomBrightlineY),
            reason: '$viewport bottom brightlines must clear resting deck',
          );
          expect(
            deck.isFloatingOverlay,
            isFalse,
            reason: '$viewport resting deck must remain solid #0E0E10 chassis',
          );
          expect(
            find.descendant(
              of: find.byType(ViewfinderBottomDeck),
              matching: find.byType(BackdropFilter),
            ),
            findsNothing,
            reason: '$viewport resting deck must not mount smoked-glass blur',
          );
          if (viewport == _proMaxPhoneViewport) {
            expect(
              tester.getSize(find.byType(TopTelemetryPlate)).height,
              closeTo(LayoutConstants.topTelemetryPlateHeight, _opacityEpsilon),
            );
            expect(
              tester
                  .getSize(
                    find.byKey(FilmicViewfinderKeys.quickFilmStockStrip),
                  )
                  .height,
              closeTo(LayoutConstants.filmStockStripHeight, _opacityEpsilon),
            );
            expect(
              tester.getSize(find.byType(ShutterControlDeck)).height,
              closeTo(LayoutConstants.bottomDeckHeight, _opacityEpsilon),
            );
            expect(
              tester
                  .getSize(
                      find.byKey(FilmicViewfinderKeys.shutterReleaseButton))
                  .height,
              closeTo(
                LayoutConstants.shutterButtonOuterDiameter,
                _opacityEpsilon,
              ),
            );
          }
        }

        // Expanding ManualDialsStrip on 411x797 switches cleanly to smoked glass.
        await _pumpFullApp(
          tester,
          _foldCoverViewport,
          mediaPadding: _portraitSafeInsets,
        );
        final restingFrame = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pump(_settlePump);
        expect(tester.takeException(), isNull);
        expect(
          tester.getRect(
            find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
          ),
          equals(restingFrame),
        );
        expect(
          tester
              .widget<ViewfinderBottomDeck>(find.byType(ViewfinderBottomDeck))
              .isFloatingOverlay,
          isTrue,
        );
        expect(
          find.descendant(
            of: find.byType(ViewfinderBottomDeck),
            matching: find.byType(BackdropFilter),
          ),
          findsNothing,
          reason:
              'Live viewfinder floating deck uses borderless translucent matte fill (zero GPU BackdropFilter blur over camera texture)',
        );
        expect(
          LayoutConstants.deckOverImageAlpha,
          greaterThanOrEqualTo(_minDaylightFrostedAlpha),
        );
        expect(
          LayoutConstants.deckOverImageAlpha,
          equals(LayoutConstants.frostedSheetBackgroundAlpha),
        );
        final deckMatteTint = tester.widget<ColoredBox>(
          find
              .descendant(
                of: find.byType(ViewfinderBottomDeck),
                matching: find.byWidgetPredicate(
                  (w) =>
                      w is ColoredBox &&
                      w.color ==
                          FilmicColors.obsidianChassis.withValues(
                            alpha: LayoutConstants.frostedSheetBackgroundAlpha,
                          ),
                ),
              )
              .first,
        );
        expect(
          deckMatteTint.color,
          equals(
            FilmicColors.obsidianChassis.withValues(
              alpha: LayoutConstants.frostedSheetBackgroundAlpha,
            ),
          ),
        );
      },
    );

    testWidgets(
      'TopTelemetryPlate hides intrinsic stock default EV at rest and shows EV only when hasManualEvOverride is true',
      (tester) async {
        final container = await _pumpFullApp(tester, _proMaxPhoneViewport);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..selectFilmStock(FilmStockId.chrome64);
        await tester.pump(_settlePump);

        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isFalse,
        );
        final restingReadout = tester
            .widget<Text>(
              find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
            )
            .data!;
        expect(restingReadout.contains('EV'), isFalse);
        expect(
          find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton),
          findsNothing,
        );

        controller.setExposureCompensation(_manualEvOverrideSample);
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isTrue,
        );
        final overriddenReadout = tester
            .widget<Text>(
              find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
            )
            .data!;
        expect(overriddenReadout, contains('+0.7 EV'));
        expect(
          find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton),
        );
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isFalse,
        );
        expect(
          tester
              .widget<Text>(
                find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
              )
              .data!
              .contains('EV'),
          isFalse,
        );
      },
    );

    testWidgets(
      'VideoRecordingHudBar renders single borderless smoked-glass strip without REC, AUTO, dB, or pill outlines',
      (tester) async {
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..setCaptureMode(CaptureMode.video)
              ..updateLiveAudioTelemetry(
                LiveAudioLevelTelemetry.fromLinearAmplitude(
                  rmsLinear: _sampleAudioRmsLinear,
                  peakLinear: _sampleAudioPeakLinear,
                ),
              );
        final activeState =
            container.read(filmicStudioControllerProvider).copyWith(
                  recordingState: const RecordingActive(
                    elapsed: _recordingSampleElapsed,
                  ),
                );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: VideoRecordingHudBar(
                  studioState: activeState,
                  controller: controller,
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        expect(find.text('00:12'), findsOneWidget);
        expect(find.text('30p'), findsOneWidget);
        expect(
          find.byKey(FilmicViewfinderKeys.proAudioInputModeChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proAudioVuMeter),
          findsOneWidget,
        );
        expect(find.text('REC'), findsNothing);
        expect(find.textContaining('REC '), findsNothing);
        expect(find.text('AUTO'), findsNothing);
        expect(find.textContaining('dB'), findsNothing);
        _expectZeroBorderAllInside(
          tester,
          find.byType(VideoRecordingHudBar),
          contextLabel: 'VideoRecordingHudBar',
        );
      },
    );

    testWidgets(
      'Viewfinder HUD badges, FocusLoupeWindowWidget, MultiExposureHudBar, ViewfinderPlate, overlays, and filter strips have zero Border.all, and converged-unlocked AF brackets gently fade',
      (tester) async {
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final state = container.read(filmicStudioControllerProvider);
        final previewBmp = state.liveFrame?.gradedBmpBytes ?? Uint8List(0);

        const scanningHud = FocusExposureHudState(
          focusReticleNormalized: Offset(
            _tapReticleNormCoord,
            _tapReticleNormCoord,
          ),
          focusTapSequence: 1,
          afLocked: false,
          hardwareAfState: HardwareAfState.activeScan,
          halFocusDistanceM: _sampleHalFocusDistanceM,
          exposureBiasEv: _manualEvOverrideSample,
          aeAfLocked: false,
          cameraShakeWarning: true,
          isMfDialActive: true,
          activeLoupe: FocusLoupeMagnification.x5,
        );

        Widget buildHud(FocusExposureHudState hud) {
          return MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: _hudTestBoxSize.width,
                height: _hudTestBoxSize.height,
                child: FocusExposureHudOverlay(
                  hudState: hud,
                  previewBmpBytes: previewBmp,
                  onTapFocusAndMeter: (_, __) {},
                  onDragEvThirdStops: (_) {},
                  onLongPressAeAfLock: (_) {},
                  onPinchScale: (_) {},
                  onToggleLoupeMagnification: () {},
                  onSnapHyperfocal: () {},
                ),
              ),
            ),
          );
        }

        await tester.pumpWidget(buildHud(scanningHud));
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusLoupeOverlay),
          findsOneWidget,
        );
        _expectZeroBorderAllInside(
          tester,
          find.byType(FocusExposureHudOverlay),
          contextLabel: 'FocusExposureHudOverlay + FocusLoupeWindowWidget',
        );

        // Converged-unlocked passiveFocused tap settles, ignores passiveScan
        // background trim on the same tap, and gently fades to 0.0.
        final convergedUnlockedHud = scanningHud.copyWith(
          hardwareAfState: HardwareAfState.passiveFocused,
          isMfDialActive: false,
        );
        await tester.pumpWidget(buildHud(convergedUnlockedHud));
        await tester.pump(_afHoldCheckElapsed);
        var reticleFade = tester.widget<FadeTransition>(
          find
              .ancestor(
                of: find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
                matching: find.byType(FadeTransition),
              )
              .first,
        );
        expect(reticleFade.opacity.value, closeTo(1.0, _opacityEpsilon));

        await tester.pumpWidget(
          buildHud(
            convergedUnlockedHud.copyWith(
              hardwareAfState: HardwareAfState.passiveScan,
            ),
          ),
        );
        await tester.pump(_afFadeCompleteElapsed);
        reticleFade = tester.widget<FadeTransition>(
          find
              .ancestor(
                of: find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
                matching: find.byType(FadeTransition),
              )
              .first,
        );
        expect(
          reticleFade.opacity.value,
          closeTo(LayoutConstants.focusReticleRestingOpacity, _opacityEpsilon),
        );

        // Sweep MultiExposureHudBar, ViewfinderPlate, canvas overlays & filter strips.
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: Column(
                  children: <Widget>[
                    MultiExposureHudBar(
                      session: const MultiExposureSession(
                        targetFrames: _multiExposureTargetFrames,
                      ),
                      onCycleBlendMode: () {},
                      onToggleGhost: () {},
                      onToggleAutoEv: () {},
                      onCancelSession: () {},
                    ),
                    SizedBox(
                      height: LayoutConstants.minViewfinderHeight,
                      child: ViewfinderPlate(
                        kind: ViewfinderPlateKind.noCamera,
                        onRetry: () {},
                        onOpenSettings: () {},
                      ),
                    ),
                    const ViewfinderCurtainPill(
                      label: 'Portra 400',
                      isHighlighted: true,
                    ),
                    const CompactIreLegendPill(),
                    ViewfinderRewindRollBanner(
                      onRewindAndLoadNewRoll: () {},
                      onDismiss: () {},
                    ),
                    QuickFilmStockStrip(
                      catalog: state.filmStockCatalog,
                      activeStockId: state.activeStockId,
                      onSelectStock: (_) {},
                    ),
                    MonoContrastFilterStrip(
                      activeFilter: MonoContrastGlassFilter.orange,
                      onSelectFilter: (_) {},
                    ),
                    InfraredFilterGlassStrip(
                      activeMode: InfraredMode.aerochromeEir,
                      onSelectMode: (_) {},
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);

        for (final (finder, name) in <(Finder, String)>[
          (find.byType(MultiExposureHudBar), 'MultiExposureHudBar'),
          (find.byType(ViewfinderPlate), 'ViewfinderPlate'),
          (find.byType(ViewfinderCurtainPill), 'ViewfinderCurtainPill'),
          (find.byType(CompactIreLegendPill), 'CompactIreLegendPill'),
          (
            find.byType(ViewfinderRewindRollBanner),
            'ViewfinderRewindRollBanner',
          ),
          (find.byType(QuickFilmStockStrip), 'QuickFilmStockStrip'),
          (find.byType(MonoContrastFilterStrip), 'MonoContrastFilterStrip'),
          (find.byType(InfraredFilterGlassStrip), 'InfraredFilterGlassStrip'),
        ]) {
          _expectZeroBorderAllInside(tester, finder, contextLabel: name);
        }
      },
    );
  });

  group('Track S71.6B — Film Lab & Darkroom UX & Borderless Sweep', () {
    testWidgets(
      'Retired Film Recipe Studio is replaced by inline Save Recipe · Share · Import · .cube LUT shelves in Stocks plus 1-tap Save as Recipe in Darkroom More',
      (tester) async {
        final container = await _pumpFullApp(tester, _proMaxPhoneViewport);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpAndSettle();

        expect(find.text(_retiredRecipeStudioLabel), findsNothing);
        expect(find.byKey(_retiredHeaderRecipeStudioKey), findsNothing);
        expect(
          find.ancestor(
            of: find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
            matching: find.byType(FilmLabHeaderBar),
          ),
          findsOneWidget,
        );

        // Untouched live-camera FilmLabHeaderBar starts minimal (Split Compare only),
        // revealing Undo, Redo, and Reset as soon as an edit is made.
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabToggleSplitButton),
          findsOneWidget,
        );
        expect(find.byKey(FilmicFilmLabKeys.resetRecipeButton), findsNothing);
        expect(find.byKey(FilmicFilmLabKeys.filmLabUndoButton), findsNothing);

        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _modifiedContrastSample),
        );
        await tester.pump(_settlePump);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabUndoButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabRedoButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.resetRecipeButton),
          findsOneWidget,
        );

        // 1. Save Preset inline shelf saves custom preset with 1-line name input and lists it below built-in stocks.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        expect(find.byType(FilmRecipeSaveShelf), findsOneWidget);
        _expectZeroBorderAllInside(
          tester,
          find.byType(FilmRecipeSaveShelf),
          contextLabel: 'FilmRecipeSaveShelf',
        );
        _expectPillFreeBrassAction(
          tester,
          FilmicFilmLabKeys.saveFilmicRecipeButton,
          contextLabel: 'FilmRecipeSaveShelf Save',
        );
        await tester.enterText(
          find.byKey(FilmicFilmLabKeys.recipeNameInput),
          _savedCustomRecipeName,
        );
        await tester.pump();
        final saveBtn = find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton);
        await tester.ensureVisible(saveBtn);
        await tester.pumpAndSettle();
        await tester.tap(saveBtn);
        await tester.pumpAndSettle();
        final savedEntries = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .where((e) => e.recipe.name == _savedCustomRecipeName)
            .toList();
        expect(savedEntries, hasLength(1));
        final savedTileFinder = find.byKey(
          FilmicFilmLabKeys.loadSavedFilmic(savedEntries.single.fileName),
        );
        expect(savedTileFinder, findsOneWidget);
        expect(find.text(_savedCustomRecipeName), findsOneWidget);
        // Built-in stocks and saved presets share one equal 2-column grid with no separate header.
        expect(
          find.text('SAVED PRESETS'),
          findsNothing,
        );
        final standardStockRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmStockCard('standard')),
        );
        final savedTileRect = tester.getRect(savedTileFinder);
        expect(
          savedTileRect.width,
          closeTo(standardStockRect.width, 1.0),
          reason:
              'Saved presets share the exact same 2-column tile geometry as built-in stocks',
        );
        expect(
          standardStockRect.top,
          lessThan(savedTileRect.top),
          reason:
              'Saved presets flow cleanly inside the unified 2-column preset grid',
        );
        _expectZeroBorderAllInside(
          tester,
          savedTileFinder,
          contextLabel: 'Unified saved preset tile',
        );

        // 2. Unified Import shelf (presets, links, .cube LUTs, photos) opens cleanly with zero Border.all.
        final importBtn = find.byKey(FilmicFilmLabKeys.stocksQuickImportButton);
        await tester.ensureVisible(importBtn);
        await tester.pumpAndSettle();
        await tester.tap(importBtn);
        await tester.pumpAndSettle();
        expect(find.byType(FilmRecipeImportShelf), findsOneWidget);
        _expectZeroBorderAllInside(
          tester,
          find.byType(FilmRecipeImportShelf),
          contextLabel: 'FilmRecipeImportShelf',
        );
        expect(
          find.descendant(
            of: find.byType(FilmRecipeImportShelf),
            matching: find.byType(TextField),
          ),
          findsNothing,
        );
        _expectZeroBorderAllInside(
          tester,
          find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
          contextLabel: 'Stocks action bar',
        );

        // 4. Item edit mode renders 6 clean icons + long-press Undo opens History.
        controller.openSelectedPhotoInFilmLab();
        await tester.pumpAndSettle();
        for (final iconKey in const <Key>[
          FilmicFilmLabKeys.filmLabUndoButton,
          FilmicFilmLabKeys.filmLabRedoButton,
          FilmicFilmLabKeys.filmLabToggleSplitButton,
          FilmicFilmLabKeys.filmLabPhotoRevertButton,
          FilmicFilmLabKeys.filmLabSaveNewRenderButton,
          FilmicFilmLabKeys.filmLabPhotoDoneButton,
        ]) {
          expect(find.byKey(iconKey), findsOneWidget, reason: '$iconKey');
        }
        await tester.longPress(find.byKey(FilmicFilmLabKeys.filmLabUndoButton));
        await tester.pumpAndSettle();
        expect(find.byType(FilmLabHistoryPanel), findsOneWidget);

        // 5. Darkroom More -> 1-tap Save as Recipe saves capture look into Stocks.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(DarkroomMoreMenu.buttonKey));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomMoreSaveAsRecipeButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.saveRecipeDialog),
          findsOneWidget,
        );
        await tester.enterText(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.saveRecipeDialog),
            matching: find.byKey(FilmicFilmLabKeys.recipeNameInput),
          ),
          _darkroomSavedRecipeName,
        );
        await tester.pump();
        await tester.tap(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.saveRecipeDialog),
            matching: find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton),
          ),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).savedFilmicRecipes.any(
                (entry) => entry.recipe.name == _darkroomSavedRecipeName,
              ),
          isTrue,
        );
      },
    );

    testWidgets(
      'Permanent floating [⛶] circle is removed while canvas single-tap and desktop F key toggle immersive full-screen in Darkroom and Film Lab',
      (tester) async {
        final container = await _pumpFullApp(tester, _desktopStudioViewport);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });

        // 1. Darkroom: zero permanent immersive button, single-tap & F toggle chrome.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_settlePump);
        expect(find.byKey(_retiredImmersiveButtonKey), findsNothing);

        bool anyHiddenChrome() => tester
            .widgetList<FilmicAnimatedStudioChrome>(
              find.byType(FilmicAnimatedStudioChrome),
            )
            .any((chrome) => chrome.isHidden);

        expect(anyHiddenChrome(), isFalse);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyF);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        expect(anyHiddenChrome(), isTrue);

        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomLoupeGestureDetector),
        );
        await tester.pump(_singleTapConfirmWait);
        await tester.pump(_settlePump);
        expect(anyHiddenChrome(), isFalse);

        // 2. Film Lab: zero permanent immersive button, single-tap & F toggle chrome.
        controller.openSelectedPhotoInFilmLab();
        await tester.pump(_settlePump);
        expect(find.byKey(_retiredImmersiveButtonKey), findsNothing);
        expect(anyHiddenChrome(), isFalse);

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabInteractiveViewer),
        );
        await tester.pump(_singleTapConfirmWait);
        await tester.pump(_settlePump);
        expect(anyHiddenChrome(), isTrue);

        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyF);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyF);
        await tester.pump(_settlePump);
        expect(anyHiddenChrome(), isFalse);
      },
    );

    testWidgets(
      'DarkroomMoreMenu, DarkroomFrameStyleBar, DarkroomCompositeBar, DarkroomStackSwitcherPill, DarkroomTrashSheet, DarkroomWorkspacePanels, and FilmLabWorkspacePreview have zero Border.all and zero menu subtitles',
      (tester) async {
        final container = await _pumpFullApp(tester, _proMaxPhoneViewport);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
          await controller.duplicateCaptureAsNewRender();
          await controller.waitForPendingCaptureFlushes();
        });
        controller
          ..setPhotoFramePreset(PhotoFramePreset.obsidianMatte)
          ..selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_settlePump);

        // Stack switcher + obsidianMatte DarkroomInteractivePhotoArea are live!
        expect(find.byType(DarkroomStackSwitcherPill), findsOneWidget);
        _expectZeroBorderAllInside(
          tester,
          find.byType(DarkroomStackSwitcherPill),
          contextLabel: 'DarkroomStackSwitcherPill',
        );
        _expectZeroBorderAllInside(
          tester,
          find.byType(DarkroomInteractivePhotoArea),
          contextLabel: 'DarkroomInteractivePhotoArea (obsidianMatte)',
        );

        // Open DarkroomMoreMenu -> zero Border.all & single-line items only.
        await tester.tap(find.byKey(DarkroomMoreMenu.buttonKey));
        await tester.pump(_settlePump);
        final moreItems = find.byType(MenuItemButton);
        expect(moreItems, findsWidgets);
        for (final element in moreItems.evaluate()) {
          final texts = find.descendant(
            of: find.byWidget(element.widget),
            matching: find.byType(Text),
          );
          expect(
            texts,
            findsOneWidget,
            reason: 'DarkroomMoreMenu items must be single-line subtitle-free',
          );
          expect(tester.widget<Text>(texts).maxLines, equals(1));
        }
        await tester.tap(find.byKey(DarkroomMoreMenu.buttonKey));
        await tester.pump(_settlePump);

        // Standalone sweep of DarkroomFrameStyleBar, DarkroomCompositeBar,
        // DarkroomTrashSheet, and FilmLabWorkspacePreviewStack.
        await tester.runAsync(() => controller.trashSelectedRollItem());
        final trashedState = container.read(filmicStudioControllerProvider);
        final samplePoster =
            trashedState.liveFrame?.gradedBmpBytes ?? Uint8List(0);
        final multiFrameClip = VideoRollItem(
          id: 'vid_s71_6',
          capturedAt: DateTime.utc(_sampleYear, _sampleMonth, _sampleDay),
          videoFilePath: 'bench_s71_6.mp4',
          fileStatus: VideoClipFileStatus.placeholder,
          posterBmpBytes: samplePoster,
          width: _videoClipSampleWidth,
          height: _videoClipSampleHeight,
          fps: _videoClipSampleFps,
          duration: _sampleVideoDuration,
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: 'ACEScct',
          stockId: FilmStockId.nostalgicSun,
          recipeSnapshot: trashedState.activeRecipe,
          recordedFrameBmps: <Uint8List>[samplePoster, samplePoster],
        );
        final previewVideoState = trashedState.copyWith(
          filmLabGradesSelectedPhoto: true,
          capturedVideoClips: <VideoRollItem>[multiFrameClip],
          selectedVideoClipId: multiFrameClip.id,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: Column(
                    children: <Widget>[
                      DarkroomFrameStyleBar(
                        studioState: trashedState,
                        controller: controller,
                      ),
                      DarkroomCompositeBar(
                        selectedFrameCount: _sampleCompositeCount,
                        blendMode: CompositeBlendMode.average,
                        autoEv: true,
                        isProcessing: false,
                        onSelectBlendMode: (_) {},
                        onToggleAutoEv: () {},
                        onDevelopComposite: () {},
                        onClearSelection: () {},
                      ),
                      DarkroomTrashSheet(
                        studioState: trashedState,
                        controller: controller,
                        onClose: () {},
                      ),
                      SizedBox(
                        height: LayoutConstants.minViewfinderHeight,
                        child: FilmLabWorkspacePreviewStack(
                          studioState: previewVideoState,
                          controller: controller,
                          photoViewerKey:
                              GlobalKey<DarkroomInteractiveViewerState>(),
                          loadedUngradedFrameId: null,
                          loadedUngradedBmpBytes: null,
                          stockBannerLabel: 'Portra 400',
                          onStepFilmStock: (_) {},
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);

        for (final (finder, name) in <(Finder, String)>[
          (find.byType(DarkroomFrameStyleBar), 'DarkroomFrameStyleBar'),
          (find.byType(DarkroomCompositeBar), 'DarkroomCompositeBar'),
          (find.byType(DarkroomTrashSheet), 'DarkroomTrashSheet'),
          (
            find.byType(FilmLabWorkspacePreviewStack),
            'FilmLabWorkspacePreviewStack',
          ),
        ]) {
          _expectZeroBorderAllInside(tester, finder, contextLabel: name);
        }
        expect(tester.takeException(), isNull);
      },
    );
  });
}
