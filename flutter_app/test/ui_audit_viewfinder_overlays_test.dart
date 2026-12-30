import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneWindow = Size(430, 932);
const Size _smallPhoneWindow = Size(360, 640);
const Duration _settlePump = Duration(milliseconds: 50);
const double _layoutTolerance = 1.0;
const String _stockCode = 'P400';
const Key _frameKey = Key('viewfinder_aspect_ratio_frame');
const Key _toggleDialsPillKey = Key('toggle_manual_dials_button');
const double _minTouchTargetDp = 44.0;
const double _svgIconSize = 20.0;
const double _svgCacheSide = 18.0;
const double _testAnamorphicWidth = 400.0;
const double _testAnamorphicHeight = 300.0;
const double _testAnamorphicFactor = 1.5;
const double _aspectTolerance = 1e-4;
const double _fullSensorPortraitAspect = 0.75;
const double _idleBiasEv = 0.7;
const double _nearLimitM = 0.30;
const double _hyperfocalDistanceM = 21.16;
const int _rollCapacityExp24 = 24;

Future<ProviderContainer> _pumpStudioApp(
  WidgetTester tester,
  Size window,
) async {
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
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settlePump);
  return container;
}

Future<void> _pumpInScaffold(WidgetTester tester, Widget child) {
  return tester.pumpWidget(MaterialApp(home: Scaffold(body: child)));
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('V9 decluttered HUD, desqueeze aspect, and drive cycling', () {
    testWidgets(
      'EV bias pill is hidden when idle at 0.0 EV without reticle and shown when non-zero',
      (tester) async {
        await _pumpInScaffold(
          tester,
          FocusExposureHudOverlay(
            hudState: const FocusExposureHudState(),
            previewBmpBytes: Uint8List(0),
            onTapFocusAndMeter: (_, _) {},
            onDragEvThirdStops: (_) {},
            onLongPressAeAfLock: (_) {},
            onPinchScale: (_) {},
            onToggleLoupeMagnification: () {},
            onSnapHyperfocal: () {},
          ),
        );
        expect(find.byKey(const Key('viewfinder_ev_bias_label')), findsNothing);

        await _pumpInScaffold(
          tester,
          FocusExposureHudOverlay(
            hudState: const FocusExposureHudState(exposureBiasEv: _idleBiasEv),
            previewBmpBytes: Uint8List(0),
            onTapFocusAndMeter: (_, _) {},
            onDragEvThirdStops: (_) {},
            onLongPressAeAfLock: (_) {},
            onPinchScale: (_) {},
            onToggleLoupeMagnification: () {},
            onSnapHyperfocal: () {},
          ),
        );
        expect(
          find.byKey(const Key('viewfinder_ev_bias_label')),
          findsOneWidget,
        );
        expect(find.text('+0.7 EV'), findsOneWidget);
      },
    );

    test(
      'ViewfinderGridPainter.shouldRepaint returns false for identical state',
      () {
        const base = ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.ruleOfThirds,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: 1.0,
          focusDistanceM: 1.5,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
        );
        const updated = ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.ruleOfThirds,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: 1.0,
          focusDistanceM: 1.5,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
        );
        expect(updated.shouldRepaint(base), isFalse);

        const insetUpdated = ViewfinderGridPainter(
          gridMode: ViewfinderGridMode.ruleOfThirds,
          framingViewMode: FramingViewMode.cropView,
          cropFactor: 1.0,
          focusDistanceM: 1.5,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          visibleSafeInsets: EdgeInsets.only(top: 51.0),
        );
        expect(insetUpdated.shouldRepaint(base), isTrue);
      },
    );

    test(
      'ViewfinderCanvas.effectiveFrameAspectRatio scales by desqueezeFactor',
      () {
        final canvas = ViewfinderCanvas(
          gradedBmpBytes: Uint8List(0),
          ungradedBmpBytes: Uint8List(0),
          frameWidth: _testAnamorphicWidth.toInt(),
          frameHeight: _testAnamorphicHeight.toInt(),
          gridMode: ViewfinderGridMode.none,
          splitCompareEnabled: false,
          splitCompareRatio: 0.5,
          falseColorEnabled: false,
          focusDistanceM: 1.5,
          focusSharpnessScore: 0.0,
          stockCode: _stockCode,
          desqueezeFactor: AnamorphicDesqueezeFactor.desqueeze1_50x,
          onUpdateSplitRatio: (_) {},
        );
        expect(
          canvas.effectiveFrameAspectRatio,
          closeTo(
            (_testAnamorphicWidth / _testAnamorphicHeight) *
                _testAnamorphicFactor,
            _aspectTolerance,
          ),
        );
      },
    );

    testWidgets(
      'capture_mode_toggle_button opens format/drive menu in single-photo mode and returns to photo from special modes in 1 tap',
      (tester) async {
        final scope = await _pumpStudioApp(tester, _phoneWindow);
        final modeToggle = find.byKey(const Key('capture_mode_toggle_button'));
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );
        expect(modeToggle, findsNothing);

        // Open ••• ProToolsHudBar to reveal capture_mode_toggle_button.
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump(_settlePump);
        expect(modeToggle, findsOneWidget);

        // Tapping in single-photo mode opens the inline CaptureFormatSheet without mutating captureMode.
        await tester.tap(modeToggle);
        await tester.pump(_settlePump);
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );
        expect(find.byKey(const Key('capture_format_sheet')), findsOneWidget);
        expect(find.byKey(const Key('format_menu_jpeg_dng')), findsOneWidget);
        expect(
          find.byKey(const Key('format_menu_mode_stack4x')),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const Key('format_menu_mode_stack4x')));
        await tester.pump();
        await tester.pump(_settlePump);
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.burstStack4x),
        );
        // Selecting a capture mode closes the format sheet straight back to shooting.
        expect(find.byKey(const Key('capture_format_sheet')), findsNothing);

        // Reopen ••• tools sheet; one tap on the active special-mode tile returns directly to JPEG + DNG.
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump(_settlePump);
        await tester.tap(modeToggle);
        await tester.pump(_settlePump);
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.photo),
        );

        // In Video mode, tapping capture_mode_toggle_button opens CaptureFormatSheet directly.
        scope
            .read(filmicStudioControllerProvider.notifier)
            .setCaptureMode(CaptureMode.video);
        await tester.pump(_settlePump);
        await tester.tap(modeToggle);
        await tester.pump(_settlePump);
        expect(
          scope.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.video),
        );
        expect(find.byKey(const Key('capture_format_sheet')), findsOneWidget);
      },
    );

    testWidgets(
      'ProToolsHudBar omits duplicate flip camera, drive, aspect, and matte opacity chips',
      (tester) async {
        final scope = await _pumpStudioApp(tester, _phoneWindow);
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump(_settlePump);

        expect(find.byKey(const Key('flip_camera_lens_button')), findsNothing);
        expect(find.byKey(const Key('assist_cycle_drive_mode')), findsNothing);
        expect(
          find.byKey(const Key('cycle_framing_aspect_button')),
          findsNothing,
        );
        expect(
          find.byKey(const Key('cycle_framing_opacity_button')),
          findsNothing,
        );

        scope
            .read(filmicStudioControllerProvider.notifier)
            .cycleFramingAspectRatio();
        await tester.pump(_settlePump);
        expect(
          find.byKey(const Key('cycle_framing_opacity_button')),
          findsNothing,
        );
      },
    );

    testWidgets('ScopesHudPanel invokes onClose when Off pill is tapped', (
      tester,
    ) async {
      final scope = await _pumpStudioApp(tester, _phoneWindow);
      final scopes = scope
          .read(filmicStudioControllerProvider)
          .liveFrame!
          .scopes;
      var closed = false;
      await _pumpInScaffold(
        tester,
        ScopesHudPanel(
          scopes: scopes,
          displayMode: ScopeDisplayMode.dualScopes,
          onSelectDisplayMode: (_) {},
          onCalibrateOneShotAwb: null,
          onClose: () => closed = true,
        ),
      );
      await tester.tap(
        find.byKey(Key('scope_mode_pill_${ScopeDisplayMode.minimalHud.name}')),
      );
      await tester.pump();
      expect(closed, isTrue);
    });

    testWidgets(
      'Edge-to-edge full sensor & 1:1 Square mode + bottom selfie/Lab vector icons',
      (tester) async {
        final scope = await _pumpStudioApp(tester, _smallPhoneWindow);

        final fullSensorRect = tester.getRect(find.byKey(_frameKey));
        expect(fullSensorRect.left, closeTo(0.0, _layoutTolerance));
        expect(
          fullSensorRect.width,
          closeTo(_smallPhoneWindow.width, _layoutTolerance),
        );
        expect(
          fullSensorRect.height,
          closeTo(
            _smallPhoneWindow.width / _fullSensorPortraitAspect,
            _layoutTolerance,
          ),
        );

        final flipBtn = find.byKey(const Key('top_flip_camera_button'));
        expect(
          find.descendant(
            of: find.byType(ShutterControlDeck),
            matching: flipBtn,
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: flipBtn,
            matching: find.byType(CameraFlipVectorIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(of: flipBtn, matching: find.byType(Text)),
          findsNothing,
        );

        final labBtn = find.byKey(const Key('workspace_nav_filmLab'));
        expect(
          find.descendant(
            of: find.byType(ShutterControlDeck),
            matching: labBtn,
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(of: labBtn, matching: find.byType(FilmLabVectorIcon)),
          findsOneWidget,
        );
        expect(
          find.descendant(of: labBtn, matching: find.byType(Text)),
          findsNothing,
        );

        final aspectBtn = find.byKey(const Key('top_aspect_selector_button'));
        expect(aspectBtn, findsOneWidget);
        await tester.tap(aspectBtn);
        await tester.pump(_settlePump);
        await tester.tap(find.byKey(const Key('top_aspect_option_ratio1x1')));
        await tester.pump(_settlePump);

        final squareRect = tester.getRect(find.byKey(_frameKey));
        expect(
          squareRect.width,
          closeTo(_smallPhoneWindow.width, _layoutTolerance),
        );
        expect(
          squareRect.height,
          closeTo(
            _smallPhoneWindow.width / _fullSensorPortraitAspect,
            _layoutTolerance,
          ),
        );

        await tester.runAsync(() async {
          await scope
              .read(filmicStudioControllerProvider.notifier)
              .triggerShutterCapture();
        });
        await tester.pump(_settlePump);

        final capture = scope
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(capture.summary.width, equals(capture.summary.height));
        expect(capture.rawMetadata, isNotNull);
        expect(
          capture.rawMetadata!.width,
          isNot(equals(capture.rawMetadata!.height)),
        );
      },
    );

    test(
      'FilmicSvgPathSpecs.parseToScaledPath caches parsed and scaled Paths',
      () {
        const size = Size(_svgCacheSide, _svgCacheSide);
        final first = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicSvgPathSpecs.backChevronPath,
          size,
        );
        final second = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicSvgPathSpecs.backChevronPath,
          size,
        );
        expect(identical(first, second), isTrue);
      },
    );

    testWidgets(
      'ProToolChipVectorIcon, ViewfinderPlateVectorIcon, DialParameterIconKind, DepthOfFieldZoneVectorIcon, and StepDeltaVectorIcon paint all variants cleanly',
      (tester) async {
        for (final (label, expected) in const <(String, DialParameterIconKind)>[
          ('SS', DialParameterIconKind.shutter),
          ('ISO', DialParameterIconKind.iso),
          ('MF', DialParameterIconKind.focus),
          ('Sensitivity', DialParameterIconKind.peakingSensitivity),
          ('EV', DialParameterIconKind.exposure),
          ('Cont', DialParameterIconKind.contrast),
          ('Shadows', DialParameterIconKind.shadow),
          ('WB', DialParameterIconKind.droplet),
          ('Tint', DialParameterIconKind.droplet),
          ('Temp', DialParameterIconKind.temperature),
          ('Warmth', DialParameterIconKind.temperature),
          ('Saturation', DialParameterIconKind.saturation),
          ('Luminance', DialParameterIconKind.exposure),
          ('Color', DialParameterIconKind.chromaDenoise),
          ('Grain', DialParameterIconKind.grain),
          ('Vign', DialParameterIconKind.vignette),
          ('Halo', DialParameterIconKind.halation),
          ('Clarity', DialParameterIconKind.clarity),
          ('Custom', DialParameterIconKind.scurve),
        ]) {
          expect(DialParameterIconKind.fromLabel(label), equals(expected));
        }
        expect(
          const DepthOfFieldZone(
            nearLimitM: _nearLimitM,
            farLimitM: _nearLimitM,
            hyperfocalDistanceM: _hyperfocalDistanceM,
          ).summaryLabel,
          equals('0.30 m'),
        );

        await _pumpInScaffold(
          tester,
          Wrap(
            children: <Widget>[
              for (final kind in ProToolVectorKind.values)
                ProToolChipVectorIcon(kind: kind),
              for (final plateKind in ViewfinderPlateKind.values)
                ViewfinderPlateVectorIcon(
                  kind: plateKind,
                  size: _svgIconSize,
                  color: FilmicColors.silverHalidePrimary,
                ),
              for (final dialKind in DialParameterIconKind.values)
                DialParameterVectorIcon(
                  label: dialKind.name,
                  kind: dialKind,
                  color: FilmicColors.silverHalidePrimary,
                ),
              const DepthOfFieldZoneVectorIcon(),
              const StepDeltaVectorIcon(isIncrement: false),
              const StepDeltaVectorIcon(isIncrement: true),
            ],
          ),
        );
        expect(
          find.byType(ProToolChipVectorIcon),
          findsNWidgets(ProToolVectorKind.values.length),
        );
        expect(
          find.byType(ViewfinderPlateVectorIcon),
          findsNWidgets(ViewfinderPlateKind.values.length),
        );
        expect(
          find.byType(DialParameterVectorIcon),
          findsNWidgets(DialParameterIconKind.values.length),
        );
        expect(find.byType(DepthOfFieldZoneVectorIcon), findsOneWidget);
        expect(find.byType(StepDeltaVectorIcon), findsNWidgets(2));
      },
    );

    testWidgets(
      'RollThumbnailButton and ShutterControlDeck enforce unscaled >= 44x44dp touch targets without FittedBox on narrow 360dp screens',
      (tester) async {
        final scope = await _pumpStudioApp(tester, _smallPhoneWindow);
        final controller = scope.read(filmicStudioControllerProvider.notifier);

        await controller.triggerShutterCapture();
        await tester.pumpAndSettle();

        // Digital shooting hides the confusing '31' countdown badge completely.
        expect(find.byKey(const Key('exp_counter_mode_toggle')), findsNothing);

        for (final btnKey in const <Key>[
          Key('workspace_nav_darkroom'),
          _toggleDialsPillKey,
        ]) {
          final btn = find.byKey(btnKey);
          expect(btn, findsOneWidget);
          expect(
            find.ancestor(of: btn, matching: find.byType(FittedBox)),
            findsNothing,
          );
          final size = tester.getSize(btn);
          expect(size.width, greaterThanOrEqualTo(_minTouchTargetDp));
          expect(size.height, greaterThanOrEqualTo(_minTouchTargetDp));
        }

        await controller.loadFilmRoll(
          capacity: FilmRollCapacity.exp24,
          noPeeking: true,
        );
        await tester.runAsync(() async {
          for (int i = 0; i < _rollCapacityExp24; i++) {
            await controller.triggerShutterCapture();
          }
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        final rewindBtn = find.byKey(const Key('rewind_film_roll_button'));
        expect(rewindBtn, findsOneWidget);
        expect(
          find.ancestor(of: rewindBtn, matching: find.byType(FittedBox)),
          findsNothing,
        );
        final rewindSize = tester.getSize(rewindBtn);
        expect(rewindSize.width, greaterThanOrEqualTo(_minTouchTargetDp));
        expect(rewindSize.height, greaterThanOrEqualTo(_minTouchTargetDp));
      },
    );
  });
}
