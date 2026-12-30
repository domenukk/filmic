import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' show FilmicBridgeService;
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _clipWidth = 1080;
const int _clipHeight = 1920;
const int _clipFps = 30;
const Duration _clipDuration = Duration(seconds: 3);
const int _tinyThumbWidth = 96;
const int _tinyThumbHeight = 170;
const int _posterWidth = 360;
const int _posterHeight = 640;
const int _scrubWidth = 405;
const int _scrubHeight = 720;
const int _exactFrameWidth = 608;
const int _exactFrameHeight = 1080;
const int _expectedScrubMaxEdge = 720;
const int _expectedExactMaxEdge = 1080;
const int _bmpHeaderBytes = 26;
const int _bmpWidthOffset = 18;
const int _bmpHeightOffset = 22;
const Duration _asyncDrainDelay = Duration(milliseconds: 80);

({int width, int height}) _bmpDims(Uint8List bytes) {
  expect(bytes.length, greaterThanOrEqualTo(_bmpHeaderBytes));
  final bd = ByteData.sublistView(bytes, 0, _bmpHeaderBytes);
  return (
    width: bd.getInt32(_bmpWidthOffset, Endian.little).abs(),
    height: bd.getInt32(_bmpHeightOffset, Endian.little).abs(),
  );
}

Uint8List _makeSolidBmp(int width, int height, int r, int g, int b) {
  final rgb = Uint8List(width * height * 3);
  for (var i = 0; i < rgb.length; i += 3) {
    rgb[i] = r;
    rgb[i + 1] = g;
    rgb[i + 2] = b;
  }
  return encodeRgb8ToBmp(rgbBytes: rgb, width: width, height: height);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => FilmicBridgeService.ensureInitialized());

  test(
    'Opening Film Lab during background render upgrades tiny scope-res recordedFrameBmps '
    'to crisp ungraded poster immediately, re-hydrates 720px scrub frames, and requests '
    'a settled 1080px exact frame at t=0',
    () async {
      TestWidgetsFlutterBinding.ensureInitialized();
      final tmpDir = Directory.systemTemp.createTempSync('filmic_s111_vid_');
      addTearDown(() => tmpDir.deleteSync(recursive: true));
      final sourceFile = File('${tmpDir.path}/raw_recording.mp4')
        ..writeAsBytesSync(const <int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);

      final tinyThumbBmp = _makeSolidBmp(
        _tinyThumbWidth,
        _tinyThumbHeight,
        40,
        40,
        40,
      );
      final crispPosterBmp = _makeSolidBmp(
        _posterWidth,
        _posterHeight,
        60,
        140,
        90,
      );
      final crispScrubA = _makeSolidBmp(_scrubWidth, _scrubHeight, 70, 150, 95);
      final crispScrubB = _makeSolidBmp(
        _scrubWidth,
        _scrubHeight,
        80,
        155,
        100,
      );
      final settledExactBmp = _makeSolidBmp(
        _exactFrameWidth,
        _exactFrameHeight,
        90,
        165,
        110,
      );

      final requestedScrubMaxEdges = <int>[];
      final requestedExactCalls =
          <({int timeMs, int maxEdge, bool exactFrame})>[];

      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel(HardwareCameraChannelName.methods),
            (call) async {
              if (call.method ==
                  HardwareCameraMethod.extractVideoScrubFrames.wire) {
                final args = Map<Object?, Object?>.from(call.arguments as Map);
                requestedScrubMaxEdges.add(
                  (args[HardwareCameraArg.maxEdge] as num).toInt(),
                );
                return <Object?, Object?>{
                  HardwareCameraKey.scrubFrameBmps: <Uint8List>[
                    crispScrubA,
                    crispScrubB,
                  ],
                };
              }
              if (call.method ==
                  HardwareCameraMethod.extractVideoFrameAtMs.wire) {
                final args = Map<Object?, Object?>.from(call.arguments as Map);
                requestedExactCalls.add((
                  timeMs: (args[HardwareCameraArg.timeMs] as num).toInt(),
                  maxEdge: (args[HardwareCameraArg.maxEdge] as num).toInt(),
                  exactFrame: args[HardwareCameraArg.exactFrame] as bool,
                ));
                return <Object?, Object?>{
                  HardwareCameraKey.frameBmpBytes: settledExactBmp,
                };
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
      final inFlightClip = VideoRollItem(
        id: 'vid-s111-rendering',
        videoFilePath: sourceFile.path,
        posterBmpBytes: crispPosterBmp,
        recordedFrameBmps: List<Uint8List>.filled(5, tinyThumbBmp),
        width: _clipWidth,
        height: _clipHeight,
        fps: _clipFps,
        duration: _clipDuration,
        droppedFrames: 0,
        is10BitLog: false,
        logSourceLabel: '',
        stockId: baseState.activeStockId,
        recipeSnapshot: baseState.activeRecipe,
        capturedAt: DateTime.utc(2026, 12, 8, 12, 0),
        fileStatus: VideoClipFileStatus.recorded,
      );

      ctrl
        ..seedVideoRollItemsForTest(<VideoRollItem>[inFlightClip])
        ..selectVideoClip(inFlightClip.id)
        ..openSelectedPhotoInFilmLab();

      // Immediate synchronous grade (before MethodChannel responses return)
      // must already choose the sharper 360x640 ungraded poster over 96x170.
      final immediateClip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      final immediateDims = _bmpDims(immediateClip.posterBmpBytes);
      expect(
        immediateDims.height,
        greaterThanOrEqualTo(_posterHeight),
        reason:
            'Immediate preview must bypass tiny 96x170 live scope thumbnail',
      );

      await Future<void>.delayed(_asyncDrainDelay);

      expect(requestedScrubMaxEdges, contains(_expectedScrubMaxEdge));
      expect(
        requestedExactCalls,
        contains((timeMs: 0, maxEdge: _expectedExactMaxEdge, exactFrame: true)),
      );

      final settledClip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(
        _bmpDims(settledClip.recordedFrameBmps.first).height,
        equals(_scrubHeight),
        reason: 'Tiny recordedFrameBmps must be re-hydrated to 720px frames',
      );
      expect(
        _bmpDims(settledClip.posterBmpBytes).height,
        equals(_exactFrameHeight),
        reason:
            'Initial open must upgrade active preview to settled 1080px exact frame',
      );
    },
  );

  test(
    'Already-developed SDR clip avoids double-grading developed poster immediately '
    'while still upgrading preview from untouched source MP4 via extractVideoFrameAtMs',
    () async {
      TestWidgetsFlutterBinding.ensureInitialized();
      final tmpDir = Directory.systemTemp.createTempSync('filmic_s111_dev_');
      addTearDown(() => tmpDir.deleteSync(recursive: true));
      final sourceFile = File('${tmpDir.path}/raw_recording.mp4')
        ..writeAsBytesSync(const <int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);
      final developedFile = File('${tmpDir.path}/developed.mp4')
        ..writeAsBytesSync(const <int>[0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70]);

      final tinyThumbBmp = _makeSolidBmp(
        _tinyThumbWidth,
        _tinyThumbHeight,
        45,
        45,
        45,
      );
      final gradedPosterBmp = _makeSolidBmp(
        _posterWidth,
        _posterHeight,
        200,
        120,
        40,
      );
      final settledExactBmp = _makeSolidBmp(
        _exactFrameWidth,
        _exactFrameHeight,
        80,
        160,
        100,
      );
      final requestedExactPaths = <String>[];
      final releaseExactFrame = Completer<void>();

      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel(HardwareCameraChannelName.methods),
            (call) async {
              if (call.method ==
                  HardwareCameraMethod.extractVideoScrubFrames.wire) {
                return <Object?, Object?>{
                  HardwareCameraKey.scrubFrameBmps: const <Uint8List>[],
                };
              }
              if (call.method ==
                  HardwareCameraMethod.extractVideoFrameAtMs.wire) {
                final args = Map<Object?, Object?>.from(call.arguments as Map);
                requestedExactPaths.add(
                  args[HardwareCameraArg.videoPath] as String,
                );
                await releaseExactFrame.future;
                return <Object?, Object?>{
                  HardwareCameraKey.frameBmpBytes: settledExactBmp,
                };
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
      final developedClip = VideoRollItem(
        id: 'vid-s111-developed',
        videoFilePath: sourceFile.path,
        developedVideoPath: developedFile.path,
        posterBmpBytes: gradedPosterBmp,
        recordedFrameBmps: <Uint8List>[tinyThumbBmp, tinyThumbBmp],
        width: _clipWidth,
        height: _clipHeight,
        fps: _clipFps,
        duration: _clipDuration,
        droppedFrames: 0,
        is10BitLog: false,
        logSourceLabel: '',
        stockId: baseState.activeStockId,
        recipeSnapshot: baseState.activeRecipe,
        capturedAt: DateTime.utc(2026, 12, 8, 12, 1),
        fileStatus: VideoClipFileStatus.recorded,
      );

      ctrl
        ..seedVideoRollItemsForTest(<VideoRollItem>[developedClip])
        ..selectVideoClip(developedClip.id)
        ..openSelectedPhotoInFilmLab();

      await Future<void>.delayed(_asyncDrainDelay);

      final immediateClip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(
        _bmpDims(immediateClip.posterBmpBytes).height,
        equals(_tinyThumbHeight),
        reason: 'Must not double-grade already-developed SDR poster',
      );

      releaseExactFrame.complete();
      await Future<void>.delayed(_asyncDrainDelay);

      expect(requestedExactPaths, equals(<String>[sourceFile.path]));
      final settledClip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(
        _bmpDims(settledClip.posterBmpBytes).height,
        equals(_exactFrameHeight),
      );
    },
  );
}
