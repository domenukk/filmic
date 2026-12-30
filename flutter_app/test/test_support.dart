import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

/// Prefix of the per-test temporary storage root.
const String testStorageRootPrefix = 'filmic_test_storage_';

/// Answers `developVideoClip` the way the native plugins do: the graded clip
/// is written to `outputClipPath` (here a byte copy of the source) and its
/// path is returned in a result map, so the real decode path is exercised.
Map<Object?, Object?> _developVideoClipLikeNative(Object? arguments) {
  final args = arguments is Map ? arguments : const <Object?, Object?>{};
  final source = args[HardwareCameraArg.sourceClipPath];
  final output = args[HardwareCameraArg.outputClipPath];
  if (source is! String || output is! String) {
    throw PlatformException(
      code: 'INVALID_ARGS',
      message: 'developVideoClip needs source and output paths',
    );
  }
  final sourceFile = File(source);
  if (!sourceFile.existsSync()) {
    throw PlatformException(
      code: 'SOURCE_MISSING',
      message: 'developVideoClip source $source does not exist',
    );
  }
  sourceFile.copySync(output);
  return <Object?, Object?>{
    HardwareCameraKey.videoFilePath: output,
    HardwareCameraKey.developedFrames: 1,
  };
}

/// Installs default mock method call handlers for `co.dmnk.filmic.camera/hardware_camera`
/// and `co.dmnk.filmic.camera/control` so tests on macOS/desktop run hermetically
/// without native camera or CoreLocation plugins.
void installDefaultMockCameraChannel({bool onlyIfUnset = false}) {
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const channel = MethodChannel(HardwareCameraChannelName.methods);
  const controlChannel = MethodChannel(HardwareCameraChannelName.control);

  final installMethods =
      !onlyIfUnset ||
      messenger.checkMockMessageHandler(
        HardwareCameraChannelName.methods,
        null,
      );
  final installControl =
      !onlyIfUnset ||
      messenger.checkMockMessageHandler(
        HardwareCameraChannelName.control,
        null,
      );

  if (installMethods) {
    messenger.setMockMethodCallHandler(channel, (call) async {
      if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
        return <Object?, Object?>{
          HardwareCameraKey.hasCameraHardware: false,
          HardwareCameraKey.fallbackReason:
              'No physical camera hardware connected to device',
        };
      }
      if (call.method == HardwareCameraMethod.startLiveStream.wire) {
        return false;
      }
      if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
        return null;
      }
      if (call.method == HardwareCameraMethod.developVideoClip.wire) {
        return _developVideoClipLikeNative(call.arguments);
      }
      if (call.method == HardwareCameraMethod.videoDevelopProgress.wire) {
        return <Object?, Object?>{HardwareCameraKey.developProgress: 1.0};
      }
      return true;
    });
  }

  if (installControl) {
    messenger.setMockMethodCallHandler(controlChannel, (call) async {
      if (call.method == HardwareCameraMethod.requestLocationPermission.wire) {
        return false;
      }
      if (call.method == HardwareCameraMethod.queryGpsLocation.wire) {
        return <Object?, Object?>{
          HardwareCameraKey.status: HardwareGpsStatus.unavailable.wire,
        };
      }
      return true;
    });
  }

  addTearDown(() {
    if (installMethods) {
      messenger.setMockMethodCallHandler(channel, null);
    }
    if (installControl) {
      messenger.setMockMethodCallHandler(controlChannel, null);
    }
  });
}

/// Creates Filmic's real storage layout under a fresh temporary directory
/// that is deleted when the current test ends.
StorageLocations createTestStorageLocations() {
  installDefaultMockCameraChannel(onlyIfUnset: true);
  final root = Directory.systemTemp.createTempSync(testStorageRootPrefix);
  addTearDown(() => root.deleteSync(recursive: true));
  return createStorageLocationsUnder(
    supportDir: joinStoragePath(root.path, 'support'),
    documentsDir: joinStoragePath(root.path, 'documents'),
  );
}

/// Provider override pointing Filmic's storage at [locations].
Override storageOverride(StorageLocations locations) =>
    storageLocationsProvider.overrideWithValue(locations);

/// Provider override pointing Filmic's system photo library at [locations.exportsDir].
Override systemPhotoLibraryOverride(StorageLocations locations) =>
    systemPhotoLibraryServiceProvider.overrideWithValue(
      SystemPhotoLibraryService(picturesDirOverride: locations.exportsDir),
    );

/// Provider overrides pointing both storage and photo library to test sandbox.
List<Override> testStorageOverrides(StorageLocations locations) => <Override>[
  storageOverride(locations),
  systemPhotoLibraryOverride(locations),
];

/// Provider override pointing Filmic's GPS location service at [service].
Override gpsLocationOverride(GpsLocationService service) =>
    gpsLocationServiceProvider.overrideWithValue(service);

/// Provider override supplying a live camera fake whose boot connect succeeds.
Override connectedLiveCameraOverride() =>
    crossPlatformCameraServiceProvider.overrideWith((ref) {
      final service = _StreamingTestCameraService();
      ref.onDispose(service.dispose);
      return service;
    });

/// A container backed by temporary storage (or [locations] when given, e.g.
/// to simulate an app restart on the same storage). Disposed at test end.
///
/// Set [includeDefaultPhotoLibrary] to `false` when [extraOverrides] supplies a
/// custom `systemPhotoLibraryServiceProvider` override (Riverpod 3 forbids
/// duplicate provider overrides in the same container).
ProviderContainer createTestContainer({
  StorageLocations? locations,
  List<Override> extraOverrides = const <Override>[],
  bool installCameraMock = true,
  bool includeDefaultPhotoLibrary = true,
}) {
  if (installCameraMock) {
    installDefaultMockCameraChannel(onlyIfUnset: true);
  }
  final effectiveLocations = locations ?? createTestStorageLocations();
  final container = ProviderContainer(
    overrides: <Override>[
      storageOverride(effectiveLocations),
      if (includeDefaultPhotoLibrary)
        systemPhotoLibraryOverride(effectiveLocations),
      ...extraOverrides,
    ],
  );
  addTearDown(container.dispose);
  return container;
}

/// Explicitly switches the controller to the Calibration Bench, the only
/// source of rendered frames in tests without camera hardware.
Future<void> selectCalibrationBench(ProviderContainer container) => container
    .read(filmicStudioControllerProvider.notifier)
    .selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);

/// Test-only view over [DevelopedFrameSummary] that falls back to [previewBmpBytes]
/// when [ungradedBmpBytes] has not yet been populated on disk/memory, preventing
/// `precacheImage(MemoryImage(...))` from receiving empty bytes.
class TestDevelopedResultView {
  const TestDevelopedResultView(this._summary);
  final DevelopedFrameSummary _summary;

  Uint8List get previewBmpBytes => _summary.previewBmpBytes;
  Uint8List get ungradedBmpBytes => _summary.ungradedBmpBytes.isNotEmpty
      ? _summary.ungradedBmpBytes
      : _summary.previewBmpBytes;
}

/// Test-only compatibility shim for screenshot precaching and bundle assertions.
extension TestCapturedFrameRecordSummaryX on CapturedFrameRecord {
  TestDevelopedResultView get developedResult =>
      TestDevelopedResultView(summary);
}

/// Test-only synchronous bundle field access when backed by native storage.
extension TestFutureOrExportedPhotoBundleX on FutureOr<ExportedPhotoBundle?> {
  ExportedPhotoBundle get _resolved => switch (this) {
    final ExportedPhotoBundle bundle => bundle,
    null => throw StateError('ExportedPhotoBundle was null'),
    final Future<ExportedPhotoBundle?> _ => throw StateError(
      'ExportedPhotoBundle is asynchronous; await exportSelectedCaptureBundle()',
    ),
  };

  String get jpgPath => _resolved.jpgPath;
  String get filmicSidecarPath => _resolved.filmicSidecarPath;
  String? get dngPath => _resolved.dngPath;
}

/// Loads real system typography (Roboto, MaterialIcons, and monospace fonts)
/// for screenshot fidelity during headless widget testing across Linux, macOS, and Windows.
Future<void> loadSystemFontsForScreenshots() async {
  final homeDir =
      Platform.environment['HOME'] ?? Platform.environment['USERPROFILE'] ?? '';
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  final candidateFontDirs = <String>[
    if (flutterRoot.isNotEmpty)
      '$flutterRoot/bin/cache/artifacts/material_fonts',
    if (homeDir.isNotEmpty)
      '$homeDir/.local/share/flutter/bin/cache/artifacts/material_fonts',
    if (homeDir.isNotEmpty)
      '$homeDir/flutter/bin/cache/artifacts/material_fonts',
    if (homeDir.isNotEmpty)
      '$homeDir/toolchains/flutter/bin/cache/artifacts/material_fonts',
  ];

  Directory? materialFontsDir;
  for (final candidate in candidateFontDirs) {
    final d = Directory(candidate);
    if (d.existsSync()) {
      materialFontsDir = d;
      break;
    }
  }

  Future<ByteData> readFontBytes(String path) async {
    final bytes = await File(path).readAsBytes();
    return ByteData.sublistView(Uint8List.fromList(bytes));
  }

  File? findFileCaseInsensitive(Directory dir, String filename) {
    final direct = File('${dir.path}/$filename');
    if (direct.existsSync()) return direct;
    final lower = filename.toLowerCase();
    try {
      for (final entity in dir.listSync()) {
        if (entity is File &&
            entity.uri.pathSegments.last.toLowerCase() == lower) {
          return entity;
        }
      }
    } on Object {
      // Ignore directory listing failures.
    }
    return null;
  }

  // 1. Roboto & MaterialIcons fonts
  if (materialFontsDir != null) {
    final robotoRegular = findFileCaseInsensitive(
      materialFontsDir,
      'Roboto-Regular.ttf',
    );
    final robotoMedium = findFileCaseInsensitive(
      materialFontsDir,
      'Roboto-Medium.ttf',
    );
    final robotoBold = findFileCaseInsensitive(
      materialFontsDir,
      'Roboto-Bold.ttf',
    );

    if (robotoRegular != null) {
      final robotoLoader = FontLoader('Roboto')
        ..addFont(readFontBytes(robotoRegular.path));
      if (robotoMedium != null) {
        robotoLoader.addFont(readFontBytes(robotoMedium.path));
      }
      if (robotoBold != null) {
        robotoLoader.addFont(readFontBytes(robotoBold.path));
      }
      await robotoLoader.load();
    }

    final materialIcons = findFileCaseInsensitive(
      materialFontsDir,
      'MaterialIcons-Regular.otf',
    );
    if (materialIcons != null) {
      final iconLoader = FontLoader('MaterialIcons')
        ..addFont(readFontBytes(materialIcons.path));
      await iconLoader.load();
    }
  }

  // 2. Monospace fonts (DejaVu Sans Mono on Linux, Consolas / Courier on Windows)
  final monoCandidates = <String>[
    '/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf',
    'C:/Windows/Fonts/consola.ttf',
    'C:/Windows/Fonts/cour.ttf',
    if (materialFontsDir != null) ...[
      '${materialFontsDir.path}/RobotoCondensed-Regular.ttf',
      '${materialFontsDir.path}/robotocondensed-regular.ttf',
    ],
  ];
  final monoBoldCandidates = <String>[
    '/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf',
    'C:/Windows/Fonts/consolab.ttf',
    'C:/Windows/Fonts/courbd.ttf',
    if (materialFontsDir != null) ...[
      '${materialFontsDir.path}/RobotoCondensed-Bold.ttf',
      '${materialFontsDir.path}/robotocondensed-bold.ttf',
    ],
  ];

  String? monoRegularPath;
  for (final path in monoCandidates) {
    if (File(path).existsSync()) {
      monoRegularPath = path;
      break;
    }
  }
  String? monoBoldPath;
  for (final path in monoBoldCandidates) {
    if (File(path).existsSync()) {
      monoBoldPath = path;
      break;
    }
  }

  if (monoRegularPath != null) {
    for (final family in <String>[
      'monospace',
      'JetBrains Mono',
      'Roboto Mono',
      'Consolas',
    ]) {
      final loader = FontLoader(family)
        ..addFont(readFontBytes(monoRegularPath));
      if (monoBoldPath != null) {
        loader.addFont(readFontBytes(monoBoldPath));
      }
      await loader.load();
    }
  }
}

/// Shared recording fake [CrossPlatformCameraService] for S3 physical lens
/// routing and S5 focus/exposure HAL verification across test suites.
class RecordingCameraService extends CrossPlatformCameraService {
  final List<String> selectedCameraIds = <String>[];
  final List<double> zoomFactorCalls = <double>[];
  final List<String> callOrderLog = <String>[];
  Completer<bool>? switchCameraGate;
  final List<Map<String, num>> focusMeteringCalls = <Map<String, num>>[];
  final List<double> exposureBiasCalls = <double>[];
  final List<bool> aeAfLockCalls = <bool>[];
  final List<bool> whiteBalanceLockCalls = <bool>[];
  final List<double> manualFocusCalls = <double>[];
  final List<Map<String, int>> manualExposureCalls = <Map<String, int>>[];

  HardwareCameraCapabilities capabilitiesToReturn =
      const HardwareCameraCapabilities(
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
        rawResolutionMode: RawResolutionMode.maximumResolution,
        supportsFocusRegions: true,
        supportsExposureRegions: true,
        supportsAeLock: true,
        supportsAfLock: true,
        supportsManualFocus: true,
        focusDistanceCalibration: FocusScaleCalibration.calibrated,
        minFocusDistanceDiopters: 10.0,
        exposureCompensationRangeStops: ExposureCompensationRange(
          minEv: -3.0,
          maxEv: 3.0,
          stepEv: 0.333333,
        ),
        exposureTimeRangeNs: ExposureTimeRange(
          minNs: 125000,
          maxNs: 1000000000,
        ),
        isoRange: IsoRange(minIso: 50, maxIso: 6400),
      );

  @override
  HardwareCameraCapabilities get capabilities => capabilitiesToReturn;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => capabilitiesToReturn;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedCameraIds.add(cameraId);
    callOrderLog.add('selectPhysicalCamera:$cameraId');
    final gate = switchCameraGate;
    if (gate != null) {
      return gate.future;
    }
    return true;
  }

  @override
  Future<bool> setZoomFactor(double factor) async {
    zoomFactorCalls.add(factor);
    callOrderLog.add('setZoomFactor:${factor.toStringAsFixed(3)}');
    return true;
  }

  @override
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
    bool continuousTracking = false,
  }) async {
    focusMeteringCalls.add(<String, num>{
      'normX': normX,
      'normY': normY,
      'sensorLeft': sensorLeft,
      'sensorTop': sensorTop,
      'sensorRight': sensorRight,
      'sensorBottom': sensorBottom,
    });
    return true;
  }

  @override
  Future<bool> setExposureBias(double evStops) async {
    exposureBiasCalls.add(evStops);
    return true;
  }

  @override
  Future<bool> setAeAfLock({required bool locked}) async {
    aeAfLockCalls.add(locked);
    return true;
  }

  @override
  Future<bool> setWhiteBalanceLock({required bool locked}) async {
    whiteBalanceLockCalls.add(locked);
    return true;
  }

  @override
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) async {
    manualFocusCalls.add(focusDioptersOrNorm);
    return true;
  }

  @override
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    manualExposureCalls.add(<String, int>{
      'exposureTimeNs': exposureTimeNs,
      'iso': iso,
    });
    return true;
  }
}

final class _StreamingTestCameraService extends RecordingCameraService {
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  bool _streaming = false;

  @override
  bool get isLiveCameraStreaming => _streaming;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
    started: _streaming,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _frames.stream;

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
  void dispose() {
    unawaited(_frames.close());
    super.dispose();
  }
}

/// Shared [CaptureRollBlobs] spy recording `read`, `write`, and `delete` keys.
final class WriteTrackingRollBlobs implements CaptureRollBlobs {
  WriteTrackingRollBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<String> writtenKeys = <String>[];
  final List<String> readKeys = <String>[];
  final List<String> deletedKeys = <String>[];

  void clearLog() {
    writtenKeys.clear();
    readKeys.clear();
    deletedKeys.clear();
  }

  @override
  Future<Uint8List?> read(String key) {
    readKeys.add(key);
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) {
    writtenKeys.add(key);
    return _inner.write(key, bytes);
  }

  @override
  Future<void> move(String fromKey, String toKey) =>
      _inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) {
    deletedKeys.add(key);
    return _inner.delete(key);
  }

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

/// Captures one Calibration Bench frame in [mode] and returns the updated state.
Future<FilmicStudioState> captureBenchFrame(
  ProviderContainer container,
  CaptureMode mode,
) async {
  final controller = container.read(filmicStudioControllerProvider.notifier);
  controller.selectCaptureMode(mode);
  await controller.triggerShutterCapture();
  return container.read(filmicStudioControllerProvider);
}

const Size _delayedPhoneViewport = Size(430, 932);
const int _delayedFrameWidth = 96;
const int _delayedFrameHeight = 72;
const int _delayedRgbChannels = 3;
const int _delayedByteMask = 0xFF;
const int _delayedDefaultStride = 17;
const int _delayedTestIso = 400;
const double _delayedTestShutterS = 1.0 / 125.0;
const double _delayedTestFocusDistM = 1.5;

/// Hardware camera driver whose `captureStillPhoto` waits on [captureGate]
/// while streaming live preview frames concurrently.
class DelayedHardwareCameraDriver implements HardwareCameraDriver {
  DelayedHardwareCameraDriver({
    required this.sampleRgbFrame,
    required this.sampleEncodedBytes,
  });

  final CapturedRgbCameraFrame sampleRgbFrame;
  final Uint8List sampleEncodedBytes;
  final StreamController<CapturedRgbCameraFrame> _livePreviewController =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  Completer<void> captureGate = Completer<void>();
  HardwareCaptureRequest? lastCaptureRequest;
  FileNegative? fileNegativeOverride;

  void pushPreviewFrame(CapturedRgbCameraFrame frame) =>
      _livePreviewController.add(frame);

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: fileNegativeOverride?.kind == NegativeKind.dng,
    deviceMake: 'Google',
    deviceModel: 'Cuttlefish Delayed Hal',
    cfaPattern: 'RGGB',
    sensorWidth: sampleRgbFrame.width,
    sensorHeight: sampleRgbFrame.height,
    lensFacing: lensFacing,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: fileNegativeOverride?.kind == NegativeKind.dng
        ? RawResolutionMode.standard
        : RawResolutionMode.none,
    cameraId: '0',
  );

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => sampleRgbFrame;

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi((controller) {
        controller.add(sampleRgbFrame);
        final sub = _livePreviewController.stream.listen(
          controller.add,
          onError: controller.addError,
          onDone: controller.close,
        );
        controller.onCancel = sub.cancel;
      });

  @override
  Stream<GravityVector> gravityVectors() => Stream<GravityVector>.multi(
    (controller) => controller.add(GravityVector.fixedUpright),
  );

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    lastCaptureRequest = request;
    await captureGate.future;
    final fileOverride = fileNegativeOverride;
    return HardwareCameraPhotoPayload(
      tier: fileOverride?.kind == NegativeKind.dng
          ? HardwareCameraCaptureTier.hardwareRaw16Dng
          : HardwareCameraCaptureTier.hardwareJpegFallback,
      width: sampleRgbFrame.width,
      height: sampleRgbFrame.height,
      deviceMake: 'Google',
      deviceModel: 'Cuttlefish Delayed Hal',
      negatives: <CapturedNegative>[
        fileOverride ??
            InMemoryNegative(
              bytes: sampleEncodedBytes,
              kind: NegativeKind.jpeg,
            ),
      ],
      sensorOrientation: SensorMountOrientation.deg90,
      lensFacing: CameraLensFacing.back,
    );
  }

  @override
  void stopLiveStream() {}
}

/// Mounts [FilmicCameraApp] connected to a [DelayedHardwareCameraDriver].
Future<(ProviderContainer, FilmicStudioController, DelayedHardwareCameraDriver)>
mountDelayedLiveCameraApp(
  WidgetTester tester, {
  CapturedRgbCameraFrame? initialFrame,
}) async {
  tester.view.physicalSize = _delayedPhoneViewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  const bridge = FilmicBridgeService();
  final sim = bridge.renderSimulatedViewfinderFrame(
    scene: SyntheticScenePreset.goldenHourPortrait,
    width: _delayedFrameWidth,
    height: _delayedFrameHeight,
    recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
    stockId: FilmStockId.chrome64,
    iso: _delayedTestIso,
    shutterSpeedS: _delayedTestShutterS,
    focusDistanceM: _delayedTestFocusDistM,
    timeSec: 0.0,
    useBayerRawPipeline: false,
  );
  final defaultRgb = Uint8List.fromList(
    List<int>.generate(
      _delayedFrameWidth * _delayedFrameHeight * _delayedRgbChannels,
      (i) => (i * _delayedDefaultStride) & _delayedByteMask,
    ),
  );
  final delayedDriver = DelayedHardwareCameraDriver(
    sampleRgbFrame:
        initialFrame ??
        CapturedRgbCameraFrame(
          width: _delayedFrameWidth,
          height: _delayedFrameHeight,
          rgbBytes: defaultRgb,
        ),
    sampleEncodedBytes: sim.ungradedBmpBytes,
  );
  final container = ProviderContainer(
    overrides: <Override>[
      storageOverride(createTestStorageLocations()),
      crossPlatformCameraServiceProvider.overrideWithValue(
        CrossPlatformCameraService(driverOverride: delayedDriver),
      ),
    ],
  );
  addTearDown(container.dispose);

  final controller = container.read(filmicStudioControllerProvider.notifier);
  await controller.selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(const Duration(milliseconds: 50));
  return (container, controller, delayedDriver);
}
