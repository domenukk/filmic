import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _zeroBytes = 0;
const int _negativeBytes = -128;
const int _subKilobyteBytes = 512;
const int _sampleKilobytes = 820;
const int _nearMegabyteBytes = 1023 * FmcByteFormat.bytesPerKilobyte + 900;
const int _sampleMegabyteBytes = 25794970; // ~24.6 MB
const int _sampleGigabyteBytes = 1288490189; // ~1.2 GB
const double _minZoomedCropThreshold = 1.4;
const double _cropEpsilon = 1e-4;
const double _editedExposureEv = 0.75;
const double _editedContrast = 1.25;
const int _batchShotCount = 3;
const Duration _asyncFlushSettleDelay = Duration(milliseconds: 25);
const String _mockIosChannelName = 'co.dmnk.filmic.test/s38_3_photokit';
const String _mockPhotoKitJpegUri = 'ph://A1B2C3D4-1111/L0/001';
const String _mockPhotoKitVideoUri = 'ph://E5F6G7H8-2222/L0/001';
const String _mockMacSecondaryPhotosUri = 'ph://MACOS-SECONDARY-3333/L0/001';
const String _mockAndroidJpegUri =
    'content://media/external/images/media/10101';
const String _mockAndroidDngUri = 'content://media/external/images/media/10102';
const String _cancelledRemovalMessage = 'Library export removal was cancelled';

final Uint8List _syntheticMp4Payload = Uint8List.fromList(<int>[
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
  0x00,
  0x01,
  0x02,
  0x03,
]);

final class _RecordedSaveCall {
  const _RecordedSaveCall({
    required this.basename,
    required this.jpegPath,
    required this.dngPath,
    required this.hasJpegBytes,
    required this.hasDngBytes,
    required this.replaceJpegUri,
  });

  final String? basename;
  final String? jpegPath;
  final String? dngPath;
  final bool hasJpegBytes;
  final bool hasDngBytes;
  final String? replaceJpegUri;
}

final class _RecordedDeleteCall {
  const _RecordedDeleteCall({
    required this.basename,
    required this.savedUris,
    required this.protectedDirectoryPrefix,
  });

  final String basename;
  final List<String> savedUris;
  final String? protectedDirectoryPrefix;
}

/// Spy [SystemPhotoLibraryService] simulating Android `MediaStore` content URIs
/// + macOS secondary `savedPhotosLocation` while delegating local file cleanup.
class _SpyAndroidMacPhotoLibraryService extends SystemPhotoLibraryService {
  _SpyAndroidMacPhotoLibraryService({required String picturesDirOverride})
    : super(picturesDirOverride: picturesDirOverride);

  final List<_RecordedSaveCall> saveCalls = <_RecordedSaveCall>[];
  final List<_RecordedDeleteCall> deleteCalls = <_RecordedDeleteCall>[];
  int _nextMediaId = 1;

  @override
  Future<SystemLibrarySaveResult> saveCapture({
    String? basename,
    String? stem,
    String? jpegPath,
    String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    int? capturedAtEpochMs,
    String? replaceJpegUri,
  }) async {
    saveCalls.add(
      _RecordedSaveCall(
        basename: basename ?? stem,
        jpegPath: jpegPath,
        dngPath: dngPath,
        hasJpegBytes: jpegBytes != null && jpegBytes.isNotEmpty,
        hasDngBytes: dngBytes != null && dngBytes.isNotEmpty,
        replaceJpegUri: replaceJpegUri,
      ),
    );
    final normalized = normalizeCaptureBasename(basename ?? stem ?? 'FMC_TEST');
    final hasDng =
        (dngPath != null && dngPath.isNotEmpty) || (dngBytes != null);
    final jpegUri =
        replaceJpegUri ??
        (_nextMediaId++ == 1
            ? _mockAndroidJpegUri
            : '$_mockAndroidJpegUri/$_nextMediaId');
    final dngUri = hasDng ? _mockAndroidDngUri : null;
    return SystemLibrarySaveResult(
      saved: true,
      basename: normalized,
      destinationFolder: 'DCIM/Filmic',
      savedJpegLocation: jpegUri,
      savedDngLocation: dngUri,
      savedPhotosLocation: _mockMacSecondaryPhotosUri,
    );
  }

  @override
  Future<({int deletedCount, bool hadUnresolvedNativeUris})>
  deleteExportedCaptureDetailed({
    required String basename,
    List<String> savedUris = const <String>[],
    String? protectedDirectoryPrefix,
  }) async {
    deleteCalls.add(
      _RecordedDeleteCall(
        basename: basename,
        savedUris: List<String>.unmodifiable(savedUris),
        protectedDirectoryPrefix: protectedDirectoryPrefix,
      ),
    );
    return (deletedCount: savedUris.length, hadUnresolvedNativeUris: false);
  }
}

/// Fake [CrossPlatformCameraService] writing recorded video clips inside `roll/videos`.
class _RollVideoCameraService extends CrossPlatformCameraService {
  _RollVideoCameraService({required this.rollDir});

  final String rollDir;
  bool _streaming = false;
  bool _recording = false;

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: '0',
    deviceMake: 'Google',
    deviceModel: 'Pixel 9 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: 4000,
    sensorHeight: 3000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.none,
    physicalCameras: <PhysicalCameraSpec>[
      PhysicalCameraSpec(
        cameraId: '0',
        lensFacing: CameraLensFacing.back,
        focalLengthMm: 6.8,
        sensorWidthMm: 9.8,
        sensorHeightMm: 7.35,
        pixelWidth: 4000,
        pixelHeight: 3000,
        equivalentFocalMm: 24.0,
        apertureFNumber: 1.7,
      ),
    ],
  );

  @override
  bool get isLiveCameraStreaming => _streaming;

  @override
  bool get isRecordingVideo => _recording;

  @override
  HardwareCameraCapabilities get capabilities => _caps;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _streaming = true;
    return true;
  }

  @override
  void disableLiveCamera() {
    _streaming = false;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    _recording = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final videosDir = Directory(joinStoragePath(rollDir, 'videos'))
      ..createSync(recursive: true);
    final negFile = File(joinStoragePath(videosDir.path, 'VID-0001_neg.mp4'))
      ..writeAsBytesSync(_syntheticMp4Payload, flush: true);
    final xmpFile = File(joinStoragePath(videosDir.path, 'VID-0001_neg.xmp'))
      ..writeAsStringSync('<x:xmpmeta/>', flush: true);
    return RecordedVideoClip(
      videoFilePath: negFile.path,
      xmpSidecarPath: xmpFile.path,
      posterBmpBytes: Uint8List(0),
      width: 1920,
      height: 1080,
      fps: 30,
      durationMs: 3000,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S38.3 Undoable RAW Pruning, Video Export Removal & Re-Save De-Dup', () {
    test(
      '1. FmcByteFormat.formatBytes and domain projections compute exact byte labels and badges',
      () {
        expect(FmcByteFormat.formatBytes(_negativeBytes), equals('0 B'));
        expect(FmcByteFormat.formatBytes(_zeroBytes), equals('0 B'));
        expect(FmcByteFormat.formatBytes(_subKilobyteBytes), equals('512 B'));
        expect(
          FmcByteFormat.formatBytes(
            _sampleKilobytes * FmcByteFormat.bytesPerKilobyte,
          ),
          equals('820 KB'),
        );
        expect(FmcByteFormat.formatBytes(_nearMegabyteBytes), equals('1.0 MB'));
        expect(
          FmcByteFormat.formatBytes(_sampleMegabyteBytes),
          equals('24.6 MB'),
        );
        expect(
          FmcByteFormat.formatBytes(_sampleGigabyteBytes),
          equals('1.2 GB'),
        );
      },
    );

    test(
      '2. Single & batch RAW pruning push QuickUndoBannerState with byte readouts, preserve savedDngLibraryUri, restore negative.dng/crop/metadata after dismiss + undo, purge superseded .pruned.dng, and support Ctrl+Z in Diagnostics',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);
        controller.selectCaptureMode(CaptureMode.singleRawDng);

        // Zoom to the furthest digital stop (> 1.4x) so captures carry non-1.0 cropFactor.
        final zoomedStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .last;
        expect(zoomedStop.cropFactor, greaterThan(_minZoomedCropThreshold));
        await controller.routeLensLatestWins(zoomedStop);

        for (var i = 0; i < _batchShotCount; i++) {
          await controller.triggerShutterCapture();
        }
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(_asyncFlushSettleDelay);

        var state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, hasLength(_batchShotCount));
        expect(state.prunableRawCount, equals(_batchShotCount));
        expect(state.prunableRawBytes, greaterThan(0));
        expect(state.selectedCapturePrunableRawBytes, greaterThan(0));

        // Toggle Full Negative on the selected frame so showFullNegative == true before prune.
        await controller.toggleSelectedCaptureFullNegative();
        await controller.waitForPendingCaptureFlushes();
        state = container.read(filmicStudioControllerProvider);
        final target = state.selectedCapture!;
        final targetId = target.id;
        final expectedSingleBytes = target.dngSizeBytes;
        final savedExternalDngUri = target.savedDngLibraryUri;
        expect(target.archiveFormatBadge, equals('RAW'));
        expect(target.cropFactor, closeTo(zoomedStop.cropFactor, _cropEpsilon));
        expect(target.showFullNegative, isTrue);
        expect(savedExternalDngUri, isNotNull);

        final negFile = File(
          joinStoragePath(locations.rollDir, '$targetId/negative.dng'),
        );
        final prunedNegFile = File(
          joinStoragePath(locations.rollDir, '$targetId/negative.pruned.dng'),
        );
        expect(negFile.existsSync(), isTrue);
        expect(prunedNegFile.existsSync(), isFalse);

        // 1) Single-frame prune -> soft-renames negative.dng -> negative.pruned.dng,
        //    normalizes cropFactor/showFullNegative, preserves savedDngLibraryUri,
        //    and surfaces QuickUndoBannerState with formatted byte size.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        final prunedOk = await controller.pruneSelectedCaptureRawNegative();
        expect(prunedOk, isTrue);

        state = container.read(filmicStudioControllerProvider);
        final afterPrune = state.selectedCapture!;
        expect(afterPrune.id, equals(targetId));
        expect(afterPrune.summary.hasNegative, isFalse);
        expect(afterPrune.archiveFormatBadge, equals('JPG'));
        expect(afterPrune.rawMetadata, isNull);
        expect(state.inspectedDngMetadata, isNull);
        expect(afterPrune.cropFactor, closeTo(1.0, _cropEpsilon));
        expect(afterPrune.showFullNegative, isFalse);
        expect(afterPrune.savedDngLibraryUri, equals(savedExternalDngUri));
        expect(negFile.existsSync(), isFalse);
        expect(prunedNegFile.existsSync(), isTrue);

        final banner = state.quickUndoBanner;
        expect(banner, isNotNull);
        expect(banner!.actionKind, equals(QuickUndoActionKind.pruneRaw));
        expect(
          banner.label,
          equals(
            '${FilmicDarkroomStrings.undoLabelPrunedRawPrefix}$targetId '
            '(${FmcByteFormat.formatBytes(expectedSingleBytes)})',
          ),
        );

        // 2) Dismissing banner does NOT purge .pruned.dng; undoLastQuickAction restores everything!
        controller.dismissQuickUndoBanner();
        expect(
          container.read(filmicStudioControllerProvider).quickUndoBanner,
          isNull,
        );
        expect(
          container.read(filmicStudioControllerProvider).canQuickUndo,
          isTrue,
        );
        expect(prunedNegFile.existsSync(), isTrue);

        await controller.undoLastQuickAction();
        state = container.read(filmicStudioControllerProvider);
        final restored = state.selectedCapture!;
        expect(restored.summary.hasNegative, isTrue);
        expect(restored.dngSizeBytes, equals(expectedSingleBytes));
        expect(restored.archiveFormatBadge, equals('RAW'));
        expect(restored.rawMetadata, isNotNull);
        expect(state.inspectedDngMetadata, isNotNull);
        expect(
          restored.cropFactor,
          closeTo(zoomedStop.cropFactor, _cropEpsilon),
        );
        expect(restored.showFullNegative, isTrue);
        expect(negFile.existsSync(), isTrue);
        expect(prunedNegFile.existsSync(), isFalse);

        // 3) Superseding prune purges the previous .pruned.dng so at most 1 prune batch lives on disk.
        final secondId = state.capturedRoll[1].id;
        final secondPrunedFile = File(
          joinStoragePath(locations.rollDir, '$secondId/negative.pruned.dng'),
        );
        expect(await controller.pruneCaptureRawNegativeById(targetId), isTrue);
        expect(prunedNegFile.existsSync(), isTrue);

        expect(await controller.pruneCaptureRawNegativeById(secondId), isTrue);
        await Future<void>.delayed(_asyncFlushSettleDelay);
        expect(prunedNegFile.existsSync(), isFalse);
        expect(secondPrunedFile.existsSync(), isTrue);

        // Undo secondId so 2 frames have RAW negatives, then switch to Settings (Diagnostics)
        // with a prior camera stock edit on EditHistory, batch-prune all RAWs, and undo via Ctrl+Z!
        await controller.undoLastQuickAction();
        expect(
          container.read(filmicStudioControllerProvider).prunableRawCount,
          equals(2),
        );

        controller
          ..selectFilmStock(FilmStockId.tungsten800T)
          ..selectWorkspace(WorkspaceTab.diagnostics);
        expect(
          container.read(filmicStudioControllerProvider).canUndoEdit,
          isTrue,
        );
        final totalBytesBeforeBatch = container
            .read(filmicStudioControllerProvider)
            .prunableRawBytes;

        final batchCount = await controller.pruneAllRollRawNegatives();
        expect(batchCount, equals(2));
        state = container.read(filmicStudioControllerProvider);
        expect(state.prunableRawCount, equals(0));
        expect(
          state.quickUndoBanner?.actionKind,
          equals(QuickUndoActionKind.pruneAllRaws),
        );
        expect(
          state.quickUndoBanner?.label,
          equals(
            'Deleted 2 RAWs (${FmcByteFormat.formatBytes(totalBytesBeforeBatch)})',
          ),
        );
        expect(state.canUndo, isTrue);

        // Ctrl+Z in WorkspaceTab.diagnostics prioritizes Quick Undo over camera EditHistory!
        controller.undoInActiveWorkspace();
        await Future<void>.delayed(_asyncFlushSettleDelay);
        state = container.read(filmicStudioControllerProvider);
        expect(state.prunableRawCount, equals(2));
        expect(state.activeStockId, equals(FilmStockId.tungsten800T));
      },
    );

    test(
      '3. Video single-export removal deletes exported video & URI, clears savedVideoLibraryUri across reload, and keeps internal roll/videos clip untouched',
      () async {
        final locations = createTestStorageLocations();
        final cameraService = _RollVideoCameraService(
          rollDir: locations.rollDir,
        );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.connectLiveCamera();

        await controller.startVideoCapture();
        await controller.stopVideoCapture();
        await Future<void>.delayed(_asyncFlushSettleDelay);

        var state = container.read(filmicStudioControllerProvider);
        final clip = state.selectedVideoClip;
        expect(clip, isNotNull);
        expect(File(clip!.videoFilePath).existsSync(), isTrue);
        expect(File(clip.xmpSidecarPath!).existsSync(), isTrue);

        // Export video clip explicitly so savedVideoLibraryUri points to exportsDir/<stem>.mp4.
        final exportedVideoPath = await controller.exportSelectedVideoClip();
        expect(exportedVideoPath, isNotNull);
        expect(File(exportedVideoPath!).existsSync(), isTrue);

        state = container.read(filmicStudioControllerProvider);
        expect(state.selectedVideoClip!.hasSavedExport, isTrue);
        expect(state.canRemoveSelectedVideoExport, isTrue);
        expect(state.canRemoveSelectedExport, isTrue);
        expect(state.selectedCapturePrunableRawBytes, equals(0));

        // Remove single export while video is selected -> deletes exported file, keeps internal roll video!
        final removed = await controller.removeSelectedCaptureExport();
        expect(removed, isTrue);

        state = container.read(filmicStudioControllerProvider);
        expect(state.selectedVideoClip!.savedVideoLibraryUri, isNull);
        expect(state.selectedVideoClip!.hasSavedExport, isFalse);
        expect(state.canRemoveSelectedVideoExport, isFalse);
        expect(state.canRemoveSelectedExport, isFalse);
        expect(File(exportedVideoPath).existsSync(), isFalse);
        expect(File(clip.videoFilePath).existsSync(), isTrue);
        expect(File(clip.xmpSidecarPath!).existsSync(), isTrue);

        // Cold-reload CaptureRollStore to verify cleared savedVideoLibraryUri persisted to disk.
        final container2 = createTestContainer(locations: locations);
        final controller2 = container2.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller2.waitForPendingCaptureFlushes();
        final reloadedClip = container2
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .single;
        expect(reloadedClip.savedVideoLibraryUri, isNull);
      },
    );

    test(
      '4. Declined iOS/macOS PHPhotoLibrary deletion (deletedCount: 0 on ph:// URI) preserves saved URIs and reports non-crashing cancellation status',
      () async {
        const channel = MethodChannel(_mockIosChannelName);
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        final deletedBatches = <List<String>>[];
        messenger.setMockMethodCallHandler(channel, (call) async {
          if (call.method == HardwareCameraMethod.saveToSystemLibrary.wire) {
            final args = call.arguments as Map<Object?, Object?>;
            final isVideo = args[HardwareCameraArg.videoPath] != null;
            return <String, Object?>{
              HardwareCameraKey.saved: true,
              if (isVideo)
                HardwareCameraKey.savedVideoUri: _mockPhotoKitVideoUri
              else ...<String, Object?>{
                HardwareCameraKey.savedJpegUri: _mockPhotoKitJpegUri,
                HardwareCameraKey.savedDngUri: _mockPhotoKitJpegUri,
              },
            };
          }
          if (call.method ==
              HardwareCameraMethod.deleteFromSystemLibrary.wire) {
            final args = call.arguments as Map<Object?, Object?>;
            final uris = (args[HardwareCameraArg.uris] as List<Object?>)
                .cast<String>();
            deletedBatches.add(uris);
            // Simulate user tapping "Don't Allow" on iOS PHPhotoLibrary confirmation sheet.
            return 0;
          }
          return null;
        });
        addTearDown(() => messenger.setMockMethodCallHandler(channel, null));

        final locations = createTestStorageLocations();
        final iosPhotoLibrary = SystemPhotoLibraryService(
          platformOverride: HostCameraPlatform.ios,
          controlChannelOverride: channel,
        );
        final cameraService = _RollVideoCameraService(
          rollDir: locations.rollDir,
        );
        final container = createTestContainer(
          locations: locations,
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(
              iosPhotoLibrary,
            ),
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Capture a photo and verify declined PhotoKit delete keeps savedJpegLibraryUri & savedDngLibraryUri.
        await selectCalibrationBench(container);
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(_asyncFlushSettleDelay);

        var state = container.read(filmicStudioControllerProvider);
        expect(
          state.selectedCapture!.savedJpegLibraryUri,
          equals(_mockPhotoKitJpegUri),
        );
        final photoRemoved = await controller.removeSelectedCaptureExport();
        expect(photoRemoved, isFalse);
        expect(deletedBatches, hasLength(1));

        state = container.read(filmicStudioControllerProvider);
        expect(
          state.selectedCapture!.savedJpegLibraryUri,
          equals(_mockPhotoKitJpegUri),
        );
        expect(
          state.selectedCapture!.savedDngLibraryUri,
          equals(_mockPhotoKitJpegUri),
        );
        expect(
          state.captureStatus,
          isA<CaptureStatusSucceeded>().having(
            (s) => s.summary,
            'summary',
            equals(_cancelledRemovalMessage),
          ),
        );

        // Record & export a video clip, then verify declined PhotoKit delete keeps savedVideoLibraryUri.
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.webOrDeviceCamera,
        );
        await controller.connectLiveCamera();
        await controller.startVideoCapture();
        await controller.stopVideoCapture();
        await Future<void>.delayed(_asyncFlushSettleDelay);

        state = container.read(filmicStudioControllerProvider);
        expect(
          state.selectedVideoClip!.savedVideoLibraryUri,
          equals(_mockPhotoKitVideoUri),
        );
        final videoRemoved = await controller.removeSelectedCaptureExport();
        expect(videoRemoved, isFalse);

        state = container.read(filmicStudioControllerProvider);
        expect(
          state.selectedVideoClip!.savedVideoLibraryUri,
          equals(_mockPhotoKitVideoUri),
        );
        expect(
          state.captureStatus,
          isA<CaptureStatusSucceeded>().having(
            (s) => s.summary,
            'summary',
            equals(_cancelledRemovalMessage),
          ),
        );
      },
    );

    test(
      '5. Re-saving an edited photo passes replaceJpegUri, skips duplicate .dng upload when savedDngLibraryUri exists, and preserves native URIs in exportSelectedCaptureBundle',
      () async {
        final locations = createTestStorageLocations();
        final spyLibrary = _SpyAndroidMacPhotoLibraryService(
          picturesDirOverride: locations.exportsDir,
        );
        final container = createTestContainer(
          locations: locations,
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(spyLibrary),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);
        controller.selectCaptureMode(CaptureMode.singleRawDng);

        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(_asyncFlushSettleDelay);

        expect(spyLibrary.saveCalls, hasLength(1));
        expect(
          spyLibrary.saveCalls.first.dngPath != null ||
              spyLibrary.saveCalls.first.hasDngBytes,
          isTrue,
        );
        expect(spyLibrary.saveCalls.first.replaceJpegUri, isNull);

        var photo = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(photo.savedJpegLibraryUri, equals(_mockAndroidJpegUri));
        expect(photo.savedDngLibraryUri, equals(_mockAndroidDngUri));
        expect(photo.savedPhotosLibraryUri, equals(_mockMacSecondaryPhotosUri));

        // Edit the photo look and re-save in place (`saveAsCopy: false`).
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                exposureCompensation: _editedExposureEv,
                contrast: _editedContrast,
              ),
        );
        await controller.redevelopSelectedCaptureWithActiveRecipe();
        await controller.waitForPendingCaptureFlushes();

        final savedUri = await controller.saveSelectedCaptureToLibrary(
          saveAsCopy: false,
        );
        expect(savedUri, equals(_mockAndroidJpegUri));
        expect(spyLibrary.saveCalls, hasLength(2));
        final inPlaceCall = spyLibrary.saveCalls.last;
        expect(inPlaceCall.replaceJpegUri, equals(_mockAndroidJpegUri));
        expect(inPlaceCall.dngPath, isNull);
        expect(inPlaceCall.hasDngBytes, isFalse);

        photo = container.read(filmicStudioControllerProvider).selectedCapture!;
        expect(photo.savedDngLibraryUri, equals(_mockAndroidDngUri));

        // Exporting a capture bundle also skips duplicate system-library DNG upload
        // and never clobbers content:// savedDngLibraryUri with bundle.dngPath!
        final bundle = await controller.exportSelectedCaptureBundle();
        expect(bundle, isNotNull);
        expect(bundle!.dngPath, isNotNull);
        final bundleCall = spyLibrary.saveCalls.last;
        expect(bundleCall.replaceJpegUri, equals(_mockAndroidJpegUri));
        expect(bundleCall.dngPath, isNull);

        photo = container.read(filmicStudioControllerProvider).selectedCapture!;
        expect(photo.savedDngLibraryUri, equals(_mockAndroidDngUri));

        // Removing export passes savedJpegLibraryUri, savedDngLibraryUri, AND macOS savedPhotosLocation!
        expect(await controller.removeSelectedCaptureExport(), isTrue);
        expect(spyLibrary.deleteCalls, hasLength(1));
        expect(
          spyLibrary.deleteCalls.single.savedUris,
          containsAll(<String>[
            _mockAndroidJpegUri,
            _mockAndroidDngUri,
            _mockMacSecondaryPhotosUri,
          ]),
        );

        // Explicit `saveAsCopy: true` (`_edit1`) does NOT pass replaceJpegUri and DOES include DNG.
        await controller.saveSelectedCaptureToLibrary(saveAsCopy: true);
        final copyCall = spyLibrary.saveCalls.last;
        expect(copyCall.replaceJpegUri, isNull);
        expect(copyCall.dngPath != null || copyCall.hasDngBytes, isTrue);
      },
    );

    test(
      '6. Post-prune toggleSelectedCaptureFullNegative is a clean no-op and post-prune redevelop falls back cleanly without double-crop',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);
        controller
          ..selectCaptureMode(CaptureMode.singleRawDng)
          ..setPhotoFramePreset(PhotoFramePreset.galleryWhite);

        final zoomedStop = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .last;
        await controller.routeLensLatestWins(zoomedStop);
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(_asyncFlushSettleDelay);

        final rollStore = container.read(captureRollStoreProvider);
        final initial = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final initialWidth = initial.summary.width;
        final initialHeight = initial.summary.height;
        expect(await rollStore.readOriginalJpeg(initial.id), isNull);

        // Prune RAW negative and dismiss banner so quickUndoBanner is null.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        expect(await controller.pruneSelectedCaptureRawNegative(), isTrue);
        controller.dismissQuickUndoBanner();
        expect(
          container.read(filmicStudioControllerProvider).quickUndoBanner,
          isNull,
        );

        // Toggling Full Negative on a pruned photo is a no-op (no state mutation, no bogus banner).
        await controller.toggleSelectedCaptureFullNegative();
        var state = container.read(filmicStudioControllerProvider);
        expect(state.selectedCapture!.showFullNegative, isFalse);
        expect(state.quickUndoBanner, isNull);

        // Re-develop pruned photo with active recipe AND via roll-character archive path:
        // neither throws nor double-crops, and ungradedBmpBytes stays populated.
        controller.selectFilmStock(FilmStockId.ironAndSilver);
        await controller.redevelopSelectedCaptureWithActiveRecipe();
        await controller.waitForPendingCaptureFlushes();

        state = container.read(filmicStudioControllerProvider);
        final afterRedevelop = state.selectedCapture!;
        expect(state.captureStatus, isA<CaptureStatusSucceeded>());
        expect(afterRedevelop.summary.width, equals(initialWidth));
        expect(afterRedevelop.summary.height, equals(initialHeight));
        expect(afterRedevelop.cropFactor, closeTo(1.0, _cropEpsilon));

        await controller.toggleCaptureRollCharacterFresh(afterRedevelop.id);
        await controller.waitForPendingCaptureFlushes();

        state = container.read(filmicStudioControllerProvider);
        expect(state.captureStatus, isA<CaptureStatusSucceeded>());
        expect(state.selectedCapture!.summary.ungradedBmpBytes, isNotEmpty);
      },
    );
  });
}
