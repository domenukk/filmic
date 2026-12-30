import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/utils/error_sanitizer.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CrossPlatformCameraService, RecordedVideoClip;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _scratchRootPrefix = 'filmic_scratch_';
const String _legacyRedevelopSuffix = '.redev.jpg';
const String _firstFrameId = 'FRM-0001';
const String _clipFileName = 'VID-CAP.mp4';
const Duration _recordingElapsed = Duration(seconds: 3);
const int _clipWidth = 1920;
const int _clipHeight = 1080;
const int _clipFps = 30;
final Uint8List _clipBytes = Uint8List.fromList(<int>[0, 0, 0, 1]);

/// Camera service that reports a running native recording and lets each test
/// choose which mid-recording features the "native plugin" supports.
class _RecordingCapabilityCameraService extends CrossPlatformCameraService {
  _RecordingCapabilityCameraService({
    required this.rollDir,
    required this.canSwitchWhileRecording,
    required this.canShootStillWhileRecording,
  });

  final String rollDir;
  final bool canSwitchWhileRecording;
  final bool canShootStillWhileRecording;

  /// A native recording is running (the bench controller never starts one).
  bool _recording = true;

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get supportsCameraSwitchWhileRecording => canSwitchWhileRecording;

  @override
  bool get supportsStillCaptureWhileRecording => canShootStillWhileRecording;

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final clip = File(joinStoragePath(rollDir, _clipFileName))
      ..writeAsBytesSync(_clipBytes);
    return RecordedVideoClip(
      videoFilePath: clip.path,
      posterBmpBytes: Uint8List(0),
      width: _clipWidth,
      height: _clipHeight,
      fps: _clipFps,
      durationMs: _recordingElapsed.inMilliseconds,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }
}

Future<ProviderContainer> _recordingContainer({
  required bool canSwitchWhileRecording,
  required bool canShootStillWhileRecording,
}) async {
  final locations = createTestStorageLocations();
  final container = createTestContainer(
    locations: locations,
    extraOverrides: <Override>[
      crossPlatformCameraServiceProvider.overrideWithValue(
        _RecordingCapabilityCameraService(
          rollDir: locations.rollDir,
          canSwitchWhileRecording: canSwitchWhileRecording,
          canShootStillWhileRecording: canShootStillWhileRecording,
        ),
      ),
    ],
  );
  await selectCalibrationBench(container);
  return container;
}

/// Starts a quick-video recording from photo mode (the red REC button path).
Future<void> _startQuickVideo(ProviderContainer container) async {
  final controller = container.read(filmicStudioControllerProvider.notifier)
    ..setCaptureMode(CaptureMode.photo);
  await controller.startVideoCapture();
  controller.advanceRecordingElapsed(_recordingElapsed);
}

List<FileSystemEntity> _legacyRedevelopFiles(StorageLocations locations) =>
    Directory(locations.rollDir)
        .listSync(recursive: true)
        .where((entity) => entity.path.endsWith(_legacyRedevelopSuffix))
        .toList();

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Re-developing a restored RAW frame', () {
    test('streams the roll negative, updates the photo, and leaves no scratch '
        'or sidecar JPEG behind', () async {
      final locations = createTestStorageLocations();
      final scratchRoot = Directory.systemTemp.createTempSync(
        _scratchRootPrefix,
      );
      addTearDown(() => scratchRoot.deleteSync(recursive: true));

      final first = createTestContainer(locations: locations);
      await selectCalibrationBench(first);
      first
          .read(filmicStudioControllerProvider.notifier)
          .selectCaptureMode(CaptureMode.singleRawDng);
      await first
          .read(filmicStudioControllerProvider.notifier)
          .triggerShutterCapture();
      final shot = first.read(filmicStudioControllerProvider).capturedRoll;
      expect(shot.single.summary.hasNegative, isTrue);
      final otherStock = shot.single.stockPreset.id == FilmStockId.classicBw
          ? FilmStockId.tungsten800T
          : FilmStockId.classicBw;

      // App restart: the in-memory capture cache is gone, only the roll is left.
      final restarted = createTestContainer(locations: locations);
      final controller = restarted.read(
        filmicStudioControllerProvider.notifier,
      );
      expect(
        restarted.read(filmicStudioControllerProvider).capturedRoll.single.id,
        _firstFrameId,
      );
      await selectCalibrationBench(restarted);
      controller
        ..selectCapturedFrame(0)
        ..selectFilmStock(otherStock);

      await IOOverrides.runZoned(
        () => controller.redevelopSelectedCaptureWithActiveRecipe(),
        getSystemTempDirectory: () => scratchRoot,
      );

      final state = restarted.read(filmicStudioControllerProvider);
      expect(state.captureStatus, isA<CaptureStatusSucceeded>());
      expect(state.capturedRoll.single.stockPreset.id, otherStock);
      expect(
        scratchRoot.listSync(),
        isEmpty,
        reason: 'the scratch JPEG must be deleted once persisted',
      );
      expect(_legacyRedevelopFiles(locations), isEmpty);
    });

    test(
      'a restored film-JPEG frame keeps its framing (no second crop/rotate)',
      () async {
        final locations = createTestStorageLocations();
        final first = createTestContainer(locations: locations);
        await selectCalibrationBench(first);
        first
            .read(filmicStudioControllerProvider.notifier)
            .selectCaptureMode(CaptureMode.singleFilmJpeg);
        await first
            .read(filmicStudioControllerProvider.notifier)
            .triggerShutterCapture();
        final before = first
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .single;
        expect(before.summary.hasNegative, isFalse);

        final restarted = createTestContainer(locations: locations);
        await selectCalibrationBench(restarted);
        final controller = restarted.read(
          filmicStudioControllerProvider.notifier,
        )..selectCapturedFrame(0);
        await controller.redevelopSelectedCaptureWithActiveRecipe();

        final after = restarted
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .single;
        expect(after.summary.width, before.summary.width);
        expect(after.summary.height, before.summary.height);
        expect(_legacyRedevelopFiles(locations), isEmpty);
      },
    );
  });

  group('CaptureError messages', () {
    test('are readable instead of "Instance of CaptureError"', () {
      const error = CaptureError(
        kind: CaptureErrorKind.io,
        detail: "writing '/x/y.jpg' failed: No such file or directory",
      );
      expect(
        describeCaptureError(error),
        "io: writing '/x/y.jpg' failed: No such file or directory",
      );
      expect(
        FilmicErrorSanitizer.sanitize(error),
        isNot(contains('Instance of')),
      );
    });
  });

  group('Mid-recording camera features follow native capabilities', () {
    test(
      'flip is refused while recording when the camera cannot switch',
      () async {
        final container = await _recordingContainer(
          canSwitchWhileRecording: false,
          canShootStillWhileRecording: false,
        );
        await _startQuickVideo(container);
        final facing = container
            .read(filmicStudioControllerProvider)
            .hardwareCapabilities
            .lensFacing;

        await container
            .read(filmicStudioControllerProvider.notifier)
            .flipCameraLensFacing();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.recordingState, isA<RecordingActive>());
        expect(state.hardwareCapabilities.lensFacing, facing);
      },
    );

    test('flip works while recording when the camera supports it', () async {
      final container = await _recordingContainer(
        canSwitchWhileRecording: true,
        canShootStillWhileRecording: false,
      );
      await _startQuickVideo(container);
      final facing = container
          .read(filmicStudioControllerProvider)
          .hardwareCapabilities
          .lensFacing;

      await container
          .read(filmicStudioControllerProvider.notifier)
          .flipCameraLensFacing();

      final state = container.read(filmicStudioControllerProvider);
      expect(state.recordingState, isA<RecordingActive>());
      expect(state.hardwareCapabilities.lensFacing, isNot(facing));
    });

    test(
      'physical camera and focal stop routing switch while recording when supported',
      () async {
        final container = await _recordingContainer(
          canSwitchWhileRecording: true,
          canShootStillWhileRecording: false,
        );
        await _startQuickVideo(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectPhysicalCameraDevice('cam-tele-3');
        var state = container.read(filmicStudioControllerProvider);
        expect(state.recordingState, isA<RecordingActive>());
        expect(state.focusExposureHud.activePhysicalCameraId, 'cam-tele-3');

        final otherStop = state.focalStops.firstWhere(
          (stop) => stop.physicalCameraId != 'cam-tele-3',
        );
        controller.selectFocalStop(otherStop);
        await pumpEventQueue();
        state = container.read(filmicStudioControllerProvider);
        expect(state.recordingState, isA<RecordingActive>());
        expect(
          state.focusExposureHud.activePhysicalCameraId,
          otherStop.physicalCameraId,
        );
      },
    );

    test(
      'the shutter takes a still and keeps recording when supported',
      () async {
        final container = await _recordingContainer(
          canSwitchWhileRecording: false,
          canShootStillWhileRecording: true,
        );
        await _startQuickVideo(container);

        await container
            .read(filmicStudioControllerProvider.notifier)
            .triggerShutterCapture();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, hasLength(1));
        expect(state.recordingState, isA<RecordingActive>());
      },
    );

    test(
      'the shutter stops the recording when stills are unsupported',
      () async {
        final container = await _recordingContainer(
          canSwitchWhileRecording: false,
          canShootStillWhileRecording: false,
        );
        await _startQuickVideo(container);

        await container
            .read(filmicStudioControllerProvider.notifier)
            .triggerShutterCapture();
        await pumpEventQueue();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, isEmpty);
        expect(state.recordingState, isNot(isA<RecordingActive>()));
      },
    );
  });
}
