import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/shortcuts/speed_key_scrub_controller.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/system_photo_library.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _dynamicIslandTopInset = 59.0;
const double _homeIndicatorBottomInset = 34.0;
const Size _iphonePortraitViewport = Size(393.0, 852.0);
const double _compactSideDockWidth = 320.0;
const double _minSideDockWidth = LayoutConstants.filmLabSideDockMinWidth;
const double _minTouchPt = LayoutConstants.minTouchTargetSize;
const double _geometryTolerance = 0.5;
const Duration _stageSettle = Duration(milliseconds: 500);
const Duration _microDelay = Duration(milliseconds: 10);
const Duration _settleDelay = Duration(milliseconds: 20);
const String _seededPhotoId = 'FRM-0001';
const String _seededPhotoTimestampIso = '2026-12-08T00:00:00Z';
const String _seededVideoId = 'VID-0010';
const String _editedCaption = 'Golden hour reel';
const List<int> _mp4HeaderBytes = <int>[0, 0, 0, 12, 0x66, 0x74, 0x79, 0x70];

CapturedFrameRecord _buildSettledTestPhoto(
  FilmicStudioController controller,
  ProviderContainer container,
) {
  controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
  final state = container.read(filmicStudioControllerProvider);
  final live = state.effectiveLiveViewfinderFrame!;
  return CapturedFrameRecord(
    id: _seededPhotoId,
    timestampIso: _seededPhotoTimestampIso,
    captureMode: state.captureMode,
    stockPreset: state.activeStockPreset,
    recipeSnapshot: state.activeRecipe,
    baseRecipeSnapshot: state.activeStockPreset.recipe,
    developed: DevelopedFrameSummary(
      width: live.width,
      height: live.height,
      previewBmpBytes: live.gradedBmpBytes,
      ungradedBmpBytes: live.ungradedBmpBytes,
      scopes: live.scopes,
      executionBackend: live.executionBackend,
      processingTimeMs: live.processingTimeMs,
      developedSizeBytes: live.gradedBmpBytes.length,
      negativeSizeBytes: null,
    ),
    shutterSpeedS: state.shutterSpeedS,
    focusDistanceM: state.focusDistanceM,
    lensFocalMm: state.effectiveLensFocalMm,
    hasCalibratedFocalLength: state.hasCalibratedFocalLength,
    lensApertureF: state.activeLensApertureF,
    cropFactor: state.effectiveViewfinderCropFactor,
    capturedAt: DateTime.utc(2026, 12, 8),
    captureOrientation: state.captureOrientation,
    isDeveloping: false,
  );
}

VideoRollItem _seedTestVideoClip(
  FilmicStudioController controller,
  StorageLocations locations,
  FilmRecipe recipe,
) {
  final rawFile = File('${locations.rollDir}/videos/${_seededVideoId}_raw.mp4')
    ..parent.createSync(recursive: true)
    ..writeAsBytesSync(_mp4HeaderBytes);
  final item = VideoRollItem(
    id: _seededVideoId,
    capturedAt: DateTime.utc(2026, 12, 8),
    utcOffsetMinutes: 0,
    videoFilePath: rawFile.path,
    fileStatus: VideoClipFileStatus.recorded,
    posterBmpBytes: Uint8List(0),
    width: 1920,
    height: 1080,
    fps: 30,
    duration: const Duration(seconds: 2),
    droppedFrames: 0,
    is10BitLog: false,
    logSourceLabel: 'Rec.709',
    stockId: FilmStockId.chrome64,
    recipeSnapshot: recipe,
  );
  controller.seedVideoRollItemsForTest(<VideoRollItem>[item]);
  return item;
}

void main() {
  const bridge = FilmicBridgeService();
  final defaultRecipe = bridge.defaultRecipe();

  group('S92.13 Film Lab layout, Overlay target & roll auto-save polish', () {
    testWidgets(
      'side-dock Overlay toggle meets >= 44x44 pt, triggers scroll fade, and is reachable via scroll+tap at 320 pt and 280 pt',
      (WidgetTester tester) async {
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final seededPhoto = _buildSettledTestPhoto(ctrl, container);
        final state = container
            .read(filmicStudioControllerProvider)
            .copyWith(
              capturedRoll: <CapturedFrameRecord>[seededPhoto],
              selectedCaptureIndex: 0,
              selectedRollItemId: seededPhoto.id,
              filmLabGradesSelectedPhoto: true,
            );
        expect(state.selectedCapture, isNotNull);
        expect(state.selectedCapture!.isDeveloping, isFalse);

        for (final dockWidth in const <double>[
          _compactSideDockWidth,
          _minSideDockWidth,
        ]) {
          var tapCount = 0;
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: Center(
                    child: SizedBox(
                      width: dockWidth,
                      child: FilmLabHeaderBar(
                        studioState: state,
                        controller: ctrl,
                        activeSectionTitle: 'Chemistry',
                        showHistoryPanel: false,
                        onNavigateBack: () {},
                        onCommitSave: () {},
                        onTapTitle: () {},
                        onToggleHistoryPanel: () {},
                        dismissPlacement:
                            FilmLabDismissPlacement.trailingCollapseRight,
                        isSideDockOverlayActive: false,
                        onToggleSideDockOverlay: () => tapCount += 1,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
          expect(
            tester.takeException(),
            isNull,
            reason: 'Expected zero overflow at dockWidth=$dockWidth',
          );

          final toggleFinder = find.byKey(
            S92UiPolishKeys.filmLabSideDockOverlayToggle,
          );
          expect(toggleFinder, findsOneWidget);
          final toggleSize = tester.getSize(toggleFinder);
          expect(
            toggleSize.width,
            greaterThanOrEqualTo(_minTouchPt),
            reason: 'Overlay toggle width at dockWidth=$dockWidth',
          );
          expect(
            toggleSize.height,
            greaterThanOrEqualTo(_minTouchPt),
            reason: 'Overlay toggle height at dockWidth=$dockWidth',
          );
          expect(
            find.byType(HorizontalEdgeFadeMask),
            findsOneWidget,
            reason:
                'Expected HorizontalEdgeFadeMask when 44 pt Overlay slot overflows $dockWidth pt dense edit header',
          );

          await tester.ensureVisible(toggleFinder);
          await tester.pump();
          await tester.tap(toggleFinder);
          await tester.pump();
          expect(
            tapCount,
            1,
            reason:
                'Expected Overlay toggle tap to hit at dockWidth=$dockWidth',
          );
        }
      },
    );

    testWidgets(
      'sideways FilmLabWorkspace docked preview clears Dynamic Island without double horizontal padding across right/left dock, deg90/deg270, and live/photo',
      (WidgetTester tester) async {
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(() {
          container.dispose();
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
          tester.view.resetPadding();
        });

        tester.view.physicalSize = _iphonePortraitViewport;
        tester.view.devicePixelRatio = 1.0;
        tester.view.padding = const FakeViewPadding(
          top: _dynamicIslandTopInset,
          bottom: _homeIndicatorBottomInset,
        );

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final seededPhoto = _buildSettledTestPhoto(ctrl, container);
        ctrl.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );

        final expectedRotatedSize = Size(
          _iphonePortraitViewport.height,
          _iphonePortraitViewport.width,
        );

        for (final isPhoto in const <bool>[false, true]) {
          ctrl.state = container
              .read(filmicStudioControllerProvider)
              .copyWith(
                capturedRoll: isPhoto
                    ? <CapturedFrameRecord>[seededPhoto]
                    : const <CapturedFrameRecord>[],
                selectedCaptureIndex: 0,
                selectedRollItemId: isPhoto ? seededPhoto.id : null,
                clearSelectedRollItemId: !isPhoto,
                filmLabGradesSelectedPhoto: isPhoto,
              );
          for (final placement in const <TabletShutterPlacement>[
            TabletShutterPlacement.rightSide,
            TabletShutterPlacement.leftSide,
          ]) {
            for (final orientation in const <CaptureOrientation>[
              CaptureOrientation.deg90,
              CaptureOrientation.deg270,
            ]) {
              ctrl.state = container
                  .read(filmicStudioControllerProvider)
                  .copyWith(
                    tabletShutterPlacement: placement,
                    captureOrientation: orientation,
                  );
              await tester.pump();
              await tester.pump(_stageSettle);
              await tester.pump(_stageSettle);

              final splitFinder = find.byKey(
                FilmicFilmLabKeys.filmLabTabletSplitLayout,
              );
              expect(splitFinder, findsOneWidget);
              final stagePositionedCandidates = find.descendant(
                of: splitFinder,
                matching: find.byType(AnimatedPositioned),
              );
              expect(stagePositionedCandidates, findsAtLeastNWidgets(1));
              final stagePositioned = stagePositionedCandidates.first;
              final stageWidget = tester.widget<AnimatedPositioned>(
                stagePositioned,
              );
              expect(stageWidget.top, 0.0);
              expect(stageWidget.bottom, 0.0);
              final stageRect = tester.getRect(stagePositioned);
              final caseLabel =
                  '${isPhoto ? 'photo' : 'live'} / ${placement.name} / ${orientation.name}';
              expect(
                stageRect.top,
                greaterThanOrEqualTo(
                  _dynamicIslandTopInset - _geometryTolerance,
                ),
                reason:
                    'Expected docked preview ($caseLabel) to stay below '
                    'Dynamic Island $_dynamicIslandTopInset, got top=${stageRect.top}',
              );

              final innerMediaQueries = find.descendant(
                of: stagePositioned,
                matching: find.byType(MediaQuery),
              );
              expect(innerMediaQueries, findsAtLeastNWidgets(1));
              final innerData = tester
                  .widget<MediaQuery>(innerMediaQueries.first)
                  .data;
              expect(
                innerData.size,
                equals(expectedRotatedSize),
                reason:
                    'Expected rotated sideways MediaQuery size ($caseLabel)',
              );
              expect(
                innerData.padding,
                equals(EdgeInsets.zero),
                reason:
                    'Expected zero docked MediaQuery padding across all edges ($caseLabel)',
              );

              final overlayToggle = find.byKey(
                S92UiPolishKeys.filmLabSideDockOverlayToggle,
              );
              expect(overlayToggle, findsOneWidget);
              await tester.tap(overlayToggle);
              await tester.pump();
              await tester.pump(_stageSettle);

              final overlayData = tester
                  .widget<MediaQuery>(
                    find
                        .descendant(
                          of: stagePositioned,
                          matching: find.byType(MediaQuery),
                        )
                        .first,
                  )
                  .data;
              final expectedOverlayPadding =
                  orientation == CaptureOrientation.deg270
                  ? const EdgeInsets.fromLTRB(
                      _dynamicIslandTopInset,
                      0.0,
                      _homeIndicatorBottomInset,
                      0.0,
                    )
                  : const EdgeInsets.fromLTRB(
                      _homeIndicatorBottomInset,
                      0.0,
                      _dynamicIslandTopInset,
                      0.0,
                    );
              expect(
                overlayData.size,
                equals(expectedRotatedSize),
                reason: 'Expected rotated overlay MediaQuery size ($caseLabel)',
              );
              expect(
                overlayData.padding,
                equals(expectedOverlayPadding),
                reason:
                    'Expected rotated Dynamic Island / home safe insets in overlay mode ($caseLabel)',
              );

              await tester.tap(overlayToggle);
              await tester.pump();
              await tester.pump(_stageSettle);
            }
          }
        }
      },
    );

    test(
      'resolveFilmLabConceptPreviewSourceBytes ignores transient 1-frame fallback where ungradedBmpBytes is identical to gradedBmpBytes',
      () {
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(container.dispose);

        final sharedGraded = Uint8List.fromList(const <int>[0x42, 0x4D, 1, 2]);
        final distinctUngraded = Uint8List.fromList(const <int>[
          0x42,
          0x4D,
          9,
          8,
        ]);
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        final baseState = container.read(filmicStudioControllerProvider);
        final baseScopes = baseState.effectiveLiveViewfinderFrame!.scopes;

        final fallbackLiveState = baseState.copyWith(
          filmLabGradesSelectedPhoto: false,
          capturedRoll: const <CapturedFrameRecord>[],
          liveFrame: LiveViewfinderFrame(
            width: 2,
            height: 2,
            gradedBmpBytes: sharedGraded,
            ungradedBmpBytes: sharedGraded,
            scopes: baseScopes,
            executionBackend: 'test',
            processingTimeMs: 1.0,
          ),
        );
        expect(
          resolveFilmLabConceptPreviewSourceBytes(
            studioState: fallbackLiveState,
            analysisSourceBytes: null,
            analysisSourceAlreadyGraded: false,
          ),
          isNull,
        );

        final trueUngradedLiveState = fallbackLiveState.copyWith(
          liveFrame: LiveViewfinderFrame(
            width: 2,
            height: 2,
            gradedBmpBytes: sharedGraded,
            ungradedBmpBytes: distinctUngraded,
            scopes: baseScopes,
            executionBackend: 'test',
            processingTimeMs: 1.0,
          ),
        );
        expect(
          resolveFilmLabConceptPreviewSourceBytes(
            studioState: trueUngradedLiveState,
            analysisSourceBytes: null,
            analysisSourceAlreadyGraded: false,
          ),
          same(distinctUngraded),
        );
      },
    );

    test(
      'in-flight video auto-save preserves all 4 truth-table cells, mid-save metadata edits, trash, and concurrent export removal',
      () async {
        final locations = createTestStorageLocations();
        final cam = _InstantVideoCamService();
        final save1Gate = Completer<void>();
        final save2Gate = Completer<void>();
        final save3Gate = Completer<void>();
        final save4Gate = Completer<void>();
        final save5Gate = Completer<void>();
        final save6Gate = Completer<void>();
        final lib = _GatedLibraryService(
          exportsDir: locations.exportsDir,
          gates: <Completer<void>>[
            save1Gate,
            save2Gate,
            save3Gate,
            save4Gate,
            save5Gate,
            save6Gate,
          ],
        );
        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        _seedTestVideoClip(ctrl, locations, defaultRecipe);

        VideoRollItem currentClip() => container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;

        // 1. Active newer develop job with pendingLibraryAutoSave == true keeps both true.
        expect(
          await ctrl.developVideoClip(_seededVideoId, resumeJobId: 'job_one'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        expect(lib.calls, hasLength(1));
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          currentClip().copyWith(
            pendingDevelopJobId: 'job_two_inflight',
            pendingLibraryAutoSave: true,
            hasUnsavedEdits: false,
          ),
        ]);
        save1Gate.complete();
        await Future<void>.delayed(_settleDelay);
        expect(currentClip().pendingLibraryAutoSave, isTrue);
        expect(currentClip().hasUnsavedEdits, isTrue);

        // 2. Explicit pendingLibraryAutoSave == false with hasUnsavedEdits == false stays false/false.
        expect(
          await ctrl.developVideoClip(_seededVideoId, resumeJobId: 'job_two'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          currentClip().copyWith(
            pendingDevelopJobId: 'job_three_nopeeking',
            pendingLibraryAutoSave: false,
            hasUnsavedEdits: false,
          ),
        ]);
        save2Gate.complete();
        await Future<void>.delayed(_settleDelay);
        expect(currentClip().pendingLibraryAutoSave, isFalse);
        expect(currentClip().hasUnsavedEdits, isFalse);

        // 3. Explicit pendingLibraryAutoSave == false with hasUnsavedEdits == true stays false/true.
        expect(
          await ctrl.developVideoClip(_seededVideoId, resumeJobId: 'job_three'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          currentClip().copyWith(
            pendingDevelopJobId: 'job_four_manual_unsaved',
            pendingLibraryAutoSave: false,
            hasUnsavedEdits: true,
          ),
        ]);
        save3Gate.complete();
        await Future<void>.delayed(_settleDelay);
        expect(currentClip().pendingLibraryAutoSave, isFalse);
        expect(currentClip().hasUnsavedEdits, isTrue);

        // 4. Concurrent metadata edit mid-save (no new develop job) must NOT wipe hasUnsavedEdits.
        expect(
          await ctrl.developVideoClip(_seededVideoId, resumeJobId: 'job_four'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          currentClip().copyWith(
            clearPendingDevelopJobId: true,
            userCaption: _editedCaption,
            hasUnsavedEdits: true,
          ),
        ]);
        save4Gate.complete();
        await Future<void>.delayed(_settleDelay);
        expect(currentClip().pendingLibraryAutoSave, isFalse);
        expect(currentClip().hasUnsavedEdits, isTrue);
        expect(currentClip().userCaption, _editedCaption);

        // 5. removeVideoClipExportById awaits in-flight save before deleting & clearing URI.
        expect(
          await ctrl.developVideoClip(_seededVideoId, resumeJobId: 'job_five'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        final removeFuture = ctrl.removeVideoClipExportById(_seededVideoId);
        await Future<void>.delayed(_microDelay);
        expect(lib.deleteCalls, isEmpty);
        save5Gate.complete();
        expect(await removeFuture, isTrue);
        expect(lib.deleteCalls, hasLength(1));
        expect(currentClip().savedVideoLibraryUri, isNull);
        expect(currentClip().pendingLibraryAutoSave, isFalse);

        // 6. Trashing a clip mid-save prevents F6 completion from resurrecting savedVideoLibraryUri.
        expect(
          await ctrl.developVideoClip(_seededVideoId, resumeJobId: 'job_six'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          currentClip().copyWith(
            trashedAt: DateTime.utc(2026, 12, 8),
            clearSavedVideoLibraryUri: true,
          ),
        ]);
        save6Gate.complete();
        await Future<void>.delayed(_settleDelay);
        expect(currentClip().isTrashed, isTrue);
        expect(currentClip().savedVideoLibraryUri, isNull);

        // 7. Chained F2 bails out cleanly when pendingLibraryAutoSave is cleared
        //    before F1 finishes (no redundant second saveVideo call).
        final chainClip = _seedTestVideoClip(ctrl, locations, defaultRecipe);
        final save7Gate = Completer<void>();
        lib.gates.add(save7Gate);
        final callsBeforeChain = lib.calls.length;
        expect(
          await ctrl.developVideoClip(chainClip.id, resumeJobId: 'job_seven_a'),
          isTrue,
        );
        await Future<void>.delayed(_microDelay);
        expect(lib.calls, hasLength(callsBeforeChain + 1));

        // Enqueue distinct-path F2 behind gated F1, then clear pendingLibraryAutoSave.
        expect(
          await ctrl.developVideoClip(chainClip.id, resumeJobId: 'job_seven_b'),
          isTrue,
        );
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          currentClip().copyWith(
            clearPendingDevelopJobId: true,
            pendingLibraryAutoSave: false,
            hasUnsavedEdits: false,
          ),
        ]);
        save7Gate.complete();
        await Future<void>.delayed(_settleDelay);
        expect(lib.calls, hasLength(callsBeforeChain + 1));
      },
    );

    testWidgets(
      'pointer taps on ExcludeSemantics-wrapped summary and trailing chevron still toggle FilmicAdvancedDisclosure',
      (WidgetTester tester) async {
        const summaryText = 'Enlarger';
        const bodyText = 'Disclosure expanded content';
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: FilmicAdvancedDisclosure(
                headerKey: const ValueKey<String>('s92_13_disc_header'),
                title: 'Print Enlarger',
                summary: summaryText,
                svgPathData: FilmicSpectralAndLutSvgPaths.chevronRightPath,
                infoButton: Semantics(
                  button: true,
                  label: 'Print Enlarger guide',
                  child: const SizedBox(
                    width: _minTouchPt,
                    height: _minTouchPt,
                  ),
                ),
                child: const Text(bodyText),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.text(bodyText), findsNothing);

        await tester.tap(find.text(summaryText));
        await tester.pumpAndSettle();
        expect(find.text(bodyText), findsOneWidget);

        await tester.tap(find.byType(AnimatedRotation));
        await tester.pumpAndSettle();
        expect(find.text(bodyText), findsNothing);
      },
    );

    testWidgets(
      'sideways deg270/deg90 seam-resize to 280 pt, live Overlay toggle scroll+tap, long-press reset, and immersive chrome-hide preserve rotated Dynamic Island insets',
      (WidgetTester tester) async {
        final prevFatal = WidgetController.hitTestWarningShouldBeFatal;
        WidgetController.hitTestWarningShouldBeFatal = true;
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(() {
          WidgetController.hitTestWarningShouldBeFatal = prevFatal;
          container.dispose();
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
          tester.view.resetPadding();
        });

        tester.view.physicalSize = _iphonePortraitViewport;
        tester.view.devicePixelRatio = 1.0;
        tester.view.padding = const FakeViewPadding(
          top: _dynamicIslandTopInset,
          bottom: _homeIndicatorBottomInset,
        );

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final seededPhoto = _buildSettledTestPhoto(ctrl, container);
        ctrl.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );
        await tester.pump();

        ctrl.state = container
            .read(filmicStudioControllerProvider)
            .copyWith(
              capturedRoll: <CapturedFrameRecord>[seededPhoto],
              selectedCaptureIndex: 0,
              selectedRollItemId: seededPhoto.id,
              filmLabGradesSelectedPhoto: true,
              tabletShutterPlacement: TabletShutterPlacement.rightSide,
              captureOrientation: CaptureOrientation.deg270,
            );
        await tester.pump();
        await tester.pump(_stageSettle);
        await tester.pump(_stageSettle);

        final splitFinder = find.byKey(
          FilmicFilmLabKeys.filmLabTabletSplitLayout,
        );
        expect(splitFinder, findsOneWidget);
        final sideDockFinder = find.descendant(
          of: splitFinder,
          matching: find.byType(FilmicAnimatedStudioChrome),
        );
        final handleFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        expect(sideDockFinder, findsOneWidget);
        expect(handleFinder, findsOneWidget);

        // In deg270 (+90° CW), screen vertical height corresponds to local dock width.
        final initialDockExtent = tester.getRect(sideDockFinder).height;
        // Drag toward the local right edge (+Y in portrait global coords) to narrow down to 280 pt + right safeInset (34 pt) = 314 pt.
        await tester.drag(handleFinder, const Offset(0.0, 120.0));
        await tester.pump();
        await tester.pump(_stageSettle);
        expect(tester.takeException(), isNull);

        final narrowedDockExtent = tester.getRect(sideDockFinder).height;
        expect(narrowedDockExtent, lessThan(initialDockExtent - 40.0));
        expect(
          narrowedDockExtent,
          closeTo(_minSideDockWidth + _homeIndicatorBottomInset, 1.5),
        );

        // Docked preview at narrowed 280 pt width still clears the 59 pt Dynamic Island.
        final stagePositioned = find
            .descendant(
              of: splitFinder,
              matching: find.byType(AnimatedPositioned),
            )
            .first;
        expect(
          tester.getRect(stagePositioned).top,
          greaterThanOrEqualTo(_dynamicIslandTopInset - _geometryTolerance),
        );

        // Scroll & tap the 44x44 pt Overlay toggle inside the narrowed 280 pt live workspace.
        final overlayToggle = find.byKey(
          S92UiPolishKeys.filmLabSideDockOverlayToggle,
        );
        await tester.ensureVisible(overlayToggle);
        await tester.pump();
        await tester.tap(overlayToggle);
        await tester.pump();
        await tester.pump(_stageSettle);

        // In Overlay mode at deg270, stage expands to top=0 while preserving rotated LTRB(59, 0, 34, 0) MediaQuery padding.
        // Header horizontal scroll state must survive the Overlay tree transition so a second tap hits immediately without re-scrolling.
        expect(
          tester.getRect(stagePositioned).top,
          closeTo(0.0, _geometryTolerance),
        );
        await tester.tap(overlayToggle);
        await tester.pump();
        await tester.pump(_stageSettle);
        expect(
          tester.getRect(stagePositioned).top,
          greaterThanOrEqualTo(_dynamicIslandTopInset - _geometryTolerance),
        );

        // Long-press seam handle resets dock width back to default.
        await tester.longPress(handleFinder);
        await tester.pump();
        await tester.pump(_stageSettle);
        expect(
          tester.getRect(sideDockFinder).height,
          closeTo(initialDockExtent, 1.5),
        );

        // Toggle full immersive chrome-hide (`_isChromeHidden = true`) at both deg270 and deg90:
        // preview expands full-bleed AND retains rotated Dynamic Island / home safe insets.
        final expectedRotatedSize = Size(
          _iphonePortraitViewport.height,
          _iphonePortraitViewport.width,
        );
        filmLabChromeToggleSignal.value += 1;
        for (final orientation in const <CaptureOrientation>[
          CaptureOrientation.deg270,
          CaptureOrientation.deg90,
        ]) {
          ctrl.state = container
              .read(filmicStudioControllerProvider)
              .copyWith(captureOrientation: orientation);
          await tester.pump();
          await tester.pump(_stageSettle);
          await tester.pump(_stageSettle);

          final immersiveStage = find
              .descendant(
                of: splitFinder,
                matching: find.byType(AnimatedPositioned),
              )
              .first;
          expect(
            tester.getRect(immersiveStage).top,
            closeTo(0.0, _geometryTolerance),
          );
          final immersiveMq = tester
              .widget<MediaQuery>(
                find
                    .descendant(
                      of: immersiveStage,
                      matching: find.byType(MediaQuery),
                    )
                    .first,
              )
              .data;
          final expectedPadding = orientation == CaptureOrientation.deg270
              ? const EdgeInsets.fromLTRB(
                  _dynamicIslandTopInset,
                  0.0,
                  _homeIndicatorBottomInset,
                  0.0,
                )
              : const EdgeInsets.fromLTRB(
                  _homeIndicatorBottomInset,
                  0.0,
                  _dynamicIslandTopInset,
                  0.0,
                );
          expect(immersiveMq.size, equals(expectedRotatedSize));
          expect(immersiveMq.padding, equals(expectedPadding));
        }
      },
    );
  });
}

final class _InstantVideoCamService extends CrossPlatformCameraService {
  @override
  bool get supportsVideoDevelop => true;

  @override
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    required String stockName,
    required HardwareLogSource logSource,
  }) async {
    final outFile = File(outputPath)
      ..parent.createSync(recursive: true)
      ..writeAsBytesSync(_mp4HeaderBytes);
    return DevelopedVideoClip(
      videoFilePath: outFile.path,
      frames: 30,
      elapsed: const Duration(milliseconds: 10),
      posterBmpBytes: Uint8List(0),
    );
  }
}

final class _GatedLibraryService extends SystemPhotoLibraryService {
  _GatedLibraryService({required String exportsDir, required this.gates})
    : _exportsDir = exportsDir,
      super(picturesDirOverride: exportsDir);

  final String _exportsDir;
  final List<Completer<void>> gates;
  final List<({String? videoPath, String? replaceUri})> calls =
      <({String? videoPath, String? replaceUri})>[];
  final List<List<String>> deleteCalls = <List<String>>[];

  @override
  Future<({int deletedCount, bool hadUnresolvedNativeUris})>
  deleteExportedCaptureDetailed({
    required String basename,
    List<String> savedUris = const <String>[],
    String? protectedDirectoryPrefix,
  }) async {
    deleteCalls.add(List<String>.unmodifiable(savedUris));
    return (
      deletedCount: savedUris.isEmpty ? 1 : savedUris.length,
      hadUnresolvedNativeUris: false,
    );
  }

  @override
  Future<SystemLibrarySaveResult> saveVideo({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
  }) async {
    final idx = calls.length;
    calls.add((videoPath: videoPath, replaceUri: activeSaveReplaceVideoUri));
    if (idx < gates.length) {
      await gates[idx].future;
    }
    return SystemLibrarySaveResult(
      saved: true,
      basename: basename ?? stem ?? 'FMC_VIDEO',
      destinationFolder: _exportsDir,
      savedVideoLocation:
          activeSaveReplaceVideoUri ?? 'content://filmic/video/${idx + 1}',
    );
  }
}
