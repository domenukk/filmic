// Shared harness for Filmic's on-device (real camera) integration tests.
//
// Every run uses a throw-away storage root inside the app sandbox and a photo
// library writer that copies into that root, so running the suite on a
// personal phone never touches the real roll, studio settings, or the system
// Photos library. Checks are soft: each one prints a `DEVICE_E2E PASS|FAIL`
// line and the test fails once at the end with every failed check listed, so
// a single slow device build reports the whole picture.

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

/// Prefix of every structured result line.
const String deviceE2eTag = 'DEVICE_E2E';

/// Prefix of the per-run sandbox directory under the app's temp directory.
const String _sandboxPrefix = 'filmic_device_e2e_';
const String _supportDirName = 'support';
const String _documentsDirName = 'documents';
const String _libraryDirName = 'photo_library';

/// Pump granularity of the live (wall-clock) binding.
const Duration pumpStep = Duration(milliseconds: 50);

/// Gesture move granularity (one display frame at 60 Hz).
const Duration gestureStep = Duration(milliseconds: 16);

/// Poll interval of [waitUntil].
const Duration _pollInterval = Duration(milliseconds: 200);

/// Initial span between the two fingers of a pinch, in logical pixels.
const double pinchStartSpanPx = 90.0;

/// Number of moves a pinch is split into.
const int _pinchMoveSteps = 14;

/// Pointer id of a pinch's first finger (the second uses the next id); far
/// from the ids the binding assigns to single-finger gestures.
const int _firstPinchPointer = 41;

/// Small clearance past platform `computeHitSlop` / `computePanSlop` so a
/// one-finger drag defeats `LongPressGestureRecognizer` before the first frame
/// pump and enters `ScaleGestureRecognizer` with minimal first-update residual
/// across both Android (`panSlop = 16 px`) and Apple/desktop (`panSlop = 36 px`).
const double _slopCrossingMarginPx = 2.0;
const int _slopCrossingSteps = 6;

/// Number of moves a drag is split into.
const int _dragMoveSteps = 12;

/// Rec.709 luma weights for measuring decoded images.
const double _lumaR = 0.2126;
const double _lumaG = 0.7152;
const double _lumaB = 0.0722;
const int _rgbaStride = 4;

/// Unit gravity vectors (device coordinates) for each capture orientation.
const double _unitGravity = 1.0;

/// Viewfinder FPS floors for hardware GPU vs. SIMD CPU-reference execution.
const double _gpuSteadyViewfinderFps = 8.0;
const double _gpuFlowViewfinderFps = 4.0;
const double _cpuSteadyViewfinderFps = 3.5;
const double _cpuFlowViewfinderFps = 2.0;

/// Authoritative compute pipeline tier reported by `filmic_engine` (`Gate H`).
enum DeviceComputeTier {
  gpuAccelerated(
    label: 'gpu-accelerated',
    minSteadyViewfinderFps: _gpuSteadyViewfinderFps,
    minFlowViewfinderFps: _gpuFlowViewfinderFps,
  ),
  cpuReference(
    label: 'cpu-reference',
    minSteadyViewfinderFps: _cpuSteadyViewfinderFps,
    minFlowViewfinderFps: _cpuFlowViewfinderFps,
  );

  const DeviceComputeTier({
    required this.label,
    required this.minSteadyViewfinderFps,
    required this.minFlowViewfinderFps,
  });

  final String label;
  final double minSteadyViewfinderFps;
  final double minFlowViewfinderFps;

  static DeviceComputeTier fromEngineStatus(EngineStatusInfo info) =>
      info.gpuAccelerated
          ? DeviceComputeTier.gpuAccelerated
          : DeviceComputeTier.cpuReference;
}

/// Collects soft check results and prints structured log lines.
final class DeviceReport {
  final List<String> _failures = <String>[];
  int _passes = 0;

  List<String> get failures => List<String>.unmodifiable(_failures);
  int get passes => _passes;

  void info(String section, String message) =>
      debugPrint('$deviceE2eTag INFO [$section] $message');

  bool check(bool passed, String section, String message) {
    debugPrint('$deviceE2eTag ${passed ? 'PASS' : 'FAIL'} [$section] $message');
    if (passed) {
      _passes += 1;
    } else {
      _failures.add('[$section] $message');
    }
    return passed;
  }

  void summarize() {
    debugPrint(
      '$deviceE2eTag SUMMARY passed=$_passes failed=${_failures.length}',
    );
    for (final failure in _failures) {
      debugPrint('$deviceE2eTag FAILED $failure');
    }
  }
}

/// Real camera service whose gravity stream can be overridden, so tests can
/// simulate device orientations while the real camera keeps streaming.
final class OrientationOverridableCameraService
    extends CrossPlatformCameraService {
  OrientationOverridableCameraService() {
    _gravity = StreamController<GravityVector>.broadcast(
      onListen: _listenToRealGravity,
      onCancel: _cancelRealGravity,
    );
  }

  late final StreamController<GravityVector> _gravity;
  StreamSubscription<GravityVector>? _realGravity;
  bool _overriding = false;

  void _listenToRealGravity() {
    _realGravity ??= super.gravityVectors.listen(
      (vector) {
        if (!_overriding) {
          _gravity.add(vector);
        }
      },
      onError: _gravity.addError,
    );
  }

  void _cancelRealGravity() {
    final subscription = _realGravity;
    _realGravity = null;
    if (subscription != null) {
      unawaited(subscription.cancel());
    }
  }

  @override
  Stream<GravityVector> get gravityVectors => _gravity.stream;

  @override
  Stream<GravityVector> get gravityEvents => _gravity.stream;

  /// Ignores real sensor samples and delivers [orientation]'s gravity instead.
  void simulateOrientation(CaptureOrientation orientation) {
    _overriding = true;
    _gravity.add(gravityFor(orientation));
  }

  /// Resumes forwarding the real sensor samples.
  void releaseOrientation() {
    _overriding = false;
  }

  /// Gravity in device coordinates when the device is held in [orientation].
  static GravityVector gravityFor(CaptureOrientation orientation) =>
      switch (orientation) {
        CaptureOrientation.deg0 => const GravityVector(
            x: 0.0,
            y: -_unitGravity,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        CaptureOrientation.deg90 => const GravityVector(
            x: _unitGravity,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        CaptureOrientation.deg180 => const GravityVector(
            x: 0.0,
            y: _unitGravity,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        CaptureOrientation.deg270 => const GravityVector(
            x: -_unitGravity,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
      };

  @override
  void dispose() {
    _cancelRealGravity();
    unawaited(_gravity.close());
    super.dispose();
  }
}

/// Throw-away storage root, roll, and photo library for one test run.
final class DeviceSandbox {
  DeviceSandbox._(this.root, this.locations, this.libraryDir);

  factory DeviceSandbox.create() {
    final root = Directory.systemTemp.createTempSync(_sandboxPrefix);
    final locations = createStorageLocationsUnder(
      supportDir: joinStoragePath(root.path, _supportDirName),
      documentsDir: joinStoragePath(root.path, _documentsDirName),
    );
    final library = Directory(joinStoragePath(root.path, _libraryDirName))
      ..createSync(recursive: true);
    return DeviceSandbox._(root, locations, library);
  }

  final Directory root;
  final StorageLocations locations;
  final Directory libraryDir;

  /// Native files (videos, sidecars) recorded during the run, deleted at the end.
  final Set<String> nativeFilesToDelete = <String>{};

  File get studioSettingsFile => File(
        joinStoragePath(
          locations.rollDir,
          StorageConstants.studioSettingsFileName,
        ),
      );

  List<File> libraryFiles() => libraryDir.existsSync()
      ? libraryDir.listSync(recursive: true).whereType<File>().toList()
      : const <File>[];

  /// Hermetic storage, photo-library, and GPS provider overrides for this sandbox.
  List<Override> get providerOverrides => <Override>[
        storageLocationsProvider.overrideWithValue(locations),
        systemPhotoLibraryServiceProvider.overrideWithValue(
          SystemPhotoLibraryService(
            picturesDirOverride: libraryDir.path,
            platformOverride: HostCameraPlatform.macos,
          ),
        ),
        gpsLocationServiceProvider.overrideWithValue(
          DeterministicGpsLocationService(),
        ),
      ];

  void dispose() {
    for (final path in nativeFilesToDelete) {
      final file = File(path);
      if (file.existsSync()) {
        file.deleteSync();
      }
    }
    if (root.existsSync()) {
      root.deleteSync(recursive: true);
    }
  }
}

/// One mounted app instance: its provider container and real camera service.
final class DeviceSession {
  DeviceSession._(this.tester, this.container, this.cameraService);

  final WidgetTester tester;
  final ProviderContainer container;
  final OrientationOverridableCameraService cameraService;

  FilmicStudioController get controller =>
      container.read(filmicStudioControllerProvider.notifier);

  FilmicStudioState get state => container.read(filmicStudioControllerProvider);

  /// Queries the settled Rust `EngineStatusInfo` directly from `filmic_engine`.
  EngineStatusInfo get liveEngineInfo =>
      const FilmicBridgeService().queryEngineInfo();

  /// Active compute tier (`gpuAccelerated` vs `cpuReference`) for FPS checks.
  DeviceComputeTier get computeTier =>
      DeviceComputeTier.fromEngineStatus(liveEngineInfo);

  /// Mounts the full app on [sandbox] storage with the real camera.
  static Future<DeviceSession> mount(
    WidgetTester tester,
    DeviceSandbox sandbox,
  ) async {
    OrientationOverridableCameraService? created;
    await tester.pumpWidget(
      ProviderScope(
        overrides: <Override>[
          ...sandbox.providerOverrides,
          crossPlatformCameraServiceProvider.overrideWith((ref) {
            final service = OrientationOverridableCameraService();
            ref.onDispose(service.dispose);
            created = service;
            return service;
          }),
        ],
        child: const FilmicCameraApp(),
      ),
    );
    final container =
        ProviderScope.containerOf(tester.element(find.byType(FilmicCameraApp)));
    // Instantiate the controller (and with it the camera service) right away.
    container.read(filmicStudioControllerProvider);
    final service = created ??
        container.read(crossPlatformCameraServiceProvider)
            as OrientationOverridableCameraService;
    return DeviceSession._(tester, container, service);
  }

  /// Unmounts the app (disposing the controller and camera) like a cold quit.
  Future<void> unmount() async {
    await tester.pumpWidget(const SizedBox.shrink());
    await pumpFor(tester, const Duration(milliseconds: 600));
  }
}

/// Pumps the live binding for [duration] of wall-clock time.
///
/// On the live binding `pump(step)` itself waits `step` before drawing a
/// frame, so no extra delay is added between pumps.
Future<void> pumpFor(WidgetTester tester, Duration duration) async {
  final watch = Stopwatch()..start();
  do {
    await tester.pump(pumpStep);
  } while (watch.elapsed < duration);
}

/// Waits [duration] of wall-clock time without pumping: the only safe way to
/// wait while the app is paused/hidden, where frames are disabled and a pump
/// would never complete.
Future<void> idleFor(WidgetTester tester, Duration duration) async {
  await tester.runAsync(() => Future<void>.delayed(duration));
}

/// Pumps until [condition] holds; returns `false` after [timeout].
Future<bool> waitUntil(
  WidgetTester tester,
  bool Function() condition, {
  required Duration timeout,
}) async {
  final deadline = DateTime.now().add(timeout);
  while (!condition()) {
    if (DateTime.now().isAfter(deadline)) {
      return false;
    }
    await pumpFor(tester, _pollInterval);
  }
  await tester.pump();
  return true;
}

/// Counts developed live frames (and their mean luma) reaching the UI state.
final class LiveFrameMeter {
  LiveFrameMeter(ProviderContainer container) {
    _subscription = container.listen<LiveViewfinderFrame?>(
      filmicStudioControllerProvider.select((s) => s.liveFrame),
      (previous, next) {
        if (next != null && !identical(previous, next)) {
          _frames += 1;
          _lumaSum += next.scopes.meanLumaIre;
        }
      },
    );
  }

  late final ProviderSubscription<LiveViewfinderFrame?> _subscription;
  int _frames = 0;
  double _lumaSum = 0.0;

  int get frames => _frames;

  void reset() {
    _frames = 0;
    _lumaSum = 0.0;
  }

  /// Frames per second and mean luma (IRE) over [window]; luma is `null` when
  /// no frame arrived.
  Future<({double fps, double? meanLumaIre})> measure(
    WidgetTester tester,
    Duration window,
  ) async {
    reset();
    final watch = Stopwatch()..start();
    await pumpFor(tester, window);
    final seconds = watch.elapsedMilliseconds / Duration.millisecondsPerSecond;
    final frames = _frames;
    return (
      fps: seconds > 0.0 ? frames / seconds : 0.0,
      meanLumaIre: frames == 0 ? null : _lumaSum / frames,
    );
  }

  void close() => _subscription.close();
}

/// One-finger drag on [target]'s center: first crosses the pan slop along
/// [direction], then moves [distancePx] further. Returns after lifting.
Future<void> dragAcross(
  WidgetTester tester,
  Finder target, {
  required Offset direction,
  required double distancePx,
  void Function()? afterSlop,
}) async {
  final unit = direction / direction.distance;
  final start = tester.getCenter(target);
  final gesture = await tester.startGesture(start);
  var position = start;
  Future<void> moveBy(Offset delta, int steps) async {
    final stepDelta = delta / steps.toDouble();
    for (var i = 0; i < steps; i++) {
      position += stepDelta;
      await gesture.moveTo(position);
      await tester.pump(gestureStep);
    }
  }

  // Cross platform touchSlop (8 px on Android, 18 px on iOS/macOS) before the
  // first live frame pump so a slow frame never lets LongPressGestureRecognizer
  // steal the arena, while keeping below panSlop (16 px / 36 px) so the scale
  // recognizer accepts cleanly during the fine sub-steps with ~2-3 px residual.
  final gestureSettings = MediaQuery.maybeGestureSettingsOf(
    tester.element(target),
  );
  final touchSlop = computeHitSlop(PointerDeviceKind.touch, gestureSettings);
  final panSlop = computePanSlop(PointerDeviceKind.touch, gestureSettings);
  final preAcceptPx = math.min(
    touchSlop + _slopCrossingMarginPx,
    math.max(0.0, panSlop - _slopCrossingMarginPx),
  );
  position += unit * preAcceptPx;
  await gesture.moveTo(position);
  final remainingSlopPx = math.max(
    _slopCrossingMarginPx,
    (panSlop + _slopCrossingMarginPx) - preAcceptPx,
  );
  await moveBy(unit * remainingSlopPx, _slopCrossingSteps);
  afterSlop?.call();
  await moveBy(unit * distancePx, _dragMoveSteps);
  await gesture.up();
  await tester.pump(gestureStep);
}

/// Two-finger pinch centered on [target] scaling the finger span from
/// [startSpanPx] by [scale]. With [holdBeforeMove] both fingers rest that long
/// before moving (a slow, deliberate pinch).
Future<void> pinchOn(
  WidgetTester tester,
  Finder target, {
  required double scale,
  double startSpanPx = pinchStartSpanPx,
  Duration holdBeforeMove = Duration.zero,
  int firstPointer = _firstPinchPointer,
}) async {
  final center = tester.getCenter(target);
  Offset half(double span) => Offset(span * 0.5, 0.0);
  final first = await tester.startGesture(
    center - half(startSpanPx),
    pointer: firstPointer,
  );
  final second = await tester.startGesture(
    center + half(startSpanPx),
    pointer: firstPointer + 1,
  );
  await tester.pump(gestureStep);
  if (holdBeforeMove > Duration.zero) {
    await pumpFor(tester, holdBeforeMove);
  }
  for (var i = 1; i <= _pinchMoveSteps; i++) {
    final span = startSpanPx * math.pow(scale, i / _pinchMoveSteps).toDouble();
    await first.moveTo(center - half(span));
    await second.moveTo(center + half(span));
    await tester.pump(gestureStep);
  }
  await first.up();
  await second.up();
  await tester.pump(gestureStep);
}

/// Screen-space drag direction that is "up" (toward the sky) for a device held
/// in [orientation]; the inverse of `rotateScreenDeltaToUpright`.
Offset screenDirectionForWorldUp(CaptureOrientation orientation) {
  final angle = orientation.counterRotationTurns * 2.0 * math.pi;
  return Offset(math.sin(angle), -math.cos(angle));
}

/// Screen-space drag direction that is "left" for a device in [orientation].
Offset screenDirectionForWorldLeft(CaptureOrientation orientation) {
  final angle = orientation.counterRotationTurns * 2.0 * math.pi;
  return Offset(-math.cos(angle), -math.sin(angle));
}

typedef ImageStats = ({int width, int height, double meanLuma});

/// Decodes encoded image bytes (BMP/JPEG/PNG) and measures size and luma.
Future<ImageStats?> decodeImageStats(
  WidgetTester tester,
  Uint8List bytes,
) async {
  if (bytes.isEmpty) {
    return null;
  }
  return tester.runAsync(() async {
    final codec = await ui.instantiateImageCodec(bytes);
    final frame = await codec.getNextFrame();
    final image = frame.image;
    final data = await image.toByteData();
    var sum = 0.0;
    final pixels = data?.buffer.asUint8List() ?? Uint8List(0);
    final count = pixels.length ~/ _rgbaStride;
    for (var i = 0; i + _rgbaStride <= pixels.length; i += _rgbaStride) {
      sum +=
          _lumaR * pixels[i] + _lumaG * pixels[i + 1] + _lumaB * pixels[i + 2];
    }
    final stats = (
      width: image.width,
      height: image.height,
      meanLuma: count == 0 ? 0.0 : sum / count,
    );
    image.dispose();
    codec.dispose();
    return stats;
  });
}
