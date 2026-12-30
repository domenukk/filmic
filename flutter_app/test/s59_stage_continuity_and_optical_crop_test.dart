import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/layout/studio_stage_geometry.dart';
import 'package:filmic/src/core/widgets/studio_sideways_rotation_stage.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitPixelRatio = 1.0;
const double _zeroJumpToleranceDp = 0.5;
const double _evenCropQuantizationToleranceDp = 1.0;
const double _sameRowTopToleranceDp = 1.0;
const double _maxCaptureFormatPillWidthDp = 160.0;
const double _maxProToolsDesktopHeightDp = 140.0;
const double _maxProToolsLandscapeHeightDp = 180.0;
const double _expectedPortrait390Top = 52.0;
const double _expectedPortrait390Height = 520.0;
const double _expectedDesktop1440Left = 120.0;
const double _expectedDesktop1440Width = 1200.0;
const double _expectedDesktop1440Height = 900.0;
const double _expectedLandscape844Left = 162.0;
const double _expectedLandscape844Width = 520.0;
const double _expectedOpticalMaskAlpha = 0.62;
const double _centerZoneMinFraction = 0.28;
const double _centerZoneMaxFraction = 0.72;
const Duration _settlePump = Duration(milliseconds: 240);

const Size _portraitPhone390x844 = Size(390, 844);
const Size _compactAndroid360x616 = Size(360, 616);
const Size _landscapePhone844x390 = Size(844, 390);
const Size _tablet1024x768 = Size(1024, 768);
const Size _desktop1440x900 = Size(1440, 900);

const List<Size> _s59Viewports = <Size>[
  _portraitPhone390x844,
  _compactAndroid360x616,
  _landscapePhone844x390,
  _tablet1024x768,
  _desktop1440x900,
];

const Key _aspectFrameKey = Key('viewfinder_aspect_ratio_frame');
const Key _filmLabGradingCanvasKey = Key('film_lab_photo_grading_canvas');
const Key _topAspectSelectorKey = Key('top_aspect_selector_button');
const Key _topAspectPickerStripKey = Key('top_aspect_picker_strip');
const Key _toggleToolsKey = Key('toggle_viewfinder_tools_button');
const Key _toggleDialsKey = Key('toggle_manual_dials_button');
const Key _toggleScopesKey = Key('assist_toggle_scopes_hud');
const Key _lensPill24Key = Key('lens_pill_24');

Future<ProviderContainer> _pumpBenchStudio(
  WidgetTester tester,
  Size viewport,
) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settlePump);
  await tester.pumpAndSettle();
  return container;
}

void _expectRectCloseTo(
  Rect actual,
  Rect expected, {
  required String reason,
  double tolerance = _zeroJumpToleranceDp,
}) {
  expect(
    actual.left,
    closeTo(expected.left, tolerance),
    reason: '$reason left ($actual vs $expected)',
  );
  expect(
    actual.top,
    closeTo(expected.top, tolerance),
    reason: '$reason top ($actual vs $expected)',
  );
  expect(
    actual.width,
    closeTo(expected.width, tolerance),
    reason: '$reason width ($actual vs $expected)',
  );
  expect(
    actual.height,
    closeTo(expected.height, tolerance),
    reason: '$reason height ($actual vs $expected)',
  );
}

ViewfinderGridPainter _findActiveGridPainter(WidgetTester tester) {
  return tester
      .widgetList<CustomPaint>(
        find.descendant(
          of: find.byKey(_aspectFrameKey),
          matching: find.byType(CustomPaint),
        ),
      )
      .map((w) => w.painter)
      .whereType<ViewfinderGridPainter>()
      .where((p) => !p.paintHorizonOnly)
      .single;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S59.2 StudioStageGeometry & 0.0dp Spatial Continuity', () {
    test(
      'StudioStageGeometry.solve exact coordinates across canonical viewports',
      () {
        final p390 = StudioStageGeometry.solve(_portraitPhone390x844);
        expect(p390.isLandscape, isFalse);
        _expectRectCloseTo(
          p390.sensorStageRect,
          const Rect.fromLTWH(
            0.0,
            _expectedPortrait390Top,
            390.0,
            _expectedPortrait390Height,
          ),
          reason: '390x844 portrait stage',
        );
        _expectRectCloseTo(
          p390.contentRectForAspect(1.0),
          const Rect.fromLTWH(0.0, 117.0, 390.0, 390.0),
          reason: '390x844 1:1 crop sub-rect',
        );

        final l844 = StudioStageGeometry.solve(_landscapePhone844x390);
        expect(l844.isLandscape, isTrue);
        _expectRectCloseTo(
          l844.sensorStageRect,
          const Rect.fromLTWH(
            _expectedLandscape844Left,
            0.0,
            _expectedLandscape844Width,
            390.0,
          ),
          reason: '844x390 landscape stage',
        );

        final t1024 = StudioStageGeometry.solve(_tablet1024x768);
        _expectRectCloseTo(
          t1024.sensorStageRect,
          const Rect.fromLTWH(0.0, 0.0, 1024.0, 768.0),
          reason: '1024x768 tablet full-bleed stage',
        );

        final d1440 = StudioStageGeometry.solve(_desktop1440x900);
        _expectRectCloseTo(
          d1440.sensorStageRect,
          const Rect.fromLTWH(
            _expectedDesktop1440Left,
            0.0,
            _expectedDesktop1440Width,
            _expectedDesktop1440Height,
          ),
          reason: '1440x900 desktop full-bleed stage',
        );
      },
    );

    testWidgets(
      'Viewfinder <-> Darkroom <-> FilmLab maintain <= 0.5dp (0.0dp) jump across 390x844, 360x616, 844x390, 1024x768 & 1440x900 for Open Gate, 1:1 & 65:24',
      (tester) async {
        for (final viewport in _s59Viewports) {
          final container = await _pumpBenchStudio(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          final expectedStage = StudioStageGeometry.solve(viewport);

          for (final ratio in const <FramingAspectRatio>[
            FramingAspectRatio.openGate,
            FramingAspectRatio.ratio1x1,
            FramingAspectRatio.ratio65x24,
          ]) {
            controller
              ..selectWorkspace(WorkspaceTab.viewfinder)
              ..setFramingAspectRatio(ratio);
            await tester.pumpAndSettle();

            // 1. Live Viewfinder always preserves full native sensor stage rect!
            final vfCanvasRect = tester.getRect(find.byKey(_aspectFrameKey));
            _expectRectCloseTo(
              vfCanvasRect,
              expectedStage.sensorStageRect,
              reason:
                  'Viewfinder full-sensor stage on $viewport (${ratio.name})',
            );

            // Compute active optical crop gate rect in workspace coordinates.
            final painter = _findActiveGridPainter(tester);
            final localGateRect = painter.framingGuideRect(vfCanvasRect.size);
            final vfActiveGateRect = localGateRect.shift(vfCanvasRect.topLeft);

            // 2. Capture frame & switch to Darkroom: unzoomed 1.0x photo rect matches vfActiveGateRect to 0.0dp!
            await tester.runAsync(() async {
              await controller.triggerShutterCapture();
              await controller.waitForPendingCaptureFlushes();
            });
            controller.selectWorkspace(WorkspaceTab.darkroom);
            await tester.pump(_settlePump);
            await tester.pumpAndSettle();

            final darkroomPhotoRect = tester.getRect(
              find.byKey(_aspectFrameKey),
            );
            _expectRectCloseTo(
              darkroomPhotoRect,
              vfActiveGateRect,
              tolerance: ratio == FramingAspectRatio.ratio65x24
                  ? _evenCropQuantizationToleranceDp
                  : _zeroJumpToleranceDp,
              reason:
                  'Viewfinder -> Darkroom 0.0dp continuity on $viewport (${ratio.name})',
            );

            // On compact Android 360x616, bottom of photo must never clip behind Darkroom bar!
            if (viewport == _compactAndroid360x616) {
              final darkroomBarTop = tester
                  .getRect(find.byKey(const Key('film_roll_contact_sheet')))
                  .top;
              expect(
                darkroomPhotoRect.bottom,
                lessThanOrEqualTo(
                  darkroomBarTop - LayoutConstants.darkroomExifBarHeight + 1.0,
                ),
                reason: '360x616 Darkroom photo must clear frosted bottom bar',
              );
            }

            // 3. Open selected photo in Film Lab: on phone portrait it keeps 0.0dp continuity;
            // on landscape split layout it bounds cleanly left of the side dock when chrome is
            // visible, and expands full-bleed to match Darkroom when chrome hides.
            controller.openSelectedPhotoInFilmLab();
            await tester.pump(_settlePump);
            await tester.pumpAndSettle();

            final filmLabFrameFinder = find.descendant(
              of: find.byKey(_filmLabGradingCanvasKey),
              matching: find.byKey(_aspectFrameKey),
            );
            final filmLabFrameRect = tester.getRect(filmLabFrameFinder);
            final isLandscapeSplit = StudioLayoutGeometry.isLandscapeStudio(
              BoxConstraints.tight(viewport),
            );
            final Rect expectedFilmLabRect;
            if (isLandscapeSplit) {
              final rightHudClearance =
                  StudioLayoutGeometry.resolveSideDockWidth(viewport.width);
              final previewViewport = Size(
                viewport.width - rightHudClearance,
                viewport.height,
              );
              final boundedStage = Offset.zero & previewViewport;
              final fitted = applyBoxFit(
                BoxFit.contain,
                darkroomPhotoRect.size,
                boundedStage.size,
              ).destination;
              expectedFilmLabRect = Alignment.center.inscribe(
                fitted,
                boundedStage,
              );
              expect(
                filmLabFrameRect.right,
                lessThanOrEqualTo(
                  viewport.width - rightHudClearance + _zeroJumpToleranceDp,
                ),
                reason:
                    'FilmLab split preview must stay left of side dock on $viewport',
              );
              _expectRectCloseTo(
                filmLabFrameRect,
                expectedFilmLabRect,
                reason:
                    'Darkroom -> FilmLab stage geometry on $viewport (${ratio.name})',
              );
            } else {
              // S88 Phase 3: portrait phone Film Lab fits 100% unobstructed above the resting bottom sheet.
              final sheetRect = tester.getRect(
                find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle),
              );
              expect(
                filmLabFrameRect.center.dx,
                closeTo(viewport.width * 0.5, _zeroJumpToleranceDp),
                reason:
                    'FilmLab portrait preview must stay horizontally centered on $viewport (${ratio.name})',
              );
              expect(
                filmLabFrameRect.bottom,
                lessThanOrEqualTo(sheetRect.top + _zeroJumpToleranceDp),
                reason:
                    'FilmLab portrait preview must stay unobstructed above resting sheet on $viewport (${ratio.name})',
              );
            }
          }
          expect(tester.takeException(), isNull);
        }
      },
    );
  });

  group('S59.2 Full-Sensor Optical Crop Mask, Unified Aspect Picker & HUD', () {
    testWidgets(
      'Live Viewfinder in 1:1, 4:5, 16:9 & 65:24 keeps full native sensor size and paints 0.62-alpha darkened optical crop mask',
      (tester) async {
        for (final (viewport, expectedSize) in const <(Size, Size)>[
          (_portraitPhone390x844, Size(390.0, _expectedPortrait390Height)),
          (
            _desktop1440x900,
            Size(_expectedDesktop1440Width, _expectedDesktop1440Height),
          ),
        ]) {
          final container = await _pumpBenchStudio(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          for (final ratio in const <FramingAspectRatio>[
            FramingAspectRatio.ratio1x1,
            FramingAspectRatio.ratio4x5,
            FramingAspectRatio.ratio16x9,
            FramingAspectRatio.ratio65x24,
          ]) {
            controller.setFramingAspectRatio(ratio);
            await tester.pumpAndSettle();

            final vfSize = tester.getSize(find.byKey(_aspectFrameKey));
            expect(
              vfSize.width,
              closeTo(expectedSize.width, _zeroJumpToleranceDp),
              reason:
                  'Full sensor width preserved on $viewport in ${ratio.name}',
            );
            expect(
              vfSize.height,
              closeTo(expectedSize.height, _zeroJumpToleranceDp),
              reason:
                  'Full sensor height preserved on $viewport in ${ratio.name}',
            );

            final painter = _findActiveGridPainter(tester);
            expect(painter.opticalAspectMaskInFullSensor, isTrue);
            expect(painter.drawsOpticalCropMask, isTrue);
            expect(
              LayoutConstants.opticalCropMaskAlpha,
              closeTo(_expectedOpticalMaskAlpha, 1e-6),
            );
          }
        }
      },
    );

    testWidgets(
      'TopTelemetryPlate unified Aspect Picker switches Full, 3:2, 1:1, 4:5, 16:9, 65:24 and Scopes HUD avoids lens-pill center collision',
      (tester) async {
        final portraitContainer = await _pumpBenchStudio(
          tester,
          _portraitPhone390x844,
        );
        expect(find.byKey(_topAspectSelectorKey), findsOneWidget);
        expect(find.byKey(_topAspectPickerStripKey), findsNothing);

        for (final target in const <FramingAspectRatio>[
          FramingAspectRatio.ratio3x2,
          FramingAspectRatio.ratio1x1,
          FramingAspectRatio.ratio4x5,
          FramingAspectRatio.ratio16x9,
          FramingAspectRatio.ratio65x24,
          FramingAspectRatio.openGate,
        ]) {
          await tester.tap(find.byKey(_topAspectSelectorKey));
          await tester.pumpAndSettle();
          expect(find.byKey(_topAspectPickerStripKey), findsOneWidget);

          final pillKey = Key('top_aspect_option_${target.name}');
          expect(find.byKey(pillKey), findsOneWidget);
          await tester.tap(find.byKey(pillKey));
          await tester.pumpAndSettle();

          expect(
            portraitContainer
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .typedFramingMask,
            equals(target),
          );
          expect(find.byKey(_topAspectPickerStripKey), findsNothing);
        }

        // Open Manual Dials + Live Scopes on 390x844: lens_pill_24 must NOT float into viewfinder center!
        await tester.tap(find.byKey(_toggleDialsKey));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(_toggleToolsKey));
        await tester.pumpAndSettle();
        // Duplicate aspect & opacity buttons must be absent from ProToolsHudBar!
        expect(
          find.byKey(const Key('cycle_framing_aspect_button')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('cycle_framing_opacity_button')),
          findsNothing,
        );

        await tester.ensureVisible(find.byKey(_toggleScopesKey));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(_toggleScopesKey));
        await tester.pumpAndSettle();

        final vfRect = tester.getRect(find.byKey(_aspectFrameKey));
        final lensPillFinder = find.byKey(_lensPill24Key);
        if (lensPillFinder.evaluate().isNotEmpty) {
          final lensRect = tester.getRect(lensPillFinder);
          final centerBandTop =
              vfRect.top + vfRect.height * _centerZoneMinFraction;
          final centerBandBottom =
              vfRect.top + vfRect.height * _centerZoneMaxFraction;
          final collidesWithCenter =
              lensRect.center.dy >= centerBandTop &&
              lensRect.center.dy <= centerBandBottom;
          expect(
            collidesWithCenter,
            isFalse,
            reason:
                'FloatingFocalLengthSelector ($lensRect) must never collide with viewfinder center ($vfRect)',
          );
        }
        expect(tester.takeException(), isNull);
      },
    );

    for (final (viewport, maxBarHeight) in const <(Size, double)>[
      (_desktop1440x900, _maxProToolsDesktopHeightDp),
      (_landscapePhone844x390, _maxProToolsLandscapeHeightDp),
    ]) {
      testWidgets(
        'ProToolsHudBar renders one compact labelled row (no bench chips) and zero overflow on ${viewport.width.toInt()}x${viewport.height.toInt()}',
        (tester) async {
          await _pumpBenchStudio(tester, viewport);
          await tester.tap(find.byKey(_toggleToolsKey));
          await tester.pumpAndSettle();

          final hudFinder = find.byType(ProToolsHudBar);
          expect(hudFinder, findsOneWidget);
          final hudRect = tester.getRect(hudFinder);
          expect(
            hudRect.height,
            lessThanOrEqualTo(maxBarHeight),
            reason:
                'ProToolsHudBar height (${hudRect.height}) must stay compact (<= $maxBarHeight) on $viewport',
          );
          expect(
            hudRect.bottom,
            lessThanOrEqualTo(viewport.height),
            reason:
                'ProToolsHudBar bottom (${hudRect.bottom}) must not overflow viewport height (${viewport.height})',
          );

          final formatBtnFinder = find.byType(CaptureFormatMenuButton);
          expect(formatBtnFinder, findsOneWidget);
          final formatBtnRect = tester.getRect(formatBtnFinder);
          expect(
            formatBtnRect.width,
            lessThanOrEqualTo(_maxCaptureFormatPillWidthDp),
            reason:
                'CaptureFormatMenuButton ($formatBtnRect) must shrink tightly to intrinsic content width on $viewport',
          );
          final gridBtnRect = tester.getRect(
            find.byKey(const Key('assist_toggle_scopes_hud')),
          );
          expect(
            (formatBtnRect.top - gridBtnRect.top).abs(),
            lessThan(_sameRowTopToleranceDp),
            reason:
                'CaptureFormatMenuButton ($formatBtnRect) must sit inline on Row 1 with assist_toggle_scopes_hud ($gridBtnRect) on $viewport',
          );

          for (final toolKey in const <Key>[
            Key('capture_mode_toggle_button'),
            Key('assist_toggle_scopes_hud'),
            Key('assist_toggle_zebra'),
            Key('assist_toggle_peaking'),
            Key('cycle_self_timer_button'),
            Key('assist_cycle_flash_mode'),
            Key('assist_open_settings_button'),
          ]) {
            final finder = find.byKey(toolKey);
            expect(
              finder,
              findsOneWidget,
              reason: '$toolKey mounted on $viewport',
            );
            final rect = tester.getRect(finder);
            expect(
              rect.left,
              greaterThanOrEqualTo(0.0),
              reason: '$toolKey unclipped left on $viewport ($rect)',
            );
            expect(
              rect.right,
              lessThanOrEqualTo(viewport.width),
              reason: '$toolKey unclipped right on $viewport ($rect)',
            );
            expect(
              rect.bottom,
              lessThanOrEqualTo(viewport.height),
              reason: '$toolKey unclipped bottom on $viewport ($rect)',
            );
          }

          // Bench scene chips live in Camera Settings, never in the tools sheet.
          for (final scene in SyntheticScenePreset.values) {
            expect(find.byKey(Key('scene_chip_${scene.name}')), findsNothing);
          }

          expect(find.byType(TopTelemetryPlate), findsOneWidget);
          expect(tester.takeException(), isNull);
        },
      );
    }

    testWidgets(
      'Pixel Fold cover (411.4x753) stage clears resting deck and suppresses duplicate stock EV badge until manually overridden',
      (tester) async {
        const pixelFoldCoverSafeViewport = Size(411.4, 753.0);
        final solved = StudioStageGeometry.solve(pixelFoldCoverSafeViewport);
        expect(
          solved.sensorStageRect.bottom,
          lessThanOrEqualTo(
            pixelFoldCoverSafeViewport.height -
                LayoutConstants.portraitStageRestingDeckHeight +
                0.5,
          ),
          reason:
              'Pixel Fold cover stage (${solved.sensorStageRect}) must not extend under resting bottom deck',
        );

        final container = await _pumpBenchStudio(
          tester,
          pixelFoldCoverSafeViewport,
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        )..selectFilmStock(FilmStockId.chrome64);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isFalse,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderEvBiasLabel),
          findsNothing,
          reason:
              'Intrinsic stock default EV is shown in TopTelemetryPlate and must not duplicate over top-left brightline',
        );

        controller.setExposureCompensation(0.7);
        await tester.pumpAndSettle();
        final evFinder = find.byKey(FilmicViewfinderKeys.viewfinderEvBiasLabel);
        expect(
          evFinder,
          findsNothing,
          reason:
              'Manual EV override is displayed in TopTelemetryPlate and must not float redundantly at rest',
        );

        final hudArea = find.byKey(
          FilmicViewfinderKeys.focusExposureHudGestureArea,
        );
        final evSwipe = await tester.startGesture(tester.getCenter(hudArea));
        await evSwipe.moveBy(const Offset(0.0, -48.0));
        await tester.pump();
        expect(
          evFinder,
          findsOneWidget,
          reason:
              'Transient EV pill must appear during active vertical brightness swipe',
        );
        final frameLeft = tester.getRect(find.byKey(_aspectFrameKey)).left;
        final evLeft = tester.getRect(evFinder).left - frameLeft;
        expect(
          evLeft,
          greaterThan(
            LayoutConstants.rangefinderBrightlineInset +
                LayoutConstants.rangefinderCornerBracketLength,
          ),
          reason:
              'Transient EV badge left ($evLeft) must clear top-left brightline corner (38dp)',
        );
        await evSwipe.up();
        await tester.pumpAndSettle();
        expect(evFinder, findsNothing);
      },
    );
  });
}
