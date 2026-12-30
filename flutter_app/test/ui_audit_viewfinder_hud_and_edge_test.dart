import 'package:filmic/main.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/shutter_control_deck.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/video_recording_hud_bar.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_bottom_deck.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_rangefinder_top_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';
import 'ui_audit_viewfinder_test.dart' hide main;

const Size _phoneWindow = Size(430, 932);
const Size _smallPhoneWindow = Size(360, 640);
const Size _compactPortraitPhone = Size(360, 780);
const Size _foldCoverPortraitPhone = Size(411, 797);
const Duration _settlePump = Duration(milliseconds: 50);
const double _layoutTolerance = 1.0;
const EdgeInsets _phonePortraitCutoutInsets = EdgeInsets.only(
  top: 49.0,
  bottom: 24.0,
);
const EdgeInsets _landscapeCutoutInsets = EdgeInsets.only(
  left: 49.0,
  top: 24.0,
  right: 20.0,
  bottom: 24.0,
);
const String _logProfile = 'ACEScct';
const Duration _recordingElapsed = Duration(seconds: 12);
const int _droppedFrames = 2;
const int _tallVerticalFrameWidth = 540;
const int _tallVerticalFrameHeight = 960;
const Key _frameKey = Key('viewfinder_aspect_ratio_frame');

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('V4 video HUD row', () {
    testWidgets('shows REC timer, merged LOG chip, FLAT and DROP only', (
      tester,
    ) async {
      final container = createTestContainer();
      final controller = container.read(filmicStudioControllerProvider.notifier)
        ..setCaptureMode(CaptureMode.video)
        ..setLogRecordingCapability(
          available: true,
          logSourceLabel: _logProfile,
        )
        ..toggleLogRecording();
      final state = container
          .read(filmicStudioControllerProvider)
          .copyWith(
            recordingState: const RecordingActive(
              elapsed: _recordingElapsed,
              droppedFrames: _droppedFrames,
            ),
          );

      await vfAuditPumpInScaffold(
        tester,
        VideoRecordingHudBar(studioState: state, controller: controller),
      );

      expect(
        find.byKey(const Key('video_hud_mode_toggle_button')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('video_stop_recording_button')),
        findsNothing,
      );
      expect(find.text('VIDEO'), findsNothing);
      expect(find.text('STOP'), findsNothing);
      expect(find.text('10-BIT LOG'), findsNothing);
      expect(
        find.text(
          '${StringConstants.videoHudLogLabel}'
          '${StringConstants.readoutSeparator}$_logProfile',
        ),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('toggle_log_flat_view_button')),
        findsOneWidget,
      );
      expect(find.text('00:12'), findsOneWidget);
      expect(
        find.text('${StringConstants.videoHudRecPrefix}00:12'),
        findsNothing,
      );
      expect(find.text('AUTO'), findsNothing);
      expect(find.textContaining('dB'), findsNothing);
      expect(find.text('DROP $_droppedFrames'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byType(VideoRecordingHudBar),
          matching: find.byWidgetPredicate(
            (w) =>
                w is Container &&
                w.decoration is BoxDecoration &&
                (w.decoration! as BoxDecoration).border != null,
          ),
        ),
        findsNothing,
      );
    });

    testWidgets('bar is hidden in idle video mode without log support', (
      tester,
    ) async {
      final container = createTestContainer();
      container.read(filmicStudioControllerProvider.notifier)
        ..setCaptureMode(CaptureMode.video)
        ..setLogRecordingCapability(available: false);
      expect(
        VideoRecordingHudBar.hasContent(
          container.read(filmicStudioControllerProvider),
        ),
        isFalse,
      );
    });

    testWidgets(
      '360x640 recording: FLAT hit area is at least 44dp and LOG shows as a badge',
      (tester) async {
        final scope = await vfAuditPumpStudioApp(tester, _smallPhoneWindow);
        scope.read(filmicStudioControllerProvider.notifier)
          ..setCaptureMode(CaptureMode.video)
          ..setLogRecordingCapability(
            available: true,
            logSourceLabel: _logProfile,
          )
          ..toggleLogRecording();
        await tester.pump();
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump(_settlePump);
        expect(
          scope.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingActive>(),
        );

        expect(
          find.byKey(const Key('viewfinder_log_monitoring_badge')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('toggle_log_recording_button')),
          findsNothing,
        );

        const flatKey = Key('toggle_log_flat_view_button');
        final hitArea = tester.getRect(find.byKey(flatKey));
        expect(
          hitArea.width,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          reason: '$flatKey width',
        );
        expect(
          hitArea.height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          reason: '$flatKey height',
        );
        expect(
          (Offset.zero & _smallPhoneWindow).contains(hitArea.center),
          isTrue,
          reason: '$flatKey on screen',
        );
        expect(tester.takeException(), isNull);

        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump(_settlePump);
      },
    );

    testWidgets(
      'hidden quick record ignores taps in idle Video mode, switches to Take Photo while recording, and Photo quick video stops from both',
      (tester) async {
        final scope = await vfAuditPumpStudioApp(tester, _phoneWindow);
        final controller = scope.read(filmicStudioControllerProvider.notifier)
          ..setCaptureMode(CaptureMode.video);
        await tester.pump();
        const shutterKey = Key('shutter_release_button');
        const quickKey = Key('quick_video_record_button');
        RecordingState recState() =>
            scope.read(filmicStudioControllerProvider).recordingState;

        await tester.tap(find.byKey(quickKey), warnIfMissed: false);
        await tester.pump();
        expect(recState(), isA<RecordingIdle>());

        await tester.tap(find.byKey(shutterKey));
        await tester.pump();
        expect(recState(), isA<RecordingActive>());
        expect(
          find.byKey(const Key('video_rec_elapsed_badge')),
          findsOneWidget,
        );
        expect(find.byKey(quickKey), findsNothing);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.stillSnapshotWhileRecordingButton),
        );
        await tester.pump();
        await tester.pump(
          const Duration(
            milliseconds: LayoutConstants.shutterSnapDurationMs * 2,
          ),
        );
        expect(recState(), isA<RecordingActive>());
        expect(
          scope.read(filmicStudioControllerProvider).capturedRoll.length,
          1,
        );
        await tester.tap(find.byKey(shutterKey));
        await tester.pump();
        expect(recState(), isA<RecordingSaved>());

        controller.setCaptureMode(CaptureMode.photo);
        await tester.pump();
        await tester.tap(find.byKey(quickKey));
        await tester.pump();
        expect(recState(), isA<RecordingActive>());
        expect(
          find.byKey(const Key('video_rec_elapsed_badge')),
          findsOneWidget,
        );
        await tester.tap(find.byKey(quickKey));
        await tester.pump();
        expect(recState(), isA<RecordingSaved>());
      },
    );
  });

  group('S71.5 True Edge-to-Edge Camera Display', () {
    testWidgets(
      'portrait phone viewports with 49dp top cutout & 24dp gesture pill fill 0..height, extend bottom deck to bottom edge, lift shutter above pill, shift 3:4 frame below cutout, and preserve SafeArea for Settings',
      (tester) async {
        for (final viewport in const <Size>[
          _phoneWindow,
          _foldCoverPortraitPhone,
        ]) {
          final scope = await vfAuditPumpStudioApp(
            tester,
            viewport,
            mediaPadding: _phonePortraitCutoutInsets,
          );
          await tester.pumpAndSettle();

          final overlayRegionFinder = find.ancestor(
            of: find.byType(Scaffold),
            matching: find.byType(AnnotatedRegion<SystemUiOverlayStyle>),
          );
          expect(overlayRegionFinder, findsOneWidget);
          final overlayStyle = tester
              .widget<AnnotatedRegion<SystemUiOverlayStyle>>(
                overlayRegionFinder,
              )
              .value;
          expect(
            overlayStyle.systemNavigationBarColor,
            equals(Colors.transparent),
          );
          expect(overlayStyle.statusBarColor, equals(Colors.transparent));
          expect(overlayStyle.systemNavigationBarContrastEnforced, isFalse);
          expect(
            SystemChrome.latestStyle?.systemNavigationBarColor,
            equals(Colors.transparent),
          );

          final workspaceRect = tester.getRect(
            find.byType(ViewfinderWorkspace),
          );
          expect(workspaceRect.top, closeTo(0.0, _layoutTolerance));
          expect(
            workspaceRect.bottom,
            closeTo(viewport.height, _layoutTolerance),
            reason: 'ViewfinderWorkspace must fill full viewport on $viewport',
          );

          final bottomDeckRect = tester.getRect(
            find.byType(ViewfinderBottomDeck),
          );
          expect(
            bottomDeckRect.bottom,
            closeTo(viewport.height, _layoutTolerance),
            reason:
                'ViewfinderBottomDeck must extend edge-to-edge behind gesture pill on $viewport',
          );

          final shutterDeckRect = tester.getRect(
            find.byType(ShutterControlDeck),
          );
          expect(
            shutterDeckRect.bottom,
            lessThanOrEqualTo(
              viewport.height -
                  _phonePortraitCutoutInsets.bottom +
                  _layoutTolerance,
            ),
            reason:
                'ShutterControlDeck must sit >= 24dp above viewport bottom on $viewport',
          );

          final frameRect = tester.getRect(find.byKey(_frameKey));
          expect(
            frameRect.top,
            greaterThanOrEqualTo(
              _phonePortraitCutoutInsets.top - _layoutTolerance,
            ),
            reason:
                '3:4 frame must start at or below 49dp top cutout on $viewport',
          );
          expect(
            frameRect.bottom,
            lessThanOrEqualTo(viewport.height + _layoutTolerance),
          );

          final topPlateFinder = find.byType(ViewfinderRangefinderTopPlateBand);
          if (topPlateFinder.evaluate().isNotEmpty) {
            expect(
              tester.getRect(topPlateFinder).top,
              greaterThanOrEqualTo(
                _phonePortraitCutoutInsets.top - _layoutTolerance,
              ),
            );
          }

          scope
              .read(filmicStudioControllerProvider.notifier)
              .selectWorkspace(WorkspaceTab.diagnostics);
          await tester.pumpAndSettle();
          final settingsRect = tester.getRect(
            find.byType(DiagnosticsWorkspace),
          );
          expect(
            settingsRect.top,
            greaterThanOrEqualTo(
              _phonePortraitCutoutInsets.top - _layoutTolerance,
            ),
          );
          expect(
            settingsRect.bottom,
            lessThanOrEqualTo(
              viewport.height -
                  _phonePortraitCutoutInsets.bottom +
                  _layoutTolerance,
            ),
          );
          expect(tester.takeException(), isNull);
        }
      },
    );

    testWidgets(
      'landscape side-dock viewfinder clears left/top/right/bottom display cutouts while staying full-bleed',
      (tester) async {
        final viewport = Size(_phoneWindow.height, _phoneWindow.width);
        await vfAuditPumpStudioApp(
          tester,
          viewport,
          mediaPadding: _landscapeCutoutInsets,
        );
        await tester.pumpAndSettle();

        final workspaceRect = tester.getRect(find.byType(ViewfinderWorkspace));
        expect(workspaceRect.top, closeTo(0.0, _layoutTolerance));
        expect(
          workspaceRect.bottom,
          closeTo(viewport.height, _layoutTolerance),
        );

        final shutterRect = tester.getRect(find.byType(ShutterControlDeck));
        expect(
          shutterRect.right,
          lessThanOrEqualTo(
            viewport.width - _landscapeCutoutInsets.right + _layoutTolerance,
          ),
        );

        final telemetryRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletControlDeck),
        );
        expect(
          telemetryRect.bottom,
          lessThanOrEqualTo(
            viewport.height - _landscapeCutoutInsets.bottom + _layoutTolerance,
          ),
        );
        expect(
          telemetryRect.left,
          greaterThanOrEqualTo(_landscapeCutoutInsets.left - _layoutTolerance),
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'tall 9:16 portrait frame bleeds full-screen to y=0 while top HUD overlays and VideoRecordingHudBar clear the 49dp top cutout',
      (tester) async {
        tester.view.physicalSize = _phoneWindow;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..setCaptureMode(CaptureMode.video)
              ..toggleSplitCompare();
        final baseState = container.read(filmicStudioControllerProvider);
        final baseFrame = baseState.liveFrame!;
        final tallFrame = LiveViewfinderFrame(
          width: _tallVerticalFrameWidth,
          height: _tallVerticalFrameHeight,
          gradedBmpBytes: baseFrame.gradedBmpBytes,
          ungradedBmpBytes: baseFrame.ungradedBmpBytes,
          scopes: baseFrame.scopes,
          executionBackend: baseFrame.executionBackend,
          processingTimeMs: baseFrame.processingTimeMs,
        );
        final recordingState = baseState.copyWith(
          liveFrame: tallFrame,
          recordingState: const RecordingActive(
            elapsed: _recordingElapsed,
            droppedFrames: 0,
          ),
        );
        final boxKey = GlobalKey();
        await vfAuditPumpInScaffold(
          tester,
          SizedBox.fromSize(
            size: _phoneWindow,
            child: ViewfinderWorkspaceBuilders.buildOverlayStackLayout(
              constraints: BoxConstraints.tight(_phoneWindow),
              studioState: recordingState,
              controller: controller,
              liveFrame: tallFrame,
              isLandscape: false,
              showLiveScopes: false,
              showToolsBar: false,
              showManualDials: false,
              fullWidthFrameHeight:
                  _phoneWindow.width /
                  (_tallVerticalFrameWidth / _tallVerticalFrameHeight),
              canOverlayFilmStrip: false,
              shutterBarHeight: LayoutConstants.bottomDeckHeight,
              restingControlsHeight:
                  LayoutConstants.portraitStageRestingDeckHeight,
              canPlaceLensChromeInDeck: true,
              forceOverFrameChrome: false,
              topSafeInset: _phonePortraitCutoutInsets.top,
              bottomSafeInset: _phonePortraitCutoutInsets.bottom,
              viewfinderBuilder: (overlayInset, overlaySafeInsets) =>
                  ViewfinderWorkspaceBuilders.buildExpandedViewfinder(
                    studioState: recordingState,
                    controller: controller,
                    liveFrame: tallFrame,
                    viewfinderBoxKey: boxKey,
                    showManualDials: false,
                    showMiniHistogram: false,
                    showLiveScopes: false,
                    stockBannerLabel: null,
                    dofBadge: null,
                    externalBelowFrameChrome: true,
                    overlayBottomInset: overlayInset,
                    overlaySafeInsets: overlaySafeInsets,
                  ),
              bottomDeckBuilder: (_, _) => const SizedBox.shrink(),
            ),
          ),
        );
        await tester.pump(_settlePump);

        final frameRect = tester.getRect(find.byKey(_frameKey));
        expect(frameRect.top, closeTo(0.0, _layoutTolerance));

        final videoHudRect = tester.getRect(find.byType(VideoRecordingHudBar));
        expect(
          videoHudRect.top,
          greaterThanOrEqualTo(
            _phonePortraitCutoutInsets.top - _layoutTolerance,
          ),
        );

        final curtainPills = find.byType(ViewfinderCurtainPill);
        expect(curtainPills, findsNWidgets(2));
        for (final element in curtainPills.evaluate()) {
          final box = element.renderObject! as RenderBox;
          final rect = box.localToGlobal(Offset.zero) & box.size;
          expect(
            rect.top,
            greaterThanOrEqualTo(
              _phonePortraitCutoutInsets.top - _layoutTolerance,
            ),
          );
        }
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'S71.6A compact resting portrait deck clears 3:4 frame & brightlines on 411x797 and 360x780 with safe insets while preserving exact full heights on 430x932',
      (tester) async {
        const foldInsets = EdgeInsets.only(top: 51.0, bottom: 24.0);
        for (final viewport in const <Size>[
          _foldCoverPortraitPhone,
          _compactPortraitPhone,
        ]) {
          await vfAuditPumpStudioApp(
            tester,
            viewport,
            mediaPadding: foldInsets,
          );
          expect(tester.takeException(), isNull);
          final frameRect = tester.getRect(find.byKey(_frameKey));
          final topPlateRect = tester.getRect(find.byType(TopTelemetryPlate));
          final deck = tester.widget<ViewfinderBottomDeck>(
            find.byType(ViewfinderBottomDeck),
          );
          expect(
            topPlateRect.top,
            greaterThanOrEqualTo(
              frameRect.bottom - LayoutConstants.deckStageOverlapEpsilon,
            ),
            reason:
                '$viewport resting deck must clear 3:4 frame & corner brightlines',
          );
          expect(
            deck.isFloatingOverlay,
            isFalse,
            reason: '$viewport resting deck must stay solid obsidian body',
          );
        }

        await vfAuditPumpStudioApp(
          tester,
          _foldCoverPortraitPhone,
          mediaPadding: foldInsets,
        );
        final restingFrame = tester.getRect(find.byKey(_frameKey));
        await tester.tap(find.byKey(vfAuditToggleDialsPillKey));
        await tester.pump(_settlePump);
        expect(tester.takeException(), isNull);
        expect(tester.getRect(find.byKey(_frameKey)), equals(restingFrame));
        expect(
          tester
              .widget<ViewfinderBottomDeck>(find.byType(ViewfinderBottomDeck))
              .isFloatingOverlay,
          isTrue,
        );

        await vfAuditPumpStudioApp(
          tester,
          _phoneWindow,
          mediaPadding: _phonePortraitCutoutInsets,
        );
        expect(tester.takeException(), isNull);
        final fullDeck = tester.widget<ViewfinderBottomDeck>(
          find.byType(ViewfinderBottomDeck),
        );
        expect(fullDeck.isFloatingOverlay, isFalse);
        expect(
          tester.getSize(find.byType(TopTelemetryPlate)).height,
          closeTo(LayoutConstants.topTelemetryPlateHeight, _layoutTolerance),
        );
        expect(
          tester
              .getSize(find.byKey(const Key('quick_film_stock_strip')))
              .height,
          closeTo(LayoutConstants.filmStockStripHeight, _layoutTolerance),
        );
        expect(
          tester.getSize(find.byType(ShutterControlDeck)).height,
          closeTo(LayoutConstants.bottomDeckHeight, _layoutTolerance),
        );
        expect(
          tester
              .getSize(find.byKey(const Key('shutter_release_button')))
              .height,
          closeTo(LayoutConstants.shutterButtonOuterDiameter, _layoutTolerance),
        );
      },
    );
  });
}
