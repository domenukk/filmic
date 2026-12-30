import 'dart:async';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'darkroom_gestures_test.dart' hide main;
import 'test_support.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Darkroom Panels, Zoom HUD, History Stack & Android Lifecycle Resume', () {
    testWidgets(
      'Darkroom collapsible panels (Roll Controls, Info Sheet, Composite Bar) animate smoothly via AnimatedSwitcher',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        await tester.pumpAndSettle();

        Future<void> verifyAnimatedToggle({
          required Key buttonKey,
          required Key panelKey,
          bool viaMoreMenu = false,
        }) async {
          Future<void> openMenuIfNeeded() async {
            if (viaMoreMenu) {
              await tester.tap(find.byKey(const Key('darkroom_more_button')));
              await tester.pumpAndSettle();
            }
          }

          expect(
            tester.getSize(find.byKey(panelKey)).height,
            closeTo(0.0, 0.1),
          );

          await openMenuIfNeeded();
          await tester.tap(find.byKey(buttonKey));
          await tester.pump();
          if (viaMoreMenu) {
            // MenuItemButton runs onPressed in a post-frame callback.
            await tester.pump();
          }
          await tester.pump(const Duration(milliseconds: 16));
          final midExpandHeight = tester.getSize(find.byKey(panelKey)).height;
          expect(midExpandHeight, greaterThan(0.5));
          final fadeFinder = find.descendant(
            of: find.byKey(panelKey),
            matching: find.byType(FadeTransition),
          );
          expect(fadeFinder, findsWidgets);
          final midExpandOpacity = tester
              .widget<FadeTransition>(fadeFinder.first)
              .opacity
              .value;
          expect(midExpandOpacity, greaterThan(0.05));
          expect(midExpandOpacity, lessThan(0.99));

          await tester.pumpAndSettle();
          final fullHeight = tester.getSize(find.byKey(panelKey)).height;
          expect(fullHeight, greaterThanOrEqualTo(midExpandHeight));
          expect(
            tester.widget<FadeTransition>(fadeFinder.first).opacity.value,
            closeTo(1.0, 0.01),
          );

          await openMenuIfNeeded();
          await tester.tap(find.byKey(buttonKey));
          await tester.pump();
          if (viaMoreMenu) {
            // MenuItemButton runs onPressed in a post-frame callback.
            await tester.pump();
          }
          await tester.pump(const Duration(milliseconds: 16));
          final midCollapseHeight = tester.getSize(find.byKey(panelKey)).height;
          expect(midCollapseHeight, lessThanOrEqualTo(fullHeight));
          expect(midCollapseHeight, greaterThan(0.5));
          final midCollapseOpacity = tester
              .widget<FadeTransition>(fadeFinder.first)
              .opacity
              .value;
          expect(midCollapseOpacity, lessThan(0.99));

          await tester.pumpAndSettle();
          expect(
            tester.getSize(find.byKey(panelKey)).height,
            closeTo(0.0, 0.1),
          );
        }

        await verifyAnimatedToggle(
          buttonKey: const Key('darkroom_toggle_photo_frame_button'),
          panelKey: const Key('darkroom_photo_frame_animated_panel'),
          viaMoreMenu: true,
        );
        await verifyAnimatedToggle(
          buttonKey: const Key('darkroom_toggle_info_button'),
          panelKey: const Key('darkroom_info_sheet_animated_panel'),
        );
        await tester.runAsync(controller.triggerShutterCapture);
        await tester.pumpAndSettle();
        await verifyAnimatedToggle(
          buttonKey: const Key('darkroom_toggle_composite_button'),
          panelKey: const Key('darkroom_composite_animated_panel'),
          viaMoreMenu: true,
        );
      },
    );

    testWidgets(
      'Darkroom viewer renders roll boundary hints on overscroll, zoom HUD minimap pill, and zoomed pan border rails',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await pumpInDarkroomTestScope(
          tester,
          container,
          const DarkroomWorkspace(),
        );
        expect(
          find.byKey(FilmRollContactSheet.leftBorderHintKey),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmRollContactSheet.rightBorderHintKey),
          findsOneWidget,
        );

        final viewerFinder = find.byType(InteractiveViewer);
        // 1. Pulling right at the first item shows the FIRST FRAME boundary hint & left glow
        final dragRight = await tester.startGesture(
          tester.getCenter(viewerFinder),
        );
        await dragRight.moveBy(const Offset(120.0, 0.0));
        await tester.pump();
        expect(
          find.byKey(DarkroomInteractiveViewer.rollBoundaryHintKey),
          findsOneWidget,
        );
        expect(
          find.byKey(DarkroomInteractiveViewer.rollBoundaryGlowLeftKey),
          findsOneWidget,
        );
        await dragRight.up();
        await tester.pumpAndSettle();
        expect(
          find.byKey(DarkroomInteractiveViewer.rollBoundaryHintKey),
          findsNothing,
        );

        // 2. Double-tap to zoom in -> shows Zoom HUD pill and border rails; tapping HUD pill resets zoom
        await tester.tap(find.byKey(darkroomPhotoLoupeKey));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(find.byKey(darkroomPhotoLoupeKey));
        await tester.pumpAndSettle();

        expect(
          find.byKey(DarkroomInteractiveViewer.zoomHudPillKey),
          findsOneWidget,
        );

        // Pan to the left border while zoomed in -> illuminates zoomed border rails
        await tester.drag(viewerFinder, const Offset(360.0, 0.0));
        await tester.pump();
        expect(
          find.byKey(DarkroomInteractiveViewer.zoomBorderRailsKey),
          findsOneWidget,
        );

        await tester.tap(find.byKey(DarkroomInteractiveViewer.zoomHudPillKey));
        await tester.pumpAndSettle();
        expect(
          find.byKey(DarkroomInteractiveViewer.zoomHudPillKey),
          findsNothing,
        );
      },
    );

    testWidgets(
      'Pinching inward zooms all the way out below 1.0x (down to 0.5x), stays centered on release, and resets to 1.0x on tap',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.openSelectedPhotoInFilmLab();

        await pumpInDarkroomTestScope(
          tester,
          container,
          const FilmLabWorkspace(),
        );
        final viewerFinder = find.byKey(darkroomFilmLabViewerKey);
        expect(viewerFinder, findsOneWidget);

        double currentScale() => tester
            .widget<InteractiveViewer>(viewerFinder)
            .transformationController!
            .value
            .getMaxScaleOnAxis();

        // Pinch inward from 120px half-span to 48px half-span -> zooms out below 1.0x
        await performTwoFingerPinch(
          tester,
          viewerFinder,
          initialHalfSpan: 120.0,
          finalHalfSpan: 48.0,
        );
        await tester.pumpAndSettle();

        final zoomedOutScale = currentScale();
        expect(
          zoomedOutScale,
          lessThan(
            LayoutConstants.unscaledCropFactor -
                LayoutConstants.photoZoomDeadband,
          ),
        );
        expect(
          zoomedOutScale,
          greaterThanOrEqualTo(LayoutConstants.minInteractiveZoomScale - 0.01),
        );
        expect(
          find.byKey(DarkroomInteractiveViewer.zoomHudPillKey),
          findsOneWidget,
        );

        // Tapping the Zoom HUD pill smoothly resets back to 1.0x
        await tester.tap(find.byKey(DarkroomInteractiveViewer.zoomHudPillKey));
        await tester.pumpAndSettle();
        expect(
          currentScale(),
          closeTo(LayoutConstants.unscaledCropFactor, 0.01),
        );
      },
    );

    testWidgets(
      'Press-and-hold on image or A/B button shows 100% original ungraded image, and Undo/Redo/History stack + 1:1 slider speed work end-to-end',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final container = await createDarkroomBenchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.runAsync(controller.triggerShutterCapture);
        controller.openSelectedPhotoInFilmLab();

        await pumpInDarkroomTestScope(
          tester,
          container,
          const FilmLabWorkspace(),
        );

        // 1. Press-and-hold on image shows 100% original (Before) preview
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveSplitCompareEnabled,
          isFalse,
        );
        final holdImage = await tester.startGesture(
          tester.getCenter(find.byKey(darkroomFilmLabLoupeKey)),
        );
        await tester.pump(const Duration(milliseconds: 220));
        expect(
          container.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isTrue,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveSplitCompareEnabled,
          isTrue,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveSplitCompareRatio,
          closeTo(LayoutConstants.splitCompareFullyUngraded, 1e-4),
        );
        await holdImage.up();
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isFalse,
        );

        // 2. Press-and-hold on A/B button also peeks at 100% original image
        final abButton = find.byKey(const Key('film_lab_toggle_split_button'));
        final holdAb = await tester.startGesture(tester.getCenter(abButton));
        await tester.pump(const Duration(milliseconds: 600));
        expect(
          container.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isTrue,
        );
        await holdAb.up();
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isFalse,
        );

        // 3. Slider 1:1 tracking speed & coalesced Undo/Redo history entry per drag
        controller.selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pumpAndSettle();
        final exposureDial = find.byType(TactileDialRow).first;
        final initialEv = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        final initialHistoryLen = container
            .read(filmicStudioControllerProvider)
            .editHistory
            .entries
            .length;

        // Touching down near the right edge of the dial does NOT teleport the value on down
        final dialRect = tester.getRect(exposureDial);
        final drag = await tester.startGesture(
          Offset(dialRect.right - 70.0, dialRect.center.dy),
        );
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(initialEv, 1e-4),
        );

        // Dragging across 4 steps coalesces into a single history step and moves smoothly
        for (var i = 0; i < 4; i++) {
          await drag.moveBy(const Offset(16.0, 0.0));
          await tester.pump(const Duration(milliseconds: 16));
        }
        await drag.up();
        await tester.pumpAndSettle();

        final afterDragState = container.read(filmicStudioControllerProvider);
        final draggedEv = afterDragState.activeRecipe.exposureCompensation;
        expect(draggedEv, greaterThan(initialEv + 0.1));
        expect(draggedEv, lessThan(initialEv + 2.5));
        expect(
          afterDragState.editHistory.entries.length,
          equals(initialHistoryLen + 1),
        );

        // Add a second distinct edit (switch stock)
        controller.selectFilmStock(FilmStockId.tungsten800T);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .entries
              .length,
          equals(initialHistoryLen + 2),
        );

        // 4. Undo, Redo, and interactive History List jump
        await tester.tap(find.byKey(const Key('film_lab_undo_button')));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          isNot(equals(FilmStockId.tungsten800T)),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(draggedEv, 1e-3),
        );

        await tester.tap(find.byKey(const Key('film_lab_redo_button')));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(FilmStockId.tungsten800T),
        );

        // Long-press Undo to open the History List panel and tap item 0 (Initial state)
        await tester.longPress(find.byKey(const Key('film_lab_undo_button')));
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('film_lab_history_panel')), findsOneWidget);
        await tester.tap(find.byKey(const Key('film_lab_history_item_0')));
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(initialEv, 1e-4),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .editHistory
              .currentIndex,
          equals(0),
        );
        expect(
          container.read(filmicStudioControllerProvider).canRedoEdit,
          isTrue,
        );
      },
    );

    testWidgets(
      '10. Android background pause and resume recovers live stream without stalling even if a pre-pause frame poll hung',
      (tester) async {
        setDarkroomTestWindow(tester, darkroomTestPhoneWindow);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        const orientationChannel = MethodChannel(
          HardwareCameraChannelName.orientation,
        );
        var startStreamCount = 0;
        var stopStreamCount = 0;
        var hangPollBeforePause = false;
        var greenChannelByte = 80;
        final hungCompleters = <Completer<Map<Object?, Object?>?>>[];

        installDefaultMockCameraChannel();
        messenger.setMockMethodCallHandler(orientationChannel, (call) async {
          return null;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(orientationChannel, null);
        });
        final androidCameraService = CrossPlatformCameraService(
          controllerOverride: PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          ),
        );
        addTearDown(androidCameraService.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              androidCameraService,
            ),
          ],
        );
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return <Object?, Object?>{
              HardwareCameraKey.hasCameraHardware: true,
              HardwareCameraKey.supportsRawSensor: true,
              HardwareCameraKey.cameraId: '0',
              HardwareCameraKey.deviceMake: 'Google',
              HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
              HardwareCameraKey.cfaPattern: 'RGGB',
              HardwareCameraKey.sensorWidth: 64,
              HardwareCameraKey.sensorHeight: 48,
              HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
              HardwareCameraKey.sensorOrientationDegrees: 90,
              HardwareCameraKey.rawResolutionMode:
                  RawResolutionMode.standard.wire,
              HardwareCameraKey.fallbackReason: null,
            };
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            startStreamCount += 1;
            return <Object?, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: null,
              HardwareCameraKey.previewRenderMode: 'engineFrameStream',
            };
          }
          if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
            stopStreamCount += 1;
            return true;
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            if (hangPollBeforePause) {
              final completer = Completer<Map<Object?, Object?>?>();
              hungCompleters.add(completer);
              return completer.future;
            }
            final rgb = Uint8List(16 * 12 * 3);
            for (var i = 0; i < rgb.length; i += 3) {
              rgb[i] = 120;
              rgb[i + 1] = greenChannelByte;
              rgb[i + 2] = 90;
            }
            return <Object?, Object?>{
              HardwareCameraKey.width: 16,
              HardwareCameraKey.height: 12,
              HardwareCameraKey.rgbBytes: rgb,
              HardwareCameraKey.cropFactor: 1.0,
            };
          }
          return true;
        });

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.webOrDeviceCamera,
          );
          await Future<void>.delayed(const Duration(milliseconds: 180));
        });
        await tester.pump(darkroomTestSettlePump);

        final beforePauseState = container.read(filmicStudioControllerProvider);
        expect(beforePauseState.liveCameraStatus, isA<LiveCameraStreaming>());
        expect(beforePauseState.liveFrame, isNotNull);
        expect(startStreamCount, greaterThanOrEqualTo(1));

        // Simulate a platform-channel frame poll getting stuck right as Android pauses the activity.
        hangPollBeforePause = true;
        await tester.runAsync(() async {
          await Future<void>.delayed(const Duration(milliseconds: 50));
          controller.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
          controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
          await Future<void>.delayed(const Duration(milliseconds: 50));
        });
        expect(stopStreamCount, greaterThanOrEqualTo(1));
        // Existing frame is preserved so reopening never flashes a blank "Loading" state.
        expect(
          container.read(filmicStudioControllerProvider).liveFrame,
          isNotNull,
        );

        // Reopen the app from background; new frames must flow immediately without stalling.
        hangPollBeforePause = false;
        greenChannelByte = 210;
        final streamCountBeforeResume = startStreamCount;
        await tester.runAsync(() async {
          controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
          await Future<void>.delayed(const Duration(milliseconds: 220));
        });
        await tester.pump(darkroomTestSettlePump);

        final afterResumeState = container.read(filmicStudioControllerProvider);
        expect(startStreamCount, greaterThan(streamCountBeforeResume));
        expect(afterResumeState.liveCameraStatus, isA<LiveCameraStreaming>());
        expect(afterResumeState.liveFrame, isNotNull);

        for (final c in hungCompleters) {
          if (!c.isCompleted) c.complete(null);
        }
      },
    );
  });
}
