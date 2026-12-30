import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/utils/fmc_media_naming.dart';
import 'package:filmic/src/features/darkroom/darkroom_export_menu.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Duration _shortAbsenceDuration = Duration(seconds: 30);
const Duration _longAbsenceDuration = Duration(minutes: 5);
const double _customSaturationBoost = 1.38;
const double _customHighlightRolloff = 0.64;
const String _recordedVideoFileName = 'VID-TEST.mp4';
const int _testCaptureYear = 2026;
const int _testCaptureMonth = 10;
const int _testCaptureDay = 30;
const int _photoCaptureHour = 8;
const int _photoCaptureMinute = 15;
const int _photoCaptureSecond = 30;
const int _videoCaptureHour = 9;
const int _videoCaptureMinute = 42;
const int _videoCaptureSecond = 7;
const int _secondBurstSequence = 2;
const String _jpgExtension = '.jpg';
const String _dngExtension = '.dng';
const String _mp4Extension = '.mp4';
final DateTime _photoCaptureUtc = DateTime.utc(
  _testCaptureYear,
  _testCaptureMonth,
  _testCaptureDay,
  _photoCaptureHour,
  _photoCaptureMinute,
  _photoCaptureSecond,
);
final DateTime _videoCaptureUtc = DateTime.utc(
  _testCaptureYear,
  _testCaptureMonth,
  _testCaptureDay,
  _videoCaptureHour,
  _videoCaptureMinute,
  _videoCaptureSecond,
);
final RegExp _canonicalFmcBasenamePattern = RegExp(
  '^${FmcMediaNaming.prefix}_\\d{8}_\\d{6}(?:_\\d{2,3})?\$',
);
final Uint8List _sampleVideoBytes = Uint8List.fromList(<int>[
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
]);

/// Spy [SystemPhotoLibraryService] that delegates to the real desktop/temp
/// implementation while recording every [saveCapture] and [saveVideo] invocation.
class _RecordingSystemPhotoLibraryService extends SystemPhotoLibraryService {
  _RecordingSystemPhotoLibraryService({required String picturesDirOverride})
    : super(picturesDirOverride: picturesDirOverride);

  final List<SystemLibrarySaveResult> savedCaptures =
      <SystemLibrarySaveResult>[];
  final List<SystemLibrarySaveResult> savedVideos = <SystemLibrarySaveResult>[];

  @override
  Future<SystemLibrarySaveResult> saveCapture({
    String? basename,
    String? stem,
    String? jpegPath,
    String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
    String? replaceJpegUri,
  }) async {
    final result = await super.saveCapture(
      basename: basename,
      stem: stem,
      jpegPath: jpegPath,
      dngPath: dngPath,
      jpegBytes: jpegBytes,
      dngBytes: dngBytes,
      replaceJpegUri: replaceJpegUri,
    );
    savedCaptures.add(result);
    return result;
  }

  @override
  Future<SystemLibrarySaveResult> saveVideo({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
  }) async {
    final result = await super.saveVideo(
      basename: basename,
      stem: stem,
      videoPath: videoPath,
      videoBytes: videoBytes,
      mimeType: mimeType,
    );
    savedVideos.add(result);
    return result;
  }
}

/// Multi-camera fake [CrossPlatformCameraService] with ultra-wide (`2`, 14mm),
/// main/middle (`0`, 24mm), telephoto (`3`, 77mm), and front (`1`, 24mm) lenses,
/// plus real file-backed video recording.
class _MultiLensLifecycleCameraService extends CrossPlatformCameraService {
  _MultiLensLifecycleCameraService({required this.videoOutputDir});

  final String videoOutputDir;
  bool _streaming = false;
  bool _recordingVideo = false;
  CameraLensFacing lastEnabledLensFacing = CameraLensFacing.back;
  final List<String> selectedPhysicalCameras = <String>[];
  final List<double> appliedZoomFactors = <double>[];

  static const List<PhysicalCameraSpec> _allCameraSpecs = <PhysicalCameraSpec>[
    PhysicalCameraSpec(
      cameraId: '2',
      lensFacing: CameraLensFacing.back,
      focalLengthMm: 2.2,
      sensorWidthMm: 5.6,
      sensorHeightMm: 4.2,
      pixelWidth: 4000,
      pixelHeight: 3000,
      equivalentFocalMm: 14.0,
      apertureFNumber: 2.2,
    ),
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
    PhysicalCameraSpec(
      cameraId: '3',
      lensFacing: CameraLensFacing.back,
      focalLengthMm: 18.0,
      sensorWidthMm: 8.4,
      sensorHeightMm: 6.3,
      pixelWidth: 4000,
      pixelHeight: 3000,
      equivalentFocalMm: 77.0,
      apertureFNumber: 2.8,
    ),
    PhysicalCameraSpec(
      cameraId: '1',
      lensFacing: CameraLensFacing.front,
      focalLengthMm: 3.2,
      sensorWidthMm: 4.8,
      sensorHeightMm: 3.6,
      pixelWidth: 3264,
      pixelHeight: 2448,
      equivalentFocalMm: 24.0,
      apertureFNumber: 2.2,
    ),
  ];

  HardwareCameraCapabilities _capabilities = const HardwareCameraCapabilities(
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
    physicalCameras: _allCameraSpecs,
  );

  @override
  bool get isLiveCameraStreaming => _streaming;

  @override
  bool get isRecordingVideo => _recordingVideo;

  @override
  bool get supportsVideoDevelop => false;

  @override
  HardwareCameraCapabilities get capabilities => _capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _streaming = true;
    lastEnabledLensFacing = lensFacing;
    final defaultIdForFacing = lensFacing == CameraLensFacing.front ? '1' : '0';
    _capabilities = _capabilities.copyWith(
      lensFacing: lensFacing,
      cameraId: defaultIdForFacing,
    );
    return true;
  }

  @override
  void disableLiveCamera() {
    _streaming = false;
  }

  @override
  Future<bool> switchCamera() async {
    final nextFacing = _capabilities.lensFacing == CameraLensFacing.front
        ? CameraLensFacing.back
        : CameraLensFacing.front;
    final nextCameraId = nextFacing == CameraLensFacing.front ? '1' : '0';
    _capabilities = _capabilities.copyWith(
      lensFacing: nextFacing,
      cameraId: nextCameraId,
    );
    return true;
  }

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedPhysicalCameras.add(cameraId);
    _capabilities = _capabilities.copyWith(cameraId: cameraId);
    return true;
  }

  @override
  Future<bool> setZoomFactor(double factor) async {
    appliedZoomFactors.add(factor);
    return true;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    _recordingVideo = true;
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recordingVideo = false;
    final videoFile = File(
      joinStoragePath(videoOutputDir, _recordedVideoFileName),
    );
    videoFile.writeAsBytesSync(_sampleVideoBytes, flush: true);
    return RecordedVideoClip(
      videoFilePath: videoFile.path,
      posterBmpBytes: Uint8List(0),
      width: 1920,
      height: 1080,
      fps: 30,
      durationMs: 4000,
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

  group('Session Close & Reopen Lifecycle Flow', () {
    test(
      'short absence (< 2 min) preserves workspace, zoom stop, front/back lens, and edit state; '
      'long absence (>= 2 min) resets to main Viewfinder and default uncropped rear main camera while keeping film sim & recipe',
      () async {
        final locations = createTestStorageLocations();
        final cameraService = _MultiLensLifecycleCameraService(
          videoOutputDir: locations.rollDir,
        );
        var currentTime = DateTime.utc(2026, 10, 30, 8, 0, 0);

        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.debugClockNow = () => currentTime;

        await controller.connectLiveCamera();
        final initialState = container.read(filmicStudioControllerProvider);
        expect(initialState.showLevelIndicator, isTrue);
        final defaultMainStop = initialState.defaultFocalStop;
        expect(defaultMainStop, isNotNull);
        expect(defaultMainStop!.physicalCameraId, equals('0'));
        expect(defaultMainStop.cropFactor, closeTo(1.0, 1e-4));
        expect(
          initialState.effectiveLensFocalMm,
          closeTo(defaultMainStop.framedFocalMm, 1e-3),
        );

        // Pick a custom film simulation + recipe adjustment, toggle level off, zoom to telephoto, and switch to Darkroom.
        controller
          ..selectFilmStock(FilmStockId.tungsten800T)
          ..toggleHorizonLevelIndicator();
        expect(
          container.read(filmicStudioControllerProvider).showLevelIndicator,
          isFalse,
        );
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                saturation: _customSaturationBoost,
                highlightRolloff: _customHighlightRolloff,
              ),
        );
        final stops = container.read(filmicStudioControllerProvider).focalStops;
        final teleStop = stops.last;
        expect(
          teleStop.framedFocalMm,
          greaterThan(defaultMainStop.framedFocalMm),
        );
        await controller.routeLensLatestWins(teleStop);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        // 1. Short absence (30 seconds < 2 minutes): everything stays as-is.
        controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        currentTime = currentTime.add(_shortAbsenceDuration);
        controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await Future<void>.delayed(const Duration(milliseconds: 20));

        final afterShortResume = container.read(filmicStudioControllerProvider);
        expect(afterShortResume.activeWorkspace, equals(WorkspaceTab.darkroom));
        expect(afterShortResume.showLevelIndicator, isFalse);
        expect(
          afterShortResume.effectiveLensFocalMm,
          closeTo(teleStop.framedFocalMm, 1e-3),
        );
        expect(
          afterShortResume.activeStockId,
          equals(FilmStockId.tungsten800T),
        );
        expect(
          afterShortResume.activeRecipe.saturation,
          closeTo(_customSaturationBoost, 1e-3),
        );

        // Flip to the front selfie camera, set self-timer and manual focus, then close for 5 minutes.
        await controller.flipCameraLensFacing();
        controller.cycleSelfTimer();
        controller.setFocusDistance(1.8);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .hardwareCapabilities
              .lensFacing,
          equals(CameraLensFacing.front),
        );

        // 2. Long absence (5 minutes >= 2 minutes):
        //    - Returns to main camera Viewfinder
        //    - Resets back to rear main (middle) uncropped camera at 1.0x
        //    - Resets transient self-timer and autofocus
        //    - Keeps the last-picked film simulation & recipe adjustments
        controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        currentTime = currentTime.add(_longAbsenceDuration);
        controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await Future<void>.delayed(const Duration(milliseconds: 30));

        final afterLongResume = container.read(filmicStudioControllerProvider);
        expect(
          afterLongResume.activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );
        expect(
          afterLongResume.hardwareCapabilities.lensFacing,
          equals(CameraLensFacing.back),
        );
        expect(
          cameraService.lastEnabledLensFacing,
          equals(CameraLensFacing.back),
        );
        expect(
          afterLongResume.effectiveLensFocalMm,
          closeTo(defaultMainStop.framedFocalMm, 1e-3),
        );
        expect(afterLongResume.activeLensRoute?.physicalCameraId, equals('0'));
        expect(afterLongResume.activeLensRoute?.cropFactor, closeTo(1.0, 1e-4));
        expect(afterLongResume.selfTimer, equals(SelfTimerDuration.off));
        expect(afterLongResume.isAutoFocus, isTrue);
        expect(afterLongResume.showLevelIndicator, isFalse);
        expect(afterLongResume.activeStockId, equals(FilmStockId.tungsten800T));
        expect(
          afterLongResume.activeRecipe.saturation,
          closeTo(_customSaturationBoost, 1e-3),
        );
        expect(
          afterLongResume.activeRecipe.highlightRolloff,
          closeTo(_customHighlightRolloff, 1e-3),
        );
      },
    );

    test(
      'cold app restart restores the last-picked film simulation & recipe while booting into Viewfinder at default zoom',
      () async {
        final locations = createTestStorageLocations();
        final container1 = createTestContainer(locations: locations);
        final controller1 = container1.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container1);
        await controller1.waitForPendingCaptureFlushes();

        expect(
          container1.read(filmicStudioControllerProvider).showLevelIndicator,
          isTrue,
        );
        controller1
          ..selectFilmStock(FilmStockId.chrome64)
          ..toggleHorizonLevelIndicator();
        controller1.updateRecipe(
          container1
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(saturation: _customSaturationBoost),
        );
        controller1.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        await controller1.waitForPendingCaptureFlushes();
        await Future<void>.delayed(const Duration(milliseconds: 30));
        container1.dispose();

        // Simulate cold restart on the same persistent storage.
        final container2 = createTestContainer(locations: locations);
        final controller2 = container2.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller2.waitForPendingCaptureFlushes();

        final restoredState = container2.read(filmicStudioControllerProvider);
        expect(restoredState.activeWorkspace, equals(WorkspaceTab.viewfinder));
        expect(restoredState.activeStockId, equals(FilmStockId.chrome64));
        expect(restoredState.showLevelIndicator, isFalse);
        expect(
          restoredState.activeRecipe.saturation,
          closeTo(_customSaturationBoost, 1e-3),
        );
      },
    );
  });

  group('Default Auto-Save of Photos & Videos + Dedicated RAW (.dng) Export', () {
    test(
      'capturing a photo automatically saves it to the system library / disk, and Export RAW (.dng) writes standalone 16-bit DNG',
      () async {
        final locations = createTestStorageLocations();
        final photoLibrary = _RecordingSystemPhotoLibraryService(
          picturesDirOverride: locations.exportsDir,
        );
        final container = createTestContainer(
          locations: locations,
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(photoLibrary),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.debugClockNow = () => _photoCaptureUtc;
        await selectCalibrationBench(container);
        await controller.waitForPendingCaptureFlushes();

        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(const Duration(milliseconds: 20));

        // 1. Photo is automatically saved to system library / disk by default
        //    under its canonical FmcMediaNaming basename (`FMC_YYYYMMDD_HHMMSS`).
        final expectedPhotoBasename = FmcMediaNaming.formatBasename(
          _photoCaptureUtc,
        );
        expect(photoLibrary.savedCaptures, isNotEmpty);
        final autoSaved = photoLibrary.savedCaptures.first;
        expect(autoSaved.saved, isTrue);
        expect(autoSaved.basename, matches(_canonicalFmcBasenamePattern));
        expect(autoSaved.basename, equals(expectedPhotoBasename));
        expect(autoSaved.savedJpegLocation, isNotNull);
        final autoSavedJpegFile = File(autoSaved.savedJpegLocation!);
        expect(autoSavedJpegFile.existsSync(), isTrue);
        expect(
          autoSavedJpegFile.uri.pathSegments.last,
          equals('$expectedPhotoBasename$_jpgExtension'),
        );
        expect(autoSavedJpegFile.lengthSync(), greaterThan(512));

        // 2. Darkroom Export menu offers dedicated Export RAW (.dng) & Share RAW (.dng) for RAW photos.
        final selected = container
            .read(filmicStudioControllerProvider)
            .selectedCapture;
        expect(selected, isNotNull);
        expect(selected!.summary.hasNegative, isTrue);
        expect(selected.effectiveExportBasename, equals(expectedPhotoBasename));
        final photoActions = DarkroomExportAction.photoActionsFor(
          hasRawNegative: selected.summary.hasNegative,
        );
        expect(
          photoActions,
          containsAll(<DarkroomExportAction>[
            DarkroomExportAction.saveToLibrary,
            DarkroomExportAction.exportRawDng,
            DarkroomExportAction.sharePhoto,
            DarkroomExportAction.shareRawDng,
          ]),
        );

        // 3. Dedicated Export RAW (.dng) writes standalone 16-bit DNG and saves it to the system library.
        final exportedDngPath = await controller.exportSelectedRawNegative();
        expect(exportedDngPath, isNotNull);
        final dngFile = File(exportedDngPath!);
        expect(dngFile.existsSync(), isTrue);
        expect(
          dngFile.uri.pathSegments.last,
          equals('$expectedPhotoBasename$_dngExtension'),
        );
        expect(
          photoLibrary.savedCaptures.last.basename,
          equals(expectedPhotoBasename),
        );
        final dngBytes = dngFile.readAsBytesSync();
        expect(dngBytes.length, greaterThan(1024));
        // Little-endian TIFF/DNG magic ('II*\0' = [0x49, 0x49, 0x2A, 0x00]).
        expect(dngBytes.sublist(0, 4), equals(<int>[0x49, 0x49, 0x2A, 0x00]));

        // 4. Same-second burst capture disambiguates with canonical `_02` sequence suffix.
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        final expectedBurstBasename = FmcMediaNaming.formatBasename(
          _photoCaptureUtc,
          subsecSeq: _secondBurstSequence,
        );
        final burstAutoSaved = photoLibrary.savedCaptures.last;
        expect(burstAutoSaved.saved, isTrue);
        expect(burstAutoSaved.basename, matches(_canonicalFmcBasenamePattern));
        expect(burstAutoSaved.basename, equals(expectedBurstBasename));
      },
    );

    test(
      'recording a video clip automatically saves it to the system library / disk, and exportSelectedVideoClip saves on demand',
      () async {
        final locations = createTestStorageLocations();
        final photoLibrary = _RecordingSystemPhotoLibraryService(
          picturesDirOverride: locations.exportsDir,
        );
        final cameraService = _MultiLensLifecycleCameraService(
          videoOutputDir: locations.rollDir,
        );
        final container = createTestContainer(
          locations: locations,
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(photoLibrary),
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.debugClockNow = () => _videoCaptureUtc;
        await controller.connectLiveCamera();
        await controller.waitForPendingCaptureFlushes();

        await controller.startVideoCapture();
        await controller.stopVideoCapture();
        await controller.waitForPendingCaptureFlushes();
        await Future<void>.delayed(const Duration(milliseconds: 40));

        final expectedVideoBasename = FmcMediaNaming.formatBasename(
          _videoCaptureUtc,
        );
        expect(photoLibrary.savedVideos, isNotEmpty);
        final autoSavedVideo = photoLibrary.savedVideos.first;
        expect(autoSavedVideo.saved, isTrue);
        expect(autoSavedVideo.basename, matches(_canonicalFmcBasenamePattern));
        expect(autoSavedVideo.basename, equals(expectedVideoBasename));
        expect(autoSavedVideo.savedVideoLocation, isNotNull);
        final savedVideoFile = File(autoSavedVideo.savedVideoLocation!);
        expect(savedVideoFile.existsSync(), isTrue);
        expect(
          savedVideoFile.uri.pathSegments.last,
          equals('$expectedVideoBasename$_mp4Extension'),
        );

        expect(
          DarkroomExportAction.videoActions,
          containsAll(<DarkroomExportAction>[
            DarkroomExportAction.saveVideoToLibrary,
            DarkroomExportAction.shareVideo,
          ]),
        );

        final previousSaveCount = photoLibrary.savedVideos.length;
        // 1-tap Save when already saved and unedited performs an instant no-op ('Saved ✓').
        final noOpSaveLocation = await controller.exportSelectedVideoClip();
        expect(noOpSaveLocation, equals(autoSavedVideo.savedVideoLocation));
        expect(photoLibrary.savedVideos.length, equals(previousSaveCount));

        // Explicit Save Copy writes an _edit1 copy on demand.
        final manualCopyLocation = await controller.exportSelectedVideoClip(
          saveAsCopy: true,
        );
        expect(manualCopyLocation, isNotNull);
        expect(photoLibrary.savedVideos.length, equals(previousSaveCount + 1));
        expect(
          photoLibrary.savedVideos.last.basename,
          equals('${expectedVideoBasename}_edit1'),
        );
      },
    );

    test(
      'interactive Film Lab editing on a RAW photo grades directly from the 16-bit DNG negative',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);

        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();

        final beforeEdit = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(beforeEdit.summary.hasNegative, isTrue);
        final initialPreviewBytes = Uint8List.fromList(
          beforeEdit.summary.previewBmpBytes,
        );

        controller.openSelectedPhotoInFilmLab();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );

        // Switch film simulation and boost exposure/contrast while editing the RAW photo.
        controller.selectFilmStock(FilmStockId.ironAndSilver);
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(exposureCompensation: 0.85, contrast: 1.30),
        );
        await Future<void>.delayed(const Duration(milliseconds: 30));

        final duringEdit = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(duringEdit.stockPreset.id, equals(FilmStockId.ironAndSilver));
        expect(
          duringEdit.summary.previewBmpBytes,
          isNot(equals(initialPreviewBytes)),
        );
        // Because grading ran against the 16-bit DNG negative, negativeSizeBytes is preserved.
        expect(
          duringEdit.summary.negativeSizeBytes,
          equals(beforeEdit.summary.negativeSizeBytes),
        );
      },
    );
  });
}
