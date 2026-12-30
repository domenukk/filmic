import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Phone portrait window used by the screenshot tour (V1 target layout).
const Size _phoneWindow = Size(430, 932);

/// Small phone window where the deck floats softly over the lower stage edge.
const Size _smallPhoneWindow = Size(360, 640);

/// Compact portrait phone and cover-screen portrait viewports (S71.4).
const Size _compactPortraitPhone = Size(360, 780);
const Size _foldCoverPortraitPhone = Size(411, 797);

/// Tablet portrait and desktop windows that must lay out without overflow.
const Size _tabletWindow = Size(834, 1194);

const Size _desktopWindow = Size(1280, 800);

const Duration _settlePump = Duration(milliseconds: 50);
const int _bmpSigB = 0x42, _bmpSigM = 0x4D;

const double _layoutTolerance = 1.0;

/// Bench frame (3:4 portrait) and canvas sizes with/without room for the band.
const int _benchFrameWidth = 480;

const int _benchFrameHeight = 640;

const Size _bandCanvasSize = Size(418, 765);

const Size _overlayCanvasSize = Size(418, 560);

const double _splitRatio = 0.5;

const double _focusDistanceM = 1.5;

const String _stockCode = 'P400';

/// Probe offset from the image's bottom-left corner, inside the 64dp inset.
const double _deadZoneProbeInset = 20.0;

/// A tap that close to the bottom normalizes to at least this y.
const double _bottomFocusMinNormalizedY = 0.9;

const Key _frameKey = Key('viewfinder_aspect_ratio_frame');

const Key _belowFrameChromeKey = Key('viewfinder_below_frame_chrome');

const Key _dofBadgeKey = Key('zone_focus_dof_badge');

const Key _lensPill50Key = Key('lens_pill_24');

const Key vfAuditToggleDialsPillKey = Key('toggle_manual_dials_button');

Future<ProviderContainer> vfAuditPumpStudioApp(
  WidgetTester tester,
  Size window, {
  EdgeInsets mediaPadding = EdgeInsets.zero,
}) async {
  tester.view.physicalSize = window;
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
  final Widget app = mediaPadding == EdgeInsets.zero
      ? const FilmicCameraApp()
      : MediaQuery(
          data: MediaQueryData(
            size: window,
            padding: mediaPadding,
            viewPadding: mediaPadding,
          ),
          child: const FilmicCameraApp(),
        );
  await tester.pumpWidget(
    UncontrolledProviderScope(container: container, child: app),
  );
  await tester.pump(_settlePump);
  return container;
}

Future<ProviderContainer> _pumpStudioApp(
  WidgetTester tester,
  Size window, {
  EdgeInsets mediaPadding = EdgeInsets.zero,
}) => vfAuditPumpStudioApp(tester, window, mediaPadding: mediaPadding);

Future<void> vfAuditPumpInScaffold(WidgetTester tester, Widget child) {
  return tester.pumpWidget(MaterialApp(home: Scaffold(body: child)));
}

ViewfinderGridPainter _gridPainter(WidgetTester tester) {
  return tester
      .widgetList<CustomPaint>(find.byType(CustomPaint))
      .map((paint) => paint.painter)
      .whereType<ViewfinderGridPainter>()
      .where((p) => !p.paintHorizonOnly)
      .single;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('V1 viewfinder frame pinned under the top bar', () {
    testWidgets('430x932: lens pills and DoF badge sit in the band below', (
      tester,
    ) async {
      final scope = await _pumpStudioApp(tester, _phoneWindow);

      final frameRect = tester.getRect(find.byKey(_frameKey));
      final topBarRect = tester.getRect(find.byType(TopTelemetryPlate));
      expect(
        topBarRect.top,
        greaterThanOrEqualTo(frameRect.bottom - _layoutTolerance),
      );
      expect(frameRect.top, greaterThanOrEqualTo(0.0));
      expect(frameRect.left, closeTo(0.0, _layoutTolerance));
      expect(frameRect.width, closeTo(_phoneWindow.width, _layoutTolerance));
      expect(find.byKey(_belowFrameChromeKey), findsOneWidget);
      expect(
        tester.getRect(find.byKey(_lensPill50Key)).top,
        greaterThanOrEqualTo(frameRect.bottom),
      );
      expect(find.byKey(_dofBadgeKey), findsNothing);
      final controller = scope.read(filmicStudioControllerProvider.notifier)
        ..setFocusDistance(2.0);
      await tester.pump(_settlePump);
      final dofRect = tester.getRect(find.byKey(_dofBadgeKey));
      expect(dofRect.top, greaterThanOrEqualTo(frameRect.bottom));
      expect(dofRect.width, lessThan(frameRect.width * 0.5));
      controller.setAutoFocus();
      await tester.pump(_settlePump);

      final lensPillRect = tester.getRect(find.byKey(_lensPill50Key));
      final stockStripRect = tester.getRect(
        find.byKey(const Key('quick_film_stock_strip')),
      );
      final shutterRect = tester.getRect(
        find.byKey(const Key('shutter_release_button')),
      );
      expect(lensPillRect.top, greaterThanOrEqualTo(stockStripRect.bottom));
      expect(shutterRect.top, greaterThanOrEqualTo(lensPillRect.bottom));
      // Zoom stops sit right above the shutter (thumb zone); film sims above them.
      final zoomToShutterGap = shutterRect.top - lensPillRect.bottom;
      expect(
        zoomToShutterGap,
        greaterThanOrEqualTo(LayoutConstants.zoomToShutterClearance),
      );
      expect(zoomToShutterGap, lessThan(LayoutConstants.filmStockStripHeight));
      final initialStop = scope
          .read(filmicStudioControllerProvider)
          .activeFocalStop;
      await tester.tapAt(Offset(shutterRect.center.dx, shutterRect.top - 2.0));
      await tester.pump(_settlePump);
      expect(
        scope.read(filmicStudioControllerProvider).activeFocalStop,
        equals(initialStop),
      );
    });

    testWidgets('opening scopes and dials falls back to the overlay', (
      tester,
    ) async {
      await _pumpStudioApp(tester, _phoneWindow);
      final initialFrameRect = tester.getRect(find.byKey(_frameKey));
      await tester.tap(find.byKey(vfAuditToggleDialsPillKey));
      await tester.pump(_settlePump);
      await tester.tap(find.byKey(const Key('toggle_viewfinder_tools_button')));
      await tester.pump(_settlePump);
      const scopesChip = Key('assist_toggle_scopes_hud');
      await tester.ensureVisible(find.byKey(scopesChip));
      await tester.pump(_settlePump);
      await tester.tap(find.byKey(scopesChip));
      await tester.pump(_settlePump);

      // Single deck panel rule: live scopes replace the tools/dials sheet.
      expect(find.byType(ScopesHudPanel), findsOneWidget);
      expect(find.byType(ManualDialsStrip), findsNothing);
      expect(find.byType(ProToolsHudBar), findsNothing);
      expect(find.byKey(_belowFrameChromeKey), findsOneWidget);
      final frameRect = tester.getRect(find.byKey(_frameKey));
      expect(
        frameRect,
        equals(initialFrameRect),
        reason: 'Viewfinder frame must never shrink when overlays open',
      );
      final lensRect = tester.getRect(find.byKey(_lensPill50Key));
      expect(
        lensRect.top,
        greaterThan(frameRect.center.dy),
        reason:
            'Lens pills must stay docked below the viewfinder center when Scopes open',
      );

      // Re-opening the dials swaps the scopes out again.
      await tester.tap(find.byKey(vfAuditToggleDialsPillKey));
      await tester.pump(_settlePump);
      expect(find.byType(ManualDialsStrip), findsOneWidget);
      expect(find.byType(ScopesHudPanel), findsNothing);
      expect(tester.getRect(find.byKey(_frameKey)), equals(initialFrameRect));
      expect(
        tester.getRect(find.byKey(_lensPill50Key)).top,
        greaterThan(frameRect.center.dy),
        reason:
            'Lens pills must stay docked below the viewfinder center when Dials open',
      );
      expect(tester.takeException(), isNull);
    });

    testWidgets(
      'phone viewport never switches to tablet side-shutter dock even if wide',
      (tester) async {
        await _pumpStudioApp(
          tester,
          Size(_phoneWindow.height, _phoneWindow.width),
        );
        expect(
          find.byKey(const Key('viewfinder_tablet_side_shutter_dock')),
          findsNothing,
        );
        expect(find.byType(ShutterControlDeck), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'tablet viewport docks shutter, zoom, timing, and ISO together on right/left side or bottom bar via TabletShutterPlacement',
      (tester) async {
        const sideDockKey = Key('viewfinder_tablet_side_shutter_dock');
        await _pumpStudioApp(tester, _tabletWindow);
        expect(find.byKey(sideDockKey), findsNothing);
        final landscapeTablet = Size(_tabletWindow.height, _tabletWindow.width);
        final scope = await _pumpStudioApp(tester, landscapeTablet);
        const sideZoomDockKey = Key('viewfinder_tablet_side_zoom_dock');
        expect(find.byKey(sideDockKey), findsOneWidget);
        expect(find.byKey(sideZoomDockKey), findsOneWidget);
        final rightDockRect = tester.getRect(find.byKey(sideDockKey));
        expect(
          rightDockRect.center.dx,
          greaterThan(landscapeTablet.width * 0.75),
        );
        final rightZoomRect = tester.getRect(find.byKey(_lensPill50Key));
        final rightTelemetryRect = tester.getRect(
          find.byKey(vfAuditToggleDialsPillKey),
        );
        expect(
          rightZoomRect.center.dx,
          greaterThan(landscapeTablet.width * 0.70),
        );
        expect(
          (rightDockRect.left - rightZoomRect.right).abs(),
          lessThan(48.0),
        );
        expect(
          (rightZoomRect.center.dy - rightDockRect.center.dy).abs(),
          lessThan(140.0),
        );
        expect(
          rightTelemetryRect.right,
          greaterThan(landscapeTablet.width * 0.35),
        );

        // 2. Switch to Left Side in Settings -> shutter and zoom move together to the left edge.
        final controller = scope.read(filmicStudioControllerProvider.notifier)
          ..selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_settlePump);
        final leftPill = find.byKey(
          const Key('tablet_shutter_placement_leftSide'),
        );
        await tester.ensureVisible(leftPill);
        await tester.tap(leftPill);
        await tester.pump(_settlePump);
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settlePump);

        expect(find.byKey(sideDockKey), findsOneWidget);
        expect(find.byKey(sideZoomDockKey), findsOneWidget);
        final leftDockRect = tester.getRect(find.byKey(sideDockKey));
        expect(leftDockRect.center.dx, lessThan(landscapeTablet.width * 0.25));
        final leftZoomRect = tester.getRect(find.byKey(_lensPill50Key));
        expect(leftZoomRect.center.dx, lessThan(landscapeTablet.width * 0.30));
        expect((leftZoomRect.left - leftDockRect.right).abs(), lessThan(48.0));
        expect(
          (leftZoomRect.center.dy - leftDockRect.center.dy).abs(),
          lessThan(140.0),
        );

        // 3. Switch to Bottom Bar -> side dock disappears and horizontal shutter sits at bottom.
        controller
          ..setTabletShutterPlacement(TabletShutterPlacement.bottomBar)
          ..selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settlePump);
        expect(find.byKey(sideDockKey), findsNothing);
        expect(find.byType(ShutterControlDeck), findsOneWidget);

        // 4. Verify AE stock box ISO vs Manual ISO preservation & effectiveLiveOrCaptureRecipe.
        expect(
          scope.read(filmicStudioControllerProvider).isAutoExposure,
          isTrue,
        );
        controller.selectFilmStock(FilmStockId.tungsten800T);
        expect(
          scope.read(filmicStudioControllerProvider).activeRecipe.iso,
          equals(800),
        );
        controller.selectFilmStock(FilmStockId.chrome64);
        expect(
          scope.read(filmicStudioControllerProvider).activeRecipe.iso,
          equals(64),
        );
        controller.setIso(1600);
        expect(
          scope.read(filmicStudioControllerProvider).isAutoExposure,
          isFalse,
        );
        controller.selectFilmStock(FilmStockId.vivid400);
        expect(
          scope.read(filmicStudioControllerProvider).activeRecipe.iso,
          equals(1600),
        );
        // On a live camera without hardware ISO/SS ranges, effectiveLiveOrCaptureRecipe
        // applies software compensation; when hardware ranges are supported, it does not double-apply.
        final limitedCameraState = scope
            .read(filmicStudioControllerProvider)
            .copyWith(
              feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
              hardwareCapabilities: const HardwareCameraCapabilities(
                hasCameraHardware: true,
                supportsRawSensor: false,
                deviceMake: 'Test',
                deviceModel: 'Webcam',
                cfaPattern: 'NONE',
                sensorWidth: 1920,
                sensorHeight: 1080,
                lensFacing: CameraLensFacing.front,
                sensorOrientation: SensorMountOrientation.deg0,
                rawResolutionMode: RawResolutionMode.none,
              ),
            );
        expect(
          limitedCameraState.effectiveLiveOrCaptureRecipe.exposureCompensation,
          greaterThan(limitedCameraState.activeRecipe.exposureCompensation),
        );
        final rollCharacterRecipe = limitedCameraState.activeRecipe.copyWith(
          tint: 14.0,
          contrast: 1.18,
        );
        final adjustedRollRecipe = limitedCameraState
            .applySoftwareManualExposureFallback(rollCharacterRecipe);
        expect(adjustedRollRecipe.tint, equals(14.0));
        expect(adjustedRollRecipe.contrast, closeTo(1.18, 1e-4));
        expect(
          adjustedRollRecipe.exposureCompensation,
          greaterThan(rollCharacterRecipe.exposureCompensation),
        );
        final hwCapableCameraState = limitedCameraState.copyWith(
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            deviceMake: 'Test',
            deviceModel: 'ProPhone',
            cfaPattern: 'RGGB',
            sensorWidth: 4032,
            sensorHeight: 3024,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode: RawResolutionMode.standard,
            exposureTimeRangeNs: ExposureTimeRange(
              minNs: 100000,
              maxNs: 1000000000,
            ),
            isoRange: IsoRange(minIso: 50, maxIso: 6400),
          ),
        );
        expect(
          hwCapableCameraState
              .effectiveLiveOrCaptureRecipe
              .exposureCompensation,
          equals(hwCapableCameraState.activeRecipe.exposureCompensation),
        );
      },
    );

    for (final window in <Size>[
      _smallPhoneWindow,
      _phoneWindow,
      _tabletWindow,
      _desktopWindow,
    ]) {
      testWidgets('lays out without overflow at $window', (tester) async {
        await _pumpStudioApp(tester, window);
        expect(tester.takeException(), isNull);
        final screen = Offset.zero & window;
        for (final key in <Key>[_lensPill50Key, _dofBadgeKey]) {
          for (final element in find.byKey(key).evaluate()) {
            final box = element.renderObject! as RenderBox;
            final rect = box.localToGlobal(Offset.zero) & box.size;
            expect(screen.contains(rect.center), isTrue, reason: '$key');
          }
        }
      });
    }

    testWidgets(
      '360x640, 360x780, and 411x797 portrait keep lens chrome inside ViewfinderBottomDeck directly above shutter with zero ViewfinderOverlayBottomChrome',
      (tester) async {
        for (final viewport in const <Size>[
          _smallPhoneWindow,
          _compactPortraitPhone,
          _foldCoverPortraitPhone,
        ]) {
          await _pumpStudioApp(tester, viewport);
          expect(
            find.byType(ViewfinderOverlayBottomChrome),
            findsNothing,
            reason: 'Portrait $viewport must not render over-frame zoom pill',
          );
          expect(
            find.descendant(
              of: find.byType(ViewfinderBottomDeck),
              matching: find.byKey(_belowFrameChromeKey),
            ),
            findsOneWidget,
            reason:
                'Portrait $viewport must keep viewfinder_below_frame_chrome inside ViewfinderBottomDeck',
          );
          expect(find.byKey(_dofBadgeKey), findsNothing);
          final stockStripRect = tester.getRect(
            find.byKey(const Key('quick_film_stock_strip')),
          );
          final lensPillRect = tester.getRect(find.byKey(_lensPill50Key));
          final shutterRect = tester.getRect(
            find.byKey(const Key('shutter_release_button')),
          );
          expect(
            lensPillRect.top,
            greaterThanOrEqualTo(stockStripRect.bottom - _layoutTolerance),
            reason: '$viewport lens pills must sit below QuickFilmStockStrip',
          );
          expect(
            shutterRect.top,
            greaterThanOrEqualTo(
              lensPillRect.bottom +
                  LayoutConstants.zoomToShutterClearance -
                  _layoutTolerance,
            ),
            reason:
                '$viewport lens pills must sit cleanly above shutter release',
          );
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      'TelemetryHeaderButton active icon and labeled controls use borderless FilmicBrassTally with zero circle fill or Border.all',
      (tester) async {
        const iconBtnKey = Key('s71_4_telemetry_icon_btn');
        const labeledBtnKey = Key('s71_4_telemetry_labeled_btn');
        await vfAuditPumpInScaffold(
          tester,
          Row(
            children: <Widget>[
              TelemetryHeaderButton(
                pillKey: iconBtnKey,
                svgKind: ProToolVectorKind.zebra,
                label: '',
                isActive: true,
                activeColor: FilmicColors.silverHalidePrimary,
                onTap: () {},
              ),
              TelemetryHeaderButton(
                pillKey: labeledBtnKey,
                svgKind: ProToolVectorKind.selfTimer,
                label: '3s',
                isActive: true,
                activeColor: FilmicColors.silverHalidePrimary,
                onTap: () {},
              ),
            ],
          ),
        );
        for (final key in const <Key>[iconBtnKey, labeledBtnKey]) {
          final btnFinder = find.byKey(key);
          expect(
            find.descendant(
              of: btnFinder,
              matching: find.byKey(FilmicBrassTally.activeKey),
            ),
            findsOneWidget,
            reason: '$key must render active FilmicBrassTally',
          );
          expect(
            find.descendant(
              of: btnFinder,
              matching: find.byWidgetPredicate(
                (widget) =>
                    widget is Container &&
                    widget.decoration is BoxDecoration &&
                    ((widget.decoration! as BoxDecoration).border != null ||
                        (widget.decoration! as BoxDecoration).shape ==
                            BoxShape.circle),
              ),
            ),
            findsNothing,
            reason: '$key must have zero Border or circular BoxDecoration',
          );
        }
      },
    );
  });

  group('V1 tap-to-focus dead zone follows the chrome placement', () {
    Future<Offset?> tapNearImageBottom(
      WidgetTester tester,
      Size canvasSize,
    ) async {
      Offset? tapped;
      tester.view.physicalSize = _phoneWindow;
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });
      final placeholderBmp = Uint8List.fromList(<int>[_bmpSigB, _bmpSigM]);
      await vfAuditPumpInScaffold(
        tester,
        Align(
          alignment: Alignment.topLeft,
          child: SizedBox.fromSize(
            size: canvasSize,
            child: ViewfinderCanvas(
              gradedBmpBytes: placeholderBmp,
              ungradedBmpBytes: placeholderBmp,
              liveSurface: const SizedBox.expand(),
              frameWidth: _benchFrameWidth,
              frameHeight: _benchFrameHeight,
              gridMode: ViewfinderGridMode.none,
              splitCompareEnabled: false,
              splitCompareRatio: _splitRatio,
              falseColorEnabled: false,
              focusDistanceM: _focusDistanceM,
              focusSharpnessScore: 0.0,
              stockCode: _stockCode,
              onUpdateSplitRatio: (_) {},
              onSelectStop: (_) {},
              hudOverlayBuilder: (placement) => FocusExposureHudOverlay(
                hudState: const FocusExposureHudState(),
                previewBmpBytes: placeholderBmp,
                chromePlacement: placement,
                onTapFocusAndMeter: (point, _) => tapped = point,
                onDragEvThirdStops: (_) {},
                onLongPressAeAfLock: (_) {},
                onPinchScale: (_) {},
                onToggleLoupeMagnification: () {},
                onSnapHyperfocal: () {},
              ),
            ),
          ),
        ),
      );
      final frameRect = tester.getRect(find.byKey(_frameKey));
      // Left edge, inside the old 64dp dead zone and clear of the lens pills.
      await tester.tapAt(
        Offset(
          frameRect.left + _deadZoneProbeInset,
          frameRect.bottom - _deadZoneProbeInset,
        ),
      );
      await tester.pump();
      return tapped;
    }

    testWidgets('band mode: a tap in the bottom 64dp sets the focus point', (
      tester,
    ) async {
      final tapped = await tapNearImageBottom(tester, _bandCanvasSize);
      expect(find.byKey(_belowFrameChromeKey), findsOneWidget);
      expect(tapped, isNotNull);
      expect(tapped!.dy, greaterThan(_bottomFocusMinNormalizedY));
    });

    testWidgets('overlay fallback: a tap in the bottom 64dp is ignored', (
      tester,
    ) async {
      final tapped = await tapNearImageBottom(tester, _overlayCanvasSize);
      expect(find.byKey(_belowFrameChromeKey), findsNothing);
      expect(tapped, isNull);
    });
  });

  group('V2 bench scene chips', () {
    Future<void> pumpTools(WidgetTester tester, FilmicStudioState studioState) {
      return vfAuditPumpInScaffold(
        tester,
        ProToolsHudBar(
          studioState: studioState,
          peakingActive: false,
          showLiveScopes: false,
          onToggleZebra: () {},
          onToggleFocusPeaking: () {},
          onToggleLiveScopes: () {},
        ),
      );
    }

    testWidgets('never appear in the tools sheet (they live in Settings)', (
      tester,
    ) async {
      final container = createTestContainer();
      await selectCalibrationBench(container);
      final benchState = container.read(filmicStudioControllerProvider);
      final sceneChip = find.byKey(
        Key('scene_chip_${SyntheticScenePreset.values.first.name}'),
      );

      await pumpTools(tester, benchState);
      expect(sceneChip, findsNothing);
      expect(find.byKey(const Key('assist_toggle_bayer')), findsNothing);
      expect(find.byKey(const Key('assist_toggle_live_camera')), findsNothing);
    });
  });

  group('V3 single reticle', () {
    testWidgets('tap AF/AE point hides the centre rangefinder patch', (
      tester,
    ) async {
      await _pumpStudioApp(tester, _phoneWindow);
      expect(_gridPainter(tester).showRangefinderBrightlines, isTrue);
      expect(_gridPainter(tester).showCoupledRangefinderPatch, isTrue);

      await tester.tap(
        find.byKey(const Key('focus_exposure_hud_gesture_area')),
      );
      await tester.pump(_settlePump);

      expect(find.byKey(const Key('viewfinder_focus_reticle')), findsOneWidget);
      expect(_gridPainter(tester).showCoupledRangefinderPatch, isFalse);
    });
  });
}
