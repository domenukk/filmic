import 'dart:async';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';
import 'dart:ui' show SemanticsAction;

import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_concept_preview_renderer.dart';
import 'package:filmic/src/core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import 'package:filmic/src/core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/rust/presets.dart' show FilmStockId;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/filmic_capture_worker_io.dart';
import 'package:filmic/src/services/system_photo_library.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _testHostName = 's92_11_test_preview_worker';
const Duration _testBootstrapTimeout = Duration(milliseconds: 200);
const Duration _testLiveFrameTimeout = Duration(milliseconds: 30);
const Duration _testQueuedStartDelay = Duration(milliseconds: 8);
const Duration _testPumpMicroDelay = Duration(milliseconds: 5);
const int _testLiveTimeoutMs = 30;
const int _testWithinGraceMs = 5;
const int _testAfterGraceMs = 35;
const String _testTitlePrintEnlarger = 'Print Enlarger';
const String _testTitleFilterStack = 'Filter Stack';
const String _testTitleNegativeScan = 'Negative Scan';
const String _testGuideLabel = 'Print Enlarger guide';
const String _testBodyPrintEnlarger = 'Print Enlarger body';
const String _testBodyFilterStack = 'Filter Stack body';
const ValueKey<String> _printEnlargerHeaderKey = ValueKey<String>(
  's92_11_print_enlarger_header',
);
const ValueKey<String> _filterStackHeaderKey = ValueKey<String>(
  's92_11_filter_stack_header',
);
const ValueKey<String> _negativeScanToggleKey = ValueKey<String>(
  's92_11_negative_scan_toggle',
);

void main() {
  final defaultRecipe = const FilmicBridgeService().defaultRecipe();

  group('S92.11 live Film Lab stall watchdog & concept guide queue', () {
    test(
      'preserves warmed preview isolate across 0ms follow-up live frames during transient timeout grace window and resets only after full second timeout',
      () async {
        final workerInbox = ReceivePort();
        addTearDown(workerInbox.close);
        final receivedEnvelopes = <Object>[];
        final firstReceived = Completer<void>();
        final inboxSub = workerInbox.listen((Object? message) {
          if (message != null) {
            receivedEnvelopes.add(message);
            if (!firstReceived.isCompleted) {
              firstReceived.complete();
            }
          }
        });
        addTearDown(inboxSub.cancel);

        var fakeNowMs = 1000;
        final resetReasons = <String>[];
        final host = CaptureWorkerIsolateHostForTesting(
          debugName: _testHostName,
          bootstrapTimeout: _testBootstrapTimeout,
          spawnSendPort: () => Future<SendPort>.value(workerInbox.sendPort),
          elapsedMsOverride: () => fakeNowMs,
          liveFrameTimeoutOverride: _testLiveFrameTimeout,
          onResetIsolate: resetReasons.add,
        )..markLiveWatchdogWarmedUp();

        await expectLater(
          host.runLiveFrameProbe(
            recipe: defaultRecipe,
            coalesceWithLivePreview: true,
          ),
          throwsA(isA<StateError>()),
        );
        await firstReceived.future;
        expect(resetReasons, isEmpty);

        await expectLater(
          host.runLiveFrameProbe(
            recipe: defaultRecipe,
            coalesceWithLivePreview: true,
          ),
          throwsA(
            isA<LivePreviewFrameSkippedError>().having(
              (err) => err.message,
              'message',
              contains('Skipping live preview job'),
            ),
          ),
        );
        fakeNowMs += _testWithinGraceMs;
        await expectLater(
          host.runLiveFrameProbe(
            recipe: defaultRecipe,
            coalesceWithLivePreview: true,
          ),
          throwsA(isA<LivePreviewFrameSkippedError>()),
        );
        expect(resetReasons, isEmpty);

        fakeNowMs += _testAfterGraceMs;
        final recoveryFuture = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(resetReasons, hasLength(1));
        expect(resetReasons.single, contains('recovering wedged'));
        expect(receivedEnvelopes, hasLength(2));
        CaptureWorkerIsolateHostForTesting.replySuccess(
          receivedEnvelopes.last,
          'recovered',
        );
        expect(await recoveryFuture, equals('recovered'));
      },
    );

    test(
      'queued live frame timing out mid-grace does not double-trip isolate reset or shift the grace clock',
      () async {
        final workerInbox = ReceivePort();
        addTearDown(workerInbox.close);
        final receivedEnvelopes = <Object>[];
        final inboxSub = workerInbox.listen((Object? message) {
          if (message != null) {
            receivedEnvelopes.add(message);
          }
        });
        addTearDown(inboxSub.cancel);

        var fakeNowMs = 2000;
        final resetReasons = <String>[];
        final host = CaptureWorkerIsolateHostForTesting(
          debugName: _testHostName,
          bootstrapTimeout: _testBootstrapTimeout,
          spawnSendPort: () => Future<SendPort>.value(workerInbox.sendPort),
          elapsedMsOverride: () => fakeNowMs,
          liveFrameTimeoutOverride: _testLiveFrameTimeout,
          onResetIsolate: resetReasons.add,
        )..markLiveWatchdogWarmedUp();

        final activeFrame = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );
        await Future<void>.delayed(_testQueuedStartDelay);
        final queuedFrame = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );

        await expectLater(activeFrame, throwsA(isA<StateError>()));
        expect(resetReasons, isEmpty);

        // Advance only slightly inside the grace window before the queued
        // frame's own timer fires; must NOT double-trip reset or shift clock.
        fakeNowMs += _testWithinGraceMs;
        await expectLater(queuedFrame, throwsA(isA<StateError>()));
        expect(resetReasons, isEmpty);

        // Advancing by the remaining original grace window (26 ms -> 31 ms
        // total since activeFrame timed out) proves the clock was not shifted.
        fakeNowMs += _testLiveTimeoutMs - _testWithinGraceMs + 1;
        final recoveryFuture = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(resetReasons, hasLength(1));
        CaptureWorkerIsolateHostForTesting.replySuccess(
          receivedEnvelopes.last,
          'ok_after_grace',
        );
        expect(await recoveryFuture, equals('ok_after_grace'));
      },
    );

    test(
      'CPU-only texture scope frames do not prematurely warm up GPU live-frame watchdog timeout',
      () async {
        final workerInbox = ReceivePort();
        addTearDown(workerInbox.close);
        final inboxSub = workerInbox.listen((Object? message) {
          if (message != null) {
            CaptureWorkerIsolateHostForTesting.replySuccess(message, 'ok');
          }
        });
        addTearDown(inboxSub.cancel);

        final host = CaptureWorkerIsolateHostForTesting(
          debugName: _testHostName,
          bootstrapTimeout: _testBootstrapTimeout,
          spawnSendPort: () => Future<SendPort>.value(workerInbox.sendPort),
        );

        for (
          var i = 0;
          i < AppConstants.liveFrameWarmupFastFramesRequired + 2;
          i++
        ) {
          await host.runLiveFrameProbe(
            recipe: defaultRecipe,
            coalesceWithLivePreview: true,
            jpegQuality: AppConstants.livePreviewTextureScopeQuality,
          );
        }
        expect(host.isLiveWatchdogWarmedUp, isFalse);

        for (
          var i = 0;
          i < AppConstants.liveFrameWarmupFastFramesRequired;
          i++
        ) {
          await host.runLiveFrameProbe(
            recipe: defaultRecipe,
            coalesceWithLivePreview: true,
            jpegQuality: AppConstants.livePreviewJpegQuality,
          );
        }
        expect(host.isLiveWatchdogWarmedUp, isTrue);
      },
    );

    test(
      'non-coalescable concept guide preview jobs are never dropped when concurrent live frames supersede each other',
      () async {
        final workerInbox = ReceivePort();
        addTearDown(workerInbox.close);
        final receivedEnvelopes = <Object>[];
        final inboxSub = workerInbox.listen((Object? message) {
          if (message != null) {
            receivedEnvelopes.add(message);
          }
        });
        addTearDown(inboxSub.cancel);

        final host = CaptureWorkerIsolateHostForTesting(
          debugName: _testHostName,
          bootstrapTimeout: _testBootstrapTimeout,
          spawnSendPort: () => Future<SendPort>.value(workerInbox.sendPort),
          liveFrameTimeoutOverride: const Duration(
            milliseconds: _testLiveTimeoutMs * 20,
          ),
        );

        final live1 = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(receivedEnvelopes, hasLength(1));

        final guide1 = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: false,
        );
        final live2Superseded = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );
        final guide2 = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: false,
        );
        final live3Latest = host.runLiveFrameProbe(
          recipe: defaultRecipe,
          coalesceWithLivePreview: true,
        );

        await expectLater(
          live2Superseded,
          throwsA(
            isA<LivePreviewFrameSkippedError>().having(
              (err) => err.message,
              'message',
              contains('superseded by newer frame'),
            ),
          ),
        );
        await Future<void>.delayed(_testPumpMicroDelay);

        expect(receivedEnvelopes, hasLength(3));
        CaptureWorkerIsolateHostForTesting.replySuccess(
          receivedEnvelopes[0],
          'live1',
        );
        CaptureWorkerIsolateHostForTesting.replySuccess(
          receivedEnvelopes[1],
          'guide1',
        );
        CaptureWorkerIsolateHostForTesting.replySuccess(
          receivedEnvelopes[2],
          'guide2',
        );

        expect(await live1, equals('live1'));
        expect(await guide1, equals('guide1'));
        expect(await guide2, equals('guide2'));

        await Future<void>.delayed(_testPumpMicroDelay);
        expect(receivedEnvelopes, hasLength(4));
        CaptureWorkerIsolateHostForTesting.replySuccess(
          receivedEnvelopes[3],
          'live3',
        );
        expect(await live3Latest, equals('live3'));
      },
    );

    testWidgets(
      'FilmicAdvancedDisclosure emits single semantics label and preserves SemanticsAction.tap toggling with and without infoButton',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          await tester.pumpWidget(
            MaterialApp(
              theme: ThemeData.dark(),
              home: Scaffold(
                body: Column(
                  children: <Widget>[
                    FilmicAdvancedDisclosure(
                      headerKey: _printEnlargerHeaderKey,
                      title: _testTitlePrintEnlarger,
                      svgPathData:
                          FilmicSpectralAndLutSvgPaths.chevronRightPath,
                      infoButton: Semantics(
                        button: true,
                        label: _testGuideLabel,
                        child: const SizedBox(width: 44.0, height: 44.0),
                      ),
                      child: const Text(_testBodyPrintEnlarger),
                    ),
                    const FilmicAdvancedDisclosure(
                      headerKey: _filterStackHeaderKey,
                      title: _testTitleFilterStack,
                      svgPathData:
                          FilmicSpectralAndLutSvgPaths.chevronRightPath,
                      child: Text(_testBodyFilterStack),
                    ),
                  ],
                ),
              ),
            ),
          );
          await tester.pump();

          final printEnlargerFinder = find.bySemanticsLabel(
            _testTitlePrintEnlarger,
          );
          final filterStackFinder = find.bySemanticsLabel(
            _testTitleFilterStack,
          );
          expect(printEnlargerFinder, findsOneWidget);
          expect(
            find.bySemanticsLabel(
              '$_testTitlePrintEnlarger\n$_testTitlePrintEnlarger',
            ),
            findsNothing,
          );
          expect(find.bySemanticsLabel(_testGuideLabel), findsOneWidget);
          expect(filterStackFinder, findsOneWidget);
          expect(
            find.bySemanticsLabel(
              '$_testTitleFilterStack\n$_testTitleFilterStack',
            ),
            findsNothing,
          );

          final printNode = tester.getSemantics(printEnlargerFinder);
          final filterNode = tester.getSemantics(filterStackFinder);
          expect(
            printNode.getSemanticsData().hasAction(SemanticsAction.tap),
            isTrue,
          );
          expect(
            filterNode.getSemanticsData().hasAction(SemanticsAction.tap),
            isTrue,
          );

          expect(find.text(_testBodyPrintEnlarger), findsNothing);
          expect(find.text(_testBodyFilterStack), findsNothing);
          tester.semantics.tap(find.semantics.byLabel(_testTitlePrintEnlarger));
          tester.semantics.tap(find.semantics.byLabel(_testTitleFilterStack));
          await tester.pumpAndSettle();
          expect(find.text(_testBodyPrintEnlarger), findsOneWidget);
          expect(find.text(_testBodyFilterStack), findsOneWidget);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    testWidgets(
      'FilmicInlineCheckToggleRow emits a single non-duplicated semantics label and toggles via SemanticsAction.tap',
      (WidgetTester tester) async {
        final semanticsHandle = tester.ensureSemantics();
        var checked = false;
        try {
          await tester.pumpWidget(
            MaterialApp(
              theme: ThemeData.dark(),
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => FilmicInlineCheckToggleRow(
                    toggleKey: _negativeScanToggleKey,
                    label: _testTitleNegativeScan,
                    svgPathData: FilmicSpectralAndLutSvgPaths.chevronRightPath,
                    isChecked: checked,
                    onChanged: (next) => setState(() => checked = next),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          final toggleFinder = find.bySemanticsLabel(_testTitleNegativeScan);
          expect(toggleFinder, findsOneWidget);
          expect(
            find.bySemanticsLabel(
              '$_testTitleNegativeScan\n$_testTitleNegativeScan',
            ),
            findsNothing,
          );
          final node = tester.getSemantics(toggleFinder);
          expect(
            node.getSemanticsData().hasAction(SemanticsAction.tap),
            isTrue,
          );
          tester.semantics.tap(find.semantics.byLabel(_testTitleNegativeScan));
          await tester.pump();
          expect(checked, isTrue);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    test(
      'FilmicConceptPreviewSource resolves fresh post-build bytes lazily and honors explicit null without falling back to stale sourceBytes',
      () {
        final worker =
            FilmicCaptureWorker(bridge: const FilmicBridgeService())
                as PlatformExtendedCaptureWorker;
        final staleBytes = Uint8List.fromList(const <int>[1, 2, 3, 4]);
        final freshLiveBytes = Uint8List.fromList(const <int>[9, 8, 7, 6]);
        Uint8List? currentLiveBytes;

        final lazySource = FilmicConceptPreviewSource(
          worker: worker,
          sourceBytes: staleBytes,
          resolveSourceBytes: () => currentLiveBytes,
        );
        // Explicit null from resolver never leaks stale static bytes.
        expect(lazySource.resolvedSourceBytes, isNull);

        // Post-build live frame update is picked up without rebuilding widgets.
        currentLiveBytes = freshLiveBytes;
        expect(lazySource.resolvedSourceBytes, same(freshLiveBytes));

        // Static callers without resolveSourceBytes keep existing behavior.
        final staticSource = FilmicConceptPreviewSource(
          worker: worker,
          sourceBytes: staleBytes,
        );
        expect(staticSource.resolvedSourceBytes, same(staleBytes));
      },
    );

    testWidgets(
      'portrait FilmLabWorkspace top grabber exposes resizeUpDown mouse cursor and SemanticsAction.tap',
      (WidgetTester tester) async {
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: testStorageOverrides(locations),
        );
        addTearDown(() {
          container.dispose();
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.filmLab);

        final semanticsHandle = tester.ensureSemantics();
        try {
          tester.view.physicalSize = const Size(412.0, 860.0);
          tester.view.devicePixelRatio = 1.0;
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: const Scaffold(body: FilmLabWorkspace()),
              ),
            ),
          );
          await tester.pump(const Duration(milliseconds: 50));
          await tester.pump(const Duration(milliseconds: 100));

          final handleFinder = find.byKey(
            FilmicFilmLabKeys.filmLabSheetDragHandle,
          );
          expect(handleFinder, findsOneWidget);
          final mouseRegion = tester.widget<MouseRegion>(
            find
                .ancestor(of: handleFinder, matching: find.byType(MouseRegion))
                .first,
          );
          expect(mouseRegion.cursor, equals(SystemMouseCursors.resizeUpDown));
          final semData = tester.getSemantics(handleFinder).getSemanticsData();
          expect(semData.hasAction(SemanticsAction.tap), isTrue);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    test(
      'reconcileCompletedVideoDevelopmentsOnDisk and resumePendingVideoDevelopments return identical Future instances for concurrent callers',
      () async {
        final locations = createTestStorageLocations();
        final gate = Completer<bool>();
        final cam = _GatedCheckCameraService(hasCompletedGate: gate);
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final rawFile = File('${locations.rollDir}/videos/VID-0001_raw.mp4')
          ..parent.createSync(recursive: true)
          ..writeAsBytesSync(const <int>[0, 0, 0, 12, 0x66, 0x74, 0x79, 0x70]);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          VideoRollItem(
            id: 'VID-0001',
            capturedAt: DateTime.utc(2026, 12, 7),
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
            recipeSnapshot: defaultRecipe,
            pendingDevelopJobId: 'job_identity_check',
          ),
        ]);

        final rec1 = ctrl.reconcileCompletedVideoDevelopmentsOnDisk();
        final rec2 = ctrl.reconcileCompletedVideoDevelopmentsOnDisk();
        expect(identical(rec1, rec2), isTrue);

        final res1 = ctrl.resumePendingVideoDevelopments();
        final res2 = ctrl.resumePendingVideoDevelopments();
        expect(identical(res1, res2), isTrue);

        gate.complete(false);
        await Future.wait(<Future<int>>[rec1, res1]);
      },
    );

    test(
      'chained distinct-path video library auto-save keeps pendingLibraryAutoSave true across F1 completion until F2 finishes with replaceVideoUri',
      () async {
        final locations = createTestStorageLocations();
        final cam = _InstantDevelopCameraService();
        final save1Gate = Completer<void>();
        final save2Gate = Completer<void>();
        final lib = _GatedVideoLibraryService(
          exportsDir: locations.exportsDir,
          gates: <Completer<void>>[save1Gate, save2Gate],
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
        final rawFile = File('${locations.rollDir}/videos/VID-0002_raw.mp4')
          ..parent.createSync(recursive: true)
          ..writeAsBytesSync(const <int>[0, 0, 0, 12, 0x66, 0x74, 0x79, 0x70]);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          VideoRollItem(
            id: 'VID-0002',
            capturedAt: DateTime.utc(2026, 12, 7),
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
            recipeSnapshot: defaultRecipe,
          ),
        ]);

        // First develop starts F1 auto-save and pauses inside save1Gate.
        expect(await ctrl.developVideoClip('VID-0002'), isTrue);
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(lib.calls, hasLength(1));

        // Second develop produces a distinct output path, chaining F2 behind F1.
        expect(await ctrl.developVideoClip('VID-0002'), isTrue);
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(lib.calls, hasLength(1));

        // Release F1 while F2 is still gated: savedVideoLibraryUri updates so
        // F2 receives replaceVideoUri, while pendingLibraryAutoSave stays true!
        save1Gate.complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(lib.calls, hasLength(2));
        expect(lib.calls[1].replaceUri, equals('content://filmic/video/1'));
        expect(lib.calls[1].videoPath, isNot(equals(lib.calls[0].videoPath)));
        final midClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(
          midClip.savedVideoLibraryUri,
          equals('content://filmic/video/1'),
        );
        expect(midClip.pendingLibraryAutoSave, isTrue);
        expect(midClip.hasUnsavedEdits, isTrue);

        // Release F2: pendingLibraryAutoSave and hasUnsavedEdits clear cleanly.
        save2Gate.complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final doneClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(doneClip.pendingLibraryAutoSave, isFalse);
        expect(doneClip.hasUnsavedEdits, isFalse);
      },
    );

    test(
      'ABA chained video library auto-save (pathA -> pathB -> pathA) never clears pendingLibraryAutoSave or hasUnsavedEdits when F1 finishes',
      () async {
        final locations = createTestStorageLocations();
        final cam = _InstantDevelopCameraService();
        final gates = <Completer<void>>[
          Completer<void>(),
          Completer<void>(),
          Completer<void>(),
        ];
        final lib = _GatedVideoLibraryService(
          exportsDir: locations.exportsDir,
          gates: gates,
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
        final rawFile = File('${locations.rollDir}/videos/VID-0003_raw.mp4')
          ..parent.createSync(recursive: true)
          ..writeAsBytesSync(const <int>[0, 0, 0, 12, 0x66, 0x74, 0x79, 0x70]);
        ctrl.seedVideoRollItemsForTest(<VideoRollItem>[
          VideoRollItem(
            id: 'VID-0003',
            capturedAt: DateTime.utc(2026, 12, 7),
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
            recipeSnapshot: defaultRecipe,
          ),
        ]);

        // Deterministic resumeJobIds produce pathA -> pathB -> pathA (ABA!).
        expect(
          await ctrl.developVideoClip('VID-0003', resumeJobId: 'aba_job_a'),
          isTrue,
        );
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(
          await ctrl.developVideoClip('VID-0003', resumeJobId: 'aba_job_b'),
          isTrue,
        );
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(
          await ctrl.developVideoClip('VID-0003', resumeJobId: 'aba_job_a'),
          isTrue,
        );
        await Future<void>.delayed(_testPumpMicroDelay);
        expect(lib.calls, hasLength(1));

        // F1(pathA) completes while F3(pathA) is tail of map: must stay dirty!
        gates[0].complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(lib.calls, hasLength(2));
        final afterF1 = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(afterF1.pendingLibraryAutoSave, isTrue);
        expect(afterF1.hasUnsavedEdits, isTrue);

        gates[1].complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(lib.calls, hasLength(3));
        expect(lib.calls[2].videoPath, equals(lib.calls[0].videoPath));
        final afterF2 = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(afterF2.pendingLibraryAutoSave, isTrue);
        expect(afterF2.hasUnsavedEdits, isTrue);

        gates[2].complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final afterF3 = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(afterF3.pendingLibraryAutoSave, isFalse);
        expect(afterF3.hasUnsavedEdits, isFalse);
      },
    );

    testWidgets(
      'FilmicAdvancedDisclosure with infoButton and summary emits no duplicate summary semantics node',
      (WidgetTester tester) async {
        const summaryLabel = 'Enlarger';
        final semanticsHandle = tester.ensureSemantics();
        try {
          await tester.pumpWidget(
            MaterialApp(
              theme: ThemeData.dark(),
              home: Scaffold(
                body: FilmicAdvancedDisclosure(
                  headerKey: _printEnlargerHeaderKey,
                  title: _testTitlePrintEnlarger,
                  summary: summaryLabel,
                  svgPathData: FilmicSpectralAndLutSvgPaths.chevronRightPath,
                  infoButton: Semantics(
                    button: true,
                    label: _testGuideLabel,
                    child: const SizedBox(width: 44.0, height: 44.0),
                  ),
                  child: const Text(_testBodyPrintEnlarger),
                ),
              ),
            ),
          );
          await tester.pump();
          expect(find.bySemanticsLabel(summaryLabel), findsNothing);
          final titleSem = tester
              .getSemantics(find.bySemanticsLabel(_testTitlePrintEnlarger))
              .getSemanticsData();
          expect(titleSem.value, equals(summaryLabel));
          expect(titleSem.hasAction(SemanticsAction.tap), isTrue);
        } finally {
          semanticsHandle.dispose();
        }
      },
    );
  });
}

final class _GatedCheckCameraService extends CrossPlatformCameraService {
  _GatedCheckCameraService({required this.hasCompletedGate});

  final Completer<bool> hasCompletedGate;

  @override
  bool get supportsVideoDevelop => true;

  @override
  Future<bool> hasCompletedVideoFile(String path) => hasCompletedGate.future;
}

final class _InstantDevelopCameraService extends CrossPlatformCameraService {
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
      ..writeAsBytesSync(const <int>[0, 0, 0, 12, 0x66, 0x74, 0x79, 0x70]);
    return DevelopedVideoClip(
      videoFilePath: outFile.path,
      frames: 30,
      elapsed: const Duration(milliseconds: 10),
      posterBmpBytes: Uint8List(0),
    );
  }
}

final class _GatedVideoLibraryService extends SystemPhotoLibraryService {
  _GatedVideoLibraryService({required String exportsDir, required this.gates})
    : _exportsDir = exportsDir,
      super(picturesDirOverride: exportsDir);

  final String _exportsDir;
  final List<Completer<void>> gates;
  final List<({String? videoPath, String? replaceUri})> calls =
      <({String? videoPath, String? replaceUri})>[];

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
