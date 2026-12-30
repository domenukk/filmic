import 'dart:ui' as ui;

import 'package:filmic/main.dart'
    hide GravityVector, OutputColorSpace, TiffOrientation;
import 'package:filmic/src/core/constants/s91_lut_and_spectral_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/darkroom/darkroom_more_menu.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_exit_edit_sheet.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/pro_lut_export_sheet.dart';
import 'package:filmic/src/features/settings/photo_frame_swipe_picker.dart';
import 'package:filmic/src/rust/api/lut_export.dart';
import 'package:filmic/src/rust/color_science/aces_cct.dart';
import 'package:filmic/src/rust/color_science/working_space.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _narrowPhoneViewport = Size(320.0, 640.0);
const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _foldableTabletopViewport = Size(701.0, 841.0);
const Size _foldableBookViewport = Size(626.0, 890.0);
const double _unitPixelRatio = 1.0;
const double _tabletopSafeTop = 42.0;
const double _tabletopCreaseTop = 420.0;
const double _tabletopCreaseHeight = 20.0;
const Rect _tabletopHorizontalFold = Rect.fromLTWH(
  0.0,
  _tabletopCreaseTop,
  701.0,
  _tabletopCreaseHeight,
);
const Rect _bookVerticalFold = Rect.fromLTWH(305.0, 0.0, 16.0, 890.0);
const Rect _widePhoneCutout = Rect.fromLTWH(120.0, 0.0, 150.0, 32.0);
const Duration _settleDuration = Duration(milliseconds: 220);
const double _geomEpsilon = 1.5;

const Key _lutTriggerKey = Key('s95_lut_sheet_trigger');
const Key _exitTriggerKey = Key('s95_exit_sheet_trigger');
const Key _guideTriggerKey = Key('s95_guide_sheet_trigger');
const Key _frameTriggerKey = Key('s95_frame_sheet_trigger');

const String _sampleRecipeTitle = 'Faded Newsprint';
const String _sampleFrameId = 'FRM-0120';
const String _sampleCustomCaption = 'Morning Harbor';
const double _sampleFocalMm = 24.0;
const double _sampleApertureF = 1.7;
const double _sampleShutterS = 1.0 / 15.0;
const int _sampleIso = 6520;
const String _expectedSampleExif = '24mm · ƒ/1.7 · 1/15 · ISO 6520';
const int _sampleRollNumber = 3;
const int _sampleRollFrameNumber = 7;

const BorderRadius _expectedAllFourCornersRadius = BorderRadius.all(
  Radius.circular(LayoutConstants.frostedOverlayCardRadius),
);
const BorderRadius _expectedTopOnlyCornersRadius = BorderRadius.vertical(
  top: Radius.circular(LayoutConstants.frostedOverlayCardRadius),
);

class _FixedDisplayPostureNotifier extends DisplayPostureNotifier {
  _FixedDisplayPostureNotifier(this._fixed);

  final DisplayPosture _fixed;

  @override
  DisplayPosture build() => _fixed;
}

Future<ProviderContainer> _pumpRootMediaWorkspace(
  WidgetTester tester, {
  required Size viewport,
  required Widget child,
  EdgeInsets padding = EdgeInsets.zero,
  DisplayPosture posture = DisplayPosture.neutral,
  List<ui.DisplayFeature> displayFeatures = const <ui.DisplayFeature>[],
  bool enableBench = false,
  bool captureSampleFrame = false,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
  tester.view.displayFeatures = displayFeatures;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    tester.view.resetDisplayFeatures();
  });

  final container = createTestContainer(
    extraOverrides: <Override>[
      displayPostureProvider.overrideWith(
        () => _FixedDisplayPostureNotifier(posture),
      ),
    ],
  );
  addTearDown(container.dispose);
  if (enableBench || captureSampleFrame) {
    await tester.runAsync(() async {
      await selectCalibrationBench(container);
      if (captureSampleFrame) {
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
      }
    });
  }

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        builder: (context, appChild) {
          final inherited = MediaQuery.of(context);
          return MediaQuery(
            data: inherited.copyWith(
              padding: padding,
              viewPadding: padding,
              displayFeatures: displayFeatures,
            ),
            child: appChild!,
          );
        },
        home: Scaffold(body: child),
      ),
    ),
  );
  await tester.pump(_settleDuration);
  return container;
}

List<FilmicConceptGuideItem<DirCouplerMode>> _buildCouplerGuideItems() {
  return const <FilmicConceptGuideItem<DirCouplerMode>>[
    FilmicConceptGuideItem<DirCouplerMode>(
      value: DirCouplerMode.edgeOnly,
      id: 'edge',
      title: 'Edge',
      description: S92UiPolishStrings.couplerEdgeDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.dirEdgePath,
      isDefault: true,
    ),
    FilmicConceptGuideItem<DirCouplerMode>(
      value: DirCouplerMode.fullDensityNeutralPreserving,
      id: 'full',
      title: 'Full',
      description: S92UiPolishStrings.couplerFullDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.dirFullPath,
    ),
    FilmicConceptGuideItem<DirCouplerMode>(
      value: DirCouplerMode.asymmetricHighExposure,
      id: 'highlight',
      title: 'Highlight',
      description: S92UiPolishStrings.couplerHighlightDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.dirHighlightPath,
    ),
    FilmicConceptGuideItem<DirCouplerMode>(
      value: DirCouplerMode.positiveSlideComplement,
      id: 'slide',
      title: 'Slide',
      description: S92UiPolishStrings.couplerSlideDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.dirSlidePath,
    ),
  ];
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Wave S95 — Modal sheets, Film Lab loupe SSoT & live frame metadata', () {
    testWidgets(
      '1. showProLutExportSheet rounds all 4 corners with safe breathing room at 378dp tabletop, enforces >=44dp touch targets at 320dp, uses FilmicCheckWell, and ignores flat cutouts',
      (tester) async {
        const tabletopFeatures = <ui.DisplayFeature>[
          ui.DisplayFeature(
            bounds: _tabletopHorizontalFold,
            type: ui.DisplayFeatureType.fold,
            state: ui.DisplayFeatureState.postureHalfOpened,
          ),
        ];
        const tabletopPosture = DisplayPosture(
          hingeStatus: DisplayHingeStatus.partiallyOpen,
          divisionRects: <Rect>[_tabletopHorizontalFold],
          isFoldableDevice: true,
        );

        Future<ExportedLutBundleOutcome?> dummyExport(
          ProLutExportSelection _,
        ) async => null;

        // A. Tabletop foldable: 701x841, top safe area 42dp, fold at 420..440 => 378dp subscreen.
        await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableTabletopViewport,
          padding: const EdgeInsets.only(top: _tabletopSafeTop),
          posture: tabletopPosture,
          displayFeatures: tabletopFeatures,
          child: Builder(
            builder: (triggerCtx) => TextButton(
              key: _lutTriggerKey,
              onPressed: () {
                showProLutExportSheet(
                  context: triggerCtx,
                  recipeTitle: _sampleRecipeTitle,
                  onExport: dummyExport,
                );
              },
              child: const Text(_sampleRecipeTitle),
            ),
          ),
        );

        await tester.tap(find.byKey(_lutTriggerKey));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final sheetFinder = find.byKey(S91LutAndSpectralKeys.proLutExportSheet);
        expect(sheetFinder, findsOneWidget);
        expect(
          find.byKey(S91LutAndSpectralKeys.proLutDragHandle),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: sheetFinder,
            matching: find.byType(VerticalEdgeFadeMask),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(S91LutAndSpectralKeys.proLutRunQaToggle),
            matching: find.byType(FilmicCheckWell),
          ),
          findsOneWidget,
        );

        final sheetMaterialFinder = find.descendant(
          of: sheetFinder,
          matching: find.byWidgetPredicate(
            (w) =>
                w is Material &&
                w.color == FilmicColors.vulcaniteSurface &&
                w.borderRadius != null,
          ),
        );
        final tabletopMaterial = tester.widget<Material>(sheetMaterialFinder);
        expect(
          tabletopMaterial.borderRadius,
          equals(_expectedAllFourCornersRadius),
          reason: 'Pro LUT sheet must round all 4 corners on horizontal fold',
        );

        final tabletopRect = tester.getRect(sheetMaterialFinder);
        expect(
          tabletopRect.top,
          greaterThanOrEqualTo(
            _tabletopSafeTop + LayoutConstants.space8 - _geomEpsilon,
          ),
          reason: 'Pro LUT sheet must clear status bar icons + 8dp breathing',
        );
        expect(
          tabletopRect.bottom,
          lessThanOrEqualTo(
            _tabletopCreaseTop - LayoutConstants.space8 + _geomEpsilon,
          ),
          reason: 'Pro LUT sheet must clear horizontal fold crease by 8dp',
        );

        // Verify touch target dimensions on key interactive elements.
        final closeSize = tester.getSize(
          find.byKey(S91LutAndSpectralKeys.proLutCloseButton),
        );
        expect(
          closeSize.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          closeSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        final formatTileSize = tester.getSize(
          find.byKey(
            S91LutAndSpectralKeys.proLutFormatChip(
              FrbLutExportFormat.cube.name,
            ),
          ),
        );
        expect(
          formatTileSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        final chipSize = tester.getSize(
          find.byKey(
            S91LutAndSpectralKeys.proLutInputSpaceChip(
              LutInputSpace.acesCct.name,
            ),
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

        final qaToggleFinder = find.byKey(
          S91LutAndSpectralKeys.proLutRunQaToggle,
        );
        await tester.ensureVisible(qaToggleFinder);
        await tester.pumpAndSettle();
        final qaToggleSize = tester.getSize(qaToggleFinder);
        expect(
          qaToggleSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        final submitFinder = find.byKey(
          S91LutAndSpectralKeys.proLutSubmitButton,
        );
        final submitRect = tester.getRect(submitFinder);
        expect(
          submitRect.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          tabletopRect.right - submitRect.right,
          greaterThanOrEqualTo(LayoutConstants.space16 - _geomEpsilon),
          reason:
              'Pinned Export button must keep >= 16dp right inset inside sheet',
        );
        expect(
          tabletopRect.bottom - submitRect.bottom,
          greaterThanOrEqualTo(LayoutConstants.space12 - _geomEpsilon),
          reason:
              'Pinned Export button must keep >= 12dp bottom inset inside sheet',
        );

        await tester.tap(find.byKey(S91LutAndSpectralKeys.proLutCloseButton));
        await tester.pumpAndSettle();
        expect(sheetFinder, findsNothing);

        // B. Narrow 320dp flat phone with a wide top camera cutout:
        //    must stay top-rounded only and render with zero overflow.
        await _pumpRootMediaWorkspace(
          tester,
          viewport: _narrowPhoneViewport,
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: _widePhoneCutout,
              type: ui.DisplayFeatureType.cutout,
              state: ui.DisplayFeatureState.unknown,
            ),
          ],
          child: Builder(
            builder: (triggerCtx) => TextButton(
              key: _lutTriggerKey,
              onPressed: () {
                showProLutExportSheet(
                  context: triggerCtx,
                  recipeTitle: _sampleRecipeTitle,
                  onExport: dummyExport,
                );
              },
              child: const Text(_sampleRecipeTitle),
            ),
          ),
        );

        await tester.tap(find.byKey(_lutTriggerKey));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final flatMaterial = tester.widget<Material>(sheetMaterialFinder);
        expect(
          flatMaterial.borderRadius,
          equals(_expectedTopOnlyCornersRadius),
          reason: 'Wide top phone cutout must keep top-only rounded corners',
        );
        final flatRect = tester.getRect(sheetMaterialFinder);
        final flatSubmitRect = tester.getRect(submitFinder);
        expect(
          flatRect.right - flatSubmitRect.right,
          greaterThanOrEqualTo(LayoutConstants.space16 - _geomEpsilon),
          reason: 'Flat sheet Export button must keep >= 16dp right inset',
        );
        expect(
          flatRect.bottom - flatSubmitRect.bottom,
          greaterThanOrEqualTo(LayoutConstants.space12 - _geomEpsilon),
          reason: 'Flat sheet Export button must keep >= 12dp bottom inset',
        );
        expect(
          tester
              .getSize(
                find.byKey(
                  S91LutAndSpectralKeys.proLutOutputSpaceChip(
                    OutputColorSpace.srgb.name,
                  ),
                ),
              )
              .height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
      },
    );

    testWidgets(
      '2. showFilmLabExitEditSheet clears status bar and fits inside 378dp tabletop subscreen without overflow',
      (tester) async {
        FilmLabExitDecision? decision;
        const tabletopFeatures = <ui.DisplayFeature>[
          ui.DisplayFeature(
            bounds: _tabletopHorizontalFold,
            type: ui.DisplayFeatureType.fold,
            state: ui.DisplayFeatureState.postureHalfOpened,
          ),
        ];
        const tabletopPosture = DisplayPosture(
          hingeStatus: DisplayHingeStatus.partiallyOpen,
          divisionRects: <Rect>[_tabletopHorizontalFold],
          isFoldableDevice: true,
        );

        await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableTabletopViewport,
          padding: const EdgeInsets.only(top: _tabletopSafeTop),
          posture: tabletopPosture,
          displayFeatures: tabletopFeatures,
          child: Builder(
            builder: (triggerCtx) => TextButton(
              key: _exitTriggerKey,
              onPressed: () async {
                decision = await showFilmLabExitEditSheet(
                  triggerCtx,
                  isLogVideo: false,
                  isRawPhoto: true,
                  canSaveAsCopy: true,
                );
              },
              child: const Text(FilmicFilmLabStrings.filmLabExitSheetTitle),
            ),
          ),
        );

        await tester.tap(find.byKey(_exitTriggerKey));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final exitSheet = find.byKey(FilmicFilmLabKeys.filmLabExitEditSheet);
        expect(exitSheet, findsOneWidget);
        expect(
          find.descendant(
            of: exitSheet,
            matching: find.byType(SingleChildScrollView),
          ),
          findsOneWidget,
        );

        final rect = tester.getRect(exitSheet);
        expect(rect.top, greaterThanOrEqualTo(_tabletopSafeTop - _geomEpsilon));
        expect(
          rect.bottom,
          lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
        );

        final saveCopyBtn = find.byKey(
          FilmicFilmLabKeys.filmLabExitSaveCopyButton,
        );
        await tester.ensureVisible(saveCopyBtn);
        await tester.tap(saveCopyBtn);
        await tester.pumpAndSettle();
        expect(decision, equals(FilmLabExitDecision.saveAsCopy));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '3. showFilmicConceptGuideSheet renders drag handle and VerticalEdgeFadeMask cleanly at 378dp tabletop height',
      (tester) async {
        DirCouplerMode? selected;
        const tabletopFeatures = <ui.DisplayFeature>[
          ui.DisplayFeature(
            bounds: _tabletopHorizontalFold,
            type: ui.DisplayFeatureType.fold,
            state: ui.DisplayFeatureState.postureHalfOpened,
          ),
        ];
        const tabletopPosture = DisplayPosture(
          hingeStatus: DisplayHingeStatus.partiallyOpen,
          divisionRects: <Rect>[_tabletopHorizontalFold],
          isFoldableDevice: true,
        );

        await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableTabletopViewport,
          padding: const EdgeInsets.only(top: _tabletopSafeTop),
          posture: tabletopPosture,
          displayFeatures: tabletopFeatures,
          child: Builder(
            builder: (triggerCtx) => TextButton(
              key: _guideTriggerKey,
              onPressed: () {
                showFilmicConceptGuideSheet<DirCouplerMode>(
                  context: triggerCtx,
                  title: S92UiPolishStrings.couplerGuideTitle,
                  subtitle: S92UiPolishStrings.couplerGuideSubtitle,
                  items: _buildCouplerGuideItems(),
                  activeValue: DirCouplerMode.edgeOnly,
                  onSelect: (mode) => selected = mode,
                );
              },
              child: const Text(S92UiPolishStrings.couplerGuideTitle),
            ),
          ),
        );

        await tester.tap(find.byKey(_guideTriggerKey));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final sheet = find.byKey(S92UiPolishKeys.conceptGuideSheet);
        expect(sheet, findsOneWidget);
        expect(
          find.byKey(S92UiPolishKeys.conceptGuideDragHandle),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: sheet,
            matching: find.byType(VerticalEdgeFadeMask),
          ),
          findsOneWidget,
        );

        final sheetRect = tester.getRect(sheet);
        expect(
          sheetRect.top,
          greaterThanOrEqualTo(
            _tabletopSafeTop +
                LayoutConstants.topTelemetryPlateHeight +
                LayoutConstants.space8 -
                _geomEpsilon,
          ),
        );
        expect(
          sheetRect.bottom,
          lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
        );

        // Scroll to the 4th card ('Slide') and verify tap-to-select works.
        final slideOption = find.byKey(
          S92UiPolishKeys.conceptGuideOption('slide'),
        );
        await tester.ensureVisible(slideOption);
        await tester.pumpAndSettle();
        await tester.tap(slideOption);
        await tester.pumpAndSettle();
        expect(selected, equals(DirCouplerMode.positiveSlideComplement));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '4. Film Lab 1:1 loupe overlay & native ROI share resolveLoupeChromeHidden and exact previewArea bounds across Tabletop, Book, and standalone flat resting stage',
      (tester) async {
        // Canonical SSoT helper matrix.
        expect(
          DarkroomOneToOneLoupeOverlay.resolveLoupeChromeHidden(
            isChromeHidden: false,
            expandStageWhenChromeHidden: true,
            centerInAvailableBounds: true,
          ),
          isTrue,
        );
        expect(
          DarkroomOneToOneLoupeOverlay.resolveLoupeChromeHidden(
            isChromeHidden: false,
            expandStageWhenChromeHidden: true,
            centerInAvailableBounds: false,
          ),
          isFalse,
        );
        expect(
          DarkroomOneToOneLoupeOverlay.resolveLoupeChromeHidden(
            isChromeHidden: true,
            expandStageWhenChromeHidden: true,
            centerInAvailableBounds: false,
          ),
          isTrue,
        );
        expect(
          DarkroomInteractivePhotoArea.resolveLoupeChromeHidden(
            isChromeHidden: false,
            expandStageWhenChromeHidden: false,
            centerInAvailableBounds: true,
          ),
          isTrue,
        );

        // Standalone FilmLabWorkspacePreviewStack with centerPreviewInStage=false
        // keeps resting portrait loupe aligned to StudioStageGeometry (isChromeHidden=false),
        // while centerPreviewInStage=true switches to centered bounds (isChromeHidden=true).
        final standaloneContainer = createTestContainer();
        addTearDown(standaloneContainer.dispose);
        await tester.runAsync(() async {
          await selectCalibrationBench(standaloneContainer);
          final ctrl = standaloneContainer.read(
            filmicStudioControllerProvider.notifier,
          );
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
          ctrl.openSelectedPhotoInFilmLab();
          ctrl.setDarkroomOneToOneLoupe(
            active: true,
            normalizedPosition: const Offset(0.5, 0.5),
          );
        });
        final standaloneState = standaloneContainer.read(
          filmicStudioControllerProvider,
        );
        final standaloneCtrl = standaloneContainer.read(
          filmicStudioControllerProvider.notifier,
        );

        for (final centered in const <bool>[false, true]) {
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: standaloneContainer,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: SizedBox.fromSize(
                    size: _phonePortraitViewport,
                    child: FilmLabWorkspacePreviewStack(
                      studioState: standaloneState,
                      controller: standaloneCtrl,
                      photoViewerKey: GlobalKey(),
                      loadedUngradedFrameId: null,
                      loadedUngradedBmpBytes: null,
                      stockBannerLabel: null,
                      isChromeHidden: false,
                      centerPreviewInStage: centered,
                      onStepFilmStock: (_) {},
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
          final consumer = tester.widget<DarkroomOneToOneLoupeConsumer>(
            find.byType(DarkroomOneToOneLoupeConsumer),
          );
          expect(consumer.isChromeHidden, equals(centered));
        }

        // Real FilmLabWorkspace in Tabletop split: previewArea height < outer height
        // and loupe consumer shares centerPreviewInStage=true parity.
        const tabletopFeatures = <ui.DisplayFeature>[
          ui.DisplayFeature(
            bounds: _tabletopHorizontalFold,
            type: ui.DisplayFeatureType.fold,
            state: ui.DisplayFeatureState.postureHalfOpened,
          ),
        ];
        const tabletopPosture = DisplayPosture(
          hingeStatus: DisplayHingeStatus.partiallyOpen,
          hingeAngleDegrees: 110.0,
          divisionRects: <Rect>[_tabletopHorizontalFold],
          isFoldableDevice: true,
        );

        final tabletopContainer = await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableTabletopViewport,
          posture: tabletopPosture,
          displayFeatures: tabletopFeatures,
          captureSampleFrame: true,
          child: const FilmLabWorkspace(),
        );
        final tabletopCtrl = tabletopContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        tabletopCtrl.openSelectedPhotoInFilmLab();
        await tester.pump(_settleDuration);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabTabletopLayout),
          findsOneWidget,
        );

        final tabletopPreviewSize = tester.getSize(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        expect(
          tabletopPreviewSize.height,
          lessThan(_foldableTabletopViewport.height),
        );

        await tester.runAsync(() async {
          tabletopCtrl.setDarkroomOneToOneLoupe(
            active: true,
            normalizedPosition: const Offset(0.5, 0.8),
          );
          await Future<void>.delayed(_settleDuration);
        });
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          tester
              .widget<DarkroomOneToOneLoupeConsumer>(
                find.byType(DarkroomOneToOneLoupeConsumer),
              )
              .isChromeHidden,
          isTrue,
        );

        // Real FilmLabWorkspace in Book split: left previewArea width < outer width
        // and loupe consumer shares centerPreviewInStage=true parity.
        const bookPosture = DisplayPosture(
          hingeStatus: DisplayHingeStatus.partiallyOpen,
          hingeAngleDegrees: 115.0,
          divisionRects: <Rect>[_bookVerticalFold],
          isFoldableDevice: true,
        );
        final bookContainer = await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableBookViewport,
          posture: bookPosture,
          captureSampleFrame: true,
          child: const FilmLabWorkspace(),
        );
        final bookCtrl = bookContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        bookCtrl.openSelectedPhotoInFilmLab();
        await tester.pump(_settleDuration);
        expect(find.byKey(FilmicFilmLabKeys.filmLabBookLayout), findsOneWidget);

        final bookPreviewSize = tester.getSize(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        expect(bookPreviewSize.width, lessThan(_foldableBookViewport.width));
        await tester.runAsync(() async {
          bookCtrl.setDarkroomOneToOneLoupe(
            active: true,
            normalizedPosition: const Offset(0.5, 0.8),
          );
          await Future<void>.delayed(_settleDuration);
        });
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          tester
              .widget<DarkroomOneToOneLoupeConsumer>(
                find.byType(DarkroomOneToOneLoupeConsumer),
              )
              .isChromeHidden,
          isTrue,
        );
        expect(
          tester
              .widget<StudioStagePositionedFrame>(
                find.byType(StudioStagePositionedFrame),
              )
              .centerInAvailableBounds,
          isTrue,
        );
      },
    );

    testWidgets(
      '5. resolvePhotoFrameSampleMetadata uses real latest photo stock, EXIF & caption, hides under No Peeking, falls back when empty, and renders in PhotoFrameSwipePickerSheet',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        final baseState = container.read(filmicStudioControllerProvider);

        // A. Empty roll falls back cleanly to sample metadata & null preview bytes.
        final emptyMeta = resolvePhotoFrameSampleMetadata(baseState);
        expect(emptyMeta.previewBytes, isNull);
        expect(
          emptyMeta.stockName,
          equals(StringConstants.photoFrameSampleStockName),
        );
        expect(
          emptyMeta.exifLine,
          equals(StringConstants.photoFrameSampleExif),
        );
        expect(
          emptyMeta.captionLine,
          equals(StringConstants.photoFrameSampleCaption),
        );
        expect(
          emptyMeta.rebateEdgeLabel,
          equals(StringConstants.photoFrameSampleRebateEdge),
        );

        // B. Capture a real bench frame, then construct a realistic capture record
        //    matching Faded Newsprint / 24mm / f/1.7 / 1/15 / ISO 6520 / FRM-0120.
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        final capturedState = container.read(filmicStudioControllerProvider);
        final baseRecord = capturedState.capturedRoll.first;
        final sampleRecord = baseRecord.copyWith(
          id: _sampleFrameId,
          recipeSnapshot: baseRecord.recipeSnapshot.copyWith(
            name: _sampleRecipeTitle,
            iso: _sampleIso,
          ),
          lensFocalMm: _sampleFocalMm,
          hasCalibratedFocalLength: true,
          lensApertureF: _sampleApertureF,
          shutterSpeedS: _sampleShutterS,
          clearUserCaption: true,
        );
        final stateWithPhoto = capturedState.copyWith(
          capturedRoll: <CapturedFrameRecord>[sampleRecord],
        );

        final liveMeta = resolvePhotoFrameSampleMetadata(stateWithPhoto);
        expect(liveMeta.previewBytes, isNotNull);
        expect(liveMeta.previewBytes, isNotEmpty);
        expect(liveMeta.stockName, equals(_sampleRecipeTitle));
        expect(liveMeta.exifLine, equals(_expectedSampleExif));
        expect(liveMeta.captionLine, equals(_sampleFrameId));
        expect(liveMeta.rebateEdgeLabel, equals(_sampleFrameId));
        expect(
          resolvePhotoFrameSamplePreviewBytes(stateWithPhoto),
          equals(liveMeta.previewBytes),
        );

        // Custom user caption overrides frame ID for both footer and 35mm rebate.
        final captionedMeta = resolvePhotoFrameSampleMetadata(
          capturedState.copyWith(
            capturedRoll: <CapturedFrameRecord>[
              sampleRecord.copyWith(userCaption: _sampleCustomCaption),
            ],
          ),
        );
        expect(captionedMeta.captionLine, equals(_sampleCustomCaption));
        expect(
          captionedMeta.rebateEdgeLabel,
          equals(_sampleCustomCaption.toUpperCase()),
        );

        // Film roll number formats canonical 'ROLL #N · kA' & '35MM · kA'.
        final rolledMeta = resolvePhotoFrameSampleMetadata(
          capturedState.copyWith(
            capturedRoll: <CapturedFrameRecord>[
              sampleRecord.copyWith(
                rollNumber: _sampleRollNumber,
                rollFrameNumber: _sampleRollFrameNumber,
              ),
            ],
          ),
        );
        expect(rolledMeta.captionLine, equals('ROLL #3 · 7A'));
        expect(rolledMeta.rebateEdgeLabel, equals('35MM · 7A'));

        // C. No Peeking hides both photo bytes and authentic metadata.
        final noPeekingState = stateWithPhoto.copyWith(
          filmRollSession: const FilmRollSession(
            rollNumber: 1,
            capacity: FilmRollCapacity.exp24,
            lockedStockId: FilmStockId.chrome64,
            lockedStockName: StringConstants.photoFrameSampleStockName,
            exposuresTaken: 1,
            phase: FilmRollPhase.active,
            noPeeking: true,
            character: FilmRollCharacterConfig(),
          ),
        );
        final hiddenMeta = resolvePhotoFrameSampleMetadata(noPeekingState);
        expect(hiddenMeta.previewBytes, isNull);
        expect(
          hiddenMeta.stockName,
          equals(StringConstants.photoFrameSampleStockName),
        );
        expect(
          hiddenMeta.exifLine,
          equals(StringConstants.photoFrameSampleExif),
        );
        expect(
          hiddenMeta.captionLine,
          equals(StringConstants.photoFrameSampleCaption),
        );
        expect(resolvePhotoFrameSamplePreviewBytes(noPeekingState), isNull);

        // D. Render real PhotoFrameSwipePickerSheet on Gallery & 35mm Rebate and
        //    verify authentic metadata replaces hardcoded sample copy.
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await _pumpRootMediaWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          child: Builder(
            builder: (triggerCtx) => TextButton(
              key: _frameTriggerKey,
              onPressed: () {
                showPhotoFrameSwipePickerSheet(
                  context: triggerCtx,
                  initialConfig: const PhotoFrameConfig(
                    preset: PhotoFramePreset.galleryWhite,
                  ),
                  controller: controller,
                  sampleMetadata: liveMeta,
                );
              },
              child: const Text(StringConstants.settingsPhotoFramePreviewLabel),
            ),
          ),
        );

        await tester.tap(find.byKey(_frameTriggerKey));
        await tester.pumpAndSettle();
        expect(find.text(_sampleRecipeTitle), findsWidgets);
        expect(find.text(_expectedSampleExif), findsWidgets);
        expect(find.text(_sampleFrameId), findsWidgets);
        expect(
          find.text(StringConstants.photoFrameSampleStockName),
          findsNothing,
        );
        expect(find.text(StringConstants.photoFrameSampleExif), findsNothing);

        // Jump to 35mm film rebate card and check uppercase edge markings.
        await tester.tap(
          find.byKey(
            FilmicSettingsKeys.photoFrameSheetDot(
              PhotoFramePreset.filmRebate35mm.name,
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text(_sampleRecipeTitle.toUpperCase()), findsOneWidget);
        expect(
          find.text(StringConstants.photoFrameSampleRebateEdge),
          findsNothing,
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '6. DarkroomMoreMenu applies frostedOverlayCardRadius, subtle breathing offset, and clears right screen edge cleanly at 320dp',
      (tester) async {
        await _pumpRootMediaWorkspace(
          tester,
          viewport: _narrowPhoneViewport,
          child: Align(
            alignment: Alignment.bottomRight,
            child: DarkroomMoreMenu(
              activeActions: const <DarkroomMoreAction>{},
              showTrashBin: false,
              trashedCount: 0,
              onToggleTrashBin: () {},
              onSelect: (_) {},
              canExportOriginal: true,
            ),
          ),
        );

        final menuAnchor = tester.widget<MenuAnchor>(find.byType(MenuAnchor));
        expect(menuAnchor.alignmentOffset?.dx, lessThan(0.0));
        expect(menuAnchor.alignmentOffset?.dy, lessThan(0.0));

        await tester.tap(find.byKey(DarkroomMoreMenu.buttonKey));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final menuSurfaceFinder = find.ancestor(
          of: find.byKey(DarkroomMoreAction.duplicate.itemKey),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        expect(menuSurfaceFinder, findsOneWidget);
        final menuSurface = tester.widget<FilmicFrostedOverlaySurface>(
          menuSurfaceFinder,
        );
        expect(menuSurface.borderRadius, equals(_expectedAllFourCornersRadius));

        final menuRect = tester.getRect(menuSurfaceFinder);
        expect(
          menuRect.right,
          lessThanOrEqualTo(
            _narrowPhoneViewport.width - LayoutConstants.space12 + _geomEpsilon,
          ),
          reason: 'Darkroom More popup must maintain right breathing margin',
        );
        expect(menuRect.left, greaterThanOrEqualTo(-_geomEpsilon));
      },
    );
  });
}
