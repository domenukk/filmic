import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/rust/capture/transform.dart' as rust_transform;
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:filmic/src/services/system_photo_library.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _testCameraId = 'cam_video_rec_0';
const String _testDeviceMake = 'Generic';
const String _testDeviceModel = 'VideoRecoveryRig';
const String _testCfaPattern = 'RGGB';
const int _testSensorWidth = 3840;
const int _testSensorHeight = 2160;
const int _testClipWidth = 1920;
const int _testClipHeight = 1080;
const int _testClipFps = 30;
const int _testRecoveredDurationMs = 2450;
const int _testClipOrientationDeg = 90;
const int _testDevelopedFrames = 74;
const int _testDevelopElapsedMs = 320;
const int _testDefaultJpegQuality = 88;
const double _testShutterSpeedS = 1.0 / 60.0;
const double _testFocusDistanceM = 2.0;
const double _testGpsLat = 47.3769;
const double _testGpsLon = 8.5417;
const double _testGpsAltM = 408.0;
const double _testGpsTolerance = 1e-4;
const double _testCustomLutMix = 0.65;
const double _testRecipeTemperatureK = 6200.0;
const double _testFloatTolerance = 1e-3;
const String _testSavedLutId = 'lut_cinema_warm_01';
const String _testMediaStoreVideoUriPrefix =
    'content://media/external/video/media/';
const String _testMediaStoreFolder = 'DCIM/Filmic';
const String _testVideo1Id = 'VID-0001';
const String _testDevelopJobId = 'VID-0001-job42';
const String _testUnshiftedFrameId = 'FRM-0001';
const String _testShiftedAliasFrameId = 'FRM-0005';
const String _testUnrelatedFrameId = 'FRM-0009';
const String _testPendingJobA = 'pcap_sym_job_a';
const String _testPendingJobB = 'pcap_sym_job_b';
const Duration _testAsyncSettleDelay = Duration(milliseconds: 40);
const List<int> _testMp4SentinelBytes = <int>[
  0x00,
  0x00,
  0x00,
  0x18,
  0x66,
  0x74,
  0x79,
  0x70,
  0x69,
  0x73,
  0x6F,
  0x36,
];

final DateTime _testFixedCaptureUtc = DateTime.utc(2026, 8, 20, 16, 45, 12);

final class _VideoRecoveryFakeCameraService extends CrossPlatformCameraService {
  _VideoRecoveryFakeCameraService({
    required this.videosDir,
  });

  final String videosDir;
  bool streaming = true;
  bool _recording = false;
  bool returnNullFromInspect = false;
  Completer<void>? startVideoRecordingGate;
  StartedVideoRecordingInfo? _lastStarted;
  final Map<String, RecoveredVideoClipInspection> inspectionsByPath =
      <String, RecoveredVideoClipInspection>{};
  final List<String> developCalls = <String>[];
  final List<String> deletedPaths = <String>[];

  @override
  HardwareCameraCapabilities get capabilities =>
      const HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        cameraId: _testCameraId,
        activePhysicalCameraId: _testCameraId,
        deviceMake: _testDeviceMake,
        deviceModel: _testDeviceModel,
        cfaPattern: _testCfaPattern,
        sensorWidth: _testSensorWidth,
        sensorHeight: _testSensorHeight,
        lensFacing: CameraLensFacing.back,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.standard,
        supportedLogSource: HardwareLogSource.hlg10,
        supports10BitHdrEncode: true,
      );

  @override
  bool get isLiveCameraStreaming => streaming;

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get supportsVideoDevelop => true;

  @override
  StartedVideoRecordingInfo? get lastStartedVideoRecording => _lastStarted;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
        started: streaming,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    streaming = true;
    return true;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    final gate = startVideoRecordingGate;
    if (gate != null) {
      await gate.future;
    }
    final outDir = Directory(request.outputDirectory ?? videosDir);
    if (!outDir.existsSync()) {
      outDir.createSync(recursive: true);
    }
    final stem =
        'filmic_video_${_testFixedCaptureUtc.millisecondsSinceEpoch}_${request.record10BitLog ? 'log10' : 'sdr'}';
    final videoPath = joinStoragePath(outDir.path, '$stem.mp4');
    final xmpPath = joinStoragePath(outDir.path, '$stem.xmp');
    File(videoPath).writeAsBytesSync(_testMp4SentinelBytes, flush: true);
    File(xmpPath).writeAsStringSync('<x:xmpmeta/>', flush: true);
    _recording = true;
    _lastStarted = StartedVideoRecordingInfo(
      videoFilePath: videoPath,
      xmpSidecarPath: xmpPath,
      width: request.width,
      height: request.height,
      fps: request.fpsValue,
      orientationDegrees: request.orientationDegrees,
      is10BitLog: request.record10BitLog,
      logSource: request.logSource,
    );
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final info = _lastStarted!;
    return RecordedVideoClip(
      videoFilePath: info.videoFilePath,
      xmpSidecarPath: info.xmpSidecarPath,
      posterBmpBytes: encodeSolidPosterBmp(),
      width: info.width,
      height: info.height,
      fps: info.fps,
      durationMs: _testRecoveredDurationMs,
      droppedFrames: 0,
      orientationDegrees: info.orientationDegrees,
      is10BitLog: info.is10BitLog,
      logSource: info.logSource,
    );
  }

  @override
  Future<RecoveredVideoClipInspection?> inspectVideoClip(String path) async {
    if (returnNullFromInspect) {
      return null;
    }
    final normalized = path.replaceAll(r'\', '/');
    for (final entry in inspectionsByPath.entries) {
      if (entry.key.replaceAll(r'\', '/') == normalized) {
        return entry.value;
      }
    }
    final file = File(path);
    if (!file.existsSync() || file.lengthSync() <= 0) {
      return RecoveredVideoClipInspection.invalid();
    }
    return RecoveredVideoClipInspection.invalid();
  }

  @override
  Future<bool> hasCompletedVideoFile(String path) async {
    final file = File(path);
    return file.existsSync() &&
        file.lengthSync() > 0 &&
        !File('$path.part.mp4').existsSync();
  }

  @override
  Future<void> deleteVideoFile(String path) async {
    deletedPaths.add(path);
    final file = File(path);
    if (file.existsSync()) {
      file.deleteSync();
    }
  }

  @override
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    required String stockName,
    required HardwareLogSource logSource,
  }) async {
    developCalls.add(jobId);
    final outFile = File(outputPath);
    outFile.parent.createSync(recursive: true);
    outFile.writeAsBytesSync(_testMp4SentinelBytes, flush: true);
    return DevelopedVideoClip(
      videoFilePath: outputPath,
      frames: _testDevelopedFrames,
      elapsed: const Duration(milliseconds: _testDevelopElapsedMs),
      posterBmpBytes: encodeSolidPosterBmp(),
    );
  }
}

final class _SpyVideoLibraryService extends SystemPhotoLibraryService {
  _SpyVideoLibraryService({required String exportsDir})
      : super(picturesDirOverride: exportsDir);

  final List<({String basename, String? videoPath, String? replaceUri})>
      savedVideos =
      <({String basename, String? videoPath, String? replaceUri})>[];
  int _nextId = 100;

  @override
  Future<SystemLibrarySaveResult> saveVideo({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
  }) async {
    final effectiveStem = basename ?? stem ?? 'FMC_VIDEO';
    savedVideos.add(
      (
        basename: effectiveStem,
        videoPath: videoPath,
        replaceUri: activeSaveReplaceVideoUri,
      ),
    );
    final uri = activeSaveReplaceVideoUri ??
        '$_testMediaStoreVideoUriPrefix${_nextId++}';
    return SystemLibrarySaveResult(
      saved: true,
      basename: effectiveStem,
      destinationFolder: _testMediaStoreFolder,
      savedVideoLocation: uri,
    );
  }

  @override
  Future<({int deletedCount, bool hadUnresolvedNativeUris})>
      deleteExportedCaptureDetailed({
    required String basename,
    List<String> savedUris = const <String>[],
    String? protectedDirectoryPrefix,
  }) async =>
          (deletedCount: savedUris.length, hadUnresolvedNativeUris: false);
}

File _pendingVideoWalFile(StorageLocations locations) => File(
      joinStoragePath(
        locations.rollDir,
        StorageConstants.pendingVideoRecordingFileName,
      ),
    );

VideoRollItem _buildPersistedVideoClip({
  required FilmicBridgeService bridge,
  required String id,
  required String videoFilePath,
  String? developedVideoPath,
  String? pendingDevelopJobId,
  String? savedVideoLibraryUri,
  bool pendingLibraryAutoSave = false,
  FilmStockId stockId = FilmStockId.chrome64,
}) =>
    VideoRollItem(
      id: id,
      capturedAt: _testFixedCaptureUtc,
      utcOffsetMinutes: 0,
      videoFilePath: videoFilePath,
      fileStatus: VideoClipFileStatus.recorded,
      posterBmpBytes: encodeSolidPosterBmp(),
      width: _testClipWidth,
      height: _testClipHeight,
      fps: _testClipFps,
      duration: const Duration(milliseconds: _testRecoveredDurationMs),
      droppedFrames: 0,
      is10BitLog: false,
      logSourceLabel: 'Rec.709',
      stockId: stockId,
      recipeSnapshot: bridge.sanitize(bridge.presetForStock(stockId).recipe),
      developedVideoPath: developedVideoPath,
      pendingDevelopJobId: pendingDevelopJobId,
      savedVideoLibraryUri: savedVideoLibraryUri,
      pendingLibraryAutoSave: pendingLibraryAutoSave,
      exportBasename: 'FMC_20260820_164512',
    );

Future<void> _seedVideoRollOnDisk({
  required StorageLocations locations,
  required FilmicBridgeService bridge,
  required List<VideoRollItem> clips,
}) async {
  final store = CaptureRollStore(
    blobs: openCaptureRollBlobs(locations),
    bridge: bridge,
  );
  await store.persistVideoRoll(clips);
}

Future<void> _settleVideoDevelopAndAutoSave(
  FilmicStudioController controller,
) async {
  await controller.waitForPendingCaptureFlushes();
  await Future<void>.delayed(_testAsyncSettleDelay);
  await controller.waitForPendingCaptureFlushes();
  await Future<void>.delayed(_testAsyncSettleDelay);
}

void main() {
  const bridge = FilmicBridgeService();

  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S92.10: Crash-safe video recording & guaranteed auto-save', () {
    test(
      '1. mid-recording kill adopts VID-XXXX with exact stock/recipe/GPS/LUT/poster, keeps viewfinder FGS-free, and resumes+auto-saves on Darkroom open',
      () async {
        final locations = createTestStorageLocations();
        const expectedGps = GpsCoordinates(
          latitudeDeg: _testGpsLat,
          longitudeDeg: _testGpsLon,
          altitudeM: _testGpsAltM,
        );
        final mockGps = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.locked(expectedGps),
          permissionGrantedOverride: true,
        );
        final cam1 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib1 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);

        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam1),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib1),
            gpsLocationOverride(mockGps),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.waitForPendingCaptureFlushes();
        await ctrl1.connectLiveCamera();
        ctrl1.setCaptureMode(CaptureMode.video);
        ctrl1.selectFilmStock(FilmStockId.golden200);
        ctrl1.selectPushPullStop(FilmPushPullStop.push1);
        final modifiedRecipe = bridge.sanitize(
          container1
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(temperature: _testRecipeTemperatureK),
        );
        ctrl1.updateRecipe(modifiedRecipe);
        ctrl1.setCustomLutMixStrength(_testCustomLutMix);
        ctrl1.setGpsTaggingMode(GpsTaggingMode.on);
        await ctrl1.refreshGpsLocation();

        await ctrl1.startVideoCapture(
          width: _testClipWidth,
          height: _testClipHeight,
          fps: _testClipFps,
        );

        final walFile = _pendingVideoWalFile(locations);
        expect(
          walFile.existsSync(),
          isTrue,
          reason: 'startVideoCapture must persist pending_video_recording.json',
        );
        final startedInfo = cam1.lastStartedVideoRecording;
        expect(startedInfo, isNotNull);
        final liveVideoPath = startedInfo!.videoFilePath;
        expect(File(liveVideoPath).existsSync(), isTrue);

        // Also stamp a saved LUT ID onto the WAL entry to confirm LUT preservation round-trip.
        final walStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final persistedWal = await walStore.loadPendingVideoRecording();
        expect(persistedWal, isNotNull);
        expect(
          persistedWal!.videoFilePath.startsWith(
            '${StorageConstants.videoNegativesSubdir}/',
          ),
          isTrue,
          reason:
              'Paths inside rollDir must be stored relative for iOS container rebasing',
        );
        await walStore.persistPendingVideoRecording(
          PendingVideoRecordingEntry(
            videoFilePath: persistedWal.videoFilePath,
            xmpSidecarPath: persistedWal.xmpSidecarPath,
            capturedAtEpochMs: persistedWal.capturedAtEpochMs,
            utcOffsetMinutes: persistedWal.utcOffsetMinutes,
            width: persistedWal.width,
            height: persistedWal.height,
            fps: persistedWal.fps,
            orientationDegrees: persistedWal.orientationDegrees,
            is10BitLog: persistedWal.is10BitLog,
            logSource: persistedWal.logSource,
            logSourceLabel: persistedWal.logSourceLabel,
            stockId: persistedWal.stockId,
            pushPullStop: persistedWal.pushPullStop,
            recipeJson: persistedWal.recipeJson,
            savedCubeLutId: _testSavedLutId,
            customLutMixStrength: _testCustomLutMix,
            gps: persistedWal.gps,
          ),
        );

        // Simulate hard OS SIGKILL while actively recording: dispose WITHOUT stopVideoCapture().
        container1.dispose();

        // Cold reopen into live camera viewfinder.
        final expectedPoster = encodeSolidPosterBmp(
          width: 32,
          height: 18,
          r: 180,
          g: 120,
          b: 60,
        );
        final cam2 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        )..inspectionsByPath[liveVideoPath] = RecoveredVideoClipInspection(
            valid: true,
            width: _testClipWidth,
            height: _testClipHeight,
            fps: _testClipFps,
            durationMs: _testRecoveredDurationMs,
            orientationDegrees: _testClipOrientationDeg,
            posterBmpBytes: expectedPoster,
          );
        final lib2 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container2 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam2),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib2),
            gpsLocationOverride(mockGps),
          ],
        );
        addTearDown(container2.dispose);

        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl2);

        final restoredState = container2.read(filmicStudioControllerProvider);
        expect(restoredState.activeWorkspace, WorkspaceTab.viewfinder);
        expect(
          cam2.developCalls,
          isEmpty,
          reason:
              'Cold launch into live camera viewfinder must stay 100% FGS-free',
        );
        expect(
          walFile.existsSync(),
          isFalse,
          reason:
              'pending_video_recording.json must clear after video_roll_index.json commit',
        );
        expect(restoredState.capturedVideoClips, hasLength(1));

        final recovered = restoredState.capturedVideoClips.single;
        expect(recovered.id, _testVideo1Id);
        expect(recovered.stockId, FilmStockId.golden200);
        expect(recovered.pushPullStop, FilmPushPullStop.push1);
        expect(
          recovered.recipeSnapshot.temperature,
          closeTo(_testRecipeTemperatureK, _testFloatTolerance),
        );
        expect(recovered.capturedAt, _testFixedCaptureUtc);
        expect(recovered.gps, isNotNull);
        expect(
          recovered.gps!.latitudeDeg,
          closeTo(_testGpsLat, _testGpsTolerance),
        );
        expect(
          recovered.gps!.longitudeDeg,
          closeTo(_testGpsLon, _testGpsTolerance),
        );
        expect(recovered.savedCubeLutId, _testSavedLutId);
        expect(
          recovered.customLutMixStrength,
          closeTo(_testCustomLutMix, _testFloatTolerance),
        );
        expect(
          recovered.duration,
          const Duration(milliseconds: _testRecoveredDurationMs),
        );
        expect(recovered.fps, _testClipFps);
        expect(recovered.posterBmpBytes, expectedPoster);
        expect(recovered.pendingDevelopJobId, isNotNull);
        expect(recovered.pendingLibraryAutoSave, isTrue);

        // Opening live-camera Film Lab keeps blocking automatic background video
        // development so live grading & concept guides avoid FGS/GPU contention.
        ctrl2.selectWorkspace(WorkspaceTab.filmLab);
        await Future<void>.delayed(Duration.zero);
        expect(cam2.developCalls, isEmpty);

        // Leaving live-camera Film Lab for Darkroom resumes grading and
        // automatically saves to system library.
        ctrl2.selectWorkspace(WorkspaceTab.darkroom);
        await _settleVideoDevelopAndAutoSave(ctrl2);

        expect(cam2.developCalls, hasLength(1));
        expect(lib2.savedVideos, hasLength(1));
        final graded = container2
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(graded.developedVideoPath, isNotNull);
        expect(graded.pendingDevelopJobId, isNull);
        expect(graded.isSavedToLibrary, isTrue);
        expect(graded.pendingLibraryAutoSave, isFalse);
      },
    );

    test(
      '2. mid-recording kill <1s (invalid clip) deletes partial video & sidecar cleanly with zero ghost clip',
      () async {
        final locations = createTestStorageLocations();
        final videosDir = Directory(locations.videoNegativesDir)
          ..createSync(recursive: true);
        final partialVideo = File(
          joinStoragePath(videosDir.path, 'filmic_video_short_sdr.mp4'),
        )..writeAsBytesSync(<int>[0x00, 0x01]);
        final partialXmp = File(
          joinStoragePath(videosDir.path, 'filmic_video_short_sdr.xmp'),
        )..writeAsStringSync('<x:xmpmeta/>');

        final walStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        await walStore.persistPendingVideoRecording(
          PendingVideoRecordingEntry(
            videoFilePath: PendingVideoRecordingEntry.relativizeUnderRollDir(
              partialVideo.path,
              locations.rollDir,
            ),
            xmpSidecarPath: PendingVideoRecordingEntry.relativizeUnderRollDir(
              partialXmp.path,
              locations.rollDir,
            ),
            capturedAtEpochMs: _testFixedCaptureUtc.millisecondsSinceEpoch,
            utcOffsetMinutes: 0,
            width: _testClipWidth,
            height: _testClipHeight,
            fps: _testClipFps,
            orientationDegrees: 0,
            is10BitLog: false,
            logSource: HardwareLogSource.none,
            logSourceLabel: 'Rec.709',
            stockId: FilmStockId.chrome64,
            recipeJson: bridge.toJson(
              bridge.presetForStock(FilmStockId.chrome64).recipe,
            ),
          ),
        );

        final cam = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        )..inspectionsByPath[partialVideo.path] =
            RecoveredVideoClipInspection.invalid();
        final lib = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl);

        expect(
          container.read(filmicStudioControllerProvider).capturedVideoClips,
          isEmpty,
        );
        expect(partialVideo.existsSync(), isFalse);
        expect(partialXmp.existsSync(), isFalse);
        expect(_pendingVideoWalFile(locations).existsSync(), isFalse);
        expect(lib.savedVideos, isEmpty);
      },
    );

    test(
      '3. post-kill reconciled completed *_dev_<job>.mp4 links developedVideoPath AND finishes gallery auto-save with zero redundant develop',
      () async {
        final locations = createTestStorageLocations();
        final videosDir = Directory(locations.videoNegativesDir)
          ..createSync(recursive: true);
        final sourcePath =
            joinStoragePath(videosDir.path, 'filmic_video_rec3_sdr.mp4');
        File(sourcePath).writeAsBytesSync(_testMp4SentinelBytes, flush: true);
        final developedPath =
            FilmicStudioControllerVideoDevelopX.developedClipPathForPlatform(
          sourcePath,
          _testDevelopJobId,
        );
        File(developedPath)
            .writeAsBytesSync(_testMp4SentinelBytes, flush: true);

        await _seedVideoRollOnDisk(
          locations: locations,
          bridge: bridge,
          clips: <VideoRollItem>[
            _buildPersistedVideoClip(
              bridge: bridge,
              id: _testVideo1Id,
              videoFilePath: sourcePath,
              pendingDevelopJobId: _testDevelopJobId,
              pendingLibraryAutoSave: true,
            ),
          ],
        );

        final cam = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl);

        final clip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(clip.developedVideoPath, developedPath);
        expect(clip.pendingDevelopJobId, isNull);
        expect(clip.isSavedToLibrary, isTrue);
        expect(clip.pendingLibraryAutoSave, isFalse);
        expect(cam.developCalls, isEmpty);
        expect(lib.savedVideos, hasLength(1));
        expect(lib.savedVideos.single.videoPath, developedPath);
      },
    );

    test(
      '4. killed post-video_roll_index.json pre-MediaStore auto-save completes gallery save with zero duplicate clips',
      () async {
        final locations = createTestStorageLocations();
        final videosDir = Directory(locations.videoNegativesDir)
          ..createSync(recursive: true);
        final sourcePath =
            joinStoragePath(videosDir.path, 'filmic_video_rec4_sdr.mp4');
        final developedPath =
            joinStoragePath(videosDir.path, 'filmic_video_rec4_sdr_dev_99.mp4');
        File(sourcePath).writeAsBytesSync(_testMp4SentinelBytes, flush: true);
        File(developedPath)
            .writeAsBytesSync(_testMp4SentinelBytes, flush: true);

        await _seedVideoRollOnDisk(
          locations: locations,
          bridge: bridge,
          clips: <VideoRollItem>[
            _buildPersistedVideoClip(
              bridge: bridge,
              id: _testVideo1Id,
              videoFilePath: sourcePath,
              developedVideoPath: developedPath,
              pendingLibraryAutoSave: true,
            ),
          ],
        );

        final cam = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl);

        final clips =
            container.read(filmicStudioControllerProvider).capturedVideoClips;
        expect(clips, hasLength(1));
        expect(clips.single.isSavedToLibrary, isTrue);
        expect(clips.single.pendingLibraryAutoSave, isFalse);
        expect(lib.savedVideos, hasLength(1));
        expect(cam.developCalls, isEmpty);
      },
    );

    test(
      '5. explicit removeVideoClipExportById clears pendingLibraryAutoSave so cold reopen NEVER re-saves removed export',
      () async {
        final locations = createTestStorageLocations();
        final videosDir = Directory(locations.videoNegativesDir)
          ..createSync(recursive: true);
        final sourcePath =
            joinStoragePath(videosDir.path, 'filmic_video_rec5_sdr.mp4');
        final developedPath =
            joinStoragePath(videosDir.path, 'filmic_video_rec5_sdr_dev_11.mp4');
        File(sourcePath).writeAsBytesSync(_testMp4SentinelBytes, flush: true);
        File(developedPath)
            .writeAsBytesSync(_testMp4SentinelBytes, flush: true);

        await _seedVideoRollOnDisk(
          locations: locations,
          bridge: bridge,
          clips: <VideoRollItem>[
            _buildPersistedVideoClip(
              bridge: bridge,
              id: _testVideo1Id,
              videoFilePath: sourcePath,
              developedVideoPath: developedPath,
              savedVideoLibraryUri: '${_testMediaStoreVideoUriPrefix}77',
              pendingLibraryAutoSave: true,
            ),
          ],
        );

        final cam1 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib1 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam1),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib1),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl1);

        final removed = await ctrl1.removeVideoClipExportById(_testVideo1Id);
        expect(removed, isTrue);
        final afterRemove = container1
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(afterRemove.isSavedToLibrary, isFalse);
        expect(afterRemove.pendingLibraryAutoSave, isFalse);
        container1.dispose();

        // Cold reopen must NOT re-save the removed export.
        final cam2 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib2 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container2 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam2),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib2),
          ],
        );
        addTearDown(container2.dispose);

        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl2);

        final reopened = container2
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(reopened.isSavedToLibrary, isFalse);
        expect(reopened.pendingLibraryAutoSave, isFalse);
        expect(lib2.savedVideos, isEmpty);
      },
    );

    test(
      '6. killed mid-video-develop stays FGS-free on live camera viewfinder and resumes+grades+auto-saves when entering Darkroom',
      () async {
        final locations = createTestStorageLocations();
        final videosDir = Directory(locations.videoNegativesDir)
          ..createSync(recursive: true);
        final sourcePath =
            joinStoragePath(videosDir.path, 'filmic_video_rec6_sdr.mp4');
        File(sourcePath).writeAsBytesSync(_testMp4SentinelBytes, flush: true);

        await _seedVideoRollOnDisk(
          locations: locations,
          bridge: bridge,
          clips: <VideoRollItem>[
            _buildPersistedVideoClip(
              bridge: bridge,
              id: _testVideo1Id,
              videoFilePath: sourcePath,
              pendingDevelopJobId: _testDevelopJobId,
              pendingLibraryAutoSave: true,
            ),
          ],
        );

        final cam = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib),
          ],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl);

        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          WorkspaceTab.viewfinder,
        );
        expect(cam.developCalls, isEmpty);
        expect(lib.savedVideos, isEmpty);

        // Live-camera Film Lab stays deferred; leaving directly via
        // finishPhotoEdit (bypassing selectWorkspace) triggers state-setter SSoT.
        ctrl.selectWorkspace(WorkspaceTab.filmLab);
        await Future<void>.delayed(Duration.zero);
        expect(cam.developCalls, isEmpty);

        ctrl.finishPhotoEdit(
            keepChanges: true, returnTo: WorkspaceTab.darkroom);
        await _settleVideoDevelopAndAutoSave(ctrl);

        expect(cam.developCalls, <String>[_testDevelopJobId]);
        expect(lib.savedVideos, hasLength(1));
        final finished = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(finished.developedVideoPath, isNotNull);
        expect(finished.pendingDevelopJobId, isNull);
        expect(finished.isSavedToLibrary, isTrue);
        expect(finished.pendingLibraryAutoSave, isFalse);
      },
    );

    test(
      '7. S92.9 P2 symmetry: committingFrameId rejects colons and _untrackPendingPhotoJob clears every alias key for jobId',
      () async {
        final preset = bridge.presetForStock(FilmStockId.chrome64);
        final recipeJson = bridge.toJson(preset.recipe);
        final baseEntry = PendingPhotoCaptureEntry(
          jobId: _testPendingJobA,
          frameId: _testUnshiftedFrameId,
          storageKind: PendingCaptureStorageKind.rollFile,
          inputBlobKeys: <String>[
            PendingPhotoCaptureIndexCodec.inputBlobKey(
              _testPendingJobA,
              0,
              'dng',
            ),
          ],
          mergeInputs: false,
          mode: CaptureMode.singleRawDng,
          recordedMode: CaptureMode.singleRawDng,
          captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          stockId: FilmStockId.chrome64,
          effectiveRecipeJson: recipeJson,
          baseRecipeJson: recipeJson,
          finishing: const CaptureFinishing(
            framing: FramingSpec(cropFactor: 1.0, aspect: AspectFrame.native),
            orientation: rust_transform.TiffOrientation.topLeft,
            output: OutputResolution.native,
          ),
          captureOrientation: CaptureOrientation.deg0,
          lensFocalMm: 28.0,
          cropFactor: 1.0,
          shutterSpeedS: _testShutterSpeedS,
          focusDistanceM: _testFocusDistanceM,
          hasCalibratedFocalLength: true,
          pushPullStop: FilmPushPullStop.boxSpeed,
          capturedAtEpochMs: _testFixedCaptureUtc.millisecondsSinceEpoch,
          utcOffsetMinutes: 0,
          photoFormat: PhotoFileFormat.jpeg,
          photoQuality: _testDefaultJpegQuality,
          cameraMake: _testDeviceMake,
          cameraModel: _testDeviceModel,
          rollExposureAlreadyReserved: false,
          committingFrameId: _testUnshiftedFrameId,
          createdAtEpochMs: _testFixedCaptureUtc.millisecondsSinceEpoch,
        );

        final validDecoded =
            PendingPhotoCaptureEntry.tryFromJson(baseEntry.toJson());
        expect(validDecoded, isNotNull);
        expect(validDecoded!.committingFrameId, _testUnshiftedFrameId);

        final colonInjectedJson = <String, Object?>{
          ...baseEntry.toJson(),
          'committingFrameId': 'C:$_testUnshiftedFrameId',
        };
        expect(
          PendingPhotoCaptureEntry.tryFromJson(colonInjectedJson),
          isNull,
          reason:
              'committingFrameId containing drive/scheme colon must be rejected',
        );

        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: <Override>[...testStorageOverrides(locations)],
        );
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.waitForPendingCaptureFlushes();

        ctrl.registerPendingPhotoJobForTest(
          _testUnshiftedFrameId,
          _testPendingJobA,
        );
        ctrl.registerPendingPhotoJobForTest(
          _testShiftedAliasFrameId,
          _testPendingJobA,
        );
        ctrl.registerPendingPhotoJobForTest(
          _testUnrelatedFrameId,
          _testPendingJobB,
        );

        ctrl.untrackPendingPhotoJobForTest(
          _testPendingJobA,
          frameId: _testUnshiftedFrameId,
        );

        final remaining = ctrl.pendingPhotoJobMappingsForTest;
        expect(remaining.containsKey(_testUnshiftedFrameId), isFalse);
        expect(
          remaining.containsKey(_testShiftedAliasFrameId),
          isFalse,
          reason:
              'Every alias frame key mapped to jobId must be cleared unconditionally',
        );
        expect(remaining[_testUnrelatedFrameId], _testPendingJobB);
      },
    );

    test(
      '8. P0-1: null inspectVideoClip preserves video, XMP, and WAL intact until subsequent healthy reopen recovers clip (plus desktop ftyp probe)',
      () async {
        final locations = createTestStorageLocations();
        final videosDir = Directory(locations.videoNegativesDir)
          ..createSync(recursive: true);
        final videoFile = File(
          joinStoragePath(videosDir.path, 'filmic_video_transient_sdr.mp4'),
        )..writeAsBytesSync(_testMp4SentinelBytes, flush: true);
        final xmpFile = File(
          joinStoragePath(videosDir.path, 'filmic_video_transient_sdr.xmp'),
        )..writeAsStringSync('<x:xmpmeta/>', flush: true);
        final walStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        await walStore.persistPendingVideoRecording(
          PendingVideoRecordingEntry(
            videoFilePath: PendingVideoRecordingEntry.relativizeUnderRollDir(
              videoFile.path,
              locations.rollDir,
            ),
            xmpSidecarPath: PendingVideoRecordingEntry.relativizeUnderRollDir(
              xmpFile.path,
              locations.rollDir,
            ),
            capturedAtEpochMs: _testFixedCaptureUtc.millisecondsSinceEpoch,
            utcOffsetMinutes: 0,
            width: _testClipWidth,
            height: _testClipHeight,
            fps: _testClipFps,
            orientationDegrees: _testClipOrientationDeg,
            is10BitLog: false,
            logSource: HardwareLogSource.none,
            logSourceLabel: 'Rec.709',
            stockId: FilmStockId.golden200,
            recipeJson: bridge.toJson(
              bridge.presetForStock(FilmStockId.golden200).recipe,
            ),
          ),
        );

        // First reopen: inspectVideoClip returns null (transient channel error).
        final cam1 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        )..returnNullFromInspect = true;
        final lib1 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam1),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib1),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl1);

        expect(
          container1.read(filmicStudioControllerProvider).capturedVideoClips,
          isEmpty,
        );
        expect(cam1.deletedPaths, isEmpty);
        expect(videoFile.existsSync(), isTrue);
        expect(xmpFile.existsSync(), isTrue);
        expect(_pendingVideoWalFile(locations).existsSync(), isTrue);
        container1.dispose();

        // Verify desktop local MP4 ftyp probe validates real headers and rejects corrupt/missing files.
        final linuxController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.linux,
        );
        addTearDown(linuxController.dispose);
        final desktopValid =
            await linuxController.inspectVideoClip(videoFile.path);
        expect(desktopValid, isNotNull);
        expect(desktopValid!.valid, isTrue);
        expect(desktopValid.durationMs, greaterThan(0));
        final corruptFile = File(joinStoragePath(videosDir.path, 'corrupt.mp4'))
          ..writeAsBytesSync(<int>[0x00, 0x01, 0x02, 0x03]);
        final desktopCorrupt =
            await linuxController.inspectVideoClip(corruptFile.path);
        expect(desktopCorrupt?.valid, isFalse);

        // Second reopen: inspection returns desktop-style valid result (width=0 -> uses WAL geometry).
        final cam2 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        )..inspectionsByPath[videoFile.path] = desktopValid;
        final lib2 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container2 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam2),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib2),
          ],
        );
        addTearDown(container2.dispose);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl2);

        final recoveredClips =
            container2.read(filmicStudioControllerProvider).capturedVideoClips;
        expect(recoveredClips, hasLength(1));
        expect(recoveredClips.single.width, _testClipWidth);
        expect(recoveredClips.single.height, _testClipHeight);
        expect(recoveredClips.single.fps, _testClipFps);
        expect(
            recoveredClips.single.orientationDegrees, _testClipOrientationDeg);
        expect(_pendingVideoWalFile(locations).existsSync(), isFalse);
      },
    );

    test(
      '9. P1-1: cancelling while arming deletes cancelled video & XMP, clears WAL, and cold reopen creates zero ghost clips',
      () async {
        final locations = createTestStorageLocations();
        final gate = Completer<void>();
        final cam1 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        )..startVideoRecordingGate = gate;
        final lib1 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container1 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam1),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib1),
          ],
        );
        final ctrl1 = container1.read(filmicStudioControllerProvider.notifier)
          ..debugClockNow = () => _testFixedCaptureUtc;
        await ctrl1.waitForPendingCaptureFlushes();
        await ctrl1.connectLiveCamera();
        ctrl1.setCaptureMode(CaptureMode.video);

        final startFuture = ctrl1.startVideoCapture(
          width: _testClipWidth,
          height: _testClipHeight,
          fps: _testClipFps,
        );
        expect(
          container1.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingArming>(),
        );

        await ctrl1.stopVideoCapture();
        expect(
          container1.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingIdle>(),
        );

        gate.complete();
        await startFuture;
        await _settleVideoDevelopAndAutoSave(ctrl1);

        final started = cam1.lastStartedVideoRecording;
        expect(started, isNotNull);
        expect(cam1.isRecordingVideo, isFalse);
        expect(File(started!.videoFilePath).existsSync(), isFalse);
        expect(File(started.xmpSidecarPath!).existsSync(), isFalse);
        expect(_pendingVideoWalFile(locations).existsSync(), isFalse);
        expect(
          container1.read(filmicStudioControllerProvider).capturedVideoClips,
          isEmpty,
        );
        container1.dispose();

        // Cold reopen must create zero ghost clips.
        final cam2 = _VideoRecoveryFakeCameraService(
          videosDir: locations.videoNegativesDir,
        );
        final lib2 = _SpyVideoLibraryService(exportsDir: locations.exportsDir);
        final container2 = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam2),
            systemPhotoLibraryServiceProvider.overrideWithValue(lib2),
          ],
        );
        addTearDown(container2.dispose);
        final ctrl2 = container2.read(filmicStudioControllerProvider.notifier);
        await _settleVideoDevelopAndAutoSave(ctrl2);

        expect(
          container2.read(filmicStudioControllerProvider).capturedVideoClips,
          isEmpty,
        );
        expect(lib2.savedVideos, isEmpty);
      },
    );
  });
}
