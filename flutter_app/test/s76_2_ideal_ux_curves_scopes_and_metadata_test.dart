import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_colors.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace_widgets.dart';
import 'package:filmic/src/features/viewfinder/shutter_release_assembly.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_rangefinder_top_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/rust/api.dart' show RawMetadataInfo;
import 'package:filmic/src/rust/capture/lens.dart' show LensRoute;
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/video_recording_models.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phonePortraitSize = Size(412.0, 915.0);
const Size _unfoldedPixelFoldDpSize = Size(841.0, 701.0);
const double _testContrast = 1.36;
const double _testExposureEv = -0.7;
const double _midpointTolerance = 0.015;
const double _expandedSheetMinRatio = 0.62;
const double _expandedDetailsMinHeight = 450.0;
const double _maxZoomToShutterGapDp = 8.0;
const double _dragUpOffsetDy = -360.0;
const double _dragDownOffsetDy = 360.0;
const int _sampleCount = 65;
const int _shadowProbeIndex = 5;
const int _midProbeIndex = 32;
const int _highlightProbeIndex = 59;
const int _jpeg3_1MbBytes = 3250585;
const int _dng8_0MbBytes = 8388608;
const int _rasterSize = 64;
const int _leftBorderProbeX = 9;
const int _leftBorderProbeY = 32;
const int _topBorderProbeY = 9;
const int _topBorderProbeX = 18;
const int _crossbarProbeRow = 31;
const int _crossbarProbeX = 24;
const Duration _settleDelay = Duration(milliseconds: 120);

const List<String> _bannedStockJargonTokens = <String>[
  'C-41',
  'E-6',
  'K-14',
  'Remjet',
  'Cubic-grain',
  'panchromatic',
  'Daylight reference:',
];

void _setViewport(WidgetTester tester, Size logicalSize) {
  tester.view.devicePixelRatio = 1.0;
  tester.view.physicalSize = logicalSize;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<ui.Image> _rasterize(CustomPainter painter, int dim) async {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  painter.paint(canvas, Size.square(dim.toDouble()));
  final picture = recorder.endRecording();
  final image = await picture.toImage(dim, dim);
  picture.dispose();
  return image;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S76.2 — Holistic UX, Curve Math, Scopes, Metadata & Foldable Audit', () {
    testWidgets(
      'Film Lab Stocks uses readable copy, auto-focuses Save Preset with TextInput.show, docks actions at thumb level with 1-tap Paste, and expands to near-full height on upward drag',
      (tester) async {
        _setViewport(tester, _phonePortraitSize);
        var textInputShowCount = 0;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.textInput, (call) async {
              if (call.method == 'TextInput.show') {
                textInputShowCount += 1;
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.textInput, null);
        });

        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller
          ..selectFilmStock(FilmStockId.standard)
          ..selectWorkspace(WorkspaceTab.filmLab);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        // 1. Readable typography + clean plain-English descriptions across all 12 stocks.
        final catalog = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog;
        expect(catalog.length, equals(FilmStockId.values.length));
        for (final preset in catalog) {
          final desc = preset.recipe.description.trim();
          expect(desc, isNotEmpty);
          for (final banned in _bannedStockJargonTokens) {
            expect(
              desc.contains(banned),
              isFalse,
              reason:
                  '${preset.name} description should avoid jargon "$banned"',
            );
          }
        }
        final explanationWidget = tester.widget<Text>(
          find.byKey(FilmicFilmLabKeys.activeStockExplanationText),
        );
        expect(
          explanationWidget.style?.fontSize,
          greaterThanOrEqualTo(LayoutConstants.fontCaption),
        );

        // 2. Thumb-first docking: Save Preset / Import / Share sit below the stock list.
        final stockListRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.emulsionsCatalogView),
        );
        final actionBarRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
        );
        expect(actionBarRect.top, greaterThan(stockListRect.top));

        // 3. Dragging the handle upward expands the sheet while keeping an
        //    unobstructed live preview band above it; dragging down collapses
        //    back to comfort height without prematurely dismissing Film Lab.
        final sheetFinder = find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet);
        final handleFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        final defaultSheetHeight = tester.getRect(sheetFinder).height;
        await tester.drag(handleFinder, const Offset(0.0, _dragUpOffsetDy));
        await tester.pumpAndSettle();
        final expandedSheetRect = tester.getRect(sheetFinder);
        final expandedSheetHeight = expandedSheetRect.height;
        expect(expandedSheetHeight, greaterThan(defaultSheetHeight + 120.0));
        expect(
          expandedSheetHeight,
          greaterThan(_phonePortraitSize.height * _expandedSheetMinRatio),
        );
        expect(
          expandedSheetRect.top,
          greaterThanOrEqualTo(
            LayoutConstants.filmLabPortraitExpandedMinPreviewHeight - 1.0,
          ),
          reason:
              'Expanded portrait sheet must leave an unobstructed preview band above it',
        );
        final previewRect = tester.getRect(
          find.byType(FilmLabWorkspacePreviewStack),
        );
        expect(
          previewRect.bottom,
          lessThanOrEqualTo(expandedSheetRect.top + 1.0),
          reason:
              'Portrait live preview must dynamically refit strictly above the expanded sheet',
        );

        await tester.drag(handleFinder, const Offset(0.0, _dragDownOffsetDy));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
        expect(
          tester.getRect(sheetFinder).height,
          closeTo(defaultSheetHeight, 2.0),
        );

        // 4. Tapping Save Preset auto-focuses the input field and triggers TextInput.show.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        final nameField = tester.widget<TextField>(
          find.byKey(FilmicFilmLabKeys.recipeNameInput),
        );
        expect(nameField.focusNode?.hasFocus, isTrue);
        expect(textInputShowCount, greaterThanOrEqualTo(1));

        // 5. Tapping Import reveals single-row File / Photo / Paste with zero TextFields.
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pumpAndSettle();
        expect(find.byType(TextField), findsNothing);
        expect(
          find.byKey(FilmicFilmLabKeys.pasteFilmicRecipeButton),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Tone curve uses smooth unclipped C1 filmic contrast + exposure math and supports direct touch dragging across shadows, midtones, highlights, and RGB channels',
      (tester) async {
        _setViewport(tester, _phonePortraitSize);
        const bridge = FilmicBridgeService();
        final standard = bridge
            .loadFilmStockCatalog()
            .firstWhere((p) => p.id == FilmStockId.standard)
            .recipe;

        // 1. Contrast = 1.36 produces a smooth filmic S-curve without flat 0/1 clipping.
        final contrasted = bridge.evaluateToneCurves(
          standard.copyWith(contrast: _testContrast, highlightRolloff: 0.0),
          numPoints: _sampleCount,
        );
        final ys = contrasted.masterLuma;
        expect(ys.first, closeTo(0.0, 1e-4));
        expect(ys.last, closeTo(1.0, 1e-4));
        expect(ys[_midProbeIndex], closeTo(0.5, _midpointTolerance));
        // Shadows at x = 5/64 (~0.078) and highlights at x = 59/64 (~0.922) are NOT hard-clipped!
        expect(ys[_shadowProbeIndex], greaterThan(0.01));
        expect(
          ys[_shadowProbeIndex],
          lessThan(contrasted.xAxis[_shadowProbeIndex]),
        );
        expect(ys[_highlightProbeIndex], lessThan(0.99));
        expect(
          ys[_highlightProbeIndex],
          greaterThan(contrasted.xAxis[_highlightProbeIndex]),
        );
        for (var i = 1; i < ys.length; i++) {
          expect(ys[i], greaterThanOrEqualTo(ys[i - 1] - 1e-5));
        }

        // 2. Non-zero Exposure EV visibly shifts the sampled master tone curve.
        final darkened = bridge.evaluateToneCurves(
          standard.copyWith(
            exposureCompensation: _testExposureEv,
            highlightRolloff: 0.0,
          ),
          numPoints: _sampleCount,
        );
        expect(darkened.masterLuma[_midProbeIndex], lessThan(0.42));

        // 3. Direct touch dragging on ToneCurveCanvasCard adjusts shadows, midtones, and Red toe,
        //    and double-tapping resets back to the stock baseline.
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller
          ..selectFilmStock(FilmStockId.standard)
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.toneCurves);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        final curveFinder = find.byKey(
          FilmicFilmLabKeys.toneCurveInteractiveCanvas,
        );
        final curveRect = tester.getRect(curveFinder);

        // Drag upward in shadow zone (left quarter) -> lifts shadowLift > 0.
        await tester.dragFrom(
          Offset(curveRect.left + curveRect.width * 0.20, curveRect.center.dy),
          const Offset(0.0, -40.0),
        );
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .shadowLift,
          greaterThan(0.1),
        );

        // Double-tap curve -> resets shadowLift back to baseline 0.0.
        final center = curveRect.center;
        await tester.tapAt(center);
        await tester.pump(const Duration(milliseconds: 60));
        await tester.tapAt(center);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .shadowLift,
          closeTo(0.0, 1e-4),
        );

        // Select Red channel swatch and drag shadow zone -> lifts curvesToeR > 0.
        final redSwatch = find.byKey(ToneRgbCurveChannel.red.swatchKey);
        await tester.ensureVisible(redSwatch);
        await tester.pumpAndSettle();
        await tester.tap(redSwatch);
        await tester.pumpAndSettle();
        await tester.ensureVisible(curveFinder);
        await tester.pumpAndSettle();
        final redCurveRect = tester.getRect(curveFinder);
        await tester.dragFrom(
          Offset(
            redCurveRect.left + redCurveRect.width * 0.22,
            redCurveRect.center.dy,
          ),
          const Offset(0.0, -38.0),
        );
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .curvesToeR,
          greaterThan(0.1),
        );
      },
    );

    testWidgets(
      'Darkroom Details expands on drag, renders full-width named Scopes, formats MB sizes & clean Kelvin WB, and never displays hardcoded RGGB or 1.00:1.00:1.00 fallbacks',
      (tester) async {
        _setViewport(tester, _phonePortraitSize);

        // 1. Standalone RawMetadataInspector with blank fields omits unknown rows completely.
        final sparseMeta = RawMetadataInfo(
          make: '',
          model: '',
          width: 4000,
          height: 3000,
          cfaPattern: '',
          wbCoeffs: Float32List.fromList(const <double>[1.0, 1.0, 1.0, 1.0]),
          blackLevels: Uint16List(0),
          whiteLevels: Uint16List(0),
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: RawMetadataInspector(
                capture: null,
                fallbackDngMetadata: sparseMeta,
              ),
            ),
          ),
        );
        expect(find.textContaining('RGGB'), findsNothing);
        expect(find.textContaining('1.00:1.00:1.00'), findsNothing);
        expect(find.textContaining('DNG 16-bit'), findsNothing);
        expect(find.textContaining('Generic'), findsNothing);
        expect(find.textContaining('12.0 MP'), findsOneWidget);

        // Genuine BGGR sensor renders clean "Bayer" label.
        final bggrMeta = RawMetadataInfo(
          make: 'Sony',
          model: 'ILCE-7CR',
          width: 4000,
          height: 3000,
          cfaPattern: 'BGGR',
          wbCoeffs: Float32List.fromList(const <double>[2.10, 1.0, 1.45, 1.0]),
          blackLevels: Uint16List(0),
          whiteLevels: Uint16List(0),
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: RawMetadataInspector(
                capture: null,
                fallbackDngMetadata: bggrMeta,
              ),
            ),
          ),
        );
        expect(find.text('Bayer'), findsOneWidget);
        expect(find.text('Sony ILCE-7CR'), findsOneWidget);
        expect(find.text('R 2.10× · B 1.45×'), findsOneWidget);

        // 2. Full Darkroom Details sheet: full-width Histogram -> Waveform switching,
        //    MB file sizes, and upward drag expansion.
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        // Check human MB formatting via FmcByteFormat directly as well.
        expect(FmcByteFormat.formatBytes(_jpeg3_1MbBytes), equals('3.1 MB'));
        expect(FmcByteFormat.formatBytes(_dng8_0MbBytes), equals('8.0 MB'));

        controller.selectWorkspace(WorkspaceTab.darkroom);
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

        expect(find.byType(ScopesHudPanel), findsOneWidget);
        expect(find.text('Histogram'), findsOneWidget);
        expect(find.textContaining('1.00:1.00:1.00'), findsNothing);

        // Switch to dedicated full-width Waveform mode.
        await tester.tap(
          find.byKey(
            FilmicViewfinderKeys.scopeModePill(
              ScopeDisplayMode.lumaWaveformIre.name,
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text('Waveform'), findsOneWidget);

        // Drag Details header upward -> expands near full height.
        final detailsPanel = find.byKey(
          FilmicDarkroomKeys.darkroomInfoSheetAnimatedPanel,
        );
        final header = find.byKey(FilmicDarkroomKeys.darkroomInfoSheetHeader);
        final compactH = tester.getRect(detailsPanel).height;
        await tester.drag(header, const Offset(0.0, _dragUpOffsetDy));
        await tester.pumpAndSettle();
        final expandedH = tester.getRect(detailsPanel).height;
        expect(expandedH, greaterThan(compactH + 100.0));
        expect(expandedH, greaterThan(_expandedDetailsMinHeight));
      },
    );

    testWidgets(
      'Film Lab Optics sets per-photo Frame borders, f brand icon stays uniformly borderless, and unfolded foldable fits zoom + shutter cleanly inside the right pillarbox',
      (tester) async {
        // 1. FilmLabVectorPainter renders borderless cursive f (no square corner box)
        //    and DiagnosticsHeaderBar omits the non-interactive decorative f mark.
        final image = await tester.runAsync(
          () => _rasterize(
            const FilmLabVectorPainter(
              color: FilmicColors.silverHalidePrimary,
              accentColor: FilmicColors.brassDialAccent,
            ),
            _rasterSize,
          ),
        );
        final rgba = await tester.runAsync(
          () => image!.toByteData(format: ui.ImageByteFormat.rawRgba),
        );
        image!.dispose();
        final bytes = rgba!.buffer.asUint8List();
        final leftBorderAlpha =
            bytes[(_leftBorderProbeY * _rasterSize + _leftBorderProbeX) * 4 +
                3];
        final topBorderAlpha =
            bytes[(_topBorderProbeY * _rasterSize + _topBorderProbeX) * 4 + 3];
        final crossbarAlpha =
            bytes[(_crossbarProbeRow * _rasterSize + _crossbarProbeX) * 4 + 3];
        expect(leftBorderAlpha, equals(0));
        expect(topBorderAlpha, equals(0));
        expect(crossbarAlpha, greaterThan(0));

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(body: DiagnosticsHeaderBar(onNavigateBack: () {})),
          ),
        );
        expect(find.byType(FilmicBrandMarkVectorIcon), findsNothing);

        // 2. Film Lab Optics lets the user apply and configure Frame borders on a saved photo.
        _setViewport(tester, _phonePortraitSize);
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.grainAndOptics);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        final galleryBorderPill = find.byKey(
          FilmicFilmLabKeys.opticsPhotoFramePill(
            PhotoFramePreset.galleryWhite.name,
          ),
        );
        await tester.scrollUntilVisible(
          galleryBorderPill,
          120.0,
          scrollable: find
              .descendant(
                of: find.byKey(
                  FilmicFilmLabKeys.filmLabSectionScroll(
                    FilmLabSection.grainAndOptics.code,
                  ),
                ),
                matching: find.byWidgetPredicate(
                  (w) =>
                      w is Scrollable && w.axisDirection == AxisDirection.down,
                ),
              )
              .first,
        );
        await tester.pumpAndSettle();
        await tester.tap(galleryBorderPill);
        await tester.pumpAndSettle();
        expect(
          controller.effectivePhotoFrameConfig.preset,
          equals(PhotoFramePreset.galleryWhite),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticsFrameInfoFilmSimPill),
          findsOneWidget,
        );

        // 3. Unfolded Pixel Fold (841x701 dp) with a 3:4 portrait frame docks
        //    both zoom strip & shutter column side-by-side inside the right pillarbox
        //    with zero overlap over the frame and zero frosted pill box.
        _setViewport(tester, _unfoldedPixelFoldDpSize);
        controller
          ..selectWorkspace(WorkspaceTab.viewfinder)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(
                  framingMask: FramingAspectRatio.ratio4x5.toRust(),
                  framingMaskMode: FramingMaskOpacity.solid100.toRust(),
                ),
          );
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(body: ViewfinderWorkspace()),
            ),
          ),
        );
        await tester.pump(_settleDelay);

        final zoomFinder = find.byKey(
          FilmicViewfinderKeys.viewfinderTabletSideZoomDock,
        );
        final shutterFinder = find.byKey(
          FilmicViewfinderKeys.viewfinderTabletSideShutterDock,
        );
        final frameFinder = find.byKey(
          FilmicViewfinderKeys.focusExposureHudGestureArea,
        );
        expect(zoomFinder, findsOneWidget);
        expect(shutterFinder, findsOneWidget);
        expect(frameFinder, findsOneWidget);
        final zoomRect = tester.getRect(zoomFinder);
        final shutterRect = tester.getRect(shutterFinder);
        final frameRect = tester.getRect(frameFinder);
        if (frameRect.right < _unfoldedPixelFoldDpSize.width - 140.0) {
          expect(zoomRect.left, greaterThanOrEqualTo(frameRect.right - 0.5));
          expect(
            shutterRect.left - zoomRect.right,
            lessThanOrEqualTo(_maxZoomToShutterGapDp),
          );
          expect(
            find.ancestor(
              of: zoomFinder,
              matching: find.byType(FilmicFrostedOverlaySurface),
            ),
            findsNothing,
          );
        } else {
          // Full-bleed 4:3 landscape frame: zoom sits cleanly adjacent to shutter.
          expect(
            shutterRect.left - zoomRect.right,
            lessThanOrEqualTo(LayoutConstants.space10),
          );
        }
      },
    );

    testWidgets(
      'Zoom strip shows 1 dot for optical lenses, 2 dots for 2x crops, consistent integer-crop mm labels (24->48, 104->208), and compact centered shutter row',
      (tester) async {
        // 1. Pixel Fold physical optics: 24.4997mm × 2 -> 48 (not 49); 104.343mm × 2 -> 208 (not 209).
        const wide1x = LensRoute(
          physicalCameraId: '2',
          cropFactor: 1.0,
          equivalentFocalMm: 24.4997,
          effectiveMegapixels: 12.0,
        );
        const wide2x = LensRoute(
          physicalCameraId: '2',
          cropFactor: 2.0,
          equivalentFocalMm: 24.4997,
          effectiveMegapixels: 3.0,
        );
        const tele1x = LensRoute(
          physicalCameraId: '4',
          cropFactor: 1.0,
          equivalentFocalMm: 104.343,
          effectiveMegapixels: 10.8,
        );
        const tele2x = LensRoute(
          physicalCameraId: '4',
          cropFactor: 2.0,
          equivalentFocalMm: 104.343,
          effectiveMegapixels: 2.7,
        );
        expect(wide1x.focalLabel, equals('24'));
        expect(wide2x.focalLabel, equals('48'));
        expect(tele1x.focalLabel, equals('104'));
        expect(tele2x.focalLabel, equals('208'));

        // 2. Indicator bars: 1 dot for unselected optical lens, 2 dots for 2x crop.
        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  LensOpticalCropIndicatorBar(
                    key: Key('probe_opt'),
                    isSelected: false,
                    isPrimaryForPhysicalCamera: true,
                    cropFactor: 1.0,
                  ),
                  LensOpticalCropIndicatorBar(
                    key: Key('probe_crop2x'),
                    isSelected: false,
                    isPrimaryForPhysicalCamera: false,
                    cropFactor: 2.0,
                  ),
                ],
              ),
            ),
          ),
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('probe_opt')),
            matching: find.byType(Container),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('probe_crop2x')),
            matching: find.byType(Container),
          ),
          findsNWidgets(2),
        );

        // 3. Portrait shutter deck: shutter dead-center, Record button tucked close beside shutter.
        _setViewport(tester, _phonePortraitSize);
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(body: ViewfinderWorkspace()),
            ),
          ),
        );
        await tester.pump(_settleDelay);

        final shutterRect = tester.getRect(find.byType(ShutterReleaseAssembly));
        final recordRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.quickVideoRecordButton),
        );
        expect(
          (shutterRect.center.dx - (_phonePortraitSize.width * 0.5)).abs(),
          lessThanOrEqualTo(1.0),
          reason: 'Shutter release must remain dead-center in portrait deck',
        );
        expect(
          shutterRect.left - recordRect.right,
          lessThanOrEqualTo(
            LayoutConstants.shutterDeckRecordToShutterGap + 1.0,
          ),
          reason:
              'Record button must sit tightly beside shutter without excess gap',
        );
      },
    );

    testWidgets(
      'Film Lab SVG header, thumb-docked video timeline scrubbing with smooth look keyframe crossfading, and pill-free Darkroom video chrome',
      (tester) async {
        _setViewport(tester, _phonePortraitSize);
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        const bridge = FilmicBridgeService();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        final frame0 = encodeSolidPosterBmp(
          width: 32,
          height: 32,
          r: 64,
          g: 120,
          b: 180,
        );
        final frame1 = encodeSolidPosterBmp(
          width: 32,
          height: 32,
          r: 120,
          g: 150,
          b: 100,
        );
        final frame2 = encodeSolidPosterBmp(
          width: 32,
          height: 32,
          r: 185,
          g: 140,
          b: 90,
        );
        final bwPreset = bridge.presetForStock(FilmStockId.ironAndSilver);
        final clip = VideoRollItem(
          id: 'VID-KF-01',
          capturedAt: DateTime.utc(2026, 11, 30, 12, 0),
          videoFilePath: 'VID-KF-01.mp4',
          fileStatus: VideoClipFileStatus.placeholder,
          posterBmpBytes: frame0,
          recordedFrameBmps: <Uint8List>[frame0, frame1, frame2],
          width: 32,
          height: 32,
          fps: 30,
          duration: const Duration(seconds: 3),
          droppedFrames: 0,
          is10BitLog: true,
          logSource: HardwareLogSource.hlg10,
          logSourceLabel: 'HLG10',
          recipeSnapshot: bwPreset.recipe,
          stockId: FilmStockId.ironAndSilver,
          pendingDevelopJobId: 'job-kf-01',
          developProgress: 0.42,
        );

        // 1. Pill-free Darkroom video developing strip & transport strip + QuickUndo strip.
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: Stack(
                  children: <Widget>[
                    DarkroomVideoPreview(clip: clip, controller: controller),
                    DarkroomQuickUndoBanner(
                      banner: const QuickUndoBannerState(
                        id: 1,
                        label: 'Edited · VID-KF-01',
                        actionKind: QuickUndoActionKind.photoLookOrFrameEdit,
                      ),
                      onUndo: () {},
                      onDismiss: () {},
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settleDelay);

        expect(
          find.byType(FilmicFrostedOverlaySurface),
          findsNothing,
          reason:
              'Darkroom video developing strip, transport bar, and QuickUndo banner must be flat & pill-free',
        );
        expect(
          find.descendant(
            of: find.byType(DarkroomVideoPreview),
            matching: find.byType(RedevelopSparkVectorIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byType(DarkroomQuickUndoBanner),
            matching: find.byType(RedevelopSparkVectorIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomVideoTransportProgress),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomQuickUndoBanner),
          findsOneWidget,
        );
        expect(
          find.text('Rendering video'),
          findsOneWidget,
          reason: 'Developing strip must explicitly explain what is rendering',
        );
        expect(find.text('42%'), findsOneWidget);

        // 2. Open clip in Film Lab: pure-SVG film roll header + thumb-docked VideoTimelineScrubberBar.
        controller
          ..seedVideoRollItemsForTest(<VideoRollItem>[
            clip,
          ], selectedClipId: clip.id)
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump(_settleDelay);

        // Header has 0 Text widgets and shows 35mm film roll SVG icon on Stocks.
        expect(
          find.descendant(
            of: find.byType(FilmLabHeaderBar),
            matching: find.byType(Text),
          ),
          findsNothing,
        );
        expect(
          find.ancestor(
            of: find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
            matching: find.byType(FilmLabHeaderBar),
          ),
          findsOneWidget,
        );

        // Timeline scrubber is docked INSIDE filmLabOverlaySheet (not floating high over preview).
        final sheetRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
        );
        final scrubberRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubber),
        );
        expect(
          scrubberRect.top,
          greaterThanOrEqualTo(sheetRect.top),
          reason:
              'Video timeline scrubber must dock inside the Film Lab sheet near the thumb',
        );
        expect(
          find.byKey(FilmicFilmLabKeys.videoTimelineScrubRuler),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.videoGradeKeyframeToggleButton),
          findsOneWidget,
        );

        // 3. Pin B&W (Iron & Silver) at frame 0, step to frame 2, pick Golden 200, pin keyframe,
        //    then step back to midpoint frame 1 and verify smooth crossfade interpolation + Rust JSON export.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoGradeKeyframeToggleButton),
        );
        await tester.pump(_settleDelay);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .gradeKeyframes
              .length,
          equals(1),
        );

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubberNextButton),
        );
        await tester.pump(_settleDelay);
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubberNextButton),
        );
        await tester.pump(_settleDelay);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .selectedPreviewFrameIndex,
          equals(2),
        );

        controller.selectFilmStock(FilmStockId.golden200);
        await tester.pump(_settleDelay);
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoGradeKeyframeToggleButton),
        );
        await tester.pump(_settleDelay);

        final keyedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(keyedClip.gradeKeyframes.length, equals(2));
        expect(keyedClip.gradeKeyframes.first.timeFraction, closeTo(0.0, 1e-6));
        expect(keyedClip.gradeKeyframes.last.timeFraction, closeTo(1.0, 1e-6));

        // Step back to midpoint frame 1 (t = 0.5) -> saturation must crossfade smoothly between B&W (0.0) and Golden 200 (~1.0+).
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubberPrevButton),
        );
        await tester.pump(_settleDelay);
        final midSat = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .saturation;
        expect(
          midSat,
          inExclusiveRange(0.25, 0.85),
          reason:
              'Midpoint frame between B&W and Golden 200 keyframes must smoothly interpolate saturation',
        );

        // 4. Cut clip start here via '[' button on the Film Lab video timeline and verify trim + keyframe JSON.
        expect(
          find.byKey(FilmicFilmLabKeys.videoTrimStartButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.videoTrimEndButton),
          findsOneWidget,
        );
        await tester.tap(find.byKey(FilmicFilmLabKeys.videoTrimStartButton));
        await tester.pump(_settleDelay);
        final trimmedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(trimmedClip.trimStartMs, equals(1500));
        expect(trimmedClip.hasTrim, isTrue);

        // Verify offline Rust develop JSON embeds video_grade_keyframes + video_total_frames + trim cleanly.
        final encodedJson = encodeVideoDevelopRecipeJson(
          baseRecipeJson: bridge.toJson(trimmedClip.recipeSnapshot),
          keyframes: trimmedClip.gradeKeyframes,
          totalFrames: 45,
          encodeRecipe: bridge.toJson,
          trimStartMs: trimmedClip.trimStartMs,
          trimEndMs: trimmedClip.trimEndMs,
          sourceDurationMs: trimmedClip.duration.inMilliseconds,
        );
        final decoded = jsonDecode(encodedJson) as Map<String, Object?>;
        expect(
          decoded[VideoGradeKeyframeJsonKeys.videoTotalFrames],
          equals(45),
        );
        expect(
          decoded[VideoGradeKeyframeJsonKeys.videoTrimStartMs],
          equals(1500),
        );
        expect(
          decoded[VideoGradeKeyframeJsonKeys.videoSourceDurationMs],
          equals(3000),
        );
        expect(
          (decoded[VideoGradeKeyframeJsonKeys.videoGradeKeyframes]
                  as List<Object?>)
              .length,
          equals(2),
        );

        // 5. Saving a custom preset with an assigned color dot places it directly in the unified 2-column grid.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(FilmicFilmLabKeys.recipeNameInput),
          'Crimson Dusk',
        );
        await tester.tap(
          find.byKey(
            FilmicFilmLabKeys.savedPresetColorSwatch(
              FilmicPresetAccentSwatch.crimson.hex,
            ),
          ),
        );
        await tester.pump();
        await tester.tap(find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton));
        await tester.pumpAndSettle();
        final savedCrimson = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .firstWhere((e) => e.recipe.name == 'Crimson Dusk');
        expect(
          savedCrimson.accentColorHex,
          equals(FilmicPresetAccentSwatch.crimson.hex),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.loadSavedFilmic(savedCrimson.fileName)),
          findsOneWidget,
        );
      },
    );
  });
}
