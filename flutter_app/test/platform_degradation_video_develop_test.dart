// Graceful degradation of background video development on hosts without a
// native decode → grade → encode pipeline (Linux / Windows / unknown).
//
// Only the AVFoundation (iOS / macOS) and Camera2 (Android) plugins behind the
// method channel develop recorded negatives. Everywhere else the camera service
// must report `supportsVideoDevelop == false`, never touch the method channel,
// and fail `developVideoClip` with a typed [HardwareCaptureUnavailableException]
// instead of writing a placeholder file the Darkroom would then try to play.
// A clip restored with a persisted in-flight develop job must not show a
// develop spinner that can never finish on such hosts.
@TestOn('vm')
library;

import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _jobId = 'platform-degradation-job';
const String _recipeJson = '{}';
const String _stockName = 'portra400';
const String _sourceClipName = 'negative.mp4';
const String _outputClipName = 'positive.mp4';
const String _tempDirPrefix = 'filmic_platform_degradation_develop_';
const String _staleJobId = 'stale-develop-job-from-another-host';
const double _staleDevelopProgress = 0.4;
const int _restorePollAttempts = 100;
const Duration _restorePollInterval = Duration(milliseconds: 20);

/// Hosts whose camera service develops clips natively over the method channel.
const Set<HostCameraPlatform> _nativeDevelopPlatforms = <HostCameraPlatform>{
  HostCameraPlatform.ios,
  HostCameraPlatform.macos,
  HostCameraPlatform.android,
};

/// Hosts without a video decoder/encoder wired up: develop must be unavailable.
const Set<HostCameraPlatform> _noDevelopPlatforms = <HostCameraPlatform>{
  HostCameraPlatform.linux,
  HostCameraPlatform.windows,
  HostCameraPlatform.other,
};

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const methods = MethodChannel(HardwareCameraChannelName.methods);

  late Directory tempDir;
  late List<MethodCall> channelCalls;

  setUp(() {
    tempDir = Directory.systemTemp.createTempSync(_tempDirPrefix);
    channelCalls = <MethodCall>[];
    messenger.setMockMethodCallHandler(methods, (call) async {
      channelCalls.add(call);
      return null;
    });
  });

  tearDown(() {
    messenger.setMockMethodCallHandler(methods, null);
    tempDir.deleteSync(recursive: true);
  });

  CrossPlatformCameraService serviceFor(HostCameraPlatform platform) {
    final service = CrossPlatformCameraService(
      controllerOverride: PlatformWebCameraController(
        platformOverride: platform,
        captureCacheDirOverride: tempDir,
      ),
    );
    addTearDown(service.dispose);
    return service;
  }

  group('supportsVideoDevelop per host platform', () {
    for (final platform in _nativeDevelopPlatforms) {
      test('${platform.name} develops clips through its native plugin', () {
        expect(serviceFor(platform).supportsVideoDevelop, isTrue);
      });
    }

    for (final platform in _noDevelopPlatforms) {
      test('${platform.name} reports video develop as unsupported', () {
        expect(serviceFor(platform).supportsVideoDevelop, isFalse);
      });
    }
  });

  group('develop API on hosts without video develop', () {
    for (final platform in _noDevelopPlatforms) {
      test('${platform.name}: developVideoClip fails typed, writes no file, '
          'and never calls the method channel', () async {
        final source = File('${tempDir.path}/$_sourceClipName')
          ..writeAsBytesSync(const <int>[0]);
        final outputPath = '${tempDir.path}/$_outputClipName';
        final service = serviceFor(platform);

        await expectLater(
          service.developVideoClip(
            jobId: _jobId,
            sourcePath: source.path,
            outputPath: outputPath,
            recipeJson: _recipeJson,
            stockName: _stockName,
            logSource: HardwareLogSource.none,
          ),
          throwsA(isA<HardwareCaptureUnavailableException>()),
        );
        expect(
          File(outputPath).existsSync(),
          isFalse,
          reason: 'no placeholder positive may be written',
        );
        expect(await service.videoDevelopProgress(_jobId), isNull);
        await service.cancelVideoDevelop(_jobId);
        expect(channelCalls, isEmpty);
      });
    }
  });

  group('restored clip with a persisted develop job', () {
    setUpAll(() async {
      await FilmicBridgeService.ensureInitialized();
    });

    File videoIndexFile(StorageLocations locations) => File(
      joinStoragePath(
        locations.rollDir,
        StorageConstants.videoRollIndexFileName,
      ),
    );

    List<Map<String, Object?>> readPersistedClips(StorageLocations locations) {
      final decoded =
          jsonDecode(videoIndexFile(locations).readAsStringSync())
              as Map<String, Object?>;
      return (decoded[VideoRollJsonKeys.clips]! as List<Object?>)
          .cast<Map<String, Object?>>();
    }

    /// Rewrites the persisted video index as if a develop job had been in
    /// flight when the app was quit (or the roll came from a phone).
    void injectStaleDevelopJob(StorageLocations locations) {
      final file = videoIndexFile(locations);
      final decoded =
          jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
      final clips = (decoded[VideoRollJsonKeys.clips]! as List<Object?>)
          .cast<Map<String, Object?>>();
      for (final clip in clips) {
        clip[VideoRollJsonKeys.developProgress] = _staleDevelopProgress;
        clip[VideoRollJsonKeys.pendingDevelopJobId] = _staleJobId;
      }
      file.writeAsStringSync(jsonEncode(decoded), flush: true);
    }

    ProviderContainer linuxStudio(StorageLocations locations) {
      final service = serviceFor(HostCameraPlatform.linux);
      return createTestContainer(
        locations: locations,
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
    }

    Future<void> pollUntil(bool Function() condition) async {
      for (var i = 0; i < _restorePollAttempts && !condition(); i++) {
        await Future<void>.delayed(_restorePollInterval);
      }
    }

    test(
      'linux: restoring the roll clears the stale job in memory and on disk',
      () async {
        final locations = createTestStorageLocations();

        final first = linuxStudio(locations);
        await selectCalibrationBench(first);
        final firstController = first.read(
          filmicStudioControllerProvider.notifier,
        );
        firstController.setCaptureMode(CaptureMode.video);
        await firstController.startVideoCapture();
        await firstController.stopVideoCapture();
        final clipId = first
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single
            .id;
        await pollUntil(() => videoIndexFile(locations).existsSync());
        injectStaleDevelopJob(locations);
        expect(
          readPersistedClips(
            locations,
          ).single[VideoRollJsonKeys.developProgress],
          _staleDevelopProgress,
        );

        // "Restart" on the same storage with a host that cannot develop video.
        final restarted = linuxStudio(locations);
        VideoRollItem? restoredClip() => restarted
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .where((clip) => clip.id == clipId)
            .firstOrNull;
        await pollUntil(() {
          final clip = restoredClip();
          return clip != null &&
              !clip.isDeveloping &&
              clip.pendingDevelopJobId == null &&
              !readPersistedClips(
                locations,
              ).single.containsKey(VideoRollJsonKeys.developProgress);
        });

        final clip = restoredClip();
        expect(clip, isNotNull, reason: 'the clip is restored from disk');
        expect(
          clip!.isDeveloping,
          isFalse,
          reason: 'no develop spinner that can never finish',
        );
        expect(clip.pendingDevelopJobId, isNull);
        expect(clip.developedVideoPath, isNull);
        final persisted = readPersistedClips(locations).single;
        expect(
          persisted.containsKey(VideoRollJsonKeys.developProgress),
          isFalse,
          reason: 'cleared state is persisted',
        );
        expect(
          persisted.containsKey(VideoRollJsonKeys.pendingDevelopJobId),
          isFalse,
        );
      },
    );
  });
}
