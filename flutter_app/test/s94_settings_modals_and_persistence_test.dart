import 'dart:io';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import 'package:filmic/src/core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_native.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _foldableTabletopViewport = Size(701.0, 841.0);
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
const Rect _verticalBookFold = Rect.fromLTWH(340.0, 0.0, 20.0, 841.0);
const Rect _widePhoneCutout = Rect.fromLTWH(120.0, 0.0, 150.0, 32.0);
const Duration _settleDuration = Duration(milliseconds: 220);
const double _geomEpsilon = 1.5;
const double _scrollStepPx = 180.0;
const double _swipeDragOffsetX = -260.0;
const Key _disclosureHeaderKey = Key('s94_test_disclosure_header');
const Key _disclosureInfoKey = Key('s94_test_disclosure_info');
const Key _disclosureBodyKey = Key('s94_test_disclosure_body');
const Key _conceptTriggerKey = Key('s94_test_concept_trigger');
const String _disclosureTitle = 'Color Pipeline';
const String _disclosureBodyText = 'Disclosure content';
const String _legacySteppedStopsValue = 'steppedStops';
const String _legacyLensStopsValue = 'lensStops';
const String _unknownPinchZoomValue = 'unknownZoomMode';
const String _customRecipePathName = 's94_custom_recipe';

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
  bool enableBench = true,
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
  if (enableBench) {
    await tester.runAsync(() => selectCalibrationBench(container));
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
        home: Scaffold(body: SafeArea(child: child)),
      ),
    ),
  );
  await tester.pump(_settleDuration);
  return container;
}

List<FilmicConceptGuideItem<TonemapCurveMode>> _buildSampleConceptItems() {
  return const <FilmicConceptGuideItem<TonemapCurveMode>>[
    FilmicConceptGuideItem<TonemapCurveMode>(
      value: TonemapCurveMode.agxDefault,
      id: 'agx',
      title: 'AgX',
      description: S92UiPolishStrings.tonemapAgxDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.curveAgxPath,
      isDefault: true,
    ),
    FilmicConceptGuideItem<TonemapCurveMode>(
      value: TonemapCurveMode.acesFilmic,
      id: 'aces',
      title: 'ACES',
      description: S92UiPolishStrings.tonemapAcesDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.curveAcesPath,
    ),
    FilmicConceptGuideItem<TonemapCurveMode>(
      value: TonemapCurveMode.reinhardExtended,
      id: 'reinhard',
      title: 'Reinhard',
      description: S92UiPolishStrings.tonemapReinhardDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.curveReinhardPath,
    ),
    FilmicConceptGuideItem<TonemapCurveMode>(
      value: TonemapCurveMode.sigmoid,
      id: 'sigmoid',
      title: 'Sigmoid',
      description: S92UiPolishStrings.tonemapSigmoidDesc,
      diagramSvgPath: FilmicSpectralAndLutSvgPaths.curveSigmoidPath,
    ),
  ];
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Wave S94 — Horizontal fold-hinge helper & modal sheets', () {
    testWidgets(
      '1. hasHorizontalFoldHinge ignores flat-phone cutouts and vertical folds, matches horizontal fold and hinge',
      (tester) async {
        Future<bool> evaluate(List<ui.DisplayFeature> features) async {
          late bool result;
          await tester.pumpWidget(
            MediaQuery(
              data: MediaQueryData(
                size: _phonePortraitViewport,
                displayFeatures: features,
              ),
              child: Builder(
                builder: (context) {
                  result = hasHorizontalFoldHinge(context);
                  return const SizedBox.shrink();
                },
              ),
            ),
          );
          return result;
        }

        expect(await evaluate(const <ui.DisplayFeature>[]), isFalse);
        expect(
          await evaluate(
            const <ui.DisplayFeature>[
              ui.DisplayFeature(
                bounds: _widePhoneCutout,
                type: ui.DisplayFeatureType.cutout,
                state: ui.DisplayFeatureState.unknown,
              ),
            ],
          ),
          isFalse,
          reason: 'Wide top camera cutouts on flat phones must not match',
        );
        expect(
          await evaluate(
            const <ui.DisplayFeature>[
              ui.DisplayFeature(
                bounds: _verticalBookFold,
                type: ui.DisplayFeatureType.fold,
                state: ui.DisplayFeatureState.postureHalfOpened,
              ),
            ],
          ),
          isFalse,
          reason: 'Vertical book-mode folds must not match horizontal hinge',
        );
        expect(
          await evaluate(
            const <ui.DisplayFeature>[
              ui.DisplayFeature(
                bounds: _tabletopHorizontalFold,
                type: ui.DisplayFeatureType.fold,
                state: ui.DisplayFeatureState.postureHalfOpened,
              ),
            ],
          ),
          isTrue,
        );
        expect(
          await evaluate(
            const <ui.DisplayFeature>[
              ui.DisplayFeature(
                bounds: _tabletopHorizontalFold,
                type: ui.DisplayFeatureType.hinge,
                state: ui.DisplayFeatureState.postureHalfOpened,
              ),
            ],
          ),
          isTrue,
        );
      },
    );

    testWidgets(
      '2. All 3 modal sheets round all 4 corners and keep top header clearance without clipping on 378dp tabletop subscreen, while wide cutouts stay top-rounded only',
      (tester) async {
        // A. Flat phone with a wide top camera cutout -> top-only corners.
        await _pumpRootMediaWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: _widePhoneCutout,
              type: ui.DisplayFeatureType.cutout,
              state: ui.DisplayFeatureState.unknown,
            ),
          ],
          child: const DiagnosticsWorkspace(),
        );

        await tester
            .tap(find.byKey(FilmicSettingsKeys.settingsInfoCaptureMode));
        await tester.pumpAndSettle();
        final flatInfoSurface = tester.widget<FilmicFrostedOverlaySurface>(
          find.ancestor(
            of: find.byKey(FilmicSettingsKeys.settingsInfoSheet),
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
        );
        expect(
          flatInfoSurface.borderRadius,
          equals(_expectedTopOnlyCornersRadius),
          reason: 'Flat phone cutout must keep top-only bottom sheet rounding',
        );
        await tester.tap(
          find.byKey(FilmicSettingsKeys.settingsInfoSheetCloseButton),
        );
        await tester.pumpAndSettle();

        // B. Tabletop foldable: 701x841 with 42dp top safe area + horizontal fold
        //    at y=420..440 => exact 378dp usable upper tabletop subscreen.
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

        final container = await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableTabletopViewport,
          padding: const EdgeInsets.only(top: _tabletopSafeTop),
          posture: tabletopPosture,
          displayFeatures: tabletopFeatures,
          child: const DiagnosticsWorkspace(),
        );

        final headerRect = tester.getRect(find.byType(DiagnosticsHeaderBar));
        final expectedMinSheetTop =
            headerRect.bottom + LayoutConstants.space8 - _geomEpsilon;

        // B1. showSettingsRowInfoSheet (Capture Mode — 4 entries).
        final infoBtn = find.byKey(FilmicSettingsKeys.settingsInfoCaptureMode);
        await tester.ensureVisible(infoBtn);
        await tester.tap(infoBtn);
        await tester.pumpAndSettle();

        final infoSurfaceFinder = find.ancestor(
          of: find.byKey(FilmicSettingsKeys.settingsInfoSheet),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        final infoSurface =
            tester.widget<FilmicFrostedOverlaySurface>(infoSurfaceFinder);
        expect(
          infoSurface.borderRadius,
          equals(_expectedAllFourCornersRadius),
        );
        final infoRect = tester.getRect(infoSurfaceFinder);
        expect(
          infoRect.top,
          greaterThanOrEqualTo(expectedMinSheetTop),
          reason: 'Info sheet must clear Settings header on tabletop fold',
        );
        expect(
          infoRect.bottom,
          lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
        );
        expect(tester.takeException(), isNull);

        await tester.tap(
          find.byKey(FilmicSettingsKeys.settingsInfoSheetCloseButton),
        );
        await tester.pumpAndSettle();

        // B2. PhotoFrameSwipePickerSheet — verify 4 corners, header clearance,
        //     and all 5 dots + 3 metadata toggles unclipped at 378dp height.
        final previewBtn = find.byKey(
          FilmicSettingsKeys.photoFramePreviewButton,
        );
        await tester.scrollUntilVisible(
          previewBtn,
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.tap(previewBtn);
        await tester.pumpAndSettle();

        await tester.drag(
          find.byKey(FilmicSettingsKeys.photoFrameSwipePageView),
          const Offset(_swipeDragOffsetX, 0.0),
        );
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider.notifier)
              .effectivePhotoFrameConfig
              .preset,
          equals(PhotoFramePreset.galleryWhite),
        );

        final frameSurfaceFinder = find.ancestor(
          of: find.byKey(FilmicSettingsKeys.photoFrameSwipeSheet),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        final frameSurface =
            tester.widget<FilmicFrostedOverlaySurface>(frameSurfaceFinder);
        expect(
          frameSurface.borderRadius,
          equals(_expectedAllFourCornersRadius),
        );
        final frameRect = tester.getRect(frameSurfaceFinder);
        expect(
          frameRect.top,
          greaterThanOrEqualTo(expectedMinSheetTop),
          reason: 'Frame picker sheet must clear Settings header on tabletop',
        );
        expect(
          frameRect.bottom,
          lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
        );

        for (final preset in PhotoFramePreset.values) {
          final dotFinder = find.byKey(
            FilmicSettingsKeys.photoFrameSheetDot(preset.name),
          );
          final dotRect = tester.getRect(dotFinder);
          expect(
            dotRect.bottom,
            lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
            reason: 'Dot for ${preset.name} must not clip at 378dp subscreen',
          );
          expect(
            dotRect.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
            reason: 'Dot for ${preset.name} must be >= 44dp wide',
          );
          expect(
            dotRect.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
            reason: 'Dot for ${preset.name} must be >= 44dp tall',
          );
        }
        for (final fieldKey in const <Key>[
          FilmicSettingsKeys.photoFrameSheetFieldFilmSim,
          FilmicSettingsKeys.photoFrameSheetFieldExif,
          FilmicSettingsKeys.photoFrameSheetFieldCaption,
        ]) {
          final toggleRect = tester.getRect(find.byKey(fieldKey));
          expect(
            toggleRect.bottom,
            lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
            reason: 'Metadata toggle $fieldKey must not clip at 378dp',
          );
        }
        expect(tester.takeException(), isNull);

        await tester.tap(
          find.byKey(FilmicSettingsKeys.photoFrameSheetDoneButton),
        );
        await tester.pumpAndSettle();

        // B3. showFilmicConceptGuideSheet — verify 4 corners, header clearance,
        //     zero overflow at 378dp, and selection callback.
        TonemapCurveMode? selectedMode;
        await _pumpRootMediaWorkspace(
          tester,
          viewport: _foldableTabletopViewport,
          padding: const EdgeInsets.only(top: _tabletopSafeTop),
          posture: tabletopPosture,
          displayFeatures: tabletopFeatures,
          enableBench: false,
          child: Builder(
            builder: (triggerCtx) => TextButton(
              key: _conceptTriggerKey,
              onPressed: () {
                showFilmicConceptGuideSheet<TonemapCurveMode>(
                  context: triggerCtx,
                  title: S92UiPolishStrings.tonemapGuideTitle,
                  subtitle: S92UiPolishStrings.tonemapGuideSubtitle,
                  items: _buildSampleConceptItems(),
                  activeValue: TonemapCurveMode.agxDefault,
                  onSelect: (value) => selectedMode = value,
                );
              },
              child: const Text(S92UiPolishStrings.tonemapGuideTitle),
            ),
          ),
        );

        await tester.tap(find.byKey(_conceptTriggerKey));
        await tester.pumpAndSettle();

        final guideSurfaceFinder = find.ancestor(
          of: find.byKey(S92UiPolishKeys.conceptGuideSheet),
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        final guideSurface =
            tester.widget<FilmicFrostedOverlaySurface>(guideSurfaceFinder);
        expect(
          guideSurface.borderRadius,
          equals(_expectedAllFourCornersRadius),
        );
        final guideRect = tester.getRect(guideSurfaceFinder);
        expect(
          guideRect.top,
          greaterThanOrEqualTo(
            _tabletopSafeTop +
                LayoutConstants.topTelemetryPlateHeight +
                LayoutConstants.space8 -
                _geomEpsilon,
          ),
          reason: 'Concept guide sheet must keep top header clearance',
        );
        expect(
          guideRect.bottom,
          lessThanOrEqualTo(_tabletopCreaseTop + _geomEpsilon),
        );
        expect(tester.takeException(), isNull);

        final acesOption = find.byKey(
          S92UiPolishKeys.conceptGuideOption('aces'),
        );
        await tester.ensureVisible(acesOption);
        await tester.tap(acesOption);
        await tester.pumpAndSettle();
        expect(selectedMode, equals(TonemapCurveMode.acesFilmic));
      },
    );
  });

  group('Wave S94 — Settings copy, alignment, header, footer & touch targets',
      () {
    testWidgets(
      '3. Settings disambiguates RAW Capture & Bracket 3x, fixes Frame Preview icon when Off, gives SDR active brass tally, aligns Cleanup column, cleans header & adds footer divider',
      (tester) async {
        // Verify canonical CaptureMode.bracketHdr3x display & badge strings.
        expect(StringConstants.settingsFormatLabel, equals('RAW Capture'));
        expect(CaptureMode.bracketHdr3x.code, equals('Bracket 3×'));
        expect(
          CaptureMode.bracketHdr3x.effectiveBadge(
            supportsRawSensor: true,
            isCalibrationBench: false,
          ),
          equals('3× EV'),
        );
        expect(
          StringConstants.settingsInfoCaptureModeHdrHeading,
          equals('Bracket 3× (±1.5 EV)'),
        );
        expect(StringConstants.formatTileHdrCaption, equals('Bracket'));
        expect(StringConstants.settingsHlgLogLabel, equals('10-Bit HLG'));

        final container = await _pumpRootMediaWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          child: const DiagnosticsWorkspace(),
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        // Capture a RAW photo so the Storage Cleanup row renders.
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        // Header: Back to Camera tooltip/semantics and zero decorative brand f.
        final backBtnFinder = find.byKey(
          FilmicWidgetKeys.workspaceNavViewfinder,
        );
        final backTooltip = tester.widget<Tooltip>(
          find.ancestor(of: backBtnFinder, matching: find.byType(Tooltip)),
        );
        expect(backTooltip.message, equals(StringConstants.backToCameraLabel));
        final backSemantics = tester.getSemantics(backBtnFinder);
        expect(backSemantics.label, equals(StringConstants.backToCameraLabel));
        expect(
          find.descendant(
            of: find.byType(DiagnosticsHeaderBar),
            matching: find.byType(FilmicBrandMarkVectorIcon),
          ),
          findsNothing,
        );

        // Row 1 uses 'RAW Capture' (distinct from 'Photo Format') and Bracket 3x.
        expect(find.text(StringConstants.settingsFormatLabel), findsOneWidget);
        expect(
          find.text(StringConstants.settingsPhotoDeliveryFormatLabel),
          findsOneWidget,
        );
        expect(find.text(CaptureMode.bracketHdr3x.code), findsOneWidget);

        // Measure standard choice-column left X on Row 1 (RAW Capture).
        final rawCaptureChoiceLeft = tester
            .getTopLeft(
              find.byKey(
                FilmicSettingsKeys.captureFormat(CaptureMode.singleRawDng.name),
              ),
            )
            .dx;

        // Frame Preview button must NOT show the slashed PhotoFramePreset.off icon when Off.
        final previewBtn = find.byKey(
          FilmicSettingsKeys.photoFramePreviewButton,
        );
        await tester.scrollUntilVisible(
          previewBtn,
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        final previewIcon = tester.widget<PhotoFramePresetVectorIcon>(
          find.descendant(
            of: previewBtn,
            matching: find.byType(PhotoFramePresetVectorIcon),
          ),
        );
        expect(
          previewIcon.preset,
          equals(PhotoFramePreset.galleryWhite),
          reason: 'Preview icon must not look disabled when Frame is Off',
        );

        // Video Range: SDR has active brass tally when selected; Log pill has no middot.
        final sdrBtn = find.byKey(FilmicSettingsKeys.settingsLogVideoOff);
        await tester.scrollUntilVisible(
          sdrBtn,
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        expect(
          find.descendant(
            of: sdrBtn,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
          reason: 'Selected SDR must display the active warm-brass tally',
        );
        final logBtn = find.byKey(FilmicSettingsKeys.toggleLogRecordingButton);
        final logBtnText = tester.widget<Text>(
          find.descendant(of: logBtn, matching: find.byType(Text)),
        );
        expect(
          logBtnText.data,
          isNot(contains(StringConstants.readoutSeparator.trim())),
          reason: 'Log choice label must not use an ambiguous middot separator',
        );
        controller.setLogRecordingCapability(
          available: true,
          logSourceLabel: StringConstants.hlg10SourceCode,
        );
        await tester.pump();
        expect(
          tester
              .widget<Text>(
                find.descendant(of: logBtn, matching: find.byType(Text)),
              )
              .data,
          equals(StringConstants.settingsHlgLogLabel),
          reason: 'HLG10 hardware log capability must display 10-Bit HLG',
        );

        // Short Off/On SettingsChoiceButtons must meet >= 44x44dp touch targets.
        final hapticsOff = find.byKey(FilmicSettingsKeys.settingsHapticsOff);
        final hapticsOn = find.byKey(FilmicSettingsKeys.settingsHapticsOn);
        await tester.scrollUntilVisible(
          hapticsOff,
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        for (final key in <Finder>[hapticsOff, hapticsOn, sdrBtn]) {
          final size = tester.getSize(key);
          expect(
            size.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
          expect(
            size.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
        }

        final hapticsChoiceLeft = tester.getTopLeft(hapticsOff).dx;

        // Storage Cleanup row aligns vertically on the exact same choice column axis.
        final pruneBtn = find.byKey(
          FilmicSettingsKeys.settingsPruneAllRawsButton,
        );
        await tester.scrollUntilVisible(
          pruneBtn,
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        final pruneLeft = tester.getTopLeft(pruneBtn).dx;
        expect(
          pruneLeft,
          closeTo(rawCaptureChoiceLeft, _geomEpsilon),
          reason: 'Cleanup actions must align with RAW Capture choice column',
        );
        expect(
          pruneLeft,
          closeTo(hapticsChoiceLeft, _geomEpsilon),
          reason: 'Cleanup actions must align with Haptics choice column',
        );

        // Footer Divider cleanly separates Monitoring/Camera Source from footer links.
        final shortcutsBtn = find.byKey(
          FilmicSettingsKeys.settingsKeyboardShortcutsButton,
        );
        await tester.scrollUntilVisible(
          shortcutsBtn,
          _scrollStepPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        final footerTop = tester.getRect(shortcutsBtn).top;
        final dividerRects = find
            .byType(Divider)
            .evaluate()
            .map((e) => tester.getRect(find.byWidget(e.widget)))
            .toList();
        expect(
          dividerRects.any(
            (r) =>
                r.bottom <= footerTop + _geomEpsilon &&
                r.bottom >= footerTop - LayoutConstants.space28,
          ),
          isTrue,
          reason: 'A hairline Divider must sit directly above the footer links',
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '4. FilmicConceptInfoButton and FilmicAdvancedDisclosure trailing chevron meet >= 44x44dp touch targets',
      (tester) async {
        var infoTapped = 0;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: _phonePortraitViewport.width,
                child: FilmicAdvancedDisclosure(
                  headerKey: _disclosureHeaderKey,
                  title: _disclosureTitle,
                  svgPathData:
                      FilmicSpectralAndLutSvgPaths.colorPipelineCurvePath,
                  infoButton: FilmicConceptInfoButton(
                    buttonKey: _disclosureInfoKey,
                    topicLabel: _disclosureTitle,
                    onPressed: () => infoTapped += 1,
                  ),
                  child:
                      const Text(_disclosureBodyText, key: _disclosureBodyKey),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final infoFinder = find.byKey(_disclosureInfoKey);
        final infoSize = tester.getSize(infoFinder);
        expect(
          infoSize.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          infoSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        final chevronInkWell = find.ancestor(
          of: find.byType(AnimatedRotation),
          matching: find.byType(InkWell),
        );
        final chevronSize = tester.getSize(chevronInkWell);
        expect(
          chevronSize.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        expect(
          chevronSize.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );

        await tester.tap(infoFinder);
        await tester.pump();
        expect(infoTapped, equals(1));
        expect(find.byKey(_disclosureBodyKey), findsNothing);

        await tester.tap(chevronInkWell);
        await tester.pumpAndSettle();
        expect(find.byKey(_disclosureBodyKey), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );
  });

  group('Wave S94 — Persistence & isolate I/O code hygiene', () {
    test(
      '5. PersistedStudioSettings.fromJson normalizes continuous, steppedStops, and lensStops to continuous while leaving absent/unknown null',
      () {
        final fromContinuous = PersistedStudioSettings.fromJson(
          <String, Object?>{
            StorageConstants.pinchZoomModeKey: PinchZoomMode.continuous.name,
          },
        );
        expect(fromContinuous.pinchZoomMode, equals(PinchZoomMode.continuous));

        final fromStepped = PersistedStudioSettings.fromJson(
          const <String, Object?>{
            StorageConstants.pinchZoomModeKey: _legacySteppedStopsValue,
          },
        );
        expect(fromStepped.pinchZoomMode, equals(PinchZoomMode.continuous));

        final fromLegacyLensStops = PersistedStudioSettings.fromJson(
          const <String, Object?>{
            StorageConstants.pinchZoomModeKey: _legacyLensStopsValue,
          },
        );
        expect(
          fromLegacyLensStops.pinchZoomMode,
          equals(PinchZoomMode.continuous),
        );

        final fromAbsent = PersistedStudioSettings.fromJson(
          const <String, Object?>{},
        );
        expect(fromAbsent.pinchZoomMode, isNull);

        final fromUnknown = PersistedStudioSettings.fromJson(
          const <String, Object?>{
            StorageConstants.pinchZoomModeKey: _unknownPinchZoomValue,
          },
        );
        expect(fromUnknown.pinchZoomMode, isNull);
      },
    );

    test(
      '6. saveFilmicRecipeAsyncPlatform resolves filename before Isolate.run and writes valid .filmic files on worker isolate',
      () async {
        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final recipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
        final serialized = bridge.toJson(recipe);

        debugForceAsyncRecipeIoPlatformForTesting = true;
        addTearDown(() {
          debugForceAsyncRecipeIoPlatformForTesting = false;
        });

        final slugPath = await saveFilmicRecipeAsyncPlatform(
          recipe: recipe,
          serializedFilmicJson: serialized,
          recipesDir: locations.recipesDir,
        );
        expect(File(slugPath).existsSync(), isTrue);
        expect(File(slugPath).readAsStringSync(), equals(serialized));

        final customPath = await saveFilmicRecipeAsyncPlatform(
          recipe: recipe,
          serializedFilmicJson: serialized,
          recipesDir: locations.recipesDir,
          customPath: _customRecipePathName,
        );
        expect(
          customPath.endsWith(
            '$_customRecipePathName${AppConstants.filmicFileExtension}',
          ),
          isTrue,
        );
        expect(File(customPath).readAsStringSync(), equals(serialized));
      },
    );
  });
}
