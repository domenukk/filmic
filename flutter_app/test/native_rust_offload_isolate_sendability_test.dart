import 'dart:async';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/filmic_web_worker_session_state.dart';
import 'package:filmic/src/services/native_rust_offload.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _respawnProbeSeed = 42;
const int _respawnExpectedMultiplier = 2;
const int _respawnHoldMs = 150;
const int _delayedExitMs = 60;
const int _waitForErrorSubMs = 20;

int Function() _buildCrashWithDelayedExitTask() => () {
      Isolate.current.setErrorsFatal(false);
      Timer.run(() {
        throw StateError('simulated_uncaught_isolate_crash');
      });
      Timer(const Duration(milliseconds: _delayedExitMs), () {
        Isolate.current.kill(priority: Isolate.immediate);
      });
      return 1;
    };

int Function() _buildDelayedOffloadTask(int seed) => () {
      sleep(const Duration(milliseconds: _respawnHoldMs));
      return seed * _respawnExpectedMultiplier;
    };

int Function() _buildNestedOffloadProbeTask(int seed) => () {
      var observed = 0;
      unawaited(
        runNativeRustOffload<int>(() {
          observed = seed * 3;
          return observed;
        }),
      );
      return observed;
    };

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  test(
    'real FilmicAuxRustOffload isolate handles framed preview, caption re-stamp, cube LUT export, nested re-entrancy, and recovers cleanly after unsendable ArgumentError',
    () async {
      debugForceNativeRustOffloadIsolateForTesting = true;
      addTearDown(() {
        debugForceNativeRustOffloadIsolateForTesting = null;
      });
      expect(isNativeRustOffloadSynchronous, isFalse);

      // 1. Unsendable closure throws ArgumentError cleanly and does not break
      //    subsequent offloaded requests or hang on an unclosed reply port.
      final unsendablePort = ReceivePort();
      addTearDown(unsendablePort.close);
      await expectLater(
        runNativeRustOffload<int>(() => unsendablePort.hashCode),
        throwsArgumentError,
      );

      // 2. Nested re-entrant call inside worker runs inline without spawning a
      //    nested persistent isolate.
      final nested =
          await runNativeRustOffload<int>(_buildNestedOffloadProbeTask(7));
      expect(nested, 21);

      // 3. Static LUT export helper crosses Isolate boundary cleanly.
      const bridge = FilmicBridgeService();
      final locations = createTestStorageLocations();
      final recipeIo = FilmicRecipeIoService(locations: locations);
      final baseRecipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
      final cubePath = await recipeIo.exportLookCubeLutFile(
        recipe: baseRecipe,
        stockId: FilmStockId.chrome64,
        recipeName: 'Offload Test Look',
      );
      expect(cubePath, endsWith('.cube'));

      // 4. Real FilmicStudioController framed preview & metadata caption re-stamp
      //    execute over the real background isolate (Findings #1 & #2).
      final worker = FilmicCaptureWorker(
        bridge: bridge,
        forceBackgroundIsolate: true,
      );
      await worker.warmUp();

      final container = ProviderContainer(
        overrides: <Override>[
          storageOverride(locations),
          filmicCaptureWorkerProvider.overrideWithValue(worker),
        ],
      );
      addTearDown(container.dispose);

      final controller =
          container.read(filmicStudioControllerProvider.notifier);
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.calibrationBench,
      );
      await controller.triggerShutterCapture();
      final captured =
          container.read(filmicStudioControllerProvider).selectedCapture;
      expect(captured, isNotNull);

      controller.setPhotoFramePreset(PhotoFramePreset.filmRebate35mm);
      final rawBytes = captured!.summary.previewBmpBytes;
      final immediate = controller.resolveDarkroomDisplayPreviewBytes(captured);
      expect(immediate, same(rawBytes));

      Uint8List? framed;
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (DateTime.now().isBefore(deadline)) {
        final candidate =
            controller.resolveDarkroomDisplayPreviewBytes(captured);
        if (!identical(candidate, rawBytes) && candidate.isNotEmpty) {
          framed = candidate;
          break;
        }
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }
      expect(
        framed,
        isNotNull,
        reason: 'Offloaded renderFramedPreviewBmp must populate framed cache',
      );

      final updatedOk = await controller.updateSelectedRollItemCaption(
        'Verified across real Dart Isolate',
      );
      expect(updatedOk, isTrue);
      final updated =
          container.read(filmicStudioControllerProvider).selectedCapture;
      expect(updated?.userCaption, 'Verified across real Dart Isolate');

      // 5. LUT library scan, custom LUT mix strength blend, filter stack save,
      //    and Log video clip poster/sequence development all send cleanly
      //    across the real FilmicAuxRustOffload isolate without capturing `this`.
      const tinyCube = 'TITLE "IsoLUT"\nLUT_3D_SIZE 2\n'
          '0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n';
      await controller.saveAndApplyCustomCubeLut(tinyCube);
      await controller.refreshSavedCubeLutLibraryAsync();
      expect(
        container.read(filmicStudioControllerProvider).savedCubeLuts,
        isNotEmpty,
      );
      controller.setCustomLutMixStrength(0.5);
      await Future<void>.delayed(const Duration(milliseconds: 80));

      controller.toggleOrAddModifierKind(ModifierKind.opticalMist);
      final savedStack =
          controller.saveCurrentFilterStack(name: 'Isolate Mist');
      expect(savedStack.filePath, endsWith('.filmic'));

      controller.toggleLogRecording();
      await controller.startVideoCapture();
      await controller.stopVideoCapture();
      final logClip = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .firstWhere((c) => c.is10BitLog);
      final developedLog = await controller.developSelectedLogVideoClip(
        clipId: logClip.id,
        targetStockId: FilmStockId.golden200,
      );
      expect(developedLog, isNotNull);
      expect(developedLog!.posterBmpBytes, isNotEmpty);
    },
  );

  test(
    'Isolate #1 uncaught crash & delayed exitSub never clobbers respawned Isolate #2 or its in-flight requests',
    () async {
      debugForceNativeRustOffloadIsolateForTesting = true;
      addTearDown(() {
        debugForceNativeRustOffloadIsolateForTesting = null;
      });

      // Warm up Isolate #1, trigger an uncaught async error (fires errorSub
      // immediately), and kill Isolate #1 60ms later (fires exitSub right in
      // the middle of Isolate #2's 150ms in-flight task).
      expect(
        await runNativeRustOffload<int>(_buildCrashWithDelayedExitTask()),
        equals(1),
      );
      await Future<void>.delayed(
        const Duration(milliseconds: _waitForErrorSubMs),
      );

      // Immediately dispatch work onto respawned Isolate #2 while Isolate #1's
      // delayed exitPort notification arrives mid-flight. Isolate #2 must succeed!
      final respawnedResult = await runNativeRustOffload<int>(
        _buildDelayedOffloadTask(_respawnProbeSeed),
      );
      expect(
        respawnedResult,
        equals(_respawnProbeSeed * _respawnExpectedMultiplier),
      );

      // Subsequent calls continue reusing healthy Isolate #2 cleanly.
      final followUp = await runNativeRustOffload<int>(
        _buildNestedOffloadProbeTask(5),
      );
      expect(followUp, equals(15));
    },
  );

  test(
    'FilmicWebWorkerCustomLutSyncState replays cached .cube text after worker timeout respawn and FilmicWebWorkerErrorKind distinguishes domain vs transport errors',
    () {
      expect(
        FilmicWebWorkerErrorKind.fromWire('domain'),
        equals(FilmicWebWorkerErrorKind.domain),
      );
      expect(
        FilmicWebWorkerErrorKind.fromWire('transport'),
        equals(FilmicWebWorkerErrorKind.transport),
      );
      expect(
        FilmicWebWorkerErrorKind.fromWire(null),
        equals(FilmicWebWorkerErrorKind.transport),
      );
      expect(
        const FilmicWebWorkerDomainException('bad jpeg').toString(),
        equals('bad jpeg'),
      );

      final sync = FilmicWebWorkerCustomLutSyncState();
      final gen1 = sync.onWorkerSpawned();
      expect(gen1, equals(1));
      expect(sync.needsReplayForCurrentWorker, isFalse);

      const cubeText = 'TITLE "KodakTest"\nLUT_3D_SIZE 2\n0 0 0\n';
      sync.recordAppliedCustomCubeLut(cubeText, appliedOnActiveWorker: true);
      expect(sync.needsReplayForCurrentWorker, isFalse);
      expect(sync.activeCubeText, equals(cubeText));

      // Simulated timeout reset preserves activeCubeText and requires replay
      // as soon as Isolate/Worker generation 2 respawns.
      sync.onWorkerReset();
      final gen2 = sync.onWorkerSpawned();
      expect(gen2, equals(2));
      expect(sync.needsReplayForCurrentWorker, isTrue);

      sync.markReplayedForGeneration(gen2);
      expect(sync.needsReplayForCurrentWorker, isFalse);

      // Clearing LUT with empty text drops the cache and stops replay.
      sync.recordAppliedCustomCubeLut('   ', appliedOnActiveWorker: true);
      expect(sync.activeCubeText, isNull);
      sync.onWorkerReset();
      sync.onWorkerSpawned();
      expect(sync.needsReplayForCurrentWorker, isFalse);
    },
  );
}
