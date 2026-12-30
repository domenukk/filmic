import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:filmic/src/services/native_share_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show createStorageLocationsUnder, joinStoragePath;
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _sensorWidth = 160;
const int _sensorHeight = 120;
const int _burstFrames = 4;
const int _tiffTagCompression = 0x0103;
const int _videoWidth = 1920;
const int _videoHeight = 1080;
const int _videoFps = 30;
const int _videoDurationMs = 2000;
const List<int> _syntheticMp4Bytes = <int>[
  0x00,
  0x00,
  0x00,
  0x18,
  0x66,
  0x74,
  0x79,
  0x70,
  0x6D,
  0x70,
  0x34,
  0x32,
];

const int _tiffIfdHeaderOffset = 8;
const int _tiffIfdEntrySize = 12;
const int _tiffTypeByte = 1;
const int _tiffTypeAscii = 2;
const int _tiffTypeShort = 3;
const int _tiffTypeLong = 4;
const int _tiffTagSubfileType = 0x00FE;
const int _tiffTagImageWidth = 0x0100;
const int _tiffTagImageLength = 0x0101;
const int _tiffTagBitsPerSample = 0x0102;
const int _tiffTagPhotometric = 0x0106;
const int _tiffTagMake = 0x010F;
const int _tiffTagModel = 0x0110;
const int _tiffTagStripOffsets = 0x0111;
const int _tiffTagOrientation = 0x0112;
const int _tiffTagSamplesPerPixel = 0x0115;
const int _tiffTagRowsPerStrip = 0x0116;
const int _tiffTagStripByteCounts = 0x0117;
const int _tiffTagPlanarConfig = 0x011C;
const int _tiffTagCfaRepeatDim = 0x828D;
const int _tiffTagCfaPattern = 0x828E;
const int _tiffTagDngVersion = 0xC612;
const int _tiffTagUniqueCameraModel = 0xC614;
const int _tiffTagBlackLevel = 0xC61A;
const int _tiffTagWhiteLevel = 0xC61D;
const int _inlineAsciiMake = 0x00434D46;
const int _inlineAsciiModel = 0x004D4143;
const int _photometricCfa = 32803;
const int _bitsPerSample16 = 16;
const int _whiteLevel10Bit = 1023;
const int _blackLevel10Bit = 64;

/// Builds a standards-compliant `Compression = 1` (uncompressed) 16-bit RGGB DNG 1.4
/// file matching Android Camera2 `FAST_CAPTURE_STAGING` output.
Uint8List buildUncompressedStagingDng() {
  const entryCount = 20;
  const pixelOffset =
      _tiffIfdHeaderOffset + 2 + entryCount * _tiffIfdEntrySize + 4;
  const pixelBytes = _sensorWidth * _sensorHeight * 2;
  final out = Uint8List(pixelOffset + pixelBytes);
  final view = ByteData.sublistView(out);
  out[0] = 0x49;
  out[1] = 0x49;
  view.setUint16(2, 42, Endian.little);
  view.setUint32(4, _tiffIfdHeaderOffset, Endian.little);
  view.setUint16(_tiffIfdHeaderOffset, entryCount, Endian.little);

  var cursor = _tiffIfdHeaderOffset + 2;
  void writeTag(int tag, int type, int count, int valueOrBytes) {
    view.setUint16(cursor, tag, Endian.little);
    view.setUint16(cursor + 2, type, Endian.little);
    view.setUint32(cursor + 4, count, Endian.little);
    view.setUint32(cursor + 8, valueOrBytes, Endian.little);
    cursor += _tiffIfdEntrySize;
  }

  writeTag(_tiffTagSubfileType, _tiffTypeLong, 1, 0);
  writeTag(_tiffTagImageWidth, _tiffTypeLong, 1, _sensorWidth);
  writeTag(_tiffTagImageLength, _tiffTypeLong, 1, _sensorHeight);
  writeTag(_tiffTagBitsPerSample, _tiffTypeShort, 1, _bitsPerSample16);
  writeTag(_tiffTagCompression, _tiffTypeShort, 1, 1);
  writeTag(_tiffTagPhotometric, _tiffTypeShort, 1, _photometricCfa);
  writeTag(_tiffTagMake, _tiffTypeAscii, 4, _inlineAsciiMake);
  writeTag(_tiffTagModel, _tiffTypeAscii, 4, _inlineAsciiModel);
  writeTag(_tiffTagStripOffsets, _tiffTypeLong, 1, pixelOffset);
  writeTag(_tiffTagOrientation, _tiffTypeShort, 1, 1);
  writeTag(_tiffTagSamplesPerPixel, _tiffTypeShort, 1, 1);
  writeTag(_tiffTagRowsPerStrip, _tiffTypeLong, 1, _sensorHeight);
  writeTag(_tiffTagStripByteCounts, _tiffTypeLong, 1, pixelBytes);
  writeTag(_tiffTagPlanarConfig, _tiffTypeShort, 1, 1);
  writeTag(_tiffTagCfaRepeatDim, _tiffTypeShort, 2, (2 << 16) | 2);
  writeTag(_tiffTagCfaPattern, _tiffTypeByte, 4, 0x02010100);
  writeTag(_tiffTagDngVersion, _tiffTypeByte, 4, 0x00000401);
  writeTag(_tiffTagUniqueCameraModel, _tiffTypeAscii, 4, _inlineAsciiModel);
  writeTag(_tiffTagBlackLevel, _tiffTypeShort, 1, _blackLevel10Bit);
  writeTag(_tiffTagWhiteLevel, _tiffTypeLong, 1, _whiteLevel10Bit);
  view.setUint32(cursor, 0, Endian.little);

  var p = pixelOffset;
  for (var y = 0; y < _sensorHeight; y++) {
    for (var x = 0; x < _sensorWidth; x++) {
      final sample = _blackLevel10Bit + ((x * 7 + y * 11) & 0x03BF);
      view.setUint16(p, sample, Endian.little);
      p += 2;
    }
  }
  return out;
}

typedef SpyCaptureCall = ({
  String? basename,
  String? jpegPath,
  String? dngPath,
  String? replaceJpegUri,
  PhotoFileFormat photoFormat,
  int? capturedAtEpochMs,
});

typedef SpyVideoCall = ({
  String? basename,
  String? videoPath,
  String? replaceVideoUri,
  int? capturedAtEpochMs,
});

({
  StorageLocations locations,
  SpySystemPhotoLibraryService spyLibrary,
  StagingHardwareCameraService stagingCam,
  ProviderContainer container,
})
createTempStorageStudioHarness(String prefix) {
  final tempRoot = Directory.systemTemp.createTempSync(prefix);
  addTearDown(() {
    FilmicStudioShell.debugHostPlatformOverride = null;
    if (tempRoot.existsSync()) {
      tempRoot.deleteSync(recursive: true);
    }
  });
  final locations = createStorageLocationsUnder(
    supportDir: joinStoragePath(tempRoot.path, 'support'),
    documentsDir: joinStoragePath(tempRoot.path, 'documents'),
  );
  final dcimDir = Directory(joinStoragePath(tempRoot.path, 'dcim'))
    ..createSync(recursive: true);
  final spyLibrary = SpySystemPhotoLibraryService(
    picturesDirOverride: dcimDir.path,
  );
  final stagingCam = StagingHardwareCameraService(
    captureCacheDir: Directory(joinStoragePath(tempRoot.path, 'cache/captures'))
      ..createSync(recursive: true),
    videoStagingDir: Directory(
      joinStoragePath(tempRoot.path, 'cache/filmic_video_captures'),
    )..createSync(recursive: true),
    bridge: const FilmicBridgeService(),
  );
  final container = createTestContainer(
    locations: locations,
    includeDefaultPhotoLibrary: false,
    extraOverrides: <Override>[
      systemPhotoLibraryServiceProvider.overrideWithValue(spyLibrary),
      crossPlatformCameraServiceProvider.overrideWithValue(stagingCam),
    ],
  );
  return (
    locations: locations,
    spyLibrary: spyLibrary,
    stagingCam: stagingCam,
    container: container,
  );
}

final class SpySystemPhotoLibraryService extends SystemPhotoLibraryService {
  SpySystemPhotoLibraryService({required String picturesDirOverride})
    : super(picturesDirOverride: picturesDirOverride);

  final List<SpyCaptureCall> captureCalls = <SpyCaptureCall>[];
  final List<SpyVideoCall> videoCalls = <SpyVideoCall>[];

  @override
  Future<SystemLibrarySaveResult> saveCapture({
    String? basename,
    String? stem,
    String? jpegPath,
    String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
    String? replaceJpegUri,
  }) {
    captureCalls.add((
      basename: basename ?? stem,
      jpegPath: jpegPath,
      dngPath: dngPath,
      replaceJpegUri: replaceJpegUri,
      photoFormat: activeSavePhotoFormat,
      capturedAtEpochMs: activeSaveCapturedAtEpochMs,
    ));
    return super.saveCapture(
      basename: basename,
      stem: stem,
      jpegPath: jpegPath,
      dngPath: dngPath,
      jpegBytes: jpegBytes,
      dngBytes: dngBytes,
      replaceJpegUri: replaceJpegUri,
    );
  }

  @override
  Future<SystemLibrarySaveResult> saveVideo({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
  }) {
    videoCalls.add((
      basename: basename ?? stem,
      videoPath: videoPath,
      replaceVideoUri: activeSaveReplaceVideoUri,
      capturedAtEpochMs: activeSaveCapturedAtEpochMs,
    ));
    return super.saveVideo(
      basename: basename,
      stem: stem,
      videoPath: videoPath,
      videoBytes: videoBytes,
      mimeType: mimeType,
    );
  }
}

final class StagingHardwareCameraService extends CrossPlatformCameraService {
  StagingHardwareCameraService({
    required this.captureCacheDir,
    required this.videoStagingDir,
    required this.bridge,
  });

  final Directory captureCacheDir;
  final Directory videoStagingDir;
  final FilmicBridgeService bridge;
  bool failVideoDevelop = false;
  bool supportsVideoDevelopFlag = false;
  VoidCallback? onAfterHardwareCapture;
  int _seq = 0;

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: '0',
    deviceMake: 'Google',
    deviceModel: 'Pixel 9 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: _sensorWidth,
    sensorHeight: _sensorHeight,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg0,
    rawResolutionMode: RawResolutionMode.standard,
  );

  @override
  bool get isLiveCameraStreaming => true;

  @override
  bool get supportsVideoDevelop => supportsVideoDevelopFlag;

  @override
  HardwareCameraCapabilities get capabilities => _caps;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  void disableLiveCamera() {}

  File _stageUncompressedDng() {
    captureCacheDir.createSync(recursive: true);
    final rawDng = buildUncompressedStagingDng();
    final file = File(
      joinStoragePath(captureCacheDir.path, 'staged_${++_seq}.dng'),
    )..writeAsBytesSync(rawDng, flush: true);
    return file;
  }

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final isBurst =
        request.mode == CaptureMode.burstStack4x ||
        request.mode == CaptureMode.bracketHdr3x;
    final count = isBurst ? _burstFrames : 1;
    final negatives = <CapturedNegative>[
      for (var i = 0; i < count; i++)
        FileNegative(
          path: _stageUncompressedDng().path,
          kind: NegativeKind.dng,
        ),
    ];
    onAfterHardwareCapture?.call();
    return HardwareCameraPhotoPayload(
      tier: isBurst
          ? HardwareCameraCaptureTier.hardwareBayerBurst16
          : HardwareCameraCaptureTier.hardwareRaw16Dng,
      width: _sensorWidth,
      height: _sensorHeight,
      deviceMake: 'Google',
      deviceModel: 'Pixel 9 Pro',
      negatives: negatives,
      sensorOrientation: SensorMountOrientation.deg0,
      lensFacing: CameraLensFacing.back,
      cameraId: '0',
    );
  }

  bool _recording = false;

  @override
  bool get isRecordingVideo => _recording;

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    videoStagingDir.createSync(recursive: true);
    final stagedClip = File(
      joinStoragePath(videoStagingDir.path, 'staged_clip_${++_seq}.mp4'),
    )..writeAsBytesSync(_syntheticMp4Bytes, flush: true);
    return RecordedVideoClip(
      videoFilePath: stagedClip.path,
      xmpSidecarPath: null,
      posterBmpBytes: Uint8List(0),
      width: _videoWidth,
      height: _videoHeight,
      fps: _videoFps,
      durationMs: _videoDurationMs,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }

  @override
  Future<String> relocateVideoFile(String sourcePath, String targetDir) async {
    final src = File(sourcePath);
    final dstDir = Directory(targetDir)..createSync(recursive: true);
    final dst = File(joinStoragePath(dstDir.path, src.uri.pathSegments.last));
    src.renameSync(dst.path);
    return dst.path;
  }

  @override
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    String? stockName,
    HardwareLogSource logSource = HardwareLogSource.none,
  }) async {
    if (failVideoDevelop) {
      File(outputPath).writeAsBytesSync(<int>[0], flush: true);
      throw PlatformException(
        code: 'CODEC_ERROR',
        message: 'Hardware MediaCodec surface unavailable',
      );
    }
    File(outputPath).writeAsBytesSync(_syntheticMp4Bytes, flush: true);
    return DevelopedVideoClip(
      videoFilePath: outputPath,
      frames: 60,
      elapsed: const Duration(milliseconds: 25),
    );
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S42.1 Share/Save Semantics, Video Develop & Roll-End Guards', () {
    test(
      '(d) 1-tap Share writes 0 library files, 1-tap Save no-ops when clean and replaces in-place on edit, import never auto-saves, and video share sends only 1 clip',
      () async {
        final shareChannelCalls = <Map<Object?, Object?>>[];
        const shareChannel = MethodChannel(AppConstants.cameraMethodChannel);
        NativeShareService.debugForceEnableChannel = true;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(shareChannel, (call) async {
              if (call.method == AppConstants.methodShareFiles) {
                shareChannelCalls.add(
                  Map<Object?, Object?>.from(call.arguments as Map),
                );
                return true;
              }
              return true;
            });
        addTearDown(() {
          NativeShareService.debugForceEnableChannel = false;
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(shareChannel, null);
        });

        final harness = createTempStorageStudioHarness('filmic_save_share_');
        final locations = harness.locations;
        final spyLibrary = harness.spyLibrary;
        final stagingCam = harness.stagingCam;
        final container = harness.container;
        const bridge = FilmicBridgeService();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.connectLiveCamera();
        await controller.waitForPendingCaptureFlushes();

        // 1. Imported photo NEVER auto-saves to DCIM/Photos!
        final sampleImportBytes = bridge
            .developRgbFrame(
              rgbBytes: Uint8List(8 * 8 * 3),
              width: 8,
              height: 8,
              recipe: bridge.defaultRecipe(),
              stockId: FilmStockId.chrome64,
            )
            .jpegBytes;
        expect(
          controller.importExternalPhotoBytes(
            bytes: sampleImportBytes,
            fileName: 'external_import.jpg',
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();
        expect(spyLibrary.captureCalls, isEmpty);
        final imported = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(imported.isImported, isTrue);
        expect(imported.hasUnsavedEdits, isTrue);
        expect(imported.savedJpegLibraryUri, isNull);
        expect(imported.needsLibrarySave, isTrue);

        // 2. 1-tap Share stages temporary file with ZERO library writes!
        expect(await controller.shareSelectedCapture(), isTrue);
        expect(spyLibrary.captureCalls, isEmpty);
        expect(shareChannelCalls, hasLength(1));
        expect(
          (shareChannelCalls.single[AppConstants.argSharePaths]! as List),
          hasLength(1),
        );

        // 3. Explicit 1-tap Save on imported photo saves once; second tap is an instant 'Saved' no-op!
        final firstSavedPath = await controller.saveSelectedCaptureToLibrary();
        expect(firstSavedPath, isNotNull);
        expect(spyLibrary.captureCalls, hasLength(1));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .needsLibrarySave,
          isFalse,
        );

        final secondTapResult = await controller.saveSelectedCaptureToLibrary();
        expect(secondTapResult, equals(firstSavedPath));
        expect(spyLibrary.captureCalls, hasLength(1));
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusSucceeded>().having(
            (s) => s.summary,
            'summary',
            'Saved',
          ),
        );

        // 4. Editing in Film Lab marks hasUnsavedEdits = true, and 1-tap Save replaces in-place!
        controller.openSelectedPhotoInFilmLab();
        controller.selectFilmStock(FilmStockId.tungsten800T);
        controller.finishPhotoEdit(keepChanges: true);
        await controller.waitForPendingCaptureFlushes();

        final edited = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(edited.hasUnsavedEdits, isTrue);
        expect(edited.needsLibrarySave, isTrue);

        await controller.saveSelectedCaptureToLibrary();
        expect(spyLibrary.captureCalls, hasLength(2));
        expect(
          spyLibrary.captureCalls.last.replaceJpegUri,
          equals(firstSavedPath),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .hasUnsavedEdits,
          isFalse,
        );

        // 5. Video recording moves clip from staging cache into roll/videos/ and shares ONLY 1 .mp4!
        await controller.startVideoCapture();
        await controller.stopVideoCapture();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(stagingCam.videoStagingDir.listSync(), isEmpty);
        final recordedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(
          recordedClip.videoFilePath,
          startsWith(
            joinStoragePath(
              locations.rollDir,
              StorageConstants.videoNegativesSubdir,
            ),
          ),
        );

        shareChannelCalls.clear();
        final videoSavesBeforeShare = spyLibrary.videoCalls.length;
        expect(await controller.shareSelectedVideoClip(), isTrue);
        expect(spyLibrary.videoCalls.length, equals(videoSavesBeforeShare));
        final sharedVideoPaths =
            shareChannelCalls.single[AppConstants.argSharePaths]! as List;
        expect(sharedVideoPaths, equals(<String>[recordedClip.playbackPath]));
      },
    );

    testWidgets(
      '(e) end-of-roll auto-advance vs No-Peeking blocked tap, .mp4 video develop + failed-develop guard, and Android volume-key double-capture guard',
      (tester) async {
        final harness = createTempStorageStudioHarness(
          'filmic_roll_and_video_',
        );
        final spyLibrary = harness.spyLibrary;
        harness.stagingCam
          ..supportsVideoDevelopFlag = true
          ..failVideoDevelop = true;
        final container = harness.container;

        // 1. Universal .mp4 container across all platforms (including iOS/macOS).
        for (final host in HostCameraPlatform.values) {
          expect(
            FilmicStudioControllerVideoDevelopX.developedVideoContainerExtension(
              platformOverride: host,
            ),
            equals('mp4'),
          );
        }

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await controller.connectLiveCamera();
          await controller.waitForPendingCaptureFlushes();

          // 2. Failed video development NEVER auto-saves ungraded negative to DCIM/Photos!
          await controller.startVideoCapture();
          await controller.stopVideoCapture();
          await Future<void>.delayed(const Duration(milliseconds: 40));
        });
        expect(spyLibrary.videoCalls, isEmpty);
        final failedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(failedClip.developError, isNotNull);
        expect(File(failedClip.videoFilePath).existsSync(), isTrue);

        // 3. Non-No-Peeking 24-exp roll reaches readyToRewind with canReleaseShutter == true,
        //    and 25th triggerShutterCapture() auto-advances to Roll #2!
        controller.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
        await tester.runAsync(() async {
          await controller.loadFilmRoll(
            capacity: FilmRollCapacity.exp24,
            noPeeking: false,
          );
          for (var i = 0; i < FilmRollCapacity.exp24.exposures; i++) {
            await controller.triggerShutterCapture();
          }
          await controller.waitForPendingCaptureFlushes();
        });
        var state = container.read(filmicStudioControllerProvider);
        expect(state.filmRollSession.rollNumber, equals(1));
        expect(
          state.filmRollSession.phase,
          equals(FilmRollPhase.readyToRewind),
        );
        expect(state.canReleaseShutter, isTrue);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        state = container.read(filmicStudioControllerProvider);
        expect(state.filmRollSession.rollNumber, equals(2));
        expect(state.filmRollSession.exposuresTaken, equals(1));
        expect(state.filmRollSession.phase, equals(FilmRollPhase.active));
        expect(
          state.captureStatus,
          isA<CaptureStatusSucceeded>().having(
            (s) => s.summary,
            'summary',
            contains('${StorageConstants.autoLoadedNextRollPrefix}2'),
          ),
        );

        // 4. Strict No-Peeking full roll sets canReleaseShutter == false, and notifyBlockedShutterTap
        //    fires haptic + sets showRewindRollPromptBanner + CaptureStatusFailed!
        await tester.runAsync(() async {
          await controller.loadFilmRoll(
            capacity: FilmRollCapacity.exp24,
            noPeeking: true,
          );
          for (var i = 0; i < FilmRollCapacity.exp24.exposures; i++) {
            await controller.triggerShutterCapture();
          }
          await controller.waitForPendingCaptureFlushes();
        });
        state = container.read(filmicStudioControllerProvider);
        expect(state.canReleaseShutter, isFalse);
        FilmicHapticService.instance.clearHistory();
        await controller.notifyBlockedShutterTap();
        state = container.read(filmicStudioControllerProvider);
        expect(state.showRewindRollPromptBanner, isTrue);
        expect(
          FilmicHapticService.instance.history,
          contains(HapticPattern.evThird),
        );
        expect(
          state.captureStatus,
          isA<CaptureStatusFailed>().having(
            (s) => s.errorMessage,
            'errorMessage',
            equals(StringConstants.rollFinishedRewindFirst),
          ),
        );

        // 5. Android hardware volume-key double-capture guard in app.dart:
        await tester.runAsync(() async {
          await controller.unloadFilmRoll();
        });
        await tester.pump();
        final countBeforeVolumeKey = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .length;
        FilmicStudioShell.debugHostPlatformOverride =
            HostCameraPlatform.android;
        await tester.sendKeyDownEvent(LogicalKeyboardKey.audioVolumeUp);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.audioVolumeUp);
        await tester.pump();
        FilmicStudioShell.debugHostPlatformOverride = null;
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(countBeforeVolumeKey),
        );
      },
    );
  });
}
