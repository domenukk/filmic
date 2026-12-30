// On-device capture checks: preview-matched photos (EV 0, +1 EV, crop stop),
// the self timer, front/back flips, and quick video recording with a still,
// a zoom, and a camera flip mid-clip.

import 'dart:math' as math;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/hardware_camera_models.dart'
    show CameraLensFacing;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'device_harness.dart';
import 'device_sections_optics.dart' show lensPill;

const Duration _developTimeout = Duration(seconds: 90);
const Duration _routeTimeout = Duration(seconds: 6);
const Duration _aeSettle = Duration(milliseconds: 2500);
const Duration _lumaWindow = Duration(milliseconds: 1200);
const Duration _flipTimeout = Duration(seconds: 15);
const Duration _flowWindow = Duration(milliseconds: 1500);

/// The controller holds back near-black AE warm-up frames for this long after a
/// camera switch (`_cameraSwitchAeWarmupWindow`), so frame flow is measured
/// only once it has passed; otherwise a genuinely dark scene reads as stalled.
const Duration _cameraSwitchWarmup = Duration(milliseconds: 1500);
const Duration _armingTimeout = Duration(minutes: 1);
const Duration _recordSegment = Duration(seconds: 3);
const Duration _clipTimeout = Duration(seconds: 30);
const Duration _gradedClipTimeout = Duration(minutes: 3);
const Duration _shortSettle = Duration(milliseconds: 400);

/// Largest accepted |developed - viewfinder| mean luma (IRE) after the Rust
/// preview exposure match (local tone mapping and crop differ from the ISP).
const double _maxLumaMismatchIre = 8.0;

/// Mean 8-bit luma below which a decoded image counts as black on a lit scene.
const double _minImageLuma = 8.0;

/// Floor for `_minImageLuma` when a camera faces a dark surface (`previewLuma < 8 IRE`).
const double _minDarkSurfaceImageLuma = 1.0;

/// Smallest developed luma gain (IRE) a +1 EV capture must show over EV 0.
const double _minEvCaptureGainIre = 3.0;
const double _focalTolerance = 0.03;

/// Relative tolerance of a crop capture's dimensions vs. full frame / crop.
const double _cropDimensionTolerance = 0.2;

/// The REC timer may show at most this much right after arming completes.
const Duration _maxInitialRecElapsed = Duration(milliseconds: 1500);

/// Accepted deviation of the REC timer from wall-clock recording time.
const Duration _recTimerTolerance = Duration(milliseconds: 1200);

/// Accepted shortfall of the recorded clip vs. the wall-clock recording time.
const Duration _maxDurationShortfall = Duration(milliseconds: 900);

/// Finger-span scale of the pinch applied while recording (crop zoom on the
/// recording camera) and the least zoom it must produce past the slop.
const double _recordingPinchScale = 2.2;
const double _minRecordingZoomGain = 1.2;
const int _selfTimerCycleLimit = 4;

/// Render objects listed when diagnosing what a pinch hit.
const int _hitPathEntries = 12;

/// Self-timer shots may fire at most this much before the countdown ends.
const Duration _selfTimerEarlyTolerance = Duration(milliseconds: 250);

const String _jpegExtension = '.jpg';
const String _dngExtension = '.dng';

const Key _shutterKey = Key('shutter_release_button');
const Key _recordKey = Key('quick_video_record_button');
const Key _flipKey = Key('top_flip_camera_button');
const Key _gestureAreaKey = Key('focus_exposure_hud_gesture_area');
const Key _recElapsedKey = Key('video_rec_elapsed_badge');

/// What a pinch at the gesture area's center would hit, and the zoom state,
/// for diagnosing a pinch that did not zoom.
String _describePinchTarget(DeviceSession s) {
  final center = s.tester.getCenter(find.byKey(_gestureAreaKey).first);
  final hits = s.tester
      .hitTestOnBinding(center)
      .path
      .map((entry) => entry.target.runtimeType.toString())
      .take(_hitPathEntries)
      .join(' > ');
  final hud = s.state.focusExposureHud;
  return 'pinch diagnostics: mode=${s.state.pinchZoomMode.name} '
      'pinching=${hud.isPinchZooming} route=${s.state.activeLensRoute?.focalLabel} '
      'stops=${s.state.focalStops.map((stop) => stop.focalLabel).join(',')} '
      'hit=$hits';
}

bool _isPortrait(CaptureOrientation orientation) =>
    orientation == CaptureOrientation.deg0 ||
    orientation == CaptureOrientation.deg180;

Future<void> _routeTo(DeviceSession s, LensRoute stop) async {
  final pill = lensPill(stop);
  if (pill.evaluate().isNotEmpty) {
    await s.tester.tap(pill.first);
  } else {
    await s.tester.runAsync(
      () => s.controller.selectFocalStopWithRouting(stop),
    );
  }
  await waitUntil(
    s.tester,
    () =>
        s.state.activeFocalStop == stop &&
        s.state.focusExposureHud.activePhysicalCameraId ==
            stop.physicalCameraId,
    timeout: _routeTimeout,
  );
}

/// Fires the shutter and waits for the developed frame; checks it against the
/// viewfinder, the framed focal length, and the photo library copy.
Future<CapturedFrameRecord?> _shoot(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
  LiveFrameMeter meter,
  String label,
) async {
  const section = 'photo';
  await pumpFor(s.tester, _aeSettle);
  final preview = await meter.measure(s.tester, _lumaWindow);
  final framedFocal = s.state.effectiveLensFocalMm;
  final rollBefore = s.state.capturedRoll.length;
  final libraryBefore = sandbox.libraryFiles().length;
  final watch = Stopwatch()..start();
  await s.tester.tap(find.byKey(_shutterKey).first);
  final developed = await waitUntil(
    s.tester,
    () =>
        s.state.capturedRoll.length > rollBefore &&
        !s.state.capturedRoll.first.isDeveloping,
    timeout: _developTimeout,
  );
  if (!r.check(
    developed,
    section,
    '$label: shutter develops a frame in ${watch.elapsedMilliseconds}ms',
  )) {
    return null;
  }
  final record = s.state.capturedRoll.first;
  final stats = await decodeImageStats(
    s.tester,
    record.developed.previewBmpBytes,
  );
  final developedLuma = record.developed.scopes.meanLumaIre;
  final previewLuma = preview.meanLumaIre ?? 0.0;
  r.info(
    section,
    '$label: tier=${record.captureTier?.code} lens=${record.lensLabel} '
    'dims=${record.developed.width}x${record.developed.height} '
    'preview=${previewLuma.toStringAsFixed(1)}IRE '
    'developed=${developedLuma.toStringAsFixed(1)}IRE '
    'recipeEv=${record.recipeSnapshot.exposureCompensation.toStringAsFixed(2)} '
    'backend=${record.developed.executionBackend} '
    'orientation=${record.captureOrientation.name}',
  );
  r.check(
    (developedLuma - previewLuma).abs() <= _maxLumaMismatchIre,
    section,
    '$label: developed brightness matches the viewfinder '
    '(${developedLuma.toStringAsFixed(1)} vs ${previewLuma.toStringAsFixed(1)}IRE)',
  );
  final minExpectedLuma = math.min(
    _minImageLuma,
    math.max(_minDarkSurfaceImageLuma, previewLuma),
  );
  r.check(
    stats != null && stats.meanLuma > minExpectedLuma,
    section,
    '$label: developed preview is a real image '
    '(${stats?.width}x${stats?.height} luma ${stats?.meanLuma.toStringAsFixed(1)})',
  );
  r.check(
    (record.lensFocalMm - framedFocal).abs() <= framedFocal * _focalTolerance,
    section,
    '$label: record focal ${record.lensFocalMm.toStringAsFixed(1)}mm '
    '(framed ${framedFocal.toStringAsFixed(1)}mm)',
  );
  r.check(record.capturedAt != null, section, '$label: capture time recorded');
  final bundle = await s.tester.runAsync(
    () => s.controller.exportSelectedCaptureBundle(),
  );
  final files = sandbox
      .libraryFiles()
      .map((f) => f.uri.pathSegments.last)
      .toList();
  final wantsDng = record.captureTier?.isRawSensor ?? false;
  r.check(
    bundle != null &&
        sandbox.libraryFiles().length > libraryBefore &&
        files.any((f) => f.toLowerCase().endsWith(_jpegExtension)) &&
        (!wantsDng ||
            files.any((f) => f.toLowerCase().endsWith(_dngExtension))),
    section,
    '$label: export saves JPEG${wantsDng ? ' + DNG' : ''} to the photo library '
    '(${files.join(', ')})',
  );
  return record;
}

/// Photos at EV 0, +1 EV, and on the default camera's crop stop.
Future<void> runPhotoCaptureChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
  LiveFrameMeter meter,
) async {
  const section = 'photo';
  LensRoute? crop;
  LensRoute? home;
  for (final stop in s.state.focalStops) {
    if (!stop.isNativeStop) {
      final parentNative = s.state.nativeStopForCamera(stop.physicalCameraId);
      if (parentNative != null) {
        home = parentNative;
        crop = stop;
        break;
      }
    }
  }
  home ??= s.state.defaultFocalStop;
  if (home == null) {
    r.check(false, section, 'no default focal stop');
    return;
  }
  await _routeTo(s, home);
  s.controller.setExposureCompensation(0.0);
  final ev0 = await _shoot(s, r, sandbox, meter, 'EV 0');
  s.controller.setExposureCompensation(1.0);
  final ev1 = await _shoot(s, r, sandbox, meter, '+1 EV');
  s.controller.setExposureCompensation(0.0);
  if (ev0 != null && ev1 != null) {
    final gain =
        ev1.developed.scopes.meanLumaIre - ev0.developed.scopes.meanLumaIre;
    r.check(
      gain >= _minEvCaptureGainIre,
      section,
      '+1 EV capture is brighter than EV 0 (+${gain.toStringAsFixed(1)}IRE)',
    );
  }
  if (crop == null || ev0 == null) {
    r.info(section, 'no crop stop on ${home.physicalCameraId}; skipped');
    return;
  }
  await _routeTo(s, crop);
  final cropShot = await _shoot(
    s,
    r,
    sandbox,
    meter,
    '${crop.focalLabel}mm crop',
  );
  if (cropShot != null) {
    final expectedLongEdge = _longEdge(ev0) / crop.cropFactor;
    final longEdge = _longEdge(cropShot);
    r.check(
      (longEdge - expectedLongEdge).abs() <=
          expectedLongEdge * _cropDimensionTolerance,
      section,
      'crop capture covers 1/${crop.cropFactor.toStringAsFixed(1)} of the frame '
      '(long edge $longEdge vs ~${expectedLongEdge.toStringAsFixed(0)})',
    );
    r.check(
      (cropShot.cropFactor - crop.cropFactor).abs() <= _focalTolerance,
      section,
      'crop capture records editable cropFactor '
      '(${cropShot.cropFactor.toStringAsFixed(2)}x vs ${crop.cropFactor.toStringAsFixed(2)}x)',
    );
    if (cropShot.summary.hasNegative && ev0.rawMetadata != null) {
      final dngBytes = await s.tester.runAsync(
        () => s.controller.loadNegative(cropShot.id),
      );
      final dngMeta = dngBytes != null && dngBytes.isNotEmpty
          ? const FilmicBridgeService().inspectDngMetadata(dngBytes)
          : null;
      final fullSensorPixels = ev0.rawMetadata!.width * ev0.rawMetadata!.height;
      r.check(
        dngMeta != null && dngMeta.width * dngMeta.height == fullSensorPixels,
        section,
        'crop capture preserves 100% uncropped full-sensor RAW negative '
        '(${dngMeta?.width}x${dngMeta?.height} vs full ${ev0.rawMetadata!.width}x${ev0.rawMetadata!.height})',
      );
    }
  }
  await _routeTo(s, home);
}

/// Switches between standard binned Bayer RAW and unbinned max-resolution RAW
/// (e.g. 48MP Apple ProRAW vs 12MP Bayer on iPhone 16 Pro) when supported.
Future<void> runMaxResolutionProRawChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
  LiveFrameMeter meter,
) async {
  const section = 'max-res-raw';
  final home = s.state.defaultFocalStop;
  if (home == null) {
    r.check(false, section, 'no default focal stop');
    return;
  }
  await _routeTo(s, home);
  if (!s.state.hardwareCapabilities.supportsMaxResolutionCapture) {
    r.info(section, 'device does not advertise max-resolution RAW; skipped');
    return;
  }
  s.controller
    ..setExposureCompensation(0.0)
    ..setMaxResolutionCaptureEnabled(false);
  final standardShot = await _shoot(s, r, sandbox, meter, '12MP Bayer RAW');
  s.controller.setMaxResolutionCaptureEnabled(true);
  final maxResShot = await _shoot(s, r, sandbox, meter, '48MP Max-Res RAW');
  s.controller.setMaxResolutionCaptureEnabled(false);
  if (standardShot == null || maxResShot == null) {
    return;
  }
  final stdBytes = await s.tester.runAsync(
    () => s.controller.loadNegative(standardShot.id),
  );
  final maxBytes = await s.tester.runAsync(
    () => s.controller.loadNegative(maxResShot.id),
  );
  final stdMeta = stdBytes != null && stdBytes.isNotEmpty
      ? const FilmicBridgeService().inspectDngMetadata(stdBytes)
      : null;
  final maxMeta = maxBytes != null && maxBytes.isNotEmpty
      ? const FilmicBridgeService().inspectDngMetadata(maxBytes)
      : null;
  final stdPixels = (stdMeta?.width ?? 0) * (stdMeta?.height ?? 0);
  final maxPixels = (maxMeta?.width ?? 0) * (maxMeta?.height ?? 0);
  r.info(
    section,
    'standard=${stdMeta?.width}x${stdMeta?.height} '
    'maxRes=${maxMeta?.width}x${maxMeta?.height}',
  );
  r.check(
    stdPixels > 0 && maxPixels > stdPixels,
    section,
    'max-resolution RAW (${maxMeta?.width}x${maxMeta?.height}) exceeds '
    'standard RAW (${stdMeta?.width}x${stdMeta?.height})',
  );
}

int _longEdge(CapturedFrameRecord record) =>
    record.developed.width > record.developed.height
    ? record.developed.width
    : record.developed.height;

/// Self timer: no exposure before the countdown ends, one right after.
Future<void> runSelfTimerChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
) async {
  const section = 'self-timer';
  for (
    var i = 0;
    i < _selfTimerCycleLimit && s.state.selfTimer != SelfTimerDuration.sec3;
    i++
  ) {
    s.controller.cycleSelfTimer();
  }
  if (!r.check(
    s.state.selfTimer == SelfTimerDuration.sec3,
    section,
    'self timer set to ${s.state.selfTimer.code}',
  )) {
    return;
  }
  final countdown = Duration(seconds: SelfTimerDuration.sec3.seconds);
  final rollBefore = s.state.capturedRoll.length;
  final watch = Stopwatch()..start();
  await s.tester.tap(find.byKey(_shutterKey).first);
  await pumpFor(s.tester, countdown - _selfTimerEarlyTolerance * 2);
  r.check(
    s.state.capturedRoll.length == rollBefore,
    section,
    'no exposure during the ${countdown.inSeconds}s countdown',
  );
  final fired = await waitUntil(
    s.tester,
    () => s.state.capturedRoll.length > rollBefore,
    timeout: _developTimeout,
  );
  r.check(
    fired && watch.elapsed >= countdown - _selfTimerEarlyTolerance,
    section,
    'exposure fires after the countdown (${watch.elapsedMilliseconds}ms)',
  );
  await waitUntil(
    s.tester,
    () => !s.state.capturedRoll.first.isDeveloping,
    timeout: _developTimeout,
  );
  while (s.state.selfTimer != SelfTimerDuration.off) {
    s.controller.cycleSelfTimer();
  }
}

Future<bool> _framesFlow(DeviceSession s, LiveFrameMeter meter) async {
  final measured = await meter.measure(s.tester, _flowWindow);
  return measured.fps >= s.computeTier.minFlowViewfinderFps;
}

/// Front/back flips via the deck button: native front FOV, rear framing restored.
Future<void> runFlipChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
  LiveFrameMeter meter,
) async {
  const section = 'flip';
  LensRoute? rearStop;
  for (final stop in s.state.focalStops) {
    if (!stop.isNativeStop) {
      rearStop = stop;
      break;
    }
  }
  rearStop ??= s.state.defaultFocalStop;
  if (rearStop != null) {
    await _routeTo(s, rearStop);
  }
  final rearFocal = s.state.effectiveLensFocalMm;
  final rearCamera = s.state.focusExposureHud.activePhysicalCameraId;
  await s.tester.tap(find.byKey(_flipKey).first);
  final front = await waitUntil(
    s.tester,
    () => s.state.hardwareCapabilities.lensFacing == CameraLensFacing.front,
    timeout: _flipTimeout,
  );
  if (!r.check(front, section, 'flip button opens the front camera')) {
    return;
  }
  await pumpFor(s.tester, _cameraSwitchWarmup);
  r.check(await _framesFlow(s, meter), section, 'front camera frames flow');
  final frontStop = s.state.activeFocalStop;
  r.check(
    frontStop != null &&
        frontStop.isNativeStop &&
        (s.state.effectiveViewfinderCropFactor - 1.0).abs() < _focalTolerance,
    section,
    'front camera opens at its native field of view '
    '(${frontStop?.focalLabel}mm x${s.state.effectiveViewfinderCropFactor.toStringAsFixed(2)})',
  );
  await _shoot(s, r, sandbox, meter, 'front camera');
  await s.tester.tap(find.byKey(_flipKey).first);
  final back = await waitUntil(
    s.tester,
    () => s.state.hardwareCapabilities.lensFacing == CameraLensFacing.back,
    timeout: _flipTimeout,
  );
  r.check(back, section, 'flip button returns to the rear camera');
  await pumpFor(s.tester, _cameraSwitchWarmup);
  await waitUntil(
    s.tester,
    () => s.state.focusExposureHud.activePhysicalCameraId == rearCamera,
    timeout: _routeTimeout,
  );
  r.check(await _framesFlow(s, meter), section, 'rear camera frames flow');
  r.check(
    (s.state.effectiveLensFocalMm - rearFocal).abs() <=
            rearFocal * _focalTolerance &&
        s.state.focusExposureHud.activePhysicalCameraId == rearCamera,
    section,
    'rear framing restored (${s.state.effectiveLensFocalMm.toStringAsFixed(1)}mm '
    'on ${s.state.focusExposureHud.activePhysicalCameraId}, was '
    '${rearFocal.toStringAsFixed(1)}mm on $rearCamera)',
  );
  final home = s.controller.sessionDefaultFocalStop;
  if (home != null) {
    await _routeTo(s, home);
  }
}

/// Quick video from photo mode via the record button: REC timer, a still,
/// a crop zoom, and a camera flip mid-clip; then duration, posters, grading.
Future<void> runVideoChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
  LiveFrameMeter meter,
) async {
  const section = 'video';
  final caps = s.state.hardwareCapabilities;
  final expectsAppleLog =
      caps.supportedLogSource == HardwareLogSource.appleLog &&
      caps.lensFacing == CameraLensFacing.back &&
      s.state.logRecordingEnabled;
  final clipsBefore = s.state.capturedVideoClips.length;
  final photosBefore = s.state.capturedRoll.length;
  final orientation = s.state.captureOrientation;
  var sawArming = false;
  await s.tester.tap(find.byKey(_recordKey).first);
  final active = await waitUntil(s.tester, () {
    final rec = s.state.recordingState;
    if (rec is RecordingArming) {
      sawArming = true;
    }
    return rec is RecordingActive;
  }, timeout: _armingTimeout);
  if (!r.check(
    active,
    section,
    'record button starts recording (arming seen=$sawArming, '
    'state=${s.state.recordingState.runtimeType})',
  )) {
    return;
  }
  final started = DateTime.now();
  final initial = s.state.recordingState;
  final initialMs = initial is RecordingActive
      ? '${initial.elapsed.inMilliseconds}'
      : 'n/a';
  r.check(
    initial is RecordingActive && initial.elapsed <= _maxInitialRecElapsed,
    section,
    'REC timer starts from zero once armed (${initialMs}ms)',
  );
  await pumpFor(s.tester, _recordSegment);
  final running = s.state.recordingState;
  final wall = DateTime.now().difference(started);
  final runningMs = running is RecordingActive
      ? '${running.elapsed.inMilliseconds}'
      : 'n/a';
  r.check(
    running is RecordingActive &&
        (running.elapsed - wall).abs() <= _recTimerTolerance,
    section,
    'REC timer tracks wall time (${runningMs}ms vs ${wall.inMilliseconds}ms)',
  );
  r.check(
    find.byKey(_recElapsedKey).evaluate().isNotEmpty,
    section,
    'REC elapsed badge visible',
  );

  var tookMidRecordingStill = false;
  if (caps.supportsStillCaptureWhileRecording) {
    tookMidRecordingStill = true;
    await s.tester.tap(find.byKey(_shutterKey).first);
    final stillQueued = await waitUntil(
      s.tester,
      () => s.state.capturedRoll.length > photosBefore,
      timeout: _developTimeout,
    );
    r.check(stillQueued, section, 'still taken while recording queues in roll');
    r.check(
      s.state.recordingState is RecordingActive,
      section,
      'still does not stop the recording',
    );
  } else {
    r.info(section, 'native plugin reports no still-while-recording support');
  }

  final focalBeforeZoom = s.state.effectiveLensFocalMm;
  await pinchOn(
    s.tester,
    find.byKey(_gestureAreaKey),
    scale: _recordingPinchScale,
  );
  await pumpFor(s.tester, _shortSettle);
  if (s.state.effectiveLensFocalMm < focalBeforeZoom * _minRecordingZoomGain) {
    r.info(section, _describePinchTarget(s));
  }
  r.check(
    s.state.effectiveLensFocalMm >= focalBeforeZoom * _minRecordingZoomGain &&
        s.state.recordingState is RecordingActive,
    section,
    'pinch zooms while recording '
    '(${focalBeforeZoom.toStringAsFixed(1)} -> '
    '${s.state.effectiveLensFocalMm.toStringAsFixed(1)}mm)',
  );

  // An Apple Log clip keeps its camera; the capability is read while recording.
  if (s.state.hardwareCapabilities.supportsCameraSwitchWhileRecording) {
    final facing = s.state.hardwareCapabilities.lensFacing;
    await s.tester.tap(find.byKey(_flipKey).first);
    final flipped = await waitUntil(
      s.tester,
      () => s.state.hardwareCapabilities.lensFacing != facing,
      timeout: _flipTimeout,
    );
    r.check(
      flipped && s.state.recordingState is RecordingActive,
      section,
      'camera flips while recording without stopping it',
    );
    await pumpFor(s.tester, _cameraSwitchWarmup);
    r.check(
      await _framesFlow(s, meter),
      section,
      'frames flow after the mid-clip flip',
    );
    await pumpFor(s.tester, _recordSegment);
  } else {
    r.info(section, 'native plugin reports no camera-switch-while-recording');
  }

  final recordedFor = DateTime.now().difference(started);
  await s.tester.tap(find.byKey(_recordKey).first);
  final saved = await waitUntil(
    s.tester,
    () => s.state.capturedVideoClips.length > clipsBefore,
    timeout: _clipTimeout,
  );
  if (!r.check(saved, section, 'record button stops and saves the clip')) {
    return;
  }
  if (tookMidRecordingStill) {
    final stillDeveloped = await waitUntil(
      s.tester,
      () =>
          s.state.capturedRoll.length > photosBefore &&
          !s.state.capturedRoll.first.isDeveloping,
      timeout: _developTimeout,
    );
    r.check(stillDeveloped, section, 'still taken while recording develops');
    if (stillDeveloped) {
      final record = s.state.capturedRoll.first;
      final stats = await decodeImageStats(
        s.tester,
        record.developed.previewBmpBytes,
      );
      r.check(
        stats != null &&
            stats.meanLuma > _minImageLuma &&
            (stats.height > stats.width) ==
                _isPortrait(record.captureOrientation),
        section,
        'mid-recording still is a real upright image '
        '(${stats?.width}x${stats?.height} luma ${stats?.meanLuma.toStringAsFixed(1)} '
        'orientation ${record.captureOrientation.name})',
      );
    }
  }
  final clip = s.state.capturedVideoClips.first;
  sandbox.nativeFilesToDelete.add(clip.videoFilePath);
  final sidecar = clip.xmpSidecarPath;
  if (sidecar != null) {
    sandbox.nativeFilesToDelete.add(sidecar);
  }
  r.info(
    section,
    'clip ${clip.width}x${clip.height}@${clip.fps} '
    'duration=${clip.duration.inMilliseconds}ms wall=${recordedFor.inMilliseconds}ms '
    'dropped=${clip.droppedFrames} log=${clip.is10BitLog} '
    'orientation=${orientation.name}',
  );
  if (expectsAppleLog) {
    r.check(
      clip.is10BitLog && clip.logSource == HardwareLogSource.appleLog,
      section,
      'quick video records real Apple Log '
      '(log=${clip.is10BitLog} ${clip.logSource.wire})',
    );
  }
  r.check(
    clip.videoFilePath.startsWith(sandbox.locations.rollDir),
    section,
    'clip original is kept in the persistent roll (${clip.videoFilePath})',
  );
  r.check(
    clip.duration >= recordedFor - _maxDurationShortfall,
    section,
    'clip lasts as long as the recording '
    '(${clip.duration.inMilliseconds} vs ${recordedFor.inMilliseconds}ms)',
  );
  r.check(
    (clip.height > clip.width) == _isPortrait(orientation),
    section,
    'clip dimensions match the capture orientation',
  );
  final poster = await decodeImageStats(s.tester, clip.posterBmpBytes);
  r.check(
    poster != null &&
        poster.meanLuma > _minImageLuma &&
        (poster.height > poster.width) == _isPortrait(orientation),
    section,
    'poster is a real upright image '
    '(${poster?.width}x${poster?.height} luma ${poster?.meanLuma.toStringAsFixed(1)})',
  );
  // Background video development yields to the live viewfinder, so wait for it
  // in the Darkroom (where the viewfinder is idle) and return afterwards.
  s.controller.selectWorkspace(WorkspaceTab.darkroom);
  final graded = await waitUntil(s.tester, () {
    final current = s.state.capturedVideoClips.firstWhere(
      (c) => c.id == clip.id,
    );
    return current.developedVideoPath != null &&
        current.developProgress == null;
  }, timeout: _gradedClipTimeout);
  s.controller.selectWorkspace(WorkspaceTab.viewfinder);
  await pumpFor(s.tester, const Duration(milliseconds: 900));
  final developed = s.state.capturedVideoClips.firstWhere(
    (c) => c.id == clip.id,
  );
  final developedPath = developed.developedVideoPath;
  if (developedPath != null) {
    sandbox.nativeFilesToDelete.add(developedPath);
  }
  final gradedPoster = await decodeImageStats(
    s.tester,
    developed.posterBmpBytes,
  );
  r.check(
    graded &&
        gradedPoster != null &&
        gradedPoster.meanLuma > _minImageLuma &&
        (gradedPoster.height > gradedPoster.width) == _isPortrait(orientation),
    section,
    'clip is graded automatically with a real upright poster '
    '(${gradedPoster?.width}x${gradedPoster?.height} '
    'luma ${gradedPoster?.meanLuma.toStringAsFixed(1)})',
  );
  if (s.state.hardwareCapabilities.lensFacing != CameraLensFacing.back) {
    await s.tester.tap(find.byKey(_flipKey).first);
    await waitUntil(
      s.tester,
      () => s.state.hardwareCapabilities.lensFacing == CameraLensFacing.back,
      timeout: _flipTimeout,
    );
  }
}
