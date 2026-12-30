import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart' show FilmicBridgeService;
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/models/video_roll_and_recording_state.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _scopeReadbackWidth = 256;
const int _scopeReadbackHeight = 144;
const int _expectedHdScrubMaxEdge = 720;
const List<int> _mp4Stub = <int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70];

Uint8List _solid256x144Bmp(int r, int g, int b) {
  final rgb = Uint8List(_scopeReadbackWidth * _scopeReadbackHeight * 3);
  for (var i = 0; i < rgb.length; i += 3) {
    rgb[i] = r;
    rgb[i + 1] = g;
    rgb[i + 2] = b;
  }
  return encodeRgb8ToBmp(
    rgbBytes: rgb,
    width: _scopeReadbackWidth,
    height: _scopeReadbackHeight,
  );
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Browser preview HD scrub hydration & render-vs-edit isolation', () {
    test(
      '256x144 scope-readback video frames hydrate at 720p maxEdge and in-flight renders cancel/re-run cleanly when edited',
      () async {
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_web_render_iso_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final sourceFile = File('${tempDir.path}/raw_clip.mp4')
          ..writeAsBytesSync(_mp4Stub);

        final requestedScrubMaxEdges = <int>[];
        final cancelledJobIds = <String>[];
        final startedJobIds = <String>[];
        final startedRecipes = <String>[];
        final jobCompleters = <String, Completer<Map<Object?, Object?>>>{};

        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(
              const MethodChannel(HardwareCameraChannelName.methods),
              (call) async {
                if (call.method ==
                    HardwareCameraMethod.extractVideoScrubFrames.wire) {
                  final args = Map<Object?, Object?>.from(
                    call.arguments as Map,
                  );
                  requestedScrubMaxEdges.add(
                    (args[HardwareCameraArg.maxEdge] as num).toInt(),
                  );
                  return <Object?, Object?>{
                    HardwareCameraKey.scrubFrameBmps: const <Uint8List>[],
                  };
                }
                if (call.method ==
                    HardwareCameraMethod.extractVideoFrameAtMs.wire) {
                  return <Object?, Object?>{
                    HardwareCameraKey.frameBmpBytes: Uint8List(0),
                  };
                }
                if (call.method ==
                    HardwareCameraMethod.videoDevelopProgress.wire) {
                  return <Object?, Object?>{
                    HardwareCameraKey.developProgress: 0.4,
                  };
                }
                if (call.method ==
                    HardwareCameraMethod.cancelVideoDevelop.wire) {
                  final args = Map<Object?, Object?>.from(
                    call.arguments as Map,
                  );
                  final jid = args[HardwareCameraArg.developJobId] as String;
                  cancelledJobIds.add(jid);
                  final pending = jobCompleters.remove(jid);
                  if (pending != null && !pending.isCompleted) {
                    pending.completeError(
                      PlatformException(
                        code: 'cancelled',
                        message: 'cancelled',
                      ),
                    );
                  }
                  return true;
                }
                if (call.method == HardwareCameraMethod.developVideoClip.wire) {
                  final args = Map<Object?, Object?>.from(
                    call.arguments as Map,
                  );
                  final jid = args[HardwareCameraArg.developJobId] as String;
                  final recipeJson =
                      args[HardwareCameraArg.recipeJson] as String;
                  final outPath =
                      args[HardwareCameraArg.outputClipPath] as String;
                  startedJobIds.add(jid);
                  startedRecipes.add(recipeJson);
                  final completer = Completer<Map<Object?, Object?>>();
                  jobCompleters[jid] = completer;
                  if (startedJobIds.length >= 2) {
                    File(outPath).writeAsBytesSync(_mp4Stub);
                    completer.complete(<Object?, Object?>{
                      HardwareCameraKey.videoFilePath: outPath,
                      HardwareCameraKey.developedFrames: 48,
                      HardwareCameraKey.developElapsedMs: 25,
                    });
                  }
                  return completer.future;
                }
                return true;
              },
            );
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(
                const MethodChannel(HardwareCameraChannelName.methods),
                null,
              );
        });

        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWith(
              (ref) => CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final baseState = container.read(filmicStudioControllerProvider);
        final scopeBmpA = _solid256x144Bmp(120, 90, 70);
        final scopeBmpB = _solid256x144Bmp(130, 95, 75);
        final clip = VideoRollItem(
          id: 'vid-web-iso',
          capturedAt: DateTime.utc(2026, 12, 9, 12),
          videoFilePath: sourceFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: scopeBmpA,
          recordedFrameBmps: <Uint8List>[scopeBmpA, scopeBmpB],
          width: 1280,
          height: 720,
          fps: 24,
          duration: const Duration(seconds: 2),
          droppedFrames: 0,
          orientationDegrees: 0,
          is10BitLog: false,
          logSourceLabel: '',
          stockId: FilmStockId.standard,
          recipeSnapshot: baseState.activeRecipe,
        );

        ctrl
          ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
          ..selectVideoClip(clip.id);

        // 1. Start initial background render (simulating auto-develop after record).
        final firstDevelopFuture = ctrl.developVideoClip(clip.id);
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(startedJobIds.length, 1);
        final firstJobId = startedJobIds.first;

        // 2. While rendering, open in Film Lab: 256x144 scope frames MUST NOT be
        //    treated as adequate resolution and must request 720p scrub frames.
        ctrl.openSelectedPhotoInFilmLab();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(requestedScrubMaxEdges, contains(_expectedHdScrubMaxEdge));

        // 3. Change grade while the first render is still running and commit.
        ctrl
          ..selectFilmStock(FilmStockId.classicBw)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(exposureCompensation: 0.75),
          )
          ..finishPhotoEdit(keepChanges: true);

        await Future<void>.delayed(const Duration(milliseconds: 60));
        await firstDevelopFuture;

        // Stale first render must have been cancelled and superseded by a fresh
        // render carrying the edited recipe.
        expect(cancelledJobIds, contains(firstJobId));
        expect(startedJobIds.length, greaterThanOrEqualTo(2));
        final latestPayload =
            jsonDecode(startedRecipes.last) as Map<String, Object?>;
        expect(
          (latestPayload['exposure_compensation'] as num).toDouble(),
          closeTo(0.75, 1e-3),
        );
        final updatedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(updatedClip.stockId, FilmStockId.classicBw);
        expect(updatedClip.developedVideoPath, isNotNull);
      },
    );
  });
}
