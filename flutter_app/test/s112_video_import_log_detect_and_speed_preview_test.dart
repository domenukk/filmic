import 'dart:io';

import 'package:filmic/main.dart' show FilmicBridgeService;
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/photo_import_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _testWidth = 1920;
const int _testHeight = 1080;
const int _testFps = 30;
const int _testDurationMs = 2400;
const List<int> _mp4StubBytes = <int>[
  0,
  0,
  0,
  24,
  0x66,
  0x74,
  0x79,
  0x70,
  0x69,
  0x73,
  0x6F,
  0x6D,
];

Uint8List _solidPosterBmp(int width, int height) {
  final rgb = Uint8List(width * height * 3)
    ..fillRange(0, width * height * 3, 96);
  return encodeRgb8ToBmp(rgbBytes: rgb, width: width, height: height);
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => FilmicBridgeService.ensureInitialized());

  test(
    'PhotoImportService recognizes video extensions and exposes unified picker list',
    () {
      expect(PhotoImportService.isVideoFileName('clip.mp4'), isTrue);
      expect(PhotoImportService.isVideoFileName('REEL.MOV'), isTrue);
      expect(PhotoImportService.isVideoFileName('archive.m4v'), isTrue);
      expect(PhotoImportService.isVideoFileName('frame.dng'), isFalse);
      expect(PhotoImportService.isVideoFileName('photo.jpg'), isFalse);
      expect(PhotoImportService.isVideoFileName('look.cube'), isFalse);
      expect(
        PhotoImportService.supportedMediaExtensions,
        containsAll(<String>['dng', 'jpg', 'mp4', 'mov', 'm4v']),
      );
    },
  );

  test(
    'decodeRecoveredVideoClipInspection decodes SDR, HLG10, Apple Log, and legacy maps',
    () {
      final poster = _solidPosterBmp(8, 8);
      final baseMap = <Object?, Object?>{
        HardwareCameraKey.valid: true,
        HardwareCameraKey.width: _testWidth,
        HardwareCameraKey.height: _testHeight,
        HardwareCameraKey.fps: _testFps,
        HardwareCameraKey.durationMs: _testDurationMs,
        HardwareCameraKey.orientationDegrees: 0,
        HardwareCameraKey.posterBmpBytes: poster,
      };

      final legacy = decodeRecoveredVideoClipInspection(baseMap);
      expect(legacy.valid, isTrue);
      expect(legacy.is10BitLog, isFalse);
      expect(legacy.logSource, equals(HardwareLogSource.none));

      final hlg = decodeRecoveredVideoClipInspection(<Object?, Object?>{
        ...baseMap,
        HardwareCameraKey.is10BitLog: true,
        HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
      });
      expect(hlg.is10BitLog, isTrue);
      expect(hlg.logSource, equals(HardwareLogSource.hlg10));

      final appleLog = decodeRecoveredVideoClipInspection(<Object?, Object?>{
        ...baseMap,
        HardwareCameraKey.is10BitLog: true,
        HardwareCameraKey.logSource: HardwareLogSource.appleLog.wire,
      });
      expect(appleLog.is10BitLog, isTrue);
      expect(appleLog.logSource, equals(HardwareLogSource.appleLog));
    },
  );

  test(
    'DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed applies live speed only when unbaked',
    () {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final baseState = container.read(filmicStudioControllerProvider);

      VideoRollItem makeClip({
        required double speed,
        String? developedPath,
        double? developProgress,
      }) => VideoRollItem(
        id: 'vid-speed-check',
        videoFilePath: '/tmp/src.mp4',
        developedVideoPath: developedPath,
        developProgress: developProgress,
        posterBmpBytes: Uint8List(0),
        width: _testWidth,
        height: _testHeight,
        fps: _testFps,
        duration: const Duration(milliseconds: _testDurationMs),
        droppedFrames: 0,
        is10BitLog: false,
        logSourceLabel: '',
        playbackSpeed: speed,
        stockId: baseState.activeStockId,
        recipeSnapshot: baseState.activeRecipe,
        capturedAt: DateTime.utc(2026, 12, 8, 16, 0),
        fileStatus: VideoClipFileStatus.recorded,
      );

      expect(
        DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(
          makeClip(speed: 0.5),
        ),
        closeTo(0.5, 1e-6),
      );
      expect(
        DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(
          makeClip(
            speed: 1.5,
            developedPath: '/tmp/old.mp4',
            developProgress: 0.25,
          ),
        ),
        closeTo(1.5, 1e-6),
      );
      expect(
        DarkroomVideoPreview.resolveEffectivePreviewPlaybackSpeed(
          makeClip(speed: 0.5, developedPath: '/tmp/baked.mp4'),
        ),
        closeTo(1.0, 1e-6),
      );
    },
  );

  test(
    'importExternalVideoFile copies non-destructively, detects HLG10 vs SDR, and rejects invalid clips',
    () async {
      final tmpDir = Directory.systemTemp.createTempSync('filmic_s112_import_');
      addTearDown(() => tmpDir.deleteSync(recursive: true));
      final hlgSource = File('${tmpDir.path}/external_hlg.mov')
        ..writeAsBytesSync(_mp4StubBytes);
      final corruptSource = File('${tmpDir.path}/corrupt.mp4')
        ..writeAsBytesSync(const <int>[1, 2, 3, 4]);
      final poster = _solidPosterBmp(16, 9);

      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
            const MethodChannel(HardwareCameraChannelName.methods),
            (call) async {
              if (call.method == HardwareCameraMethod.inspectVideoClip.wire) {
                final args = Map<Object?, Object?>.from(call.arguments as Map);
                final path = args[HardwareCameraArg.videoPath] as String;
                if (path.endsWith('.mov')) {
                  return <Object?, Object?>{
                    HardwareCameraKey.valid: true,
                    HardwareCameraKey.width: _testWidth,
                    HardwareCameraKey.height: _testHeight,
                    HardwareCameraKey.fps: _testFps,
                    HardwareCameraKey.durationMs: _testDurationMs,
                    HardwareCameraKey.orientationDegrees: 0,
                    HardwareCameraKey.posterBmpBytes: poster,
                    HardwareCameraKey.is10BitLog: true,
                    HardwareCameraKey.logSource: HardwareLogSource.hlg10.wire,
                  };
                }
                return <Object?, Object?>{HardwareCameraKey.valid: false};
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
      final ok = await ctrl.importExternalVideoFile(hlgSource.path);
      expect(ok, isTrue);
      expect(
        hlgSource.existsSync(),
        isTrue,
        reason: 'Must preserve original user file',
      );

      final imported = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(imported.videoFilePath, isNot(equals(hlgSource.path)));
      expect(File(imported.videoFilePath).existsSync(), isTrue);
      expect(imported.is10BitLog, isTrue);
      expect(imported.logSource, equals(HardwareLogSource.hlg10));
      expect(imported.logSourceLabel, equals('HLG10'));
      expect(imported.rawLogPosterBmpBytes, isNotEmpty);
      expect(imported.pendingLibraryAutoSave, isFalse);
      expect(imported.width, equals(_testWidth));
      expect(imported.height, equals(_testHeight));

      final rejected = await ctrl.importExternalVideoFile(corruptSource.path);
      expect(rejected, isFalse);
    },
  );

  test(
    'Desktop ffprobe inspection auto-detects real 10-bit HLG10 HEVC vs 8-bit SDR H.264 MP4',
    () async {
      final hasFfmpeg =
          (await Process.run('which', <String>['ffmpeg'])).exitCode == 0;
      final hasFfprobe =
          (await Process.run('which', <String>['ffprobe'])).exitCode == 0;
      if (!hasFfmpeg || !hasFfprobe) {
        return;
      }
      final tmpDir = Directory.systemTemp.createTempSync(
        'filmic_s112_ffprobe_',
      );
      addTearDown(() => tmpDir.deleteSync(recursive: true));
      final sdrPath = '${tmpDir.path}/sdr.mp4';
      final hlgPath = '${tmpDir.path}/hlg10.mp4';

      final sdrGen = await Process.run('ffmpeg', <String>[
        '-hide_banner',
        '-loglevel',
        'error',
        '-y',
        '-f',
        'lavfi',
        '-i',
        'testsrc2=size=64x48:rate=24:duration=0.3',
        '-c:v',
        'libx264',
        '-pix_fmt',
        'yuv420p',
        sdrPath,
      ]);
      expect(sdrGen.exitCode, equals(0));

      final hlgGen = await Process.run('ffmpeg', <String>[
        '-hide_banner',
        '-loglevel',
        'error',
        '-y',
        '-f',
        'lavfi',
        '-i',
        'testsrc2=size=64x48:rate=24:duration=0.3',
        '-vf',
        'format=yuv420p10le',
        '-c:v',
        'libx265',
        '-profile:v',
        'main10',
        '-pix_fmt',
        'yuv420p10le',
        '-x265-params',
        'log-level=error:colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc',
        '-color_primaries',
        'bt2020',
        '-color_trc',
        'arib-std-b67',
        '-colorspace',
        'bt2020nc',
        hlgPath,
      ]);
      expect(hlgGen.exitCode, equals(0));

      final controller = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.linux,
      );
      addTearDown(controller.dispose);

      final sdrInfo = await controller.inspectVideoClip(sdrPath);
      expect(sdrInfo, isNotNull);
      expect(sdrInfo!.valid, isTrue);
      expect(sdrInfo.width, equals(64));
      expect(sdrInfo.height, equals(48));
      expect(sdrInfo.is10BitLog, isFalse);
      expect(sdrInfo.logSource, equals(HardwareLogSource.none));
      expect(sdrInfo.posterBmpBytes, isNotEmpty);

      final hlgInfo = await controller.inspectVideoClip(hlgPath);
      expect(hlgInfo, isNotNull);
      expect(hlgInfo!.valid, isTrue);
      expect(hlgInfo.is10BitLog, isTrue);
      expect(hlgInfo.logSource, equals(HardwareLogSource.hlg10));
      expect(hlgInfo.posterBmpBytes, isNotEmpty);
    },
  );
}
