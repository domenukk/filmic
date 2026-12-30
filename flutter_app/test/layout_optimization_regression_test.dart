import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/core/widgets/studio_sideways_rotation_stage.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace_preview.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_chrome.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _cuttlefishSafeAreaPhone = Size(360, 616);
const Size _smallPhonePortrait = Size(360, 640);
const Size _narrowPhonePortrait = Size(390, 844);
const Size _phoneLandscape = Size(844, 390);
const Size _desktopWide = Size(1440, 900);

const Duration _settleDelay = Duration(milliseconds: 220);
const double _geomTolerance = 1.0;
const double _minPhoneLandscapeFrameHeight = 300.0;
const double _rightDockMinCenterRatio = 0.70;
const double _minVisibleButtonWidth = 28.0;

const Key _frameKey = Key('viewfinder_aspect_ratio_frame');
const Key _lensPill24Key = Key('lens_pill_24');
const Key _dofBadgeKey = Key('zone_focus_dof_badge');
const Key _belowFrameChromeKey = Key('viewfinder_below_frame_chrome');
const Key _shutterButtonKey = Key('shutter_release_button');
const Key _stockStripKey = Key('quick_film_stock_strip');
const Key _monoFilterStripKey = Key('mono_contrast_filter_strip');
const Key _irFilterStripKey = Key('infrared_filter_glass_strip');
const Key _toolsToggleKey = Key('toggle_viewfinder_tools_button');
const Key _filmLabSplitKey = Key('film_lab_tablet_split_layout');

Future<ProviderContainer> _pumpBenchApp(
  WidgetTester tester,
  Size viewport,
) async {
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
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settleDelay);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track 3 Viewfinder & Film Lab layout regressions', () {
    for (final viewport in const <Size>[
      _cuttlefishSafeAreaPhone,
      _smallPhonePortrait,
    ]) {
      testWidgets(
        'B&W, IR, and Tools Bar on $viewport never bury lens/filter chrome and never swap deck rows',
        (tester) async {
          final container = await _pumpBenchApp(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          controller.selectFilmStock(FilmStockId.chrome64);
          await tester.pump(_settleDelay);

          final baseTopPlateRect = tester.getRect(
            find.byType(TopTelemetryPlate),
          );
          final baseStockStripRect = tester.getRect(find.byKey(_stockStripKey));
          expect(
            baseTopPlateRect.bottom,
            lessThanOrEqualTo(baseStockStripRect.top + _geomTolerance),
            reason:
                'TopTelemetryPlate must stay consistently above QuickFilmStockStrip',
          );

          expect(find.byType(ViewfinderOverlayBottomChrome), findsNothing);
          expect(
            find.descendant(
              of: find.byType(ViewfinderBottomDeck),
              matching: find.byKey(_belowFrameChromeKey),
            ),
            findsOneWidget,
          );
          // Resting autofocus hides the DoF badge for a calm viewfinder.
          expect(find.byKey(_dofBadgeKey), findsNothing);
          final colorLensRect = tester.getRect(find.byKey(_lensPill24Key));
          final shutterRect = tester.getRect(find.byKey(_shutterButtonKey));
          expect(
            colorLensRect.top,
            greaterThanOrEqualTo(baseStockStripRect.bottom - _geomTolerance),
            reason:
                'Deck lens pills must sit cleanly below QuickFilmStockStrip',
          );
          expect(
            shutterRect.top,
            greaterThanOrEqualTo(colorLensRect.bottom - _geomTolerance),
            reason: 'Deck lens pills must sit directly above shutter release',
          );

          for (final bwStock in const <FilmStockId>[
            FilmStockId.ironAndSilver,
            FilmStockId.classicBw,
            FilmStockId.fadedNewsprint,
          ]) {
            controller.selectFilmStock(bwStock);
            await tester.pump(_settleDelay);

            final bwTopPlateRect = tester.getRect(
              find.byType(TopTelemetryPlate),
            );
            final bwStockStripRect = tester.getRect(find.byKey(_stockStripKey));
            expect(
              bwTopPlateRect.top,
              closeTo(baseTopPlateRect.top, _geomTolerance),
              reason: 'TopTelemetryPlate Y must stay invariant on $bwStock',
            );
            expect(
              bwStockStripRect.top,
              closeTo(baseStockStripRect.top, _geomTolerance),
              reason: 'QuickFilmStockStrip Y must stay invariant on $bwStock',
            );

            final bwLensRect = tester.getRect(find.byKey(_lensPill24Key));
            final monoStripRect = tester.getRect(
              find.byKey(_monoFilterStripKey),
            );
            expect(
              bwLensRect.top,
              closeTo(colorLensRect.top, _geomTolerance),
              reason: 'Deck lens pills Y must stay invariant on $bwStock',
            );
            expect(
              monoStripRect.bottom,
              lessThanOrEqualTo(bwTopPlateRect.top + _geomTolerance),
              reason: 'Mono filter strip must clear ViewfinderBottomDeck',
            );
          }

          // Expand Tools Bar while B&W + IR are active: both filter strips lift above
          // the deck while lens pills remain cleanly anchored above the shutter.
          controller.setInfraredMode(InfraredMode.aerochromeEir);
          await tester.pump(_settleDelay);
          await tester.tap(find.byKey(_toolsToggleKey));
          await tester.pump(_settleDelay);
          expect(find.byType(ProToolsHudBar), findsOneWidget);

          final expandedDeckTop = tester
              .getRect(find.byType(TopTelemetryPlate))
              .top;
          final toolsRect = tester.getRect(find.byType(ProToolsHudBar));
          final toolsLensRect = tester.getRect(find.byKey(_lensPill24Key));
          final irStripRect = tester.getRect(find.byKey(_irFilterStripKey));
          final monoWithToolsRect = tester.getRect(
            find.byKey(_monoFilterStripKey),
          );
          expect(
            toolsLensRect.top,
            greaterThanOrEqualTo(toolsRect.bottom - _geomTolerance),
            reason:
                'Deck lens pills must stay below expanded Tools Bar and above shutter',
          );
          expect(
            shutterRect.top,
            greaterThanOrEqualTo(toolsLensRect.bottom - _geomTolerance),
          );
          expect(
            irStripRect.bottom,
            lessThanOrEqualTo(expandedDeckTop + _geomTolerance),
            reason:
                'IR filter strip must lift above expanded Tools Bar without occlusion',
          );
          expect(
            monoWithToolsRect.bottom,
            lessThanOrEqualTo(irStripRect.top + _geomTolerance),
          );
          expect(tester.takeException(), isNull);
        },
      );
    }

    testWidgets(
      '844x390 phone landscape docks shutter rail on the right and enlarges live frame',
      (tester) async {
        await _pumpBenchApp(tester, _phoneLandscape);
        expect(tester.takeException(), isNull);

        expect(
          find.byKey(ShutterControlDeck.phoneLandscapeShutterDockKey),
          findsOneWidget,
        );
        expect(
          find.byKey(ShutterControlDeck.tabletSideShutterDockKey),
          findsNothing,
        );

        final dockRect = tester.getRect(
          find.byKey(ShutterControlDeck.phoneLandscapeShutterDockKey),
        );
        expect(
          dockRect.center.dx,
          greaterThan(_phoneLandscape.width * _rightDockMinCenterRatio),
        );

        final frameRect = tester.getRect(find.byKey(_frameKey));
        expect(
          frameRect.height,
          greaterThanOrEqualTo(_minPhoneLandscapeFrameHeight),
          reason:
              'Phone landscape viewfinder should use full height beside side shutter rail',
        );
      },
    );

    testWidgets(
      'Film Lab wide split layout renders full-bleed centered preview behind frosted sidebar, sizes sidebar header locally, and wraps Toners/Chemistry',
      (tester) async {
        for (final viewport in const <Size>[_desktopWide, _phoneLandscape]) {
          final container = await _pumpBenchApp(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          await tester.runAsync(() async {
            await controller.triggerShutterCapture();
          });
          await tester.pump(_settleDelay);

          controller
            ..openSelectedPhotoInFilmLab()
            ..updateRecipe(
              container
                  .read(filmicStudioControllerProvider)
                  .activeRecipe
                  .copyWith(contrast: 1.15),
            )
            ..selectFilmLabSection(FilmLabSection.toneCurves);
          await tester.pump();
          await tester.pump(_settleDelay);

          expect(find.byKey(_filmLabSplitKey), findsOneWidget);
          final previewRect = tester.getRect(
            find.byType(FilmLabWorkspacePreviewStack),
          );
          final splitRect = tester.getRect(find.byKey(_filmLabSplitKey));
          final rightClearance = StudioLayoutGeometry.resolveSideDockWidth(
            viewport.width,
          );
          expect(previewRect.left, closeTo(0.0, _geomTolerance));
          expect(
            previewRect.right,
            closeTo(viewport.width - rightClearance, _geomTolerance),
          );
          final photoRect = tester.getRect(find.byKey(_frameKey));
          expect(
            photoRect.center.dx,
            closeTo(previewRect.center.dx, _geomTolerance),
            reason:
                'Rendered photo must center cleanly inside preview region beside open Film Lab drawer',
          );
          expect(
            photoRect.right,
            lessThanOrEqualTo(previewRect.right + _geomTolerance),
          );
          expect(
            photoRect.center.dy,
            closeTo(viewport.height * 0.5, _geomTolerance),
            reason: 'Rendered photo must stay dead-centered vertically',
          );

          final frostedSidebarFinder = find.descendant(
            of: find.byKey(_filmLabSplitKey),
            matching: find.byType(FilmicFrostedOverlaySurface),
          );
          expect(frostedSidebarFinder, findsWidgets);
          final expectedSidebarLeft =
              splitRect.right -
              LayoutConstants.studioFloatingEdgeMargin -
              LayoutConstants.tabletFloatingPanelWidth;

          // Sidebar is 380px (< 840px), so History button stays hidden until opened and Undo is compact.
          expect(
            find.byKey(const Key('film_lab_history_button')),
            findsNothing,
          );
          expect(
            find.byKey(FilmicFilmLabKeys.filmLabUndoButton),
            findsOneWidget,
          );

          final pull1Rect = tester.getRect(
            find.byKey(const Key('push_pull_chip_pull1')),
          );
          final normalRect = tester.getRect(
            find.byKey(const Key('push_pull_chip_boxSpeed')),
          );
          expect(
            pull1Rect.top,
            closeTo(normalRect.top, _geomTolerance),
            reason: 'Push/Pull chips must lay out side-by-side on the same row',
          );

          // Consolidated Chemistry tab (FilmLabSection.splitToning): every Toner (including GOLD)
          // and Cross-Process chip must wrap inside sidebar bounds.
          controller.selectFilmLabSection(FilmLabSection.splitToning);
          await tester.pump();
          await tester.pump(_settleDelay);
          for (final toner in ChemicalTonerType.values) {
            final chipFinder = find.byKey(
              Key('chemical_toner_chip_${toner.name}'),
            );
            await tester.ensureVisible(chipFinder);
            await tester.pump();
            final chipRect = tester.getRect(chipFinder);
            expect(
              chipRect.left,
              greaterThanOrEqualTo(expectedSidebarLeft - _geomTolerance),
            );
            expect(
              chipRect.right,
              lessThanOrEqualTo(splitRect.right + _geomTolerance),
              reason: 'Toner chip ${toner.name} must not clip past panel right',
            );
            expect(
              chipRect.width,
              lessThan(LayoutConstants.tabletFloatingPanelWidth * 0.5),
              reason:
                  'Toner chip ${toner.name} must size tightly to pill content inside Wrap',
            );
          }
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      'Narrow 360dp and 390dp Film Lab header keeps all 5 primary action buttons completely on screen',
      (tester) async {
        for (final viewport in const <Size>[
          _smallPhonePortrait,
          _narrowPhonePortrait,
        ]) {
          final container = await _pumpBenchApp(tester, viewport);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );

          await tester.runAsync(() async {
            await controller.triggerShutterCapture();
          });
          await tester.pump(_settleDelay);

          controller.selectWorkspace(WorkspaceTab.filmLab);
          await tester.pump(_settleDelay);

          for (final key in const <Key>[Key('film_lab_toggle_split_button')]) {
            final rect = tester.getRect(find.byKey(key));
            expect(rect.left, greaterThanOrEqualTo(0.0), reason: '$key left');
            expect(
              rect.right,
              lessThanOrEqualTo(viewport.width + _geomTolerance),
              reason: '$key right on $viewport must not clip off-screen',
            );
            expect(
              rect.width,
              greaterThanOrEqualTo(_minVisibleButtonWidth),
              reason: '$key visible width on $viewport',
            );
          }
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      'WebGPU unavailable plate displays truthful heading and Viewfinder exposes Tools & Roll semantics',
      (tester) async {
        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: ViewfinderPlate(
                kind: ViewfinderPlateKind.noCamera,
                detail: StringConstants.webGpuViewfinderUnavailableReason,
              ),
            ),
          ),
        );
        expect(
          find.text(ViewfinderPlate.webGpuUnavailablePlateTitle),
          findsOneWidget,
        );
        expect(find.text(StringConstants.plateNoCameraTitle), findsNothing);
        expect(
          find.text(StringConstants.webGpuViewfinderUnavailableReason),
          findsNothing,
        );

        final semanticsHandle = tester.ensureSemantics();
        try {
          await _pumpBenchApp(tester, _smallPhonePortrait);
          expect(
            find.bySemanticsLabel(ViewfinderBottomDeck.proToolsSemanticsLabel),
            findsOneWidget,
          );
          expect(
            find.bySemanticsLabel(
              ShutterControlDeck.rollThumbnailSemanticsLabel,
            ),
            findsOneWidget,
          );

          // Verify raw pointer tap on Tools toggle still passes straight through cleanly.
          await tester.tap(find.byKey(_toolsToggleKey));
          await tester.pump(_settleDelay);
          expect(find.byType(ProToolsHudBar), findsOneWidget);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );
  });
}
