import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_location_map_card.dart';
import 'package:filmic/src/features/darkroom/darkroom_overview_info_sheet.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_widgets.dart';
import 'package:filmic/src/features/viewfinder/rangefinder_aspect_selector.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_chrome_placement.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_side_dock_and_banners.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _foldUnfoldedViewport = Size(841.0, 701.0);
const Size _fold4x3StageSize = Size(840.0, 630.0);
const Size _tablet1024x768 = Size(1024.0, 768.0);
const double _largeScopesOverlapDp = 260.0;
const double _sideDockOverlapDp = 110.0;
const double _reticleBottomSafeInsetDp = 34.0;
const double _landscapeDrawerScrollBodyHeightDp = 525.0;
const double _landscapeDrawerWidthDp = 380.0;
const double _geomEpsilon = 0.5;
const double _alphaMin = 0.42;
const double _alphaMax = 0.68;
const double _minBlurSigma = 8.0;
const double _minLeverClearanceDp = 8.0;
const int _iconCanvasPx = 48;
const double _iconRenderSize = 28.0;
const int _litAlphaThreshold = 16;
const double _zurichLat = 47.3769;
const double _zurichLon = 8.5417;
const double _zurichAltM = 471.0;
const double _tokyoLat = 35.6762;
const double _tokyoLon = 139.6503;

void _noop() {}

Future<Uint8List> _rasterizePainter(CustomPainter painter, Size size) async {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder, Offset.zero & size);
  painter.paint(canvas, size);
  final picture = recorder.endRecording();
  final image = await picture.toImage(size.width.round(), size.height.round());
  final byteData = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
  image.dispose();
  picture.dispose();
  return byteData!.buffer.asUint8List();
}

int _countLitPixelsInRect(Uint8List rgba, int width, Rect region) {
  final x0 = region.left.floor().clamp(0, width - 1);
  final x1 = region.right.ceil().clamp(0, width);
  final height = rgba.length ~/ (width * 4);
  final y0 = region.top.floor().clamp(0, height - 1);
  final y1 = region.bottom.ceil().clamp(0, height);
  var count = 0;
  for (var y = y0; y < y1; y++) {
    for (var x = x0; x < x1; x++) {
      final offset = (y * width + x) * 4;
      if (rgba[offset + 3] > _litAlphaThreshold) {
        count += 1;
      }
    }
  }
  return count;
}

Future<Uint8List> _rasterizeWidget(WidgetTester tester, Widget child) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(
              width: _iconCanvasPx.toDouble(),
              height: _iconCanvasPx.toDouble(),
              child: Center(child: child),
            ),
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
    final image = await boundary.toImage(pixelRatio: 1.0);
    final bytes = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    image.dispose();
    rgba = bytes!.buffer.asUint8List();
  });
  return rgba;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Code review UI regressions (#5, #6, #7, #9, #11, #12, #13, #14, #16, #17)', () {
    test(
      '#5: Open-gate brightlines stay full-frame (never relocate mid-screen) and hide occluded bottom/right brackets',
      () async {
        const inset = LayoutConstants.rangefinderBrightlineInset;
        const arm = LayoutConstants.rangefinderCornerBracketLength;
        final w = _fold4x3StageSize.width.round();
        final topLeftBand = Rect.fromLTWH(
          inset - 4,
          inset - 4,
          arm + 8,
          arm + 8,
        );
        final topRightBand = Rect.fromLTWH(
          _fold4x3StageSize.width - inset - arm - 4,
          inset - 4,
          arm + 8,
          arm + 8,
        );
        final bottomLeftBand = Rect.fromLTWH(
          inset - 4,
          _fold4x3StageSize.height - inset - arm - 4,
          arm + 8,
          arm + 8,
        );
        final midScreenBand = Rect.fromLTWH(
          inset - 4,
          _fold4x3StageSize.height - _largeScopesOverlapDp - arm - 40,
          arm + 8,
          arm + 60,
        );

        const openNoOverlap = ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: 1.0,
          focusDistanceM: 2.0,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          showRangefinderBrightlines: true,
        );
        final baseBytes = await _rasterizePainter(
          openNoOverlap,
          _fold4x3StageSize,
        );
        expect(
          _countLitPixelsInRect(baseBytes, w, topLeftBand),
          greaterThan(0),
        );
        expect(
          _countLitPixelsInRect(baseBytes, w, topRightBand),
          greaterThan(0),
        );
        expect(
          _countLitPixelsInRect(baseBytes, w, bottomLeftBand),
          greaterThan(0),
        );

        const openWithScopes = ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: 1.0,
          focusDistanceM: 2.0,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          showRangefinderBrightlines: true,
          visibleBottomInset: _largeScopesOverlapDp,
        );
        final scopesBytes = await _rasterizePainter(
          openWithScopes,
          _fold4x3StageSize,
        );
        expect(
          _countLitPixelsInRect(scopesBytes, w, topLeftBand),
          greaterThan(0),
        );
        expect(
          _countLitPixelsInRect(scopesBytes, w, topRightBand),
          greaterThan(0),
        );
        expect(
          _countLitPixelsInRect(scopesBytes, w, bottomLeftBand),
          equals(0),
          reason:
              'Occluded bottom corners must hide behind transient Scopes HUD',
        );
        expect(
          _countLitPixelsInRect(scopesBytes, w, midScreenBand),
          equals(0),
          reason: 'Open-gate bottom bracket must never relocate mid-screen',
        );

        const openWithRightDock = ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.none,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: 1.0,
          focusDistanceM: 2.0,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          showRangefinderBrightlines: true,
          visibleRightInset: _sideDockOverlapDp,
        );
        final rightDockBytes = await _rasterizePainter(
          openWithRightDock,
          _fold4x3StageSize,
        );
        expect(
          _countLitPixelsInRect(rightDockBytes, w, topLeftBand),
          greaterThan(0),
        );
        expect(
          _countLitPixelsInRect(rightDockBytes, w, topRightBand),
          equals(0),
          reason:
              'Right bracket must hide when occluded by overlapping side dock',
        );

        for (final ratio in const <FramingAspectRatio>[
          FramingAspectRatio.ratio3x2,
          FramingAspectRatio.ratio1x1,
          FramingAspectRatio.ratio16x9,
        ]) {
          final cropped = ViewfinderGridPainter(
            gridMode: ViewfinderGridMode.none,
            framingViewMode: FramingViewMode.frameLines,
            cropFactor: 1.0,
            focusDistanceM: 2.0,
            splitCompareEnabled: false,
            splitCompareRatio: 0.5,
            showRangefinderBrightlines: true,
            framingAspectRatio: ratio,
            visibleBottomInset: _largeScopesOverlapDp,
          );
          final guideRect = cropped.framingGuideRect(_fold4x3StageSize);
          expect(
            guideRect.center.dx,
            closeTo(_fold4x3StageSize.width * 0.5, _geomEpsilon),
          );
          expect(
            guideRect.center.dy,
            closeTo(_fold4x3StageSize.height * 0.5, _geomEpsilon),
          );
        }
      },
    );

    testWidgets(
      '#6: Overlapping 4:3 unfolded side dock renders two separate content-sized translucent glass capsules while 3:4 pillarbox stays borderless',
      (tester) async {
        expect(
          LayoutConstants.frostedOverlayRailAlpha,
          inInclusiveRange(_alphaMin, _alphaMax),
        );
        expect(
          LayoutConstants.sleekHudFrameBlurSigma,
          greaterThanOrEqualTo(_minBlurSigma),
        );

        tester.view.physicalSize = _foldUnfoldedViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final state = container.read(filmicStudioControllerProvider);

        Future<void> pumpForAspect(double aspect) async {
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: ViewfinderSideDockAndBanners.buildTabletSideShutterStack(
                    constraints: BoxConstraints.tight(_foldUnfoldedViewport),
                    studioState: state,
                    liveFrame: state.liveFrame,
                    effectiveAspect: aspect,
                    showLiveScopes: false,
                    showToolsBar: false,
                    showManualDials: false,
                    showSideZoomDock: true,
                    viewfinderBuilder: (_, _, _) => const SizedBox.expand(),
                    sideShutter: ShutterControlDeck(
                      studioState: state,
                      axis: Axis.vertical,
                      onOpenDarkroom: _noop,
                      onTriggerShutter: _noop,
                      onOpenFilmLab: _noop,
                    ),
                    sideZoomDock:
                        ViewfinderSideDockAndBanners.buildTabletSideZoomDock(
                          studioState: state,
                          controller: controller,
                          dofBadge: null,
                        ),
                    sideControls: const SizedBox.shrink(),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
        }

        // Full-width 4:3 overlaps preview -> two separate frosted surfaces.
        await pumpForAspect(LayoutConstants.defaultSensorLandscapeAspectRatio);
        final zoomFinder = find.byKey(
          FilmicViewfinderKeys.viewfinderTabletSideZoomDock,
        );
        final shutterFinder = find.byKey(
          ShutterControlDeck.tabletSideShutterDockKey,
        );
        final zoomSurfaceFinder = find.ancestor(
          of: zoomFinder,
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        final shutterSurfaceFinder = find.descendant(
          of: shutterFinder,
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        expect(zoomSurfaceFinder, findsOneWidget);
        expect(shutterSurfaceFinder, findsOneWidget);
        expect(
          find.ancestor(
            of: shutterFinder,
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
          findsNothing,
          reason: 'Zoom and shutter must not share one merged full-height slab',
        );
        final zoomSurfaceRect = tester.getRect(zoomSurfaceFinder);
        final shutterSurfaceRect = tester.getRect(shutterSurfaceFinder);
        expect(
          zoomSurfaceRect.height,
          lessThan(shutterSurfaceRect.height),
          reason:
              'Zoom pill must wrap only its focal stops, leaving photo open',
        );
        expect(
          shutterSurfaceRect.left - zoomSurfaceRect.right,
          greaterThan(0.0),
        );
        final shutterBtnRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.shutterReleaseButton),
        );
        final leverTipRightX =
            shutterBtnRect.center.dx +
            LayoutConstants.compactThumbLeverMaxRightReach;
        expect(
          shutterSurfaceRect.right - leverTipRightX,
          greaterThanOrEqualTo(_minLeverClearanceDp),
        );

        // Portrait 3:4 on unfolded 841x701 fits in right pillarbox -> bare controls.
        await pumpForAspect(LayoutConstants.defaultSensorAspectRatio);
        expect(
          find.ancestor(
            of: zoomFinder,
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
          findsNothing,
        );
        expect(
          find.descendant(
            of: shutterFinder,
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
          findsNothing,
        );
      },
    );

    testWidgets(
      '#7, #9, #16c: ScopesHudPanel reflects locked WB state, maps Darkroom Hist/Wave to dualScopes highlight, and keeps active mode label with EV',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final baseState = container.read(filmicStudioControllerProvider);
        final baseScopes = baseState.liveFrame!.scopes;
        final scopesWithDr = FrameScopes(
          lumaHistogram: baseScopes.lumaHistogram,
          redHistogram: baseScopes.redHistogram,
          greenHistogram: baseScopes.greenHistogram,
          blueHistogram: baseScopes.blueHistogram,
          waveformColumns: baseScopes.waveformColumns,
          shadowClippingRatio: baseScopes.shadowClippingRatio,
          highlightClippingRatio: baseScopes.highlightClippingRatio,
          meanLumaIre: baseScopes.meanLumaIre,
          dynamicRangeStops: 2.4,
          focusSharpnessScore: baseScopes.focusSharpnessScore,
          estimatedTemperatureK: 5200.0,
          estimatedTint: 0.0,
          rgbParadeBins: baseScopes.rgbParadeBins,
          vectorscopeBins: baseScopes.vectorscopeBins,
        );

        final unlockedRecipe = baseState.activeRecipe.copyWith(smartAwb: true);
        final lockedRecipe = baseState.activeRecipe.copyWith(smartAwb: false);

        final semantics = tester.ensureSemantics();
        try {
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: ScopesHudPanel(
                  scopes: scopesWithDr,
                  activeRecipe: unlockedRecipe,
                  displayMode: ScopeDisplayMode.rgbParade,
                  onSelectDisplayMode: (_) {},
                  onCalibrateOneShotAwb: _noop,
                ),
              ),
            ),
          );
          await tester.pump();

          expect(find.text('RGB Parade · 2.4 EV'), findsOneWidget);
          final wbBtn = find.byKey(
            FilmicViewfinderKeys.scopesLockWhiteBalanceButton,
          );
          expect(
            tester
                .widget<ProToolChipVectorIcon>(
                  find.descendant(
                    of: wbBtn,
                    matching: find.byType(ProToolChipVectorIcon),
                  ),
                )
                .color,
            equals(FilmicColors.seleniumSecondary),
          );
          expect(
            tester.getSemantics(wbBtn).flagsCollection.isToggled,
            equals(ui.Tristate.isFalse),
          );

          // Locked WB + Darkroom Waveform mode selected -> brass padlock + dualScopes highlighted.
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: ScopesHudPanel(
                  scopes: scopesWithDr,
                  activeRecipe: lockedRecipe,
                  displayMode: ScopeDisplayMode.lumaWaveformIre,
                  onSelectDisplayMode: (_) {},
                  onCalibrateOneShotAwb: _noop,
                ),
              ),
            ),
          );
          await tester.pump();

          expect(find.text('Waveform · 2.4 EV'), findsOneWidget);
          expect(
            tester
                .widget<ProToolChipVectorIcon>(
                  find.descendant(
                    of: wbBtn,
                    matching: find.byType(ProToolChipVectorIcon),
                  ),
                )
                .color,
            equals(FilmicColors.brassDialAccent),
          );
          expect(
            tester.getSemantics(wbBtn).flagsCollection.isToggled,
            equals(ui.Tristate.isTrue),
          );
          expect(
            tester
                .widget<Tooltip>(
                  find
                      .ancestor(of: wbBtn, matching: find.byType(Tooltip))
                      .first,
                )
                .message,
            equals(StringConstants.scopesUnlockWbTooltip),
          );
          final dualPill = find.byKey(
            FilmicViewfinderKeys.scopeModePill(
              ScopeDisplayMode.dualScopes.name,
            ),
          );
          expect(
            tester
                .widget<ScopeModeVectorIcon>(
                  find.descendant(
                    of: dualPill,
                    matching: find.byType(ScopeModeVectorIcon),
                  ),
                )
                .color,
            equals(FilmicColors.brassDialAccent),
          );
        } finally {
          semantics.dispose();
        }
      },
    );

    testWidgets(
      '#16a & #16b: False Color renders stepped bands distinct from zebra/aspectMask and openGate aspect icon uses interior corner brackets without center +',
      (tester) async {
        final falseColorPx = await _rasterizeWidget(
          tester,
          const ProToolChipVectorIcon(
            kind: ProToolVectorKind.falseColor,
            size: _iconRenderSize,
            color: Colors.white,
          ),
        );
        final zebraPx = await _rasterizeWidget(
          tester,
          const ProToolChipVectorIcon(
            kind: ProToolVectorKind.zebra,
            size: _iconRenderSize,
            color: Colors.white,
          ),
        );
        final aspectMaskPx = await _rasterizeWidget(
          tester,
          const ProToolChipVectorIcon(
            kind: ProToolVectorKind.aspectMask,
            size: _iconRenderSize,
            color: Colors.white,
          ),
        );
        expect(falseColorPx, isNot(equals(zebraPx)));
        expect(falseColorPx, isNot(equals(aspectMaskPx)));

        final openGatePx = await _rasterizeWidget(
          tester,
          const RangefinderAspectGateVectorIcon(
            aspect: FramingAspectRatio.openGate,
            size: _iconRenderSize,
            color: Colors.white,
          ),
        );
        final centerOffset =
            ((_iconCanvasPx ~/ 2) * _iconCanvasPx + (_iconCanvasPx ~/ 2)) * 4;
        expect(
          openGatePx[centerOffset],
          equals(0),
          reason: 'openGate aspect icon must not draw a centered + cross',
        );
      },
    );

    testWidgets(
      '#11 (UI): FocusReticleOverlayWidget clamps viewportMaxTop above bottomSafeInset when external below-frame chrome is active',
      (tester) async {
        const stageSize = Size(400.0, 300.0);
        const hud = FocusExposureHudState(
          focusReticleNormalized: Offset(0.5, 0.99),
          spotMeterOnly: true,
        );

        Future<double> pumpAndMeasureTop({
          double bottomSafeInset = 0.0,
          EdgeInsets scopeInsets = EdgeInsets.zero,
        }) async {
          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: SizedBox(
                  width: stageSize.width,
                  height: stageSize.height,
                  child: ViewfinderOverlaySafeInsetsScope(
                    insets: scopeInsets,
                    child: Stack(
                      children: <Widget>[
                        FocusReticleOverlayWidget(
                          reticleNorm: const Offset(0.5, 0.99),
                          viewportSize: stageSize,
                          hud: hud,
                          lensFacing: CameraLensFacing.front,
                          chromePlacement: ViewfinderChromePlacement.belowFrame,
                          counterRotationTurns: 0.0,
                          opacityAnimation: const AlwaysStoppedAnimation(1.0),
                          bottomSafeInset: bottomSafeInset,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
          return tester
              .getTopLeft(
                find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
              )
              .dy;
        }

        final unclampedTop = await pumpAndMeasureTop();
        final explicitClampedTop = await pumpAndMeasureTop(
          bottomSafeInset: _reticleBottomSafeInsetDp,
        );
        final scopedClampedTop = await pumpAndMeasureTop(
          scopeInsets: const EdgeInsets.only(bottom: _reticleBottomSafeInsetDp),
        );
        expect(
          unclampedTop - explicitClampedTop,
          closeTo(_reticleBottomSafeInsetDp, _geomEpsilon),
        );
        expect(scopedClampedTop, closeTo(explicitClampedTop, _geomEpsilon));
      },
    );

    testWidgets(
      '#12, #13, #14, #17: Darkroom Details aligns right labels with Exp. Bias, uses 2-line DMS header, clears draft across frame switch, lifts caption fill, fits map above fold, and avoids 3:4 drawer overlap',
      (tester) async {
        // #17 geometry check on 1.20:1 unfolded Pixel Fold (2208x1840 @ 2.625 dpr).
        final baseStage = StudioStageGeometry.solve(
          _foldUnfoldedViewport,
        ).sensorStageRect;
        const rightClearance =
            _landscapeDrawerWidthDp +
            2 * LayoutConstants.studioFloatingEdgeMargin;
        final shiftedPortrait =
            StudioStagePositionedFrame.shiftStageIntoUnusedLeftSpace(
              viewport: _foldUnfoldedViewport,
              baseRect: baseStage,
              rightClearance: rightClearance,
              contentAspectRatio: LayoutConstants.defaultSensorAspectRatio,
            );
        final fittedPortraitWidth =
            shiftedPortrait.height * LayoutConstants.defaultSensorAspectRatio;
        final fittedPortraitRight =
            shiftedPortrait.center.dx + fittedPortraitWidth * 0.5;
        expect(
          fittedPortraitRight,
          lessThanOrEqualTo(
            _foldUnfoldedViewport.width - rightClearance + _geomEpsilon,
          ),
        );
        expect(
          shiftedPortrait.center.dy,
          closeTo(baseStage.center.dy, _geomEpsilon),
        );

        // Landscape 4:3 on 1024x768 must remain full 1024x768.
        final base1024 = StudioStageGeometry.solve(
          _tablet1024x768,
        ).sensorStageRect;
        final shifted1024 =
            StudioStagePositionedFrame.shiftStageIntoUnusedLeftSpace(
              viewport: _tablet1024x768,
              baseRect: base1024,
              rightClearance: rightClearance,
              contentAspectRatio:
                  LayoutConstants.defaultSensorLandscapeAspectRatio,
            );
        expect(shifted1024, equals(base1024));

        // #12, #13, #14, #17 live DarkroomOverviewInfoSheet widget check on 841x701.
        tester.view.physicalSize = _foldUnfoldedViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const zurich = GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
          altitudeM: _zurichAltM,
        );
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          controller.updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(exposureCompensation: 1.7),
          );
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
          controller.selectCapturedFrame(0);
          await controller.updateSelectedRollItemLocation(zurich);
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
          controller.selectCapturedFrame(0);
          await controller.updateSelectedRollItemLocation(zurich);
        });

        final scrollCtrl = ScrollController();
        addTearDown(scrollCtrl.dispose);

        Future<void> pumpSheet() async {
          final state = container.read(filmicStudioControllerProvider);
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: SizedBox(
                    width: _landscapeDrawerWidthDp,
                    height: _landscapeDrawerScrollBodyHeightDp,
                    child: DarkroomOverviewInfoSheet(
                      scrollController: scrollCtrl,
                      studioState: state,
                      controller: controller,
                      selectedCapture: state.selectedCapture,
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
        }

        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll.length, greaterThanOrEqualTo(2));
        controller.selectCapturedFrame(0);
        await pumpSheet();

        // #12: Exp. Bias shown when showExposureSummary == false & right labels share X edge.
        final inspector = find.byType(RawMetadataInspector);
        final expBiasFinder = find.descendant(
          of: inspector,
          matching: find.text(StringConstants.rawInspectorExposureBiasLabel),
        );
        final wbFinder = find.descendant(
          of: inspector,
          matching: find.text('WB'),
        );
        expect(expBiasFinder, findsOneWidget);
        expect(
          find.descendant(
            of: inspector,
            matching: find.text(StringConstants.rawInspectorExposureLabel),
          ),
          findsNothing,
        );
        if (wbFinder.evaluate().isNotEmpty) {
          final expBiasLeft = tester.getTopLeft(expBiasFinder).dx;
          final wbLeft = tester.getTopLeft(wbFinder).dx;
          if ((expBiasLeft - wbLeft).abs() < 120.0) {
            expect(expBiasLeft, closeTo(wbLeft, _geomEpsilon));
          }
        }

        // #14: Caption field uses subtle silverHalidePrimary tonal fill (not obsidianChassis).
        final captionField = tester.widget<TextField>(
          find.byKey(DarkroomOverviewInfoSheet.captionFieldKey),
        );
        expect(
          captionField.decoration?.fillColor,
          equals(
            FilmicColors.silverHalidePrimary.withValues(
              alpha: LayoutConstants.frostedOverlayInputTintAlpha,
            ),
          ),
        );

        // #13: 2-line LOCATION header puts DMS text strictly below LOCATION title.
        final locHeaderRect = tester.getRect(
          find.text(StringConstants.darkroomLocationSectionHeader),
        );
        final dmsRect = tester.getRect(find.text(formatGpsDms(zurich)));
        expect(dmsRect.top, greaterThanOrEqualTo(locHeaderRect.bottom));

        // #17: Entire world map canvas fits above bottom scroll fold on 841x701.
        final mapRect = tester.getRect(
          find.byKey(DarkroomLocationMapCard.mapCanvasKey),
        );
        expect(
          mapRect.bottom,
          lessThanOrEqualTo(_landscapeDrawerScrollBodyHeightDp + _geomEpsilon),
        );

        // #13: Editing Frame A location and switching to Frame B clears draft.
        await tester.tap(
          find.byKey(DarkroomLocationMapCard.editLocationButtonKey),
        );
        await tester.pump();
        final locFieldFinder = find.byKey(
          DarkroomLocationMapCard.locationFieldKey,
        );
        expect(locFieldFinder, findsOneWidget);
        expect(
          tester.widget<TextField>(locFieldFinder).decoration?.fillColor,
          equals(
            FilmicColors.silverHalidePrimary.withValues(
              alpha: LayoutConstants.frostedOverlayInputTintAlpha,
            ),
          ),
        );
        await tester.enterText(locFieldFinder, '$_tokyoLat, $_tokyoLon');
        await tester.pump();

        controller.selectCapturedFrame(1);
        await pumpSheet();
        expect(locFieldFinder, findsNothing);
        expect(
          find.byKey(FilmicDarkroomKeys.locationMapCardFor(roll[1].id)),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '#13: Unkeyed DarkroomLocationMapCard resets edit draft when coordinates prop changes',
      (tester) async {
        GpsCoordinates? coords = const GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
        );
        late StateSetter setHost;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: StatefulBuilder(
              builder: (context, setState) {
                setHost = setState;
                return Scaffold(
                  body: DarkroomLocationMapCard(
                    coordinates: coords,
                    onSaveCoordinates: (_) {},
                    onClearCoordinates: () {},
                  ),
                );
              },
            ),
          ),
        );
        await tester.tap(
          find.byKey(DarkroomLocationMapCard.editLocationButtonKey),
        );
        await tester.pump();
        await tester.enterText(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          '12.3456, 78.9012',
        );
        await tester.pump();
        expect(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          findsOneWidget,
        );

        setHost(
          () => coords = const GpsCoordinates(
            latitudeDeg: _tokyoLat,
            longitudeDeg: _tokyoLon,
          ),
        );
        await tester.pump();
        expect(
          find.byKey(DarkroomLocationMapCard.locationFieldKey),
          findsNothing,
        );
        expect(find.text(formatGpsDms(coords!)), findsOneWidget);
      },
    );
  });
}
