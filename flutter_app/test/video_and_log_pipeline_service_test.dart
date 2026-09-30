import 'dart:io';

import 'package:filmic_flutter/src/services/cross_platform_camera_service.dart';
import 'package:filmic_flutter/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

final class _FakeVideoCameraDriver extends HardwareCameraDriver {
  _FakeVideoCameraDriver({
    required this.supportedLogSource,
    required this.supports10BitHdrEncode,
  });

  final HardwareLogSource supportedLogSource;
  final bool supports10BitHdrEncode;
  bool _streaming = false;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      const Stream<CapturedRgbCameraFrame>.empty();

  @override
  Stream<GravityVector> gravityVectors() =>
      Stream<GravityVector>.value(GravityVector.fixedUpright);

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        deviceMake: 'FilmicTest',
        deviceModel: 'CinemaRig10Bit',
        cfaPattern: 'RGGB',
        sensorWidth: 4032,
        sensorHeight: 3024,
        lensFacing: lensFacing,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.standard,
        supportedLogSource: supportedLogSource,
        supports10BitHdrEncode: supports10BitHdrEncode,
      );

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _streaming = true;
    return true;
  }

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    if (!_streaming) {
      return null;
    }
    return CapturedRgbCameraFrame(
      width: 4,
      height: 4,
      rgbBytes: Uint8List.fromList(List<int>.filled(4 * 4 * 3, 96)),
    );
  }

  @override
  Future<CapturedPhotoBatch> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async =>
      throw UnimplementedError();

  @override
  void stopLiveStream() {
    _streaming = false;
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late Directory tempDir;

  setUp(() async {
    tempDir = await Directory.systemTemp.createTemp('filmic_video_log_test_');
  });

  tearDown(() async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
      const MethodChannel(HardwareCameraChannelName.methods),
      null,
    );
    if (tempDir.existsSync()) {
      await tempDir.delete(recursive: true);
    }
  });

  test(
    '180-degree shutter default and SDR + 10-bit Log recording write MP4, colr box, and XMP sidecar',
    () async {
      expect(default180DegreeShutterDenominator(24), 48);
      expect(default180DegreeShutterDenominator(30), 60);
      expect(default180DegreeShutterDenominator(60), 120);
      expect(VideoFrameRate.fps24.default180DegreeShutterDenominator, 48);
      expect(VideoFrameRate.fps30.default180DegreeShutterDenominator, 60);
      expect(VideoFrameRate.fps60.default180DegreeShutterDenominator, 120);

      final controller = PlatformWebCameraController(
        driverOverride: _FakeVideoCameraDriver(
          supportedLogSource: HardwareLogSource.filmicLogFromRaw,
          supports10BitHdrEncode: true,
        ),
        captureCacheDirOverride: tempDir,
      );

      final started = await controller.startVideoStream(
        targetWidth: 1920,
        targetHeight: 1080,
      );
      expect(started, isTrue);

      // 1. SDR 1080p24 recording with orientation hint and dropped-frame tracking.
      const sdrRequest = VideoRecordingRequest(
        resolution: VideoResolutionPreset.fhd1080p,
        fps: VideoFrameRate.fps24,
        orientationDegrees: 90,
        record10BitLog: false,
      );
      expect(await controller.startVideoRecording(sdrRequest), isTrue);
      expect(controller.isRecordingVideo, isTrue);
      expect(
        controller.lastAppliedVideoExposureTimeNs,
        VideoFrameRate.fps24.default180DegreeExposureTimeNs,
      );
      controller.recordDroppedVideoFrame(2);

      final sdrClip = await controller.stopVideoRecording();
      expect(controller.isRecordingVideo, isFalse);
      expect(File(sdrClip.videoFilePath).existsSync(), isTrue);
      expect(File(sdrClip.videoFilePath).lengthSync(), greaterThan(32));
      expect(sdrClip.width, 1920);
      expect(sdrClip.height, 1080);
      expect(sdrClip.fps, 24);
      expect(sdrClip.orientationDegrees, 90);
      expect(sdrClip.droppedFrames, 2);
      expect(sdrClip.durationMs, greaterThanOrEqualTo(33));
      expect(sdrClip.is10BitLog, isFalse);
      expect(sdrClip.logSource, HardwareLogSource.none);
      expect(sdrClip.mp4ColrBoxBytes, isNull);
      expect(sdrClip.posterBmpBytes.sublist(0, 2), <int>[0x42, 0x4D]);

      // 2. 10-bit Log recording writes colr nclx atom and XMP recipe sidecar.
      const logRequest = VideoRecordingRequest(
        resolution: VideoResolutionPreset.uhd4k,
        fps: VideoFrameRate.fps30,
        orientationDegrees: 270,
        record10BitLog: true,
        logSource: HardwareLogSource.filmicLogFromRaw,
        recipeJson: '{"name":"Kodachrome64","contrast":1.15}',
      );
      expect(await controller.startVideoRecording(logRequest), isTrue);
      expect(
        controller.lastAppliedVideoExposureTimeNs,
        VideoFrameRate.fps30.default180DegreeExposureTimeNs,
      );

      final logClip = await controller.stopVideoRecording();
      expect(logClip.is10BitLog, isTrue);
      expect(logClip.logSource, HardwareLogSource.filmicLogFromRaw);
      expect(logClip.orientationDegrees, 270);
      expect(logClip.xmpSidecarPath, isNotNull);
      expect(File(logClip.xmpSidecarPath!).existsSync(), isTrue);
      final xmpText = await File(logClip.xmpSidecarPath!).readAsString();
      expect(xmpText, contains('filmic:LogSource="filmicLogFromRaw"'));
      expect(xmpText, contains('filmic:BitDepth="10"'));
      expect(xmpText, contains('Kodachrome64'));

      final colr = logClip.mp4ColrBoxBytes;
      expect(colr, isNotNull);
      expect(colr!.length, 19);
      expect(String.fromCharCodes(colr.sublist(4, 8)), 'colr');
      expect(String.fromCharCodes(colr.sublist(8, 12)), 'nclx');
    },
  );

  test(
    'strictly rejects 8-bit Log recording when HardwareLogSource.none or !supports10BitHdrEncode',
    () async {
      expect(
        () => buildMp4ColrBox10Bit(HardwareLogSource.hlg10, bitDepth: 8),
        throwsStateError,
      );
      expect(
        () => buildMp4ColrBox10Bit(HardwareLogSource.none, bitDepth: 10),
        throwsStateError,
      );

      // Device without log source (8-bit ISP only) must reject record10BitLog.
      final sdrOnlyService = CrossPlatformCameraService(
        driverOverride: _FakeVideoCameraDriver(
          supportedLogSource: HardwareLogSource.none,
          supports10BitHdrEncode: false,
        ),
      );
      await sdrOnlyService.enableLiveCamera(width: 1280, height: 720);

      await expectLater(
        () => sdrOnlyService.startVideoRecording(
          const VideoRecordingRequest(
            resolution: VideoResolutionPreset.hd720p,
            fps: VideoFrameRate.fps24,
            record10BitLog: true,
          ),
        ),
        throwsStateError,
      );

      // Device with Log source but without 10-bit HDR encoder must also reject record10BitLog.
      final no10BitEncoderService = CrossPlatformCameraService(
        driverOverride: _FakeVideoCameraDriver(
          supportedLogSource: HardwareLogSource.hlg10,
          supports10BitHdrEncode: false,
        ),
      );
      await no10BitEncoderService.enableLiveCamera(width: 1280, height: 720);

      await expectLater(
        () => no10BitEncoderService.startVideoRecording(
          const VideoRecordingRequest(
            resolution: VideoResolutionPreset.fhd1080p,
            fps: VideoFrameRate.fps30,
            record10BitLog: true,
            logSource: HardwareLogSource.hlg10,
          ),
        ),
        throwsStateError,
      );
    },
  );

  test(
    'benchmarkVideoModes filters out unsustainable modes and reports droppedFrames',
    () async {
      final service = CrossPlatformCameraService(
        driverOverride: _FakeVideoCameraDriver(
          supportedLogSource: HardwareLogSource.hlg10,
          supports10BitHdrEncode: true,
        ),
      );

      const candidates = <VideoModeOption>[
        VideoModeOption(
          resolution: VideoResolutionPreset.hd720p,
          fps: VideoFrameRate.fps30,
          isSustainable: true,
          measuredFrameMs: 9.4,
          droppedFrames: 0,
        ),
        VideoModeOption(
          resolution: VideoResolutionPreset.fhd1080p,
          fps: VideoFrameRate.fps30,
          isSustainable: true,
          measuredFrameMs: 18.2,
          droppedFrames: 0,
        ),
        VideoModeOption(
          resolution: VideoResolutionPreset.uhd4k,
          fps: VideoFrameRate.fps60,
          isSustainable: false,
          measuredFrameMs: 28.5, // exceeds 16.67 ms budget for 60 fps
          droppedFrames: 4,
        ),
      ];

      final sustainableOnly = await service.benchmarkVideoModes(
        candidates: candidates,
      );
      expect(sustainableOnly.length, 2);
      expect(
        sustainableOnly.map((m) => m.label),
        <String>['720p 30fps', '1080p 30fps'],
      );
      expect(sustainableOnly.every((m) => m.droppedFrames == 0), isTrue);

      final allModes = await service.benchmarkVideoModes(
        candidates: candidates,
        onlySustainable: false,
      );
      expect(allModes.length, 3);
      final unsustained4k60 = allModes.last;
      expect(unsustained4k60.isSustainable, isFalse);
      expect(unsustained4k60.droppedFrames, 4);
    },
  );

  test(
    'developLogVideoClip writes a new graded clip in the capture cache and leaves the original 10-bit Log clip untouched on disk',
    () async {
      final controller = PlatformWebCameraController(
        driverOverride: _FakeVideoCameraDriver(
          supportedLogSource: HardwareLogSource.appleLog,
          supports10BitHdrEncode: true,
        ),
        captureCacheDirOverride: tempDir,
      );
      await controller.startVideoStream(targetWidth: 1920, targetHeight: 1080);

      await controller.startVideoRecording(
        const VideoRecordingRequest(
          resolution: VideoResolutionPreset.fhd1080p,
          fps: VideoFrameRate.fps24,
          orientationDegrees: 90,
          record10BitLog: true,
          logSource: HardwareLogSource.appleLog,
          recipeJson: '{"name":"Cinestill800T","halation_amount":0.4}',
        ),
      );
      final logClip = await controller.stopVideoRecording();
      final originalFile = File(logClip.videoFilePath);
      final originalBytesBefore = await originalFile.readAsBytes();

      final developedClip = await controller.developLogVideoClip(
        sourceClip: logClip,
        recipeJson: '{"name":"Cinestill800T","halation_amount":0.6}',
        outputDirectoryPath: tempDir.path,
      );

      expect(developedClip.videoFilePath, isNot(equals(logClip.videoFilePath)));
      expect(File(developedClip.videoFilePath).existsSync(), isTrue);
      expect(developedClip.is10BitLog, isFalse);
      expect(developedClip.logSource, HardwareLogSource.none);
      expect(developedClip.width, logClip.width);
      expect(developedClip.height, logClip.height);
      expect(developedClip.fps, logClip.fps);

      // Verify original 10-bit Log clip file is byte-for-byte untouched on disk.
      final originalBytesAfter = await originalFile.readAsBytes();
      expect(originalBytesAfter, equals(originalBytesBefore));

      // Calling developLogVideoClip on an already-graded SDR clip must throw StateError.
      await expectLater(
        () => controller.developLogVideoClip(
          sourceClip: developedClip,
          recipeJson: '{}',
        ),
        throwsStateError,
      );
    },
  );

  test(
    'native MethodChannel round-trips startVideoRecording, stopVideoRecording, benchmarkVideoModes, and developLogVideoClip',
    () async {
      final calls = <MethodCall>[];
      final nativeClipFile = File('${tempDir.path}/native_hlg10.mp4')
        ..writeAsBytesSync(<int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70]);
      final nativeXmpFile = File('${tempDir.path}/native_hlg10.xmp')
        ..writeAsStringSync('<x:xmpmeta/>');

      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
        const MethodChannel(HardwareCameraChannelName.methods),
        (call) async {
          calls.add(call);
          switch (call.method) {
            case 'probeCapabilities':
              return <String, Object?>{
                'hasCameraHardware': true,
                'supportsRawSensor': true,
                'deviceMake': 'Google',
                'deviceModel': 'Pixel 9 Pro',
                'cfaPattern': 'RGGB',
                'sensorWidth': 4032,
                'sensorHeight': 3024,
                'lensFacing': 'back',
                'sensorOrientationDegrees': 90,
                'rawResolutionMode': 'standard',
                'supportedLogSource': 'hlg10',
                'supports10BitHdrEncode': true,
              };
            case 'startLiveStream':
              return <String, Object?>{
                'started': true,
                'previewTextureId': 7,
                'previewRenderMode': 'flutterTexture',
              };
            case 'startVideoRecording':
              return true;
            case 'stopVideoRecording':
              return <String, Object?>{
                'videoFilePath': nativeClipFile.path,
                'xmpSidecarPath': nativeXmpFile.path,
                'posterBmpBytes': encodeSolidPosterBmp(),
                'width': 1920,
                'height': 1080,
                'fps': 24,
                'durationMs': 2450,
                'droppedFrames': 0,
                'orientationDegrees': 90,
                'is10BitLog': true,
                'logSource': 'hlg10',
              };
            case 'benchmarkVideoModes':
              return <Map<String, Object?>>[
                <String, Object?>{
                  'width': 1920,
                  'height': 1080,
                  'fps': 24,
                  'measuredFrameMs': 11.2,
                  'droppedFrames': 0,
                  'isSustainable': true,
                },
                <String, Object?>{
                  'width': 3840,
                  'height': 2160,
                  'fps': 60,
                  'measuredFrameMs': 25.0,
                  'droppedFrames': 3,
                  'isSustainable': false,
                },
              ];
            case 'developLogVideoClip':
              final args = call.arguments as Map<Object?, Object?>;
              final outPath = args['outputClipPath'] as String;
              File(outPath).writeAsBytesSync(<int>[1, 2, 3, 4]);
              return <String, Object?>{
                'videoFilePath': outPath,
                'posterBmpBytes': encodeSolidPosterBmp(),
                'width': 1920,
                'height': 1080,
                'fps': 24,
                'durationMs': 2450,
                'droppedFrames': 0,
                'orientationDegrees': 90,
                'is10BitLog': false,
                'logSource': 'none',
              };
            default:
              return null;
          }
        },
      );

      final controller = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.android,
        captureCacheDirOverride: tempDir,
      );
      expect(
        await controller.startVideoStream(
          targetWidth: 1920,
          targetHeight: 1080,
        ),
        isTrue,
      );
      expect(
        await controller.startVideoRecording(
          const VideoRecordingRequest(
            resolution: VideoResolutionPreset.fhd1080p,
            fps: VideoFrameRate.fps24,
            orientationDegrees: 90,
            record10BitLog: true,
            logSource: HardwareLogSource.hlg10,
            recipeJson: '{"name":"NostalgicSun"}',
          ),
        ),
        isTrue,
      );
      final clip = await controller.stopVideoRecording();
      expect(clip.videoFilePath, nativeClipFile.path);
      expect(clip.is10BitLog, isTrue);
      expect(clip.logSource, HardwareLogSource.hlg10);

      final sustainable = await controller.benchmarkVideoModes();
      expect(sustainable.length, 1);
      expect(sustainable.single.label, '1080p 24fps');

      final developed = await controller.developLogVideoClip(
        sourceClip: clip,
        recipeJson: '{"name":"NostalgicSun"}',
        outputDirectoryPath: tempDir.path,
      );
      expect(developed.is10BitLog, isFalse);
      expect(File(developed.videoFilePath).existsSync(), isTrue);
      expect(
        calls.map((c) => c.method),
        containsAll(<String>[
          'startVideoRecording',
          'stopVideoRecording',
          'benchmarkVideoModes',
          'developLogVideoClip',
        ]),
      );
    },
  );
}
