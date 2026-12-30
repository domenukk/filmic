// On-device optics checks: boot, shutter deck layout, lens stops, continuous
// pinch zoom with physical camera hand-off, and rotation-aware brightness
// swipes measured on the real viewfinder signal.

import 'dart:math' as math;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'device_harness.dart';

const Duration _firstFrameTimeout = Duration(minutes: 3);
const Duration _bootWarmup = Duration(milliseconds: 1500);
const Duration _fpsWindow = Duration(seconds: 3);
const Duration _lensSwitchTimeout = Duration(seconds: 6);
const Duration _postSwitchWindow = Duration(milliseconds: 1500);
const Duration _pinchSettle = Duration(milliseconds: 1200);
const Duration _aeSettle = Duration(milliseconds: 2500);
const Duration _lumaWindow = Duration(milliseconds: 1500);
const Duration _gestureSettle = Duration(milliseconds: 400);
const Duration _orientationSettle = Duration(milliseconds: 500);

const double _cropTolerance = 0.02;
const double _evTolerance = 0.01;
const double _maxHeldExposureDriftEv = 0.25;
const double _evPerThirdStop = 1.0 / 3.0;
const int _thirdStopsPerEv = 3;

/// Extra drag beyond whole detents so float rounding never drops a detent.
const double _detentMarginRatio = 0.5;

/// The pan slop is partly reported to the first update, so a swipe of N
/// detents may land one detent further.
const int _slopResidualDetents = 1;

/// Smallest viewfinder luma change (IRE) that counts as visibly brighter/darker.
const double _minVisibleLumaDeltaIre = 2.0;

/// Finger-span scale of one pinch and the number of pinches allowed to reach
/// the longest stop (and back). The scale recognizer only reports scale from
/// the span it reached when it accepted (after its slop), so one pinch zooms
/// by less than its finger-span scale.
const double _pinchZoomScale = 2.4;
const int _maxPinchGestures = 10;

/// Finger rest before a deliberate slow pinch: longer than the long-press
/// deadline, which must not swallow the pinch.
const Duration _slowPinchHold = Duration(milliseconds: 700);

/// Fraction of the previous focal length a pinch must at least change it by.
const double _minPinchFocalChangeRatio = 1.15;

/// Relative distance to a stop's focal below which a focal counts as "on" it.
const double _onStopRelativeTolerance = 0.03;

/// Fraction of the extreme stops that counts as having reached them.
const double _reachedExtremeRatio = 0.97;

/// Native-camera match epsilon of the continuous router (see
/// `continuousNativeCameraMatchEpsilon`).
const double _nativeMatchEpsilon = 0.02;

/// Horizontal drag (beyond the pan slop) that steps the film stock exactly once
/// whether or not the recognizer reports the slop distance.
const double _stockSwipeDistancePx = 60.0;

/// Normalized point tapped for focus/metering.
const Offset _tapFocusPoint = Offset(0.3, 0.4);
const double _reticleTolerance = 0.05;

const Key _gestureAreaKey = Key('focus_exposure_hud_gesture_area');
const Key _hudOverlayKey = Key('focus_exposure_hud_overlay');
const Key _rollThumbKey = Key('workspace_nav_darkroom');
const Key _recordKey = Key('quick_video_record_button');
const Key _shutterKey = Key('shutter_release_button');
const Key _flipKey = Key('top_flip_camera_button');
const Key _filmLabKey = Key('workspace_nav_filmLab');

/// Minimum touch target edge (Apple HIG 44 pt).
const double _minTouchTargetPt = 44.0;

Finder lensPill(LensRoute stop) =>
    find.byKey(Key('lens_pill_${stop.focalLabel}'));

double _exposureProduct(FilmicStudioState state) =>
    state.activeRecipe.exposureTimeNs.toDouble() * state.activeRecipe.iso;

/// Boot: first live frame, capabilities, stops, and viewfinder frame rate.
Future<bool> runBootChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'boot';
  final streaming = await waitUntil(
    s.tester,
    () =>
        s.state.liveFrame != null &&
        s.state.liveCameraStatus is LiveCameraStreaming,
    timeout: _firstFrameTimeout,
  );
  r.check(
    streaming,
    section,
    'live camera streams (status=${s.state.liveCameraStatus.runtimeType})',
  );
  if (!streaming) {
    return false;
  }
  final caps = s.state.hardwareCapabilities;
  final ev = caps.exposureCompensationRangeStops;
  r.info(
    section,
    'device=${caps.deviceMake} ${caps.deviceModel} camera=${caps.cameraId} '
    'facing=${caps.lensFacing.name} raw=${caps.supportsRawSensor} '
    'ev=${ev.minEv}..${ev.maxEv} iso=${caps.isoRange.minIso}..${caps.isoRange.maxIso} '
    'switchWhileRec=${caps.supportsCameraSwitchWhileRecording} '
    'stillWhileRec=${caps.supportsStillCaptureWhileRecording} '
    'surface=${s.state.livePreviewSurface.name} '
    'frame=${s.state.liveFrame?.width}x${s.state.liveFrame?.height} '
    'framing=${s.state.framingViewMode.name} pinch=${s.state.pinchZoomMode.name}',
  );
  for (final cam in caps.physicalCameras) {
    r.info(
      section,
      'physical ${cam.cameraId} ${cam.lensFacing.name} focal=${cam.focalLengthMm}mm '
      'sensor=${cam.sensorWidthMm}x${cam.sensorHeightMm}mm '
      'px=${cam.pixelWidth}x${cam.pixelHeight} f/${cam.apertureFNumber}',
    );
  }
  final stops = s.state.focalStops;
  r.info(
    section,
    'stops=${stops.map((st) => '${st.focalLabel}mm'
        '${st.isNativeStop ? '' : '(x${st.cropFactor.toStringAsFixed(2)})'}'
        '@${st.physicalCameraId}').join(' ')}',
  );
  r.check(stops.isNotEmpty, section, '${stops.length} device focal stops');
  final facingCameras = caps.physicalCameras
      .where((cam) => cam.lensFacing == caps.lensFacing)
      .map((cam) => cam.cameraId)
      .toSet();
  final nativeCameras = stops
      .where((st) => st.isNativeStop)
      .map((st) => st.physicalCameraId)
      .toSet();
  r.check(
    facingCameras.isEmpty ||
        nativeCameras.length >= math.min(2, facingCameras.length),
    section,
    'native stops cover the physical cameras ($nativeCameras of $facingCameras)',
  );
  // Let cold-boot Dart JIT / shader compilation and async GPU prewarm settle
  // before measuring steady-state viewfinder frame rate.
  await pumpFor(s.tester, _bootWarmup);
  final engine = s.liveEngineInfo;
  final tier = DeviceComputeTier.fromEngineStatus(engine);
  r.info(
    section,
    'engine=${engine.activeBackend} tier=${tier.label} '
    'minSteadyFps=${tier.minSteadyViewfinderFps} '
    'minFlowFps=${tier.minFlowViewfinderFps}',
  );
  final measured = await meter.measure(s.tester, _fpsWindow);
  r.check(
    measured.fps >= tier.minSteadyViewfinderFps,
    section,
    'viewfinder fps=${measured.fps.toStringAsFixed(1)} '
    '(min ${tier.minSteadyViewfinderFps.toStringAsFixed(1)} on ${tier.label}) '
    'luma=${measured.meanLumaIre?.toStringAsFixed(1)}IRE '
    'exposure=${s.state.activeRecipe.exposureTimeNs}ns iso=${s.state.activeRecipe.iso}',
  );
  return true;
}

/// Shutter deck order: roll, record, shutter, flip, Film Lab.
Future<void> runDeckLayoutChecks(DeviceSession s, DeviceReport r) async {
  const section = 'deck';
  const ordered = <Key>[
    _rollThumbKey,
    _recordKey,
    _shutterKey,
    _flipKey,
    _filmLabKey,
  ];
  final screen = s.tester.view.physicalSize / s.tester.view.devicePixelRatio;
  final rects = <Rect>[];
  for (final key in ordered) {
    final finder = find.byKey(key);
    final count = finder.evaluate().length;
    if (!r.check(count >= 1, section, '$key on screen (found $count)')) {
      return;
    }
    final rect = s.tester.getRect(finder.first);
    rects.add(rect);
    r.check(
      rect.left >= 0.0 && rect.right <= screen.width,
      section,
      '$key inside the screen ($rect)',
    );
    r.check(
      rect.width >= _minTouchTargetPt && rect.height >= _minTouchTargetPt,
      section,
      '$key touch target ${rect.width.toStringAsFixed(0)}x${rect.height.toStringAsFixed(0)}pt',
    );
  }
  for (var i = 1; i < rects.length; i++) {
    r.check(
      rects[i].center.dx > rects[i - 1].center.dx,
      section,
      '${ordered[i]} is right of ${ordered[i - 1]}',
    );
  }
}

/// Taps every lens pill and checks routing, the native camera, crop, and frames.
Future<void> runLensStopChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'lens-stops';
  final stops = s.state.focalStops;
  for (final stop in stops) {
    await _selectStopByTap(s, r, section, stop, meter: meter);
  }
}

Future<bool> _selectStopByTap(
  DeviceSession s,
  DeviceReport r,
  String section,
  LensRoute stop, {
  LiveFrameMeter? meter,
}) async {
  final pill = lensPill(stop);
  if (!r.check(
    pill.evaluate().isNotEmpty,
    section,
    '${stop.focalLabel}mm pill on screen',
  )) {
    return false;
  }
  final watch = Stopwatch()..start();
  await s.tester.tap(pill.first);
  final routed = await waitUntil(
    s.tester,
    () =>
        s.state.activeFocalStop == stop &&
        s.state.focusExposureHud.activePhysicalCameraId ==
            stop.physicalCameraId,
    timeout: _lensSwitchTimeout,
  );
  r.check(
    routed,
    section,
    '${stop.focalLabel}mm routes to ${stop.physicalCameraId} '
    'x${stop.cropFactor.toStringAsFixed(2)} in ${watch.elapsedMilliseconds}ms',
  );
  if (meter == null) {
    await s.tester.pump(_gestureSettle);
    return routed;
  }
  final measured = await meter.measure(s.tester, _postSwitchWindow);
  final nativeId = s.cameraService.capabilities.cameraId;
  r.check(
    nativeId == stop.physicalCameraId,
    section,
    '${stop.focalLabel}mm native camera=$nativeId',
  );
  r.check(
    (s.state.effectiveViewfinderCropFactor - stop.cropFactor).abs() <
        _cropTolerance,
    section,
    '${stop.focalLabel}mm viewfinder crop '
    '${s.state.effectiveViewfinderCropFactor.toStringAsFixed(2)} '
    '(frame crop ${s.state.liveFrameCropFactor.toStringAsFixed(2)})',
  );
  r.check(
    measured.fps >= s.computeTier.minFlowViewfinderFps,
    section,
    '${stop.focalLabel}mm frames keep flowing '
    '(${measured.fps.toStringAsFixed(1)} fps, '
    'luma ${measured.meanLumaIre?.toStringAsFixed(1)}IRE)',
  );
  return routed;
}

String? _expectedCameraZoomingIn(List<LensRoute> natives, double focalMm) {
  String? camera;
  for (final native in natives) {
    if (native.equivalentFocalMm <= focalMm * (1.0 + _nativeMatchEpsilon)) {
      camera = native.physicalCameraId;
    }
  }
  return camera ?? natives.firstOrNull?.physicalCameraId;
}

String? _expectedCameraZoomingOut(
  List<LensRoute> natives,
  double focalMm,
  String? previousCamera,
) {
  for (final native in natives.skip(1)) {
    if (native.physicalCameraId == previousCamera &&
        focalMm < native.equivalentFocalMm &&
        focalMm >=
            native.equivalentFocalMm * continuousZoomOutHysteresisRatio) {
      return previousCamera;
    }
  }
  return _expectedCameraZoomingIn(natives, focalMm);
}

/// Real two-finger pinches from the widest to the longest stop and back.
Future<void> runContinuousPinchChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'pinch';
  if (s.state.pinchZoomMode != PinchZoomMode.continuous) {
    s.controller.setPinchZoomMode(PinchZoomMode.continuous);
  }
  final stops = s.state.focalStops;
  if (stops.isEmpty) {
    r.check(false, section, 'no focal stops to pinch between');
    return;
  }
  final natives = stops.where((st) => st.isNativeStop).toList()
    ..sort((a, b) => a.equivalentFocalMm.compareTo(b.equivalentFocalMm));
  final minFocal = stops.first.framedFocalMm;
  final maxFocal = stops.last.framedFocalMm;
  await _selectStopByTap(s, r, section, stops.first);
  final area = find.byKey(_gestureAreaKey);
  var focal = s.state.effectiveLensFocalMm;
  var camera = s.state.activeLensRoute?.physicalCameraId;
  var sawBetweenStops = false;
  final camerasVisited = <String>{?camera};

  Future<void> pinchAndCheck(double scale, {required bool zoomIn}) async {
    await pinchOn(
      s.tester,
      area,
      scale: scale,
      startSpanPx: zoomIn ? pinchStartSpanPx : pinchStartSpanPx / scale,
    );
    await pumpFor(s.tester, _pinchSettle);
    final next = s.state.effectiveLensFocalMm;
    final route = s.state.activeLensRoute;
    final expected = zoomIn
        ? _expectedCameraZoomingIn(natives, next)
        : _expectedCameraZoomingOut(natives, next, camera);
    final grew = zoomIn
        ? next >=
              math.min(
                maxFocal * _reachedExtremeRatio,
                focal * _minPinchFocalChangeRatio,
              )
        : next <=
              math.max(
                minFocal / _reachedExtremeRatio,
                focal / _minPinchFocalChangeRatio,
              );
    r.check(
      grew,
      section,
      '${zoomIn ? 'pinch-out' : 'pinch-in'} x${scale.toStringAsFixed(2)}: '
      '${focal.toStringAsFixed(1)} -> ${next.toStringAsFixed(1)}mm',
    );
    r.check(
      route?.physicalCameraId == expected &&
          s.state.focusExposureHud.activePhysicalCameraId == expected,
      section,
      '${next.toStringAsFixed(1)}mm on camera ${route?.physicalCameraId} '
      'x${route?.cropFactor.toStringAsFixed(2)} (expected $expected, '
      'streaming ${s.state.focusExposureHud.activePhysicalCameraId}, '
      'native ${s.cameraService.capabilities.cameraId})',
    );
    final onStop = stops.any(
      (st) =>
          (st.framedFocalMm - next).abs() / st.framedFocalMm <
          _onStopRelativeTolerance,
    );
    sawBetweenStops = sawBetweenStops || !onStop;
    final measured = await meter.measure(s.tester, _postSwitchWindow);
    r.check(
      measured.fps >= s.computeTier.minFlowViewfinderFps,
      section,
      '${next.toStringAsFixed(1)}mm frames flowing '
      '(${measured.fps.toStringAsFixed(1)} fps)',
    );
    focal = next;
    camera = route?.physicalCameraId;
    if (camera != null) {
      camerasVisited.add(camera!);
    }
  }

  for (
    var i = 0;
    i < _maxPinchGestures && focal < maxFocal * _reachedExtremeRatio;
    i++
  ) {
    await pinchAndCheck(_pinchZoomScale, zoomIn: true);
  }
  r.check(
    focal >= maxFocal * _reachedExtremeRatio,
    section,
    'pinch-out reaches the longest stop (${focal.toStringAsFixed(1)} of '
    '${maxFocal.toStringAsFixed(1)}mm)',
  );
  r.check(
    camerasVisited.length ==
        natives.map((n) => n.physicalCameraId).toSet().length,
    section,
    'continuous zoom handed off across every camera ($camerasVisited)',
  );
  r.check(
    sawBetweenStops,
    section,
    'continuous zoom lands between the predefined stops',
  );
  for (
    var i = 0;
    i < _maxPinchGestures && focal > minFocal / _reachedExtremeRatio;
    i++
  ) {
    await pinchAndCheck(1.0 / _pinchZoomScale, zoomIn: false);
  }
  r.check(
    focal <= minFocal / _reachedExtremeRatio &&
        camera == natives.first.physicalCameraId,
    section,
    'pinch-in returns to the widest camera (${focal.toStringAsFixed(1)}mm on $camera)',
  );

  // A slow pinch (fingers resting past the long-press deadline) still zooms
  // and never toggles the AE/AF lock.
  final home = s.controller.sessionDefaultFocalStop;
  if (home != null) {
    await _selectStopByTap(s, r, section, home);
  }
  final beforeSlow = s.state.effectiveLensFocalMm;
  final lockedBefore = s.state.focusExposureHud.aeAfLocked;
  await pinchOn(
    s.tester,
    area,
    scale: _pinchZoomScale,
    holdBeforeMove: _slowPinchHold,
  );
  await pumpFor(s.tester, _pinchSettle);
  r.check(
    s.state.effectiveLensFocalMm >= beforeSlow * _minPinchFocalChangeRatio &&
        s.state.focusExposureHud.aeAfLocked == lockedBefore,
    section,
    'slow pinch (${_slowPinchHold.inMilliseconds}ms rest) zooms '
    '${beforeSlow.toStringAsFixed(1)} -> '
    '${s.state.effectiveLensFocalMm.toStringAsFixed(1)}mm without AE/AF lock '
    '(locked=${s.state.focusExposureHud.aeAfLocked})',
  );
  if (home != null) {
    await _selectStopByTap(s, r, section, home);
  }
}

/// Measures the viewfinder after [settle]: luma (IRE) and the AE exposure product.
Future<({double? luma, double exposure})> _settledSignal(
  DeviceSession s,
  LiveFrameMeter meter,
) async {
  await pumpFor(s.tester, _aeSettle);
  final measured = await meter.measure(s.tester, _lumaWindow);
  return (luma: measured.meanLumaIre, exposure: _exposureProduct(s.state));
}

String _ev(double value) => value.toStringAsFixed(2);

double _log2(double ratio) => ratio > 0.0 ? math.log(ratio) / math.ln2 : 0.0;

/// Upright drag travel, in third-stop steps, that moves the HUD EV by [detents]
/// from [startThirds], honouring the neutral `0 EV` detent of
/// `resolveEvDragThirdStops`: leaving `0 EV` costs
/// [LayoutConstants.focusReticleEvZeroDetentStepMultiplier] steps, and a drag
/// that reaches `0 EV` drops the rest of that move event's travel (at most one
/// `dragAcross` increment, covered by half a step).
double _evDragTravelSteps(int startThirds, int detents) {
  const leaveZeroSteps = LayoutConstants.focusReticleEvZeroDetentStepMultiplier;
  const zeroHitLossSteps = 0.5;
  final targetThirds = startThirds + detents;
  if (startThirds == 0) {
    return leaveZeroSteps + (detents.abs() - 1);
  }
  final crossesZero =
      targetThirds != 0 && targetThirds.sign != startThirds.sign;
  if (!crossesZero) {
    return detents.abs().toDouble();
  }
  return startThirds.abs() +
      zeroHitLossSteps +
      leaveZeroSteps +
      (targetThirds.abs() - 1);
}

/// Swipes [detents] thirds of a stop in [orientation]'s world-up direction
/// (negative = down) and checks the HUD EV moved by exactly that much.
Future<void> _swipeEv(
  DeviceSession s,
  DeviceReport r,
  String section,
  CaptureOrientation orientation,
  int detents,
) async {
  final area = find.byKey(_gestureAreaKey);
  final up = screenDirectionForWorldUp(orientation);
  double ev() => s.state.focusExposureHud.exposureBiasEv;
  final before = ev();
  var afterSlop = before;
  final travelSteps = _evDragTravelSteps(
    (before / _evPerThirdStop).round(),
    detents,
  );
  await dragAcross(
    s.tester,
    area,
    direction: detents >= 0 ? up : -up,
    distancePx:
        (travelSteps + _detentMarginRatio) *
        LayoutConstants.focusReticleEvThirdStopStep,
    afterSlop: () => afterSlop = ev(),
  );
  await s.tester.pump(_gestureSettle);
  final after = ev();
  final movedDetents = ((after - before) / _evPerThirdStop).round();
  final slopDetents = ((afterSlop - before) / _evPerThirdStop).round();
  r.check(
    movedDetents * detents.sign >= detents.abs() &&
        movedDetents * detents.sign <= detents.abs() + _slopResidualDetents,
    section,
    '${orientation.name} swipe ${detents > 0 ? 'up' : 'down'} '
    '${detents.abs()} detents: EV ${_ev(before)} -> ${_ev(after)} '
    '($movedDetents detents, $slopDetents during the slop)',
  );
}

/// Brightness: measured hardware EV response, single application of EV in
/// the software grade, and rotation-aware swipes in all four orientations.
Future<void> runBrightnessChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'brightness';
  final home = s.controller.sessionDefaultFocalStop;
  if (home != null) {
    await _selectStopByTap(s, r, section, home);
  }
  s.cameraService.simulateOrientation(CaptureOrientation.deg0);
  await pumpFor(s.tester, _orientationSettle);
  s.controller.setExposureCompensation(0.0);
  final base = await _settledSignal(s, meter);

  await _swipeEv(s, r, section, CaptureOrientation.deg0, _thirdStopsPerEv);
  final hwRange = s.state.hardwareCapabilities.exposureCompensationRangeStops;
  final softwareEv = s.state.effectiveLiveOrCaptureRecipe.exposureCompensation;
  final isPhysicallySaturated =
      s.state.aeExposureTargetOffsetEv != null &&
      s.state.isAutoExposureAtPhysicalIsoCeiling;
  final shortfallEv = s.state.autoExposureShortfallEv;
  final expectedSpillEv = hwRange.isSupported
      ? s.state.effectiveAutoExposureSpillEv()
      : 0.0;
  r.check(
    !hwRange.isSupported ||
        (isPhysicallySaturated || (shortfallEv.isFinite && shortfallEv > 0.0)
            ? (softwareEv - expectedSpillEv).abs() < _evTolerance
            : softwareEv.abs() < _evTolerance),
    section,
    'within the hardware EV range the grade adds no unbudgeted software EV '
    '(software=${_ev(softwareEv)}, expectedSpill=${_ev(expectedSpillEv)}, '
    'shortfall=${_ev(shortfallEv)}, saturated=$isPhysicallySaturated, '
    'hw ${hwRange.minEv}..${hwRange.maxEv})',
  );
  final brighter = await _settledSignal(s, meter);
  final achievedUpEv = _log2(brighter.exposure / base.exposure);
  r.info(
    section,
    '+1 EV: luma ${base.luma?.toStringAsFixed(1)} -> '
    '${brighter.luma?.toStringAsFixed(1)}IRE, sensor exposure '
    '${_ev(achievedUpEv)} EV, grade '
    '${_ev(s.state.effectiveLiveOrCaptureRecipe.exposureCompensation)} EV '
    '(iso=${s.state.activeRecipe.iso} '
    't=${s.state.activeRecipe.exposureTimeNs}ns)',
  );
  r.check(
    (brighter.luma ?? 0.0) > (base.luma ?? 0.0) + _minVisibleLumaDeltaIre,
    section,
    'swiping +1 EV visibly brightens the viewfinder '
    '(${base.luma?.toStringAsFixed(1)} -> ${brighter.luma?.toStringAsFixed(1)}IRE)',
  );

  await _swipeEv(s, r, section, CaptureOrientation.deg0, -2 * _thirdStopsPerEv);
  final darker = await _settledSignal(s, meter);
  final achievedDownEv = _log2(darker.exposure / base.exposure);
  r.info(
    section,
    '-1 EV: luma ${darker.luma?.toStringAsFixed(1)}IRE, sensor exposure '
    '${_ev(achievedDownEv)} EV',
  );
  r.check(
    (darker.luma ?? 0.0) < (base.luma ?? 0.0) - _minVisibleLumaDeltaIre,
    section,
    'swiping -1 EV visibly darkens the viewfinder '
    '(${base.luma?.toStringAsFixed(1)} -> ${darker.luma?.toStringAsFixed(1)}IRE)',
  );
  await _swipeEv(s, r, section, CaptureOrientation.deg0, _thirdStopsPerEv);

  // Tap to focus/meter, then swipe again: the EV must still act on the image.
  final area = find.byKey(_gestureAreaKey);
  final overlayRect = s.tester.getRect(find.byKey(_hudOverlayKey));
  await s.tester.tapAt(
    overlayRect.topLeft +
        Offset(
          overlayRect.width * _tapFocusPoint.dx,
          overlayRect.height * _tapFocusPoint.dy,
        ),
  );
  final reticleShown = await waitUntil(
    s.tester,
    () => s.state.focusExposureHud.focusReticleNormalized != null,
    timeout: _lensSwitchTimeout,
  );
  final reticle = s.state.focusExposureHud.focusReticleNormalized;
  r.check(
    reticleShown &&
        reticle != null &&
        (reticle.dx - _tapFocusPoint.dx).abs() < _reticleTolerance &&
        (reticle.dy - _tapFocusPoint.dy).abs() < _reticleTolerance,
    section,
    'tap focuses/meters at the tapped point (reticle=$reticle)',
  );
  final afterTap = await _settledSignal(s, meter);
  // Focus-and-hold + exposure-and-hold: well past the old continuous-AF
  // handover the tap is still a settled lock at the tapped point, and sensor
  // exposure remains held across a cancelled shutter half-press (`restorePostCaptureAeAfIfNeeded`).
  final heldHud = s.state.focusExposureHud;
  r.check(
    !heldHud.afTrackingMode.isEnabled &&
        heldHud.focusReticleNormalized == reticle &&
        heldHud.afLocked &&
        !heldHud.hardwareAfState.isScanning,
    section,
    'tap focus holds after settling (locked=${heldHud.afLocked}, '
    'af=${heldHud.hardwareAfState.name}, '
    'distance=${s.state.focusDistanceM.toStringAsFixed(2)}m)',
  );
  await s.cameraService.prepareShutterHalfPress();
  await s.cameraService.cancelShutterHalfPress();
  await pumpFor(s.tester, _gestureSettle);
  final afterHalfPressCancel = await _settledSignal(s, meter);
  final halfPressDriftEv = _log2(
    afterHalfPressCancel.exposure / afterTap.exposure,
  ).abs();
  r.check(
    s.state.focusExposureHud.focusReticleNormalized == reticle &&
        s.state.focusExposureHud.afLocked &&
        halfPressDriftEv <= _maxHeldExposureDriftEv,
    section,
    'tap focus & exposure stay held after half-press cancel '
    '(drift=${_ev(halfPressDriftEv)} EV, '
    'iso=${s.state.activeRecipe.iso}, '
    't=${s.state.activeRecipe.exposureTimeNs}ns)',
  );
  await _swipeEv(s, r, section, CaptureOrientation.deg0, _thirdStopsPerEv);
  final afterTapBrighter = await _settledSignal(s, meter);
  r.check(
    (afterTapBrighter.luma ?? 0.0) >
        (afterTap.luma ?? 0.0) + _minVisibleLumaDeltaIre,
    section,
    'after tap-to-focus, +1 EV still brightens '
    '(${afterTap.luma?.toStringAsFixed(1)} -> '
    '${afterTapBrighter.luma?.toStringAsFixed(1)}IRE, sensor '
    '${_ev(_log2(afterTapBrighter.exposure / afterTap.exposure))} EV, grade '
    '${_ev(s.state.effectiveLiveOrCaptureRecipe.exposureCompensation)} EV, '
    'shortfall ${_ev(s.state.autoExposureShortfallEv)} EV, '
    'auto=${s.state.isAutoExposure})',
  );
  await _swipeEv(s, r, section, CaptureOrientation.deg0, -_thirdStopsPerEv);
  await s.controller.clearTapFocusReticle();
  await pumpFor(s.tester, _gestureSettle);
  r.check(
    s.state.focusExposureHud.focusReticleNormalized == null &&
        !s.state.focusExposureHud.afLocked,
    section,
    'clearTapFocusReticle releases tap focus & exposure hold',
  );

  // Rotation-aware swipes: world-up is always brighter, world-left steps the
  // film stock (unless a loaded roll locks it) and never touches the EV.
  final stockBefore = s.state.activeStockId;
  for (final orientation in <CaptureOrientation>[
    CaptureOrientation.deg90,
    CaptureOrientation.deg180,
    CaptureOrientation.deg270,
    CaptureOrientation.deg0,
  ]) {
    s.cameraService.simulateOrientation(orientation);
    await pumpFor(s.tester, _orientationSettle);
    if (!r.check(
      s.state.captureOrientation == orientation,
      section,
      'simulated ${orientation.name} orientation applied '
      '(${s.state.captureOrientation.name})',
    )) {
      continue;
    }
    await _swipeEv(s, r, section, orientation, 1);
    await _swipeEv(s, r, section, orientation, -1);
    final evBefore = s.state.focusExposureHud.exposureBiasEv;
    final stockStart = s.state.activeStockId;
    await dragAcross(
      s.tester,
      area,
      direction: screenDirectionForWorldLeft(orientation),
      distancePx: _stockSwipeDistancePx,
    );
    await s.tester.pump(_gestureSettle);
    final locked = s.state.filmRollSession.isStockLocked;
    r.check(
      (s.state.focusExposureHud.exposureBiasEv - evBefore).abs() <
              _evTolerance &&
          (locked
              ? s.state.activeStockId == stockStart
              : s.state.activeStockId != stockStart),
      section,
      '${orientation.name} world-left swipe: stock ${stockStart.name} -> '
      '${s.state.activeStockId.name} (roll locked=$locked), EV unchanged',
    );
  }
  s.cameraService.releaseOrientation();
  s.controller.selectFilmStock(stockBefore);
  s.controller.setExposureCompensation(0.0);
  await s.tester.runAsync(() => s.controller.clearTapFocusReticle());
  await pumpFor(s.tester, _orientationSettle);
}
