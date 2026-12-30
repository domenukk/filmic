import 'dart:ui' as ui;

import 'package:filmic/main.dart';
import 'package:filmic/src/core/device_orientation_policy.dart';
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// iPhone Duo (iPhone19,4) 5.4" outer closed display at @3x (1398x2034 px).
const Size _iPhoneDuoClosedOuter = Size(466.0, 678.0);

/// iPhone Duo (iPhone19,4) 7.6" unfolded inner display at @3x (1878x2670 px).
const Size _iPhoneDuoOpenPortrait = Size(626.0, 890.0);
const Size _iPhoneDuoOpenLandscape = Size(890.0, 626.0);

/// Representative Android book-style foldable unfolded inner display.
const Size _androidFoldableOpen = Size(841.0, 701.0);

const Duration _settleDuration = Duration(milliseconds: 80);
const Duration _singleTapDisambiguation = Duration(milliseconds: 400);
const double _layoutEpsilon = 1.0;

class _FixedDisplayPostureNotifier extends DisplayPostureNotifier {
  _FixedDisplayPostureNotifier(this._fixed);

  final DisplayPosture _fixed;

  @override
  DisplayPosture build() => _fixed;
}

Future<void> _pumpFoldableWorkspace(
  WidgetTester tester, {
  required Size viewport,
  required Widget child,
  EdgeInsets padding = EdgeInsets.zero,
  List<ui.DisplayFeature> displayFeatures = const <ui.DisplayFeature>[],
  DisplayPosture nativePosture = DisplayPosture.neutral,
  bool captureSampleFrame = false,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final container = createTestContainer(
    extraOverrides: <Override>[
      displayPostureProvider.overrideWith(
        () => _FixedDisplayPostureNotifier(nativePosture),
      ),
    ],
  );
  addTearDown(container.dispose);

  await tester.runAsync(() => selectCalibrationBench(container));
  if (captureSampleFrame) {
    final controller = container.read(filmicStudioControllerProvider.notifier);
    await tester.runAsync(() async {
      await controller.triggerShutterCapture();
      await controller.waitForPendingCaptureFlushes();
    });
  }

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        home: MediaQuery(
          data: MediaQueryData(
            size: viewport,
            padding: padding,
            viewPadding: padding,
            displayFeatures: displayFeatures,
          ),
          child: Scaffold(
            backgroundColor: FilmicColors.obsidianChassis,
            body: child,
          ),
        ),
      ),
    ),
  );
  await tester.pump(_settleDuration);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('DisplayPosture model (iPhone Duo + Android foldables)', () {
    test(
      'decodes iOS 27.1 UIHinge & UIView.ReservedRegion channel payload',
      () {
        final posture = DisplayPosture.fromChannelMap(const <String, Object?>{
          'hingeStatus': 'partiallyOpen',
          'hingeAngleDegrees': 110.5,
          'isFoldableDevice': true,
          'divisionRects': <Map<String, Object?>>[
            <String, Object?>{
              'left': 0.0,
              'top': 300.0,
              'width': 890.0,
              'height': 26.0,
            },
          ],
          'occlusionRects': <Map<String, Object?>>[
            <String, Object?>{
              'left': 418.0,
              'top': 0.0,
              'width': 30.0,
              'height': 36.0,
            },
          ],
        });

        expect(posture.hingeStatus, DisplayHingeStatus.partiallyOpen);
        expect(posture.hingeAngleDegrees, closeTo(110.5, 1e-6));
        expect(posture.isFoldableDevice, isTrue);
        expect(
          posture.resolveFoldLayoutMode(_iPhoneDuoOpenLandscape),
          DisplayFoldLayoutMode.tabletop,
        );
        final mergedInsets = posture.mergeOcclusionInsets(
          const EdgeInsets.only(top: 12.0),
          _iPhoneDuoClosedOuter,
        );
        expect(mergedInsets.top, closeTo(36.0, _layoutEpsilon));
      },
    );

    test(
      'resolves Android MediaQuery DisplayFeature folds into tabletop/book',
      () {
        const horizontalMedia = MediaQueryData(
          size: _androidFoldableOpen,
          displayFeatures: <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: Rect.fromLTWH(0.0, 340.0, 841.0, 20.0),
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
        );
        final horizontalPosture = DisplayPosture.fromMediaQuery(
          horizontalMedia,
        );
        expect(
          horizontalPosture.resolveFoldLayoutMode(_androidFoldableOpen),
          DisplayFoldLayoutMode.tabletop,
        );

        const verticalMedia = MediaQueryData(
          size: _iPhoneDuoOpenPortrait,
          displayFeatures: <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: Rect.fromLTWH(305.0, 0.0, 16.0, 890.0),
              type: ui.DisplayFeatureType.hinge,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
        );
        final verticalPosture = DisplayPosture.fromMediaQuery(verticalMedia);
        expect(
          verticalPosture.resolveFoldLayoutMode(_iPhoneDuoOpenPortrait),
          DisplayFoldLayoutMode.book,
        );

        const flatMedia = MediaQueryData(
          size: _androidFoldableOpen,
          displayFeatures: <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: Rect.fromLTWH(0.0, 340.0, 841.0, 20.0),
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureFlat,
            ),
          ],
        );
        expect(
          DisplayPosture.fromMediaQuery(
            flatMedia,
          ).resolveFoldLayoutMode(_androidFoldableOpen),
          DisplayFoldLayoutMode.standard,
        );
      },
    );

    test(
      'iPhone Duo closed locks portrait and unfolded inner unlocks rotation',
      () {
        expect(
          preferredDeviceOrientationsFor(
            platform: TargetPlatform.iOS,
            isWeb: false,
            displayShortestSideDp: _iPhoneDuoClosedOuter.shortestSide,
          ),
          const <DeviceOrientation>[DeviceOrientation.portraitUp],
        );
        expect(
          preferredDeviceOrientationsFor(
            platform: TargetPlatform.iOS,
            isWeb: false,
            displayShortestSideDp: _iPhoneDuoOpenPortrait.shortestSide,
          ),
          const <DeviceOrientation>[
            DeviceOrientation.portraitUp,
            DeviceOrientation.landscapeLeft,
            DeviceOrientation.landscapeRight,
            DeviceOrientation.portraitDown,
          ],
        );
      },
    );
  });

  group('iPhone Duo closed & unfolded adaptive viewports', () {
    testWidgets(
      'Viewfinder, Film Lab, Darkroom, and Settings lay out cleanly on 466x678 closed Duo and 626x890 / 890x626 unfolded Duo',
      (WidgetTester tester) async {
        for (final viewport in const <Size>[
          _iPhoneDuoClosedOuter,
          _iPhoneDuoOpenPortrait,
          _iPhoneDuoOpenLandscape,
        ]) {
          await _pumpFoldableWorkspace(
            tester,
            viewport: viewport,
            padding: const EdgeInsets.only(top: 44.0, bottom: 24.0),
            child: const ViewfinderWorkspace(),
          );
          expect(
            tester.takeException(),
            isNull,
            reason: 'Viewfinder $viewport',
          );

          await _pumpFoldableWorkspace(
            tester,
            viewport: viewport,
            padding: const EdgeInsets.only(top: 44.0, bottom: 24.0),
            child: const FilmLabWorkspace(),
          );
          expect(tester.takeException(), isNull, reason: 'FilmLab $viewport');

          await _pumpFoldableWorkspace(
            tester,
            viewport: viewport,
            padding: const EdgeInsets.only(top: 44.0, bottom: 24.0),
            captureSampleFrame: true,
            child: const DarkroomWorkspace(),
          );
          expect(tester.takeException(), isNull, reason: 'Darkroom $viewport');

          await _pumpFoldableWorkspace(
            tester,
            viewport: viewport,
            padding: const EdgeInsets.only(top: 44.0, bottom: 24.0),
            child: const DiagnosticsWorkspace(),
          );
          expect(tester.takeException(), isNull, reason: 'Settings $viewport');
        }
      },
    );
  });

  group('Tabletop & Book mode across iPhone Duo and Android foldables', () {
    testWidgets(
      'Viewfinder enters Tabletop Mode above/below horizontal crease on iPhone Duo (native posture) and Android foldable (DisplayFeature)',
      (WidgetTester tester) async {
        const duoCrease = Rect.fromLTWH(0.0, 300.0, 890.0, 26.0);
        await _pumpFoldableWorkspace(
          tester,
          viewport: _iPhoneDuoOpenLandscape,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            hingeAngleDegrees: 105.0,
            divisionRects: <Rect>[duoCrease],
            isFoldableDevice: true,
          ),
          child: const ViewfinderWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletopLayout),
          findsOneWidget,
        );
        final upperRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletopUpperPane),
        );
        final lowerRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletopLowerPane),
        );
        expect(
          upperRect.bottom,
          lessThanOrEqualTo(duoCrease.top + _layoutEpsilon),
        );
        expect(
          lowerRect.top,
          greaterThanOrEqualTo(duoCrease.bottom - _layoutEpsilon),
        );

        const androidCrease = Rect.fromLTWH(0.0, 340.0, 841.0, 20.0);
        await _pumpFoldableWorkspace(
          tester,
          viewport: _androidFoldableOpen,
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: androidCrease,
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
          child: const ViewfinderWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletopLayout),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Film Lab adapts to Tabletop (horizontal crease) and Book (vertical crease) modes cleanly',
      (WidgetTester tester) async {
        const horizontalCrease = Rect.fromLTWH(0.0, 300.0, 890.0, 26.0);
        await _pumpFoldableWorkspace(
          tester,
          viewport: _iPhoneDuoOpenLandscape,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            divisionRects: <Rect>[horizontalCrease],
            isFoldableDevice: true,
          ),
          child: const FilmLabWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabTabletopLayout),
          findsOneWidget,
        );

        const verticalCrease = Rect.fromLTWH(305.0, 0.0, 16.0, 890.0);
        await _pumpFoldableWorkspace(
          tester,
          viewport: _iPhoneDuoOpenPortrait,
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: verticalCrease,
              type: ui.DisplayFeatureType.hinge,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
          child: const FilmLabWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(find.byKey(FilmicFilmLabKeys.filmLabBookLayout), findsOneWidget);
        // Immersive tap-to-hide expands the preview full-bleed across the fold
        // and tapping again restores the Book Mode grading pane cleanly.
        expect(
          find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabLoupeGestureDetector),
        );
        await tester.pump(_singleTapDisambiguation);
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
          findsNothing,
        );
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabLoupeGestureDetector),
        );
        await tester.pump(_singleTapDisambiguation);
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Darkroom splits viewer above and controls below horizontal crease in Tabletop Mode and supports immersive tap-to-hide',
      (WidgetTester tester) async {
        const crease = Rect.fromLTWH(0.0, 330.0, 841.0, 20.0);
        await _pumpFoldableWorkspace(
          tester,
          viewport: _androidFoldableOpen,
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: crease,
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
          captureSampleFrame: true,
          child: const DarkroomWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomTabletopLayout),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.filmRollContactSheet),
          findsOneWidget,
        );
        // Tapping the preview hides Tabletop chrome for full-screen inspection,
        // and a second tap restores the split layout cleanly.
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomLoupeGestureDetector),
        );
        await tester.pump(_singleTapDisambiguation);
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicDarkroomKeys.filmRollContactSheet),
          findsNothing,
        );
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomLoupeGestureDetector),
        );
        await tester.pump(_singleTapDisambiguation);
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicDarkroomKeys.filmRollContactSheet),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'closed iPhone Duo 466x678 resting deck stays solid, clears 3:4 frame & brightlines, and holds 0.0dp stage continuity when opening dials',
      (WidgetTester tester) async {
        await _pumpFoldableWorkspace(
          tester,
          viewport: _iPhoneDuoClosedOuter,
          padding: const EdgeInsets.only(top: 44.0, bottom: 24.0),
          child: const ViewfinderWorkspace(),
        );
        expect(tester.takeException(), isNull);
        final frameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        final topPlateRect = tester.getRect(find.byType(TopTelemetryPlate));
        final deck = tester.widget<ViewfinderBottomDeck>(
          find.byType(ViewfinderBottomDeck),
        );
        expect(
          topPlateRect.top,
          greaterThanOrEqualTo(
            frameRect.bottom - LayoutConstants.deckStageOverlapEpsilon,
          ),
        );
        expect(deck.isFloatingOverlay, isFalse);

        // Opening Manual Dials must not jump/resize the 3:4 stage on closed Duo.
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        expect(
          tester.getRect(
            find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
          ),
          equals(frameRect),
        );
        expect(
          tester
              .widget<ViewfinderBottomDeck>(find.byType(ViewfinderBottomDeck))
              .isFloatingOverlay,
          isTrue,
        );
      },
    );

    testWidgets(
      'Viewfinder and Darkroom enter Book Mode cleanly on vertical crease across iPhone Duo and Android foldables, including opening dials/tools without overflow',
      (WidgetTester tester) async {
        const verticalCrease = Rect.fromLTWH(305.0, 0.0, 16.0, 890.0);
        await _pumpFoldableWorkspace(
          tester,
          viewport: _iPhoneDuoOpenPortrait,
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            divisionRects: <Rect>[verticalCrease],
            isFoldableDevice: true,
          ),
          child: const ViewfinderWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderBookLayout),
          findsOneWidget,
        );
        final leftRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderBookLeftPane),
        );
        final rightRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderBookRightPane),
        );
        expect(
          leftRect.right,
          lessThanOrEqualTo(verticalCrease.left + _layoutEpsilon),
        );
        expect(
          rightRect.left,
          greaterThanOrEqualTo(verticalCrease.right - _layoutEpsilon),
        );

        // Narrow ~305dp Book right pane must host Manual Dials & Tools cleanly
        // and dismiss them via the preview scrim without RenderFlex overflow.
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
        );
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
        );
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.viewfinderDismissPanelsScrim),
        );
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);

        await _pumpFoldableWorkspace(
          tester,
          viewport: _androidFoldableOpen,
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: Rect.fromLTWH(410.0, 0.0, 20.0, 701.0),
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
          captureSampleFrame: true,
          child: const DarkroomWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomBookLayout),
          findsOneWidget,
        );
        // Opening Darkroom EXIF Info drawer inside the Book right pane lays out
        // cleanly without overflowing or displacing the left preview pane.
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
        );
        await tester.pump(_settleDuration);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'Camera Settings exposes unfolded shutter placement on folded Duo and clears extra hardware occlusions',
      (WidgetTester tester) async {
        await _pumpFoldableWorkspace(
          tester,
          viewport: _iPhoneDuoClosedOuter,
          padding: const EdgeInsets.only(top: 16.0, bottom: 24.0),
          nativePosture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.closed,
            occlusionRects: <Rect>[Rect.fromLTWH(418.0, 0.0, 32.0, 40.0)],
            isFoldableDevice: true,
          ),
          child: const DiagnosticsWorkspace(),
        );
        expect(tester.takeException(), isNull);
        expect(
          find.byKey(
            FilmicSettingsKeys.tabletShutterPlacement(
              TabletShutterPlacement.rightSide.name,
            ),
          ),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Darkroom Book and Tabletop split render exactly one DarkroomVideoDevelopingBadge for a developing VideoRollItem (even with Info open) and keep transport out of the preview pane',
      (WidgetTester tester) async {
        const developProgress = 0.05;
        const videoWidth = 1920;
        const videoHeight = 1080;
        const videoFps = 30;
        const videoDuration = Duration(seconds: 4);

        final scenarios =
            <
              ({String name, Size viewport, Rect crease, Key expectedLayoutKey})
            >[
              (
                name: 'Book',
                viewport: _androidFoldableOpen,
                crease: const Rect.fromLTWH(410.0, 0.0, 20.0, 701.0),
                expectedLayoutKey: FilmicDarkroomKeys.darkroomBookLayout,
              ),
              (
                name: 'Tabletop',
                viewport: _androidFoldableOpen,
                crease: const Rect.fromLTWH(0.0, 330.0, 841.0, 20.0),
                expectedLayoutKey: FilmicDarkroomKeys.darkroomTabletopLayout,
              ),
            ];

        for (final scenario in scenarios) {
          tester.view.physicalSize = scenario.viewport;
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
          final baseState = container.read(filmicStudioControllerProvider);
          final developingClip = VideoRollItem(
            id: 'VID-FOLD-DEV-1',
            capturedAt: DateTime.utc(2026, 12, 3, 12),
            videoFilePath: 'VID-FOLD-DEV-1.mp4',
            fileStatus: VideoClipFileStatus.placeholder,
            posterBmpBytes: Uint8List(0),
            width: videoWidth,
            height: videoHeight,
            fps: videoFps,
            duration: videoDuration,
            droppedFrames: 0,
            is10BitLog: true,
            logSource: HardwareLogSource.hlg10,
            logSourceLabel: 'HLG10',
            stockId: FilmStockId.chrome64,
            recipeSnapshot: baseState.activeRecipe,
            pendingDevelopJobId: 'job-fold-dev-1',
            developProgress: developProgress,
          );
          final siblingVariant = developingClip.copyWith(
            id: 'VID-FOLD-DEV-2',
            stackId: developingClip.id,
            renderOrdinal: 2,
            clearDevelopProgress: true,
            clearPendingDevelopJobId: true,
          );
          controller
            ..seedVideoRollItemsForTest(<VideoRollItem>[
              developingClip,
              siblingVariant,
            ])
            ..selectVideoClip(developingClip.id);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: MediaQuery(
                  data: MediaQueryData(
                    size: scenario.viewport,
                    displayFeatures: <ui.DisplayFeature>[
                      ui.DisplayFeature(
                        bounds: scenario.crease,
                        type: ui.DisplayFeatureType.fold,
                        state: ui.DisplayFeatureState.postureHalfOpened,
                      ),
                    ],
                  ),
                  child: const Scaffold(
                    backgroundColor: FilmicColors.obsidianChassis,
                    body: DarkroomWorkspace(),
                  ),
                ),
              ),
            ),
          );
          await tester.pump(_settleDuration);

          expect(tester.takeException(), isNull, reason: scenario.name);
          expect(
            find.byKey(scenario.expectedLayoutKey),
            findsOneWidget,
            reason: scenario.name,
          );
          expect(
            find.byKey(DarkroomVideoDevelopingBadge.badgeKey),
            findsOneWidget,
            reason:
                '${scenario.name}: must show exactly one video developing badge, not a duplicate in DarkroomVideoPreview',
          );
          final previewWidget = tester.widget<DarkroomVideoPreview>(
            find.byType(DarkroomVideoPreview),
          );
          expect(
            previewWidget.transportBridge,
            isNotNull,
            reason:
                '${scenario.name}: DarkroomVideoPreview must delegate transport & badge to the split controls pane',
          );

          // Opening the Info sheet in Book/Tabletop split must keep the single
          // rendering progress badge visible cleanly in the controls pane.
          await tester.tap(
            find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
          );
          await tester.pump(_settleDuration);
          expect(
            tester.takeException(),
            isNull,
            reason: '${scenario.name} info open',
          );
          expect(
            find.byKey(DarkroomVideoDevelopingBadge.badgeKey),
            findsOneWidget,
            reason:
                '${scenario.name}: developing badge stays visible when Info sheet is open',
          );
        }
      },
    );
  });
}
