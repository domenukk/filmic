import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/models/live_stream_size.dart';
import 'package:filmic/src/services/camera_feed_io.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CrossPlatformCameraService, RecordedVideoClip;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _cameraId = 'back-main';
const int _sensorWidth = 4032;
const int _sensorHeight = 3024;
const int _sensorOrientationDegrees = 90;
const int _clipWidth = 1080;
const int _clipHeight = 1920;
const int _clipFps = 30;
const Duration _clipDuration = Duration(seconds: 2);
const Duration _ioSettle = Duration(milliseconds: 50);
const String _logClipName = 'filmic_ios_1_applelog.mov';
const String _legacyCacheSegments = 'Library/Caches/captures';
const String _legacyAndroidCacheSegments = 'cache/captures';
const String _legacyClipName = 'filmic_ios_0_log10.mp4';
const String _legacyRootPrefix = 'filmic_legacy_container_';
const String _deviceMake = 'Apple';
const String _deviceModel = 'iPhone 16 Pro';
const String _cfaPattern = 'RGGB';
const String _requestedClipFolder = '/roll/videos';
final Uint8List _clipBytes = Uint8List.fromList(<int>[0, 0, 0, 1]);
const int _rgbChannels = 3;

/// Enough high-resolution frames to exceed the inline playback budget twice.
const int _recordedLiveFrames = 30;
const int _inlinePlaybackBudgetBytes = 32 * 1024 * 1024;

const HardwareCameraCapabilities _appleLogCapabilities =
    HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      cameraId: _cameraId,
      deviceMake: _deviceMake,
      deviceModel: _deviceModel,
      cfaPattern: _cfaPattern,
      sensorWidth: _sensorWidth,
      sensorHeight: _sensorHeight,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.standard,
      supportedLogSource: HardwareLogSource.appleLog,
      supports10BitHdrEncode: true,
      supportsCameraSwitchWhileRecording: true,
    );

Map<Object?, Object?> _capabilitiesMap({required bool canSwitch}) =>
    <Object?, Object?>{
      HardwareCameraKey.hasCameraHardware: true,
      HardwareCameraKey.supportsRawSensor: true,
      HardwareCameraKey.cameraId: _cameraId,
      HardwareCameraKey.deviceMake: _deviceMake,
      HardwareCameraKey.deviceModel: _deviceModel,
      HardwareCameraKey.cfaPattern: _cfaPattern,
      HardwareCameraKey.sensorWidth: _sensorWidth,
      HardwareCameraKey.sensorHeight: _sensorHeight,
      HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
      HardwareCameraKey.sensorOrientationDegrees: _sensorOrientationDegrees,
      HardwareCameraKey.rawResolutionMode: RawResolutionMode.standard.wire,
      HardwareCameraKey.supportedLogSource: HardwareLogSource.appleLog.wire,
      HardwareCameraKey.supports10BitHdrEncode: true,
      HardwareCameraKey.supportsCameraSwitchWhileRecording: canSwitch,
    };

/// Live iPhone-like camera that records what the controller asks of it.
class _LogCameraService extends CrossPlatformCameraService {
  _LogCameraService({required this.clipPath, this.reportsLog = true});

  /// Where the "native recorder" writes the clip.
  final String clipPath;

  /// `false` simulates a camera without Apple Log that recorded SDR.
  final bool reportsLog;

  final List<bool> videoModeRequests = <bool>[];
  final List<VideoRecordingRequest> recordingRequests =
      <VideoRecordingRequest>[];
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  bool _recording = false;

  @override
  HardwareCameraCapabilities get capabilities => _appleLogCapabilities;

  @override
  bool get isLiveCameraStreaming => true;

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get supportsVideoDevelop => false;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
    started: true,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _frames.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _appleLogCapabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async => true;

  @override
  Future<bool> setZoomFactor(double factor) async => true;

  @override
  Future<bool> configureVideoMode({
    required bool record10BitLog,
    required int width,
    required int height,
    required int fps,
    bool? inVideoMode,
    VideoStabilizationMode? videoStabilizationMode,
    int? exposureTimeNs,
    bool lock180ShutterAngle = false,
  }) async {
    videoModeRequests.add(record10BitLog);
    return true;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    recordingRequests.add(request);
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final file = File(clipPath);
    file.parent.createSync(recursive: true);
    file.writeAsBytesSync(_clipBytes);
    return RecordedVideoClip(
      videoFilePath: clipPath,
      posterBmpBytes: Uint8List(0),
      width: _clipWidth,
      height: _clipHeight,
      fps: _clipFps,
      durationMs: _clipDuration.inMilliseconds,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: reportsLog,
      logSource: reportsLog
          ? HardwareLogSource.appleLog
          : HardwareLogSource.none,
    );
  }

  void closeFrames() => unawaited(_frames.close());

  void pushFrame(CapturedRgbCameraFrame frame) => _frames.add(frame);
}

Future<(ProviderContainer, FilmicStudioController)> _liveController(
  StorageLocations locations,
  _LogCameraService camera,
) async {
  addTearDown(camera.closeFrames);
  final container = createTestContainer(
    locations: locations,
    extraOverrides: <Override>[
      crossPlatformCameraServiceProvider.overrideWithValue(camera),
    ],
  );
  final controller = container.read(filmicStudioControllerProvider.notifier);
  await controller.connectLiveCamera();
  await Future<void>.delayed(_ioSettle);
  return (container, controller);
}

String _videosDir(StorageLocations locations) =>
    joinStoragePath(locations.rollDir, StorageConstants.videoNegativesSubdir);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Sharper live viewfinder', () {
    test('GPU-resampling hosts stream the high-resolution viewfinder', () {
      const gpuPlatforms = <HostCameraPlatform>{
        HostCameraPlatform.android,
        HostCameraPlatform.ios,
        HostCameraPlatform.macos,
      };
      for (final platform in HostCameraPlatform.values) {
        expect(
          platform.resamplesLivePreviewOnGpu,
          gpuPlatforms.contains(platform),
          reason: '$platform',
        );
      }
      const LiveStreamSize highPortrait = (
        width: AppConstants.viewfinderHighResWidth,
        height: AppConstants.viewfinderHighResHeight,
      );
      const LiveStreamSize highLandscape = (
        width: AppConstants.viewfinderHighResLandscapeWidth,
        height: AppConstants.viewfinderHighResLandscapeHeight,
      );
      const LiveStreamSize bitmapHighPortrait = (
        width: AppConstants.viewfinderBitmapHighResWidth,
        height: AppConstants.viewfinderBitmapHighResHeight,
      );
      const LiveStreamSize bitmapHighLandscape = (
        width: AppConstants.viewfinderBitmapHighResLandscapeWidth,
        height: AppConstants.viewfinderBitmapHighResLandscapeHeight,
      );
      const LiveStreamSize compactPortrait = (
        width: AppConstants.viewfinderDefaultWidth,
        height: AppConstants.viewfinderDefaultHeight,
      );
      final ios = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.ios,
      );
      expect(ios.liveStreamSize(isLandscape: false), bitmapHighPortrait);
      expect(ios.liveStreamSize(isLandscape: true), bitmapHighLandscape);
      final macos = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.macos,
      );
      expect(macos.liveStreamSize(isLandscape: false), bitmapHighPortrait);
      expect(macos.liveStreamSize(isLandscape: true), bitmapHighLandscape);
      final android = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.android,
      );
      expect(android.liveStreamSize(isLandscape: false), highPortrait);
      expect(android.liveStreamSize(isLandscape: true), highLandscape);
      final linux = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.linux,
      );
      expect(linux.liveStreamSize(isLandscape: false), compactPortrait);
    });
  });

  group('Apple Log video mode contract', () {
    test('recording requests carry the persistent clip folder', () {
      final withFolder = encodeStartVideoRecording(
        const VideoRecordingRequest(outputDirectory: _requestedClipFolder),
      );
      expect(
        withFolder[HardwareCameraArg.outputDirectory],
        _requestedClipFolder,
      );
      final withoutFolder = encodeStartVideoRecording(
        const VideoRecordingRequest(),
      );
      expect(
        withoutFolder.containsKey(HardwareCameraArg.outputDirectory),
        isFalse,
      );
      expect(
        encodeConfigureVideoMode(
          record10BitLog: true,
          width: _clipWidth,
          height: _clipHeight,
          fps: _clipFps,
        ),
        <String, Object?>{
          HardwareCameraArg.record10BitLog: true,
          HardwareCameraArg.width: _clipWidth,
          HardwareCameraArg.height: _clipHeight,
          HardwareCameraArg.fps: _clipFps,
        },
      );
    });

    test('iOS switches Log on, refreshes capabilities, and only restores '
        'photo mode after Log ran', () async {
      const channel = MethodChannel(HardwareCameraChannelName.methods);
      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      final calls = <MethodCall>[];
      messenger.setMockMethodCallHandler(channel, (call) async {
        calls.add(call);
        if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
          return _capabilitiesMap(canSwitch: true);
        }
        if (call.method == HardwareCameraMethod.startLiveStream.wire) {
          return <Object?, Object?>{
            HardwareCameraKey.started: true,
            HardwareCameraKey.previewRenderMode:
                PreviewRenderMode.engineFrameStream.wire,
          };
        }
        if (call.method == HardwareCameraMethod.configureVideoMode.wire) {
          final args = call.arguments as Map<Object?, Object?>;
          final log = args[HardwareCameraArg.record10BitLog] == true;
          return _capabilitiesMap(canSwitch: !log);
        }
        return true;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));

      final ios = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.ios,
      );
      expect(
        await ios.startVideoStream(
          targetWidth: AppConstants.viewfinderHighResWidth,
          targetHeight: AppConstants.viewfinderHighResHeight,
        ),
        isTrue,
      );
      int configureCalls() => calls
          .where(
            (c) => c.method == HardwareCameraMethod.configureVideoMode.wire,
          )
          .length;

      expect(
        await ios.configureVideoMode(
          record10BitLog: false,
          width: _clipWidth,
          height: _clipHeight,
          fps: _clipFps,
        ),
        isFalse,
        reason: 'photo mode is already active: no session reconfiguration',
      );
      expect(configureCalls(), 0);

      expect(
        await ios.configureVideoMode(
          record10BitLog: true,
          width: _clipWidth,
          height: _clipHeight,
          fps: _clipFps,
        ),
        isTrue,
      );
      expect(configureCalls(), 1);
      expect(
        ios.supportsCameraSwitchWhileRecording,
        isFalse,
        reason: 'Apple Log recordings keep their camera',
      );

      expect(
        await ios.configureVideoMode(
          record10BitLog: false,
          width: _clipWidth,
          height: _clipHeight,
          fps: _clipFps,
        ),
        isTrue,
      );
      expect(configureCalls(), 2);
      expect(ios.supportsCameraSwitchWhileRecording, isTrue);

      final android = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.android,
      );
      expect(
        await android.configureVideoMode(
          record10BitLog: true,
          width: _clipWidth,
          height: _clipHeight,
          fps: _clipFps,
        ),
        isFalse,
      );
      expect(configureCalls(), 2, reason: 'Android has no such mode');
    });
  });

  group('Log-first recording', () {
    test('video mode with Log arms the camera ahead of the record press and '
        'photo mode or Log off restore it', () async {
      final locations = createTestStorageLocations();
      final camera = _LogCameraService(
        clipPath: joinStoragePath(_videosDir(locations), _logClipName),
      );
      final (container, controller) = await _liveController(locations, camera);
      expect(
        container.read(filmicStudioControllerProvider).canEnableLogRecording,
        isTrue,
      );

      camera.videoModeRequests.clear();
      controller.setCaptureMode(CaptureMode.video);
      await Future<void>.delayed(_ioSettle);
      expect(camera.videoModeRequests, <bool>[true]);

      controller.toggleLogRecording();
      await Future<void>.delayed(_ioSettle);
      expect(camera.videoModeRequests.last, isFalse);

      controller.toggleLogRecording();
      await Future<void>.delayed(_ioSettle);
      expect(camera.videoModeRequests.last, isTrue);

      controller.setCaptureMode(CaptureMode.photo);
      await Future<void>.delayed(_ioSettle);
      expect(camera.videoModeRequests.last, isFalse);
    });

    test('a Log clip is written to the persistent roll folder and keeps its '
        'Log tags', () async {
      final locations = createTestStorageLocations();
      final clipPath = joinStoragePath(_videosDir(locations), _logClipName);
      final camera = _LogCameraService(clipPath: clipPath);
      final (container, controller) = await _liveController(locations, camera);
      controller.setCaptureMode(CaptureMode.video);
      await controller.startVideoCapture();
      await controller.stopVideoCapture();

      final request = camera.recordingRequests.single;
      expect(request.record10BitLog, isTrue);
      expect(request.logSource, HardwareLogSource.appleLog);
      expect(request.outputDirectory, _videosDir(locations));
      final clip = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .single;
      expect(clip.videoFilePath, clipPath);
      expect(clip.is10BitLog, isTrue);
      expect(clip.logSource, HardwareLogSource.appleLog);
    });

    test(
      'a clip the camera could only record in SDR is not labeled Log',
      () async {
        final locations = createTestStorageLocations();
        final camera = _LogCameraService(
          clipPath: joinStoragePath(_videosDir(locations), _logClipName),
          reportsLog: false,
        );
        final (container, controller) = await _liveController(
          locations,
          camera,
        );
        controller.setCaptureMode(CaptureMode.video);
        await controller.startVideoCapture();
        expect(camera.recordingRequests.single.record10BitLog, isTrue);
        await controller.stopVideoCapture();

        final clip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(clip.is10BitLog, isFalse);
        expect(clip.logSource, HardwareLogSource.none);
      },
    );

    test('inline playback frames stay within the memory budget at high '
        'resolution', () async {
      final locations = createTestStorageLocations();
      final camera = _LogCameraService(
        clipPath: joinStoragePath(_videosDir(locations), _logClipName),
      );
      final (container, controller) = await _liveController(locations, camera);
      controller.setCaptureMode(CaptureMode.video);
      await controller.startVideoCapture();
      const width = AppConstants.viewfinderHighResWidth;
      const height = AppConstants.viewfinderHighResHeight;
      for (var i = 0; i < _recordedLiveFrames; i++) {
        camera.pushFrame(
          CapturedRgbCameraFrame(
            width: width,
            height: height,
            rgbBytes: Uint8List(width * height * _rgbChannels),
          ),
        );
        await Future<void>.delayed(_ioSettle);
      }
      await controller.stopVideoCapture();

      final frames = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .single
          .recordedFrameBmps;
      final retainedBytes = frames.fold<int>(0, (sum, bmp) => sum + bmp.length);
      expect(frames, isNotEmpty);
      expect(frames.length, lessThan(_recordedLiveFrames));
      expect(retainedBytes, lessThanOrEqualTo(_inlinePlaybackBudgetBytes));
    });

    test('clips an earlier version left in the purgeable cache move into the '
        'roll', () async {
      final locations = createTestStorageLocations();
      final legacyRoot = Directory.systemTemp.createTempSync(_legacyRootPrefix);
      addTearDown(() => legacyRoot.deleteSync(recursive: true));
      final cacheDir = Directory(
        joinStoragePath(legacyRoot.path, _legacyCacheSegments),
      )..createSync(recursive: true);
      final legacyClip = joinStoragePath(cacheDir.path, _legacyClipName);
      final camera = _LogCameraService(clipPath: legacyClip);
      final (container, controller) = await _liveController(locations, camera);
      controller.setCaptureMode(CaptureMode.video);
      await controller.startVideoCapture();
      await controller.stopVideoCapture();
      final expectedPath = joinStoragePath(
        _videosDir(locations),
        _legacyClipName,
      );
      expect(
        container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single
            .videoFilePath,
        expectedPath,
      );
      expect(File(legacyClip).existsSync(), isFalse);

      await controller.adoptPurgeableVideoFiles();

      final adopted = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .single;
      expect(adopted.videoFilePath, expectedPath);
      expect(File(expectedPath).readAsBytesSync(), _clipBytes);
      expect(File(legacyClip).existsSync(), isFalse);
    });

    test(
      'native startVideoRecording forwards outputDirectory over MethodChannel',
      () async {
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        Map<Object?, Object?>? recordedArgs;
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _capabilitiesMap(canSwitch: true);
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <Object?, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.engineFrameStream.wire,
            };
          }
          if (call.method == HardwareCameraMethod.startVideoRecording.wire) {
            recordedArgs = call.arguments as Map<Object?, Object?>?;
            return true;
          }
          return true;
        });
        addTearDown(() => messenger.setMockMethodCallHandler(channel, null));

        final android = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        expect(
          await android.startVideoStream(
            targetWidth: AppConstants.viewfinderDefaultWidth,
            targetHeight: AppConstants.viewfinderDefaultHeight,
          ),
          isTrue,
        );
        expect(
          await android.startVideoRecording(
            const VideoRecordingRequest(outputDirectory: _requestedClipFolder),
          ),
          isTrue,
        );
        expect(recordedArgs, isNotNull);
        expect(
          recordedArgs![HardwareCameraArg.outputDirectory],
          _requestedClipFolder,
        );
      },
    );

    test(
      'clips left in Android cache/captures also move into the roll',
      () async {
        final locations = createTestStorageLocations();
        final legacyRoot = Directory.systemTemp.createTempSync(
          _legacyRootPrefix,
        );
        addTearDown(() => legacyRoot.deleteSync(recursive: true));
        final cacheDir = Directory(
          joinStoragePath(legacyRoot.path, _legacyAndroidCacheSegments),
        )..createSync(recursive: true);
        final legacyClip = joinStoragePath(cacheDir.path, _legacyClipName);
        final camera = _LogCameraService(clipPath: legacyClip);
        final (container, controller) = await _liveController(
          locations,
          camera,
        );
        controller.setCaptureMode(CaptureMode.video);
        await controller.startVideoCapture();
        await controller.stopVideoCapture();

        await controller.adoptPurgeableVideoFiles();

        final adopted = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        final expectedPath = joinStoragePath(
          _videosDir(locations),
          _legacyClipName,
        );
        expect(adopted.videoFilePath, expectedPath);
        expect(File(expectedPath).readAsBytesSync(), _clipBytes);
        expect(File(legacyClip).existsSync(), isFalse);
      },
    );
  });
}
