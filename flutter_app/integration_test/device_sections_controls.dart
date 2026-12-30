// On-device manual-control checks: AE/AF lock by a real long-press, manual
// shutter/ISO driving the sensor (measured on the viewfinder signal), and
// manual focus.

import 'dart:async';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CapturedRgbCameraFrame;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'device_harness.dart';

const Duration _longPressHold = Duration(milliseconds: 800);
const Duration _settle = Duration(milliseconds: 500);
const Duration _aeSettle = Duration(milliseconds: 2500);
const Duration _lumaWindow = Duration(milliseconds: 1200);

/// Largest viewfinder luma change (IRE) when manual exposure takes over at
/// exactly the metered shutter/ISO.
const double _maxManualHandoverDeltaIre = 8.0;

/// Smallest luma change (IRE) one stop of manual exposure must produce.
const double _minStopDeltaIre = 2.0;
const double _nanosPerSecond = 1e9;
const int _oneStopFactor = 2;
const double _manualFocusM = 0.5;
const double _focusToleranceM = 0.05;

const Key _gestureAreaKey = Key('focus_exposure_hud_gesture_area');
const Key _aeAfLockBadgeKey = Key('viewfinder_ae_af_lock_badge');

Future<double?> _settledLuma(DeviceSession s, LiveFrameMeter meter) async {
  await pumpFor(s.tester, _aeSettle);
  return (await meter.measure(s.tester, _lumaWindow)).meanLumaIre;
}

/// Latest sensor ISO / exposure time the native camera reports on live frames,
/// so manual-exposure results show what the hardware actually applied.
final class _SensorTelemetry {
  _SensorTelemetry(DeviceSession s) {
    _subscription = s.cameraService.previewFrames.listen(_onFrame);
  }

  late final StreamSubscription<CapturedRgbCameraFrame> _subscription;
  int? _iso;
  int? _exposureNs;

  void _onFrame(CapturedRgbCameraFrame frame) {
    _iso = frame.sensorIso ?? _iso;
    _exposureNs = frame.sensorExposureTimeNs ?? _exposureNs;
  }

  String describe() => 'sensor ISO ${_iso ?? 'n/a'} ${_exposureNs ?? 'n/a'}ns';

  Future<void> close() => _subscription.cancel();
}

Future<void> _longPressCenter(DeviceSession s) async {
  final press = await s.tester.startGesture(
    s.tester.getCenter(find.byKey(_gestureAreaKey)),
  );
  await pumpFor(s.tester, _longPressHold);
  await press.up();
  await pumpFor(s.tester, _settle);
}

String _ire(double? luma) => luma?.toStringAsFixed(1) ?? 'n/a';

/// AE/AF lock, manual exposure, and manual focus on the real camera.
Future<void> runManualControlChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'controls';
  await _longPressCenter(s);
  r.check(
    s.state.focusExposureHud.aeAfLocked &&
        find.byKey(_aeAfLockBadgeKey).evaluate().isNotEmpty,
    section,
    'long-press locks AE/AF and shows the AE·AF L badge',
  );
  await _longPressCenter(s);
  r.check(
    !s.state.focusExposureHud.aeAfLocked,
    section,
    'a second long-press unlocks AE/AF',
  );

  final sensor = _SensorTelemetry(s);
  try {
    await _runManualExposureChecks(s, r, meter, sensor, section);
  } finally {
    await sensor.close();
  }

  s.controller.setFocusDistance(_manualFocusM);
  await pumpFor(s.tester, _settle);
  r.check(
    !s.state.isAutoFocus &&
        (s.state.focusDistanceM - _manualFocusM).abs() <= _focusToleranceM,
    section,
    'manual focus set to ${s.state.focusDistanceM.toStringAsFixed(2)}m',
  );
  s.controller.setAutoFocus();
  await pumpFor(s.tester, _settle);
  r.check(s.state.isAutoFocus, section, 'autofocus restored');
}

/// Manual shutter/ISO driving the sensor, measured on the viewfinder signal and
/// annotated with the sensor values the camera reports for each reading.
Future<void> _runManualExposureChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
  _SensorTelemetry sensor,
  String section,
) async {
  final autoLuma = await _settledLuma(s, meter);
  final autoSensor = sensor.describe();
  final meteredNs = s.state.activeRecipe.exposureTimeNs.toInt();
  final meteredIso = s.state.activeRecipe.iso;
  final meteredSeconds = meteredNs / _nanosPerSecond;
  await s.tester.runAsync(
    () => s.controller.setManualSensorExposure(
      shutterSpeedSeconds: meteredSeconds,
      iso: meteredIso,
    ),
  );
  final manualLuma = await _settledLuma(s, meter);
  r.check(
    !s.state.isAutoExposure &&
        autoLuma != null &&
        manualLuma != null &&
        (manualLuma - autoLuma).abs() <= _maxManualHandoverDeltaIre,
    section,
    'manual exposure at the metered ${meteredNs}ns ISO $meteredIso keeps the '
    'brightness (${_ire(autoLuma)} -> ${_ire(manualLuma)}IRE; '
    'auto $autoSensor, manual ${sensor.describe()})',
  );

  final isoRange = s.state.hardwareCapabilities.isoRange;
  final brighterIso = meteredIso * _oneStopFactor;
  if (brighterIso <= isoRange.effectiveMaxIso) {
    await s.tester.runAsync(
      () => s.controller.setManualSensorExposure(iso: brighterIso),
    );
    final brighter = await _settledLuma(s, meter);
    r.check(
      (brighter ?? 0.0) > (manualLuma ?? 0.0) + _minStopDeltaIre,
      section,
      'manual ISO $meteredIso -> $brighterIso brightens '
      '(${_ire(manualLuma)} -> ${_ire(brighter)}IRE; ${sensor.describe()})',
    );
  } else {
    r.info(section, 'ISO $meteredIso has no stop of headroom; skipped +1');
  }
  await s.tester.runAsync(
    () => s.controller.setManualSensorExposure(
      shutterSpeedSeconds: meteredSeconds / _oneStopFactor,
      iso: meteredIso,
    ),
  );
  final darker = await _settledLuma(s, meter);
  r.check(
    (darker ?? double.infinity) < (manualLuma ?? 0.0) - _minStopDeltaIre,
    section,
    'manual shutter ${meteredNs}ns -> ${meteredNs ~/ _oneStopFactor}ns darkens '
    '(${_ire(manualLuma)} -> ${_ire(darker)}IRE; ${sensor.describe()})',
  );

  await s.tester.runAsync(() => s.controller.setAutoExposure(true));
  final backToAuto = await _settledLuma(s, meter);
  r.check(
    s.state.isAutoExposure &&
        autoLuma != null &&
        backToAuto != null &&
        (backToAuto - autoLuma).abs() <= _maxManualHandoverDeltaIre,
    section,
    'auto exposure restored (${_ire(autoLuma)} -> ${_ire(backToAuto)}IRE; '
    'auto $autoSensor, restored ${sensor.describe()})',
  );
}
