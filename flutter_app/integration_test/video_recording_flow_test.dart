// On-device check of the video flows the user reported on iPhone (works on iOS and Android):
//   flutter test integration_test/video_recording_flow_test.dart -d <device-id>
//
// Records a quick video from photo mode, flips the camera and shoots a still mid-recording
// (each only when the native plugin reports support), stops, and checks: the clip lasts as
// long as it was recorded, its poster and the still are real images (not black), the poster
// is upright for the device orientation, and the auto-developed clip gets a graded poster.
// Needs a physical camera pointed at a lit scene. Results are printed as `VIDEO_FLOW` lines.

import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/hardware_camera_models.dart'
    show HardwareCameraCapabilities;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'device_harness.dart';

/// Mean luma (0–255) below which an image counts as black (unexposed frames are < 0.5).
const double _minMeanLuma = 3.5;

/// Accepted shortfall of the recorded clip vs. the wall-clock recording time.
const Duration _maxDurationShortfall = Duration(milliseconds: 900);

const Duration _recordSegment = Duration(seconds: 3);

/// A fresh install shows the camera permission alert; leave time to tap Allow.
const Duration _permissionGraceTimeout = Duration(minutes: 3);

/// Rec.709 luma weights.
const double _lumaR = 0.2126;
const double _lumaG = 0.7152;
const double _lumaB = 0.0722;
const int _rgbaStride = 4;

Future<void> _pumpFor(WidgetTester tester, Duration duration) =>
    pumpFor(tester, duration);

Future<void> _waitFor(
  WidgetTester tester,
  bool Function() condition, {
  required String what,
  Duration timeout = const Duration(seconds: 30),
}) async {
  final deadline = DateTime.now().add(timeout);
  while (!condition()) {
    if (DateTime.now().isAfter(deadline)) {
      fail('Timed out after ${timeout.inSeconds}s waiting for $what');
    }
    await _pumpFor(tester, const Duration(milliseconds: 200));
  }
}

typedef _ImageStats = ({
  int width,
  int height,
  double meanR,
  double meanG,
  double meanB,
  double meanLuma,
});

/// Decodes encoded image bytes (BMP/JPEG/PNG) and measures size, mean RGB, and mean luma.
Future<_ImageStats> _imageStats(WidgetTester tester, Uint8List bytes) async {
  final stats = await tester.runAsync(() async {
    final codec = await ui.instantiateImageCodec(bytes);
    final frame = await codec.getNextFrame();
    final image = frame.image;
    final data = await image.toByteData();
    var sumR = 0.0;
    var sumG = 0.0;
    var sumB = 0.0;
    var sumLuma = 0.0;
    final pixels = data!.buffer.asUint8List();
    final count = pixels.length ~/ _rgbaStride;
    for (var i = 0; i < pixels.length; i += _rgbaStride) {
      final r = pixels[i].toDouble();
      final g = pixels[i + 1].toDouble();
      final b = pixels[i + 2].toDouble();
      sumR += r;
      sumG += g;
      sumB += b;
      sumLuma += _lumaR * r + _lumaG * g + _lumaB * b;
    }
    final result = (
      width: image.width,
      height: image.height,
      meanR: count == 0 ? 0.0 : sumR / count,
      meanG: count == 0 ? 0.0 : sumG / count,
      meanB: count == 0 ? 0.0 : sumB / count,
      meanLuma: count == 0 ? 0.0 : sumLuma / count,
    );
    image.dispose();
    codec.dispose();
    return result;
  });
  return stats!;
}

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  testWidgets('quick video: flip + still mid-recording, full duration, real posters', (
    tester,
  ) async {
    await FilmicBridgeService.ensureInitialized();
    final sandbox = DeviceSandbox.create();
    await tester.pumpWidget(
      ProviderScope(
        overrides: sandbox.providerOverrides,
        child: const FilmicCameraApp(),
      ),
    );
    final container = ProviderScope.containerOf(
      tester.element(find.byType(FilmicCameraApp)),
    );
    final controller = container.read(filmicStudioControllerProvider.notifier);
    FilmicStudioState state() => container.read(filmicStudioControllerProvider);
    addTearDown(() async {
      await tester.pumpWidget(const SizedBox.shrink());
      await tester.pump();
      sandbox.dispose();
    });

    await _waitFor(
      tester,
      () =>
          state().liveFrame != null &&
          state().hardwareCapabilities.hasCameraHardware,
      what:
          'the first live camera frame (tap Allow if iOS asks for camera '
          'access — the app reconnects as soon as the alert closes)',
      timeout: _permissionGraceTimeout,
    );
    // Let the first real hardware camera frames replace the initial synthetic boot preview.
    await _pumpFor(tester, const Duration(milliseconds: 2500));

    final caps = state().hardwareCapabilities;
    final initialViewfinderLuma = state().liveFrame?.scopes.meanLumaIre ?? 0.0;
    debugPrint(
      'VIDEO_FLOW caps switchWhileRecording=${caps.supportsCameraSwitchWhileRecording} '
      'stillWhileRecording=${caps.supportsStillCaptureWhileRecording} '
      'captureOrientation=${state().captureOrientation.name} '
      'sensorOrientation=${caps.sensorOrientation.degrees} '
      'initialViewfinderLuma=${initialViewfinderLuma.toStringAsFixed(1)}IRE',
    );

    // If the starting (rear) camera is covered (e.g. phone lying face-up on a desk),
    // flip to the front camera first and boost EV so the recording starts on a well-lit frame.
    final rearLensCovered = initialViewfinderLuma < 8.0;
    if (rearLensCovered) {
      controller.setExposureCompensation(2.0);
      await tester.runAsync(controller.flipCameraLensFacing);
      await _waitFor(
        tester,
        () => (state().liveFrame?.scopes.meanLumaIre ?? 0.0) >= _minMeanLuma,
        what:
            'front camera auto-exposure to ramp up above black before recording',
        timeout: const Duration(seconds: 15),
      );
      await _pumpFor(tester, const Duration(seconds: 2));
      debugPrint(
        'VIDEO_FLOW flipped to ${state().hardwareCapabilities.lensFacing.name} before recording '
        '(sensorOrientation=${state().hardwareCapabilities.sensorOrientation.degrees}, '
        'viewfinderLuma=${(state().liveFrame?.scopes.meanLumaIre ?? 0.0).toStringAsFixed(1)}IRE)',
      );
    }

    controller.setCaptureMode(CaptureMode.photo);
    final clipsBefore = state().capturedVideoClips.length;
    final photosBefore = state().capturedRoll.length;
    final recordingCaps = state().hardwareCapabilities;
    final recordingOrientation = state().captureOrientation;
    final preRecordLiveFrame = state().liveFrame;
    final expectPortraitClip = expectUprightCaptureIsPortrait(
      liveFrameWidth: preRecordLiveFrame?.width,
      liveFrameHeight: preRecordLiveFrame?.height,
      sensorOrientation: recordingCaps.sensorOrientation,
      lensFacing: recordingCaps.lensFacing,
      captureOrientation: recordingOrientation,
      displayRotationDegrees: state().displayRotationDegrees,
      sensorWidth: recordingCaps.sensorWidth,
      sensorHeight: recordingCaps.sensorHeight,
    );
    await tester.runAsync(() => controller.startVideoCapture());
    await _waitFor(
      tester,
      () => state().recordingState is RecordingActive,
      what: 'recording to start (tap Allow if iOS asks for the microphone)',
      timeout: _permissionGraceTimeout,
    );
    final initialActive = state().recordingState as RecordingActive;
    expect(
      initialActive.elapsed,
      lessThan(const Duration(seconds: 2)),
      reason: 'arming / microphone prompt wait must not advance the REC timer',
    );
    final recordingStarted = DateTime.now();
    await _pumpFor(tester, _recordSegment);

    final activeCanStill = state().canShootStillWhileRecording;
    final activeCanSwitch = state().canSwitchCameraWhileRecording;
    debugPrint(
      'VIDEO_FLOW activeRecordingCaps '
      'stillWhileRecording=$activeCanStill '
      'switchWhileRecording=$activeCanSwitch',
    );

    CaptureOrientation? midRecordingStillOrientation;
    HardwareCameraCapabilities? midRecordingStillCaps;
    bool? expectPortraitStill;
    if (activeCanStill) {
      midRecordingStillOrientation = state().captureOrientation;
      midRecordingStillCaps = state().hardwareCapabilities;
      final midLiveFrame = state().liveFrame;
      expectPortraitStill = expectUprightCaptureIsPortrait(
        liveFrameWidth: midLiveFrame?.width,
        liveFrameHeight: midLiveFrame?.height,
        sensorOrientation: midRecordingStillCaps.sensorOrientation,
        lensFacing: midRecordingStillCaps.lensFacing,
        captureOrientation: midRecordingStillOrientation,
        displayRotationDegrees: state().displayRotationDegrees,
        sensorWidth: midRecordingStillCaps.sensorWidth,
        sensorHeight: midRecordingStillCaps.sensorHeight,
      );
      await tester.tap(find.byKey(FilmicViewfinderKeys.shutterReleaseButton));
      await _waitFor(
        tester,
        () => state().capturedRoll.length > photosBefore,
        what: 'the mid-recording still capture to queue in the roll',
        timeout: const Duration(seconds: 60),
      );
      expect(
        state().recordingState,
        isA<RecordingActive>(),
        reason: 'a still must not stop the recording',
      );
    }

    if (activeCanSwitch) {
      final facing = state().hardwareCapabilities.lensFacing;
      await tester.runAsync(controller.flipCameraLensFacing);
      await _waitFor(
        tester,
        () => state().hardwareCapabilities.lensFacing != facing,
        what: 'the camera flip while recording',
      );
      expect(
        state().recordingState,
        isA<RecordingActive>(),
        reason: 'flipping must not stop the recording',
      );
      await _pumpFor(tester, _recordSegment);
    }

    final recordedFor = DateTime.now().difference(recordingStarted);
    await tester.runAsync(() => controller.stopVideoCapture());
    await _waitFor(
      tester,
      () => state().capturedVideoClips.length > clipsBefore,
      what: 'the stopped clip',
    );
    if (midRecordingStillOrientation != null &&
        midRecordingStillCaps != null &&
        expectPortraitStill != null) {
      await _waitFor(
        tester,
        () =>
            state().capturedRoll.length > photosBefore &&
            !state().capturedRoll.first.isDeveloping,
        what:
            'the queued mid-recording still to finish developing after recording stops',
        timeout: const Duration(seconds: 60),
      );
      final still = state().capturedRoll.first;
      final stillStats = await _imageStats(
        tester,
        still.developed.previewBmpBytes,
      );
      debugPrint(
        'VIDEO_FLOW still ${stillStats.width}x${stillStats.height} '
        'luma=${stillStats.meanLuma.toStringAsFixed(1)} tier=${still.captureTier} '
        'orientation=${midRecordingStillOrientation.name} '
        'sensorOrientation=${midRecordingStillCaps.sensorOrientation.degrees}',
      );
      expect(
        stillStats.meanLuma,
        greaterThan(_minMeanLuma),
        reason: 'the still taken while recording must not be black',
      );
      expect(
        stillStats.height > stillStats.width,
        expectPortraitStill,
        reason:
            'the mid-recording still must be upright for the live frame and sensor orientation',
      );
    }
    final clip = state().capturedVideoClips.first;
    debugPrint(
      'VIDEO_FLOW clip ${clip.width}x${clip.height}@${clip.fps} '
      'duration=${clip.duration.inMilliseconds}ms wall=${recordedFor.inMilliseconds}ms '
      'dropped=${clip.droppedFrames} orientation=${recordingOrientation.name} '
      'file=${clip.videoFilePath}',
    );
    expect(
      clip.duration,
      greaterThanOrEqualTo(recordedFor - _maxDurationShortfall),
      reason: 'the clip must be as long as the recording',
    );
    expect(
      clip.height > clip.width,
      expectPortraitClip,
      reason: 'the recorded clip dimensions must match the capture orientation',
    );
    final posterStats = await _imageStats(tester, clip.posterBmpBytes);
    debugPrint(
      'VIDEO_FLOW poster ${posterStats.width}x${posterStats.height} '
      'luma=${posterStats.meanLuma.toStringAsFixed(1)}',
    );
    expect(posterStats.meanLuma, greaterThan(_minMeanLuma));
    expect(
      posterStats.height > posterStats.width,
      expectPortraitClip,
      reason: 'the poster must be upright for the capture orientation',
    );

    // The recorded clip is developed (graded) automatically after recording. Background
    // video development yields to the live viewfinder, so wait for it in the Darkroom (where
    // the viewfinder is idle) like a photographer reviewing the roll would.
    controller.selectWorkspace(WorkspaceTab.darkroom);
    await _waitFor(
      tester,
      () {
        final current = state().capturedVideoClips.firstWhere(
          (c) => c.id == clip.id,
        );
        return current.developedVideoPath != null &&
            current.developProgress == null;
      },
      what: 'the graded clip',
      timeout: const Duration(seconds: 180),
    );
    expect(
      state().capturedRoll.where((r) => r.isDeveloping),
      isEmpty,
      reason: 'no queued still may stay stuck as a developing placeholder',
    );
    controller.selectWorkspace(WorkspaceTab.viewfinder);
    await _pumpFor(tester, const Duration(seconds: 2));
    final developed = state().capturedVideoClips.firstWhere(
      (c) => c.id == clip.id,
    );
    final developedStats = await _imageStats(tester, developed.posterBmpBytes);
    debugPrint(
      'VIDEO_FLOW developed ${developed.developedVideoPath} '
      'poster ${developedStats.width}x${developedStats.height} '
      'luma=${developedStats.meanLuma.toStringAsFixed(1)}',
    );
    expect(developedStats.meanLuma, greaterThan(_minMeanLuma));
    expect(
      developedStats.height > developedStats.width,
      expectPortraitClip,
      reason: 'the graded clip must be upright',
    );

    // Verify crop stop routing (~2x crop stop on rear multi-lens system) and
    // preview-vs-final still capture parity (colors, exposure, and crop geometry).
    final cropStop = state().focalStops
        .where((s) => s.cropFactor > 1.25)
        .firstOrNull;
    if (cropStop != null) {
      await tester.runAsync(
        () => controller.selectFocalStopWithRouting(cropStop),
      );
      await _pumpFor(tester, const Duration(seconds: 2));
      expect(
        state().activeLensRoute?.cropFactor,
        closeTo(cropStop.cropFactor, 0.05),
      );
      debugPrint(
        'CROP_CHECK_2X focal=${cropStop.equivalentFocalMm.toStringAsFixed(0)}mm '
        'expectedCrop=${cropStop.cropFactor.toStringAsFixed(2)}x '
        'activeCrop=${(state().activeLensRoute?.cropFactor ?? 1.0).toStringAsFixed(2)}x',
      );
    }

    if (rearLensCovered &&
        state().hardwareCapabilities.lensFacing.name == 'back') {
      await tester.runAsync(controller.flipCameraLensFacing);
      controller.setExposureCompensation(2.0);
      await _waitFor(
        tester,
        () => (state().liveFrame?.scopes.meanLumaIre ?? 0.0) >= _minMeanLuma,
        what: 'lit front camera frame before still parity check',
        timeout: const Duration(seconds: 15),
      );
      await _pumpFor(tester, const Duration(seconds: 1));
    }

    await _waitFor(
      tester,
      () => state().liveFrame != null && state().canReleaseShutter,
      what: 'a settled live viewfinder frame before still parity capture',
    );
    final preCaptureLiveFrame = state().liveFrame!;
    final previewStats = await _imageStats(
      tester,
      preCaptureLiveFrame.gradedBmpBytes,
    );
    final rollBeforeParityShot = state().capturedRoll.length;
    await tester.runAsync(controller.triggerShutterCapture);
    await _waitFor(
      tester,
      () =>
          state().capturedRoll.length > rollBeforeParityShot &&
          !state().capturedRoll.first.isDeveloping,
      what: 'the parity still photo to finish developing',
      timeout: const Duration(seconds: 60),
    );
    final parityRecord = state().capturedRoll.first;
    final finalPreviewStats = await _imageStats(
      tester,
      parityRecord.developed.previewBmpBytes,
    );
    final fullJpegBytes = await tester.runAsync(
      () => controller.loadDevelopedJpeg(parityRecord.id),
    );
    final fullJpegStats = await _imageStats(tester, fullJpegBytes!);
    debugPrint(
      'PARITY_CHECK focal=${parityRecord.lensFocalMm.toStringAsFixed(1)}mm '
      'cropFactor=${(state().activeLensRoute?.cropFactor ?? 1.0).toStringAsFixed(2)}x '
      'preview=${previewStats.width}x${previewStats.height} '
      'RGB=(${previewStats.meanR.toStringAsFixed(1)},${previewStats.meanG.toStringAsFixed(1)},${previewStats.meanB.toStringAsFixed(1)}) '
      'luma=${previewStats.meanLuma.toStringAsFixed(1)} | '
      'finalThumb=${finalPreviewStats.width}x${finalPreviewStats.height} '
      'RGB=(${finalPreviewStats.meanR.toStringAsFixed(1)},${finalPreviewStats.meanG.toStringAsFixed(1)},${finalPreviewStats.meanB.toStringAsFixed(1)}) '
      'luma=${finalPreviewStats.meanLuma.toStringAsFixed(1)} | '
      'finalJpeg=${fullJpegStats.width}x${fullJpegStats.height} '
      'RGB=(${fullJpegStats.meanR.toStringAsFixed(1)},${fullJpegStats.meanG.toStringAsFixed(1)},${fullJpegStats.meanB.toStringAsFixed(1)}) '
      'luma=${fullJpegStats.meanLuma.toStringAsFixed(1)}',
    );
    final expectParityPortrait = expectUprightCaptureIsPortrait(
      liveFrameWidth: previewStats.width,
      liveFrameHeight: previewStats.height,
      sensorOrientation: state().hardwareCapabilities.sensorOrientation,
      lensFacing: state().hardwareCapabilities.lensFacing,
      captureOrientation: parityRecord.captureOrientation,
      displayRotationDegrees: state().displayRotationDegrees,
      sensorWidth: state().hardwareCapabilities.sensorWidth,
      sensorHeight: state().hardwareCapabilities.sensorHeight,
    );
    final previewIsPortrait = previewStats.height > previewStats.width;
    final expectedJpegAspect = expectParityPortrait == previewIsPortrait
        ? previewStats.width / previewStats.height
        : previewStats.height / previewStats.width;
    expect(
      (fullJpegStats.width / fullJpegStats.height),
      closeTo(expectedJpegAspect, 0.05),
      reason: 'final developed JPEG aspect ratio must match live viewfinder',
    );
    expect(
      (fullJpegStats.meanLuma - previewStats.meanLuma).abs(),
      lessThan(22.0),
      reason: 'final developed JPEG exposure must match live viewfinder',
    );
    expect(
      (fullJpegStats.meanR - finalPreviewStats.meanR).abs(),
      lessThan(4.0),
      reason: 'developed preview thumbnail and full-res JPEG colors must match',
    );

    // Verify 1:1 Square framing crop produces an exact 1:1 square JPEG.
    controller.setFramingAspectRatio(FramingAspectRatio.ratio1x1);
    await _pumpFor(tester, const Duration(milliseconds: 600));
    final rollBeforeSquareShot = state().capturedRoll.length;
    await tester.runAsync(controller.triggerShutterCapture);
    await _waitFor(
      tester,
      () =>
          state().capturedRoll.length > rollBeforeSquareShot &&
          !state().capturedRoll.first.isDeveloping,
      what: 'the 1:1 square still photo to finish developing',
      timeout: const Duration(seconds: 60),
    );
    final squareRecord = state().capturedRoll.first;
    final squareJpegBytes = await tester.runAsync(
      () => controller.loadDevelopedJpeg(squareRecord.id),
    );
    final squareJpegStats = await _imageStats(tester, squareJpegBytes!);
    debugPrint(
      'CROP_CHECK_1X1 summary=${squareRecord.summary.width}x${squareRecord.summary.height} '
      'fullJpeg=${squareJpegStats.width}x${squareJpegStats.height} '
      'rawSensor=${squareRecord.rawMetadata?.width}x${squareRecord.rawMetadata?.height}',
    );
    expect(
      squareRecord.summary.width,
      equals(squareRecord.summary.height),
      reason: '1:1 square crop summary must have equal width and height',
    );
    expect(
      squareJpegStats.width,
      equals(squareJpegStats.height),
      reason: '1:1 square crop full-res JPEG must have equal width and height',
    );
    controller.setFramingAspectRatio(FramingAspectRatio.openGate);
  });
}
