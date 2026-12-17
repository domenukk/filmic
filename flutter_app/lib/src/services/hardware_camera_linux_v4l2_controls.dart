part of 'hardware_camera_linux_v4l2.dart';

const String _v4l2CtrlAutoExposure = 'auto_exposure';
const String _v4l2CtrlAutoExposureBias = 'auto_exposure_bias';
const String _v4l2CtrlExposureAbsolute = 'exposure_time_absolute';
const String _v4l2CtrlIso = 'iso_sensitivity';
const String _v4l2CtrlAutoFocus = 'focus_automatic_continuous';
const String _v4l2CtrlFocusAbsolute = 'focus_absolute';
const String _v4l2CtrlWhiteBalanceAutomatic = 'white_balance_automatic';
const int _v4l2ExposureAuto = 3;
const int _v4l2ExposureManual = 1;
const int _v4l2AutoFocusContinuous = 1;
const int _v4l2AutoFocusOff = 0;
const int _v4l2WhiteBalanceAuto = 1;
const int _v4l2WhiteBalanceManual = 0;
const int _v4l2MinExposure100Us = 1;
const int _v4l2MaxExposure100Us = 100000;
const double _v4l2FocusAbsoluteMax = 255.0;
const double _v4l2NormalizedMin = 0.0;
const double _v4l2NormalizedMax = 1.0;
const String _v4l2SetCtrlFlag = '--set-ctrl';
const String _v4l2GetCtrlFlag = '--get-ctrl';
const int _v4l2DefaultMeteredExposureNs = 8000000;
const int _v4l2DefaultMeteredIso = IsoRange.defaultIso;
final RegExp _v4l2CtrlValuePattern = RegExp(
  r'^\s*([a-z0-9_]+)\s*:\s*(-?\d+)',
  multiLine: true,
);

/// Focus, exposure, AE/AF lock, guardrail clamping, and MethodChannel control
/// handlers for [LinuxV4l2Camera].
extension LinuxV4l2CameraControlsX on LinuxV4l2Camera {
  /// Sets V4L2 `V4L2_CID_FOCUS_ABSOLUTE` (`focus_absolute`) when manual focus or
  /// focus metering is requested (`S5`).
  Future<bool> setManualFocus(double focusDioptersOrNorm) async {
    LinuxV4l2Camera._pinnedTapPointsByDevice.remove(devicePath);
    LinuxV4l2Camera._halfPressLockedDevices.remove(devicePath);
    if (focusDioptersOrNorm < 0.0) {
      LinuxV4l2Camera._manualFocusDevices.remove(devicePath);
      return _setControls('$_v4l2CtrlAutoFocus=$_v4l2AutoFocusContinuous');
    }
    LinuxV4l2Camera._manualFocusDevices.add(devicePath);
    final normalized = (focusDioptersOrNorm <= _v4l2NormalizedMax
            ? focusDioptersOrNorm
            : (focusDioptersOrNorm / LinuxV4l2Camera._v4l2MaxDiopters))
        .clamp(_v4l2NormalizedMin, _v4l2NormalizedMax);
    final focusRange =
        LinuxV4l2Camera._probedControlsByDevice[devicePath]?.focusAbsoluteRange;
    final minAbs = focusRange?.min ?? 0;
    final maxAbs = focusRange?.max ?? _v4l2FocusAbsoluteMax.round();
    final focusAbsolute =
        (minAbs + normalized * (maxAbs - minAbs)).round().clamp(minAbs, maxAbs);
    return _setManualFocusAbsolute(focusAbsolute);
  }

  /// Enables or re-triggers V4L2 autofocus for tap-to-focus / continuous tracking (`S5`)
  /// without overwriting `V4L2_CID_FOCUS_ABSOLUTE` with 2D screen coordinates.
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    bool continuousTracking = false,
  }) async {
    assert(normX.isFinite && normY.isFinite);
    final clampedX = normX.clamp(_v4l2NormalizedMin, _v4l2NormalizedMax);
    final clampedY = normY.clamp(_v4l2NormalizedMin, _v4l2NormalizedMax);
    LinuxV4l2Camera._manualFocusDevices.remove(devicePath);
    LinuxV4l2Camera._explicitAeAfLockedDevices.remove(devicePath);
    LinuxV4l2Camera._halfPressLockedDevices.remove(devicePath);
    if (!continuousTracking) {
      LinuxV4l2Camera._pinnedTapPointsByDevice[devicePath] =
          (clampedX, clampedY);
      // Nudge V4L2 autofocus off and back to continuous so UVC webcams re-acquire AF.
      await _setControls('$_v4l2CtrlAutoFocus=$_v4l2AutoFocusOff');
    } else {
      LinuxV4l2Camera._pinnedTapPointsByDevice.remove(devicePath);
    }
    return _setControls('$_v4l2CtrlAutoFocus=$_v4l2AutoFocusContinuous');
  }

  Future<bool> _setManualFocusAbsolute(int focusAbsolute) => _setControls(
        '$_v4l2CtrlAutoFocus=$_v4l2AutoFocusOff,$_v4l2CtrlFocusAbsolute=$focusAbsolute',
      );

  /// Sets V4L2 exposure bias (`auto_exposure_bias`) (`S5`).
  Future<bool> setExposureBias(double evStops) async {
    final biasStep = (evStops * LinuxV4l2Camera._v4l2EvStopMultiplier).round();
    return _setControls('$_v4l2CtrlAutoExposureBias=$biasStep');
  }

  /// Locks or unlocks V4L2 auto-exposure and continuous autofocus (`S5`).
  Future<bool> setAeAfLock({required bool locked}) async {
    LinuxV4l2Camera._halfPressLockedDevices.remove(devicePath);
    if (locked) {
      LinuxV4l2Camera._explicitAeAfLockedDevices.add(devicePath);
    } else {
      LinuxV4l2Camera._explicitAeAfLockedDevices.remove(devicePath);
      LinuxV4l2Camera._manualFocusDevices.remove(devicePath);
      LinuxV4l2Camera._pinnedTapPointsByDevice.remove(devicePath);
    }
    final preserveManualAe =
        !locked && LinuxV4l2Camera._manualExposureDevices.contains(devicePath);
    final autoFocus = locked ? _v4l2AutoFocusOff : _v4l2AutoFocusContinuous;
    if (preserveManualAe) {
      return _setControls('$_v4l2CtrlAutoFocus=$autoFocus');
    }
    final autoExposureMode = locked ? _v4l2ExposureManual : _v4l2ExposureAuto;
    return _setControls(
      '$_v4l2CtrlAutoExposure=$autoExposureMode,$_v4l2CtrlAutoFocus=$autoFocus',
    );
  }

  /// Locks or unlocks V4L2 automatic white balance (`white_balance_automatic`)
  /// without disturbing auto-exposure or autofocus controls.
  Future<bool> setWhiteBalanceLock({required bool locked}) {
    final mode = locked ? _v4l2WhiteBalanceManual : _v4l2WhiteBalanceAuto;
    return _setControls('$_v4l2CtrlWhiteBalanceAutomatic=$mode');
  }

  /// Locks V4L2 exposure and autofocus during shutter half-press (`S6`) when not
  /// already in manual or user-locked AE/AF mode.
  Future<bool> prepareShutterHalfPress() async {
    if (LinuxV4l2Camera._explicitAeAfLockedDevices.contains(devicePath)) {
      return true;
    }
    final lockAe =
        !LinuxV4l2Camera._manualExposureDevices.contains(devicePath) &&
            !LinuxV4l2Camera._clampedDevices.contains(devicePath);
    final lockAf = !LinuxV4l2Camera._manualFocusDevices.contains(devicePath);
    if (!lockAe && !lockAf) {
      return true;
    }
    LinuxV4l2Camera._halfPressLockedDevices.add(devicePath);
    final specs = <String>[
      if (lockAe) '$_v4l2CtrlAutoExposure=$_v4l2ExposureManual',
      if (lockAf) '$_v4l2CtrlAutoFocus=$_v4l2AutoFocusOff',
    ];
    return _setControls(specs.join(','));
  }

  /// Restores continuous V4L2 autofocus and auto-exposure after a still capture
  /// unless the user explicitly locked AE/AF, pinned a tap focus point, or is in manual mode.
  Future<void> restorePostCaptureAeAfIfNeeded() async {
    final wasHalfPress =
        LinuxV4l2Camera._halfPressLockedDevices.remove(devicePath);
    if (LinuxV4l2Camera._explicitAeAfLockedDevices.contains(devicePath)) {
      return;
    }
    final restoreAe =
        !LinuxV4l2Camera._manualExposureDevices.contains(devicePath) &&
            !LinuxV4l2Camera._clampedDevices.contains(devicePath);
    final restoreAf =
        !LinuxV4l2Camera._manualFocusDevices.contains(devicePath) &&
            !LinuxV4l2Camera._pinnedTapPointsByDevice.containsKey(devicePath);
    if (!wasHalfPress && !restoreAe && !restoreAf) {
      return;
    }
    final specs = <String>[
      if (restoreAe) '$_v4l2CtrlAutoExposure=$_v4l2ExposureAuto',
      if (restoreAf) '$_v4l2CtrlAutoFocus=$_v4l2AutoFocusContinuous',
    ];
    if (specs.isNotEmpty) {
      await _setControls(specs.join(','));
    }
  }

  /// Sets manual exposure time (`exposure_time_absolute` in 100µs units) and ISO
  /// (`iso_sensitivity`), clamped to hardware and active guardrail bounds (`S5`, `S31.2`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    LinuxV4l2Camera._halfPressLockedDevices.remove(devicePath);
    if (exposureTimeNs <= 0 || iso <= 0) {
      LinuxV4l2Camera._manualExposureDevices.remove(devicePath);
      return _setControls('$_v4l2CtrlAutoExposure=$_v4l2ExposureAuto');
    }
    LinuxV4l2Camera._manualExposureDevices.add(devicePath);
    final bounds = activeAutoExposureBounds;
    final exposure100Us =
        (exposureTimeNs ~/ LinuxV4l2Camera._nanosPerHundredMicros).clamp(
      bounds.effectiveMinExposure100Us,
      bounds.effectiveMaxExposure100Us,
    );
    final clampedIso = iso.clamp(
      bounds.effectiveMinIso,
      bounds.effectiveMaxIso,
    );
    return _setControls(
      '$_v4l2CtrlAutoExposure=$_v4l2ExposureManual,$_v4l2CtrlExposureAbsolute=$exposure100Us,$_v4l2CtrlIso=$clampedIso',
    );
  }

  /// Stores active auto-exposure guardrail bounds (`Min/Max Shutter`, `1/f`, `Min/Max ISO`)
  /// and clamps `V4L2_CID_EXPOSURE_ABSOLUTE` / `V4L2_CID_ISO_SENSITIVITY` (`S31.2`).
  Future<bool> setAutoExposureLimits({
    required int minExposureTimeNs,
    required int maxExposureTimeNs,
    required int minIso,
    required int maxIso,
    double slowestShutterSeconds = 0.0,
    double fastestShutterSeconds = 0.0,
    bool enforceReciprocalShutter = false,
    double reciprocalSafetyFactor = 1.0,
    double effectiveFocalLengthMm = 0.0,
  }) =>
      setAutoExposureBounds(
        V4l2AutoExposureBounds.fromChannelArguments(
          encodeAutoExposureLimits(
            minExposureTimeNs: minExposureTimeNs,
            maxExposureTimeNs: maxExposureTimeNs,
            minIso: minIso,
            maxIso: maxIso,
            slowestShutterSeconds: slowestShutterSeconds,
            fastestShutterSeconds: fastestShutterSeconds,
            enforceReciprocalShutter: enforceReciprocalShutter,
            reciprocalSafetyFactor: reciprocalSafetyFactor,
            effectiveFocalLengthMm: effectiveFocalLengthMm,
          ),
        ),
      );

  /// Applies [bounds] for [devicePath], enforcing or releasing V4L2 exposure clamping (`S31.2`).
  Future<bool> setAutoExposureBounds(V4l2AutoExposureBounds bounds) async {
    if (!bounds.isActive) {
      LinuxV4l2Camera._activeBoundsByDevice.remove(devicePath);
      final wasClamped = LinuxV4l2Camera._clampedDevices.remove(devicePath);
      return wasClamped
          ? _setControls('$_v4l2CtrlAutoExposure=$_v4l2ExposureAuto')
          : true;
    }
    LinuxV4l2Camera._activeBoundsByDevice[devicePath] = bounds;
    return _reconcileBoundedExposureWithDriver(bounds);
  }

  Future<bool> _reconcileBoundedExposureWithDriver(
    V4l2AutoExposureBounds bounds,
  ) async {
    final queried = await _queryRawExposureControls();
    final meteredNs = queried?.$1 ?? _v4l2DefaultMeteredExposureNs;
    final meteredIso = queried?.$2 ?? _v4l2DefaultMeteredIso;
    final wasClamped = LinuxV4l2Camera._clampedDevices.contains(devicePath);
    if (wasClamped &&
        queried != null &&
        bounds.evaluateClampedAeRelease(
          meteredExposureTimeNs: meteredNs,
          meteredIso: meteredIso,
        )) {
      LinuxV4l2Camera._clampedDevices.remove(devicePath);
      return _setControls('$_v4l2CtrlAutoExposure=$_v4l2ExposureAuto');
    }
    final status = bounds.enforceBoundedExposure(
      meteredExposureTimeNs: meteredNs,
      meteredIso: meteredIso,
    );
    if (!status.isClamped && !wasClamped) {
      return true;
    }
    LinuxV4l2Camera._clampedDevices.add(devicePath);
    return _setControls(
      '$_v4l2CtrlAutoExposure=$_v4l2ExposureManual,$_v4l2CtrlExposureAbsolute=${status.exposure100Us},$_v4l2CtrlIso=${status.iso}',
    );
  }

  Future<(int, int)?> _queryRawExposureControls() async {
    try {
      final result = await _runV4l2Ctl(
        '$_v4l2GetCtrlFlag=$_v4l2CtrlExposureAbsolute,$_v4l2CtrlIso',
      );
      if (result.exitCode != LinuxV4l2Camera._exitCodeSuccess) {
        return null;
      }
      int? exp100Us;
      int? isoVal;
      for (final match
          in _v4l2CtrlValuePattern.allMatches(result.stdout.toString())) {
        final name = match.group(1);
        final parsed = int.tryParse(match.group(2) ?? '');
        if (parsed == null) {
          continue;
        }
        if (name == _v4l2CtrlExposureAbsolute) {
          exp100Us = parsed.clamp(_v4l2MinExposure100Us, _v4l2MaxExposure100Us);
        } else if (name == _v4l2CtrlIso) {
          isoVal = parsed.clamp(
            V4l2AutoExposureBounds.v4l2MinIso,
            V4l2AutoExposureBounds.v4l2MaxIso,
          );
        }
      }
      if (exp100Us == null && isoVal == null) {
        return null;
      }
      return (
        (exp100Us ??
                (_v4l2DefaultMeteredExposureNs ~/
                    LinuxV4l2Camera._nanosPerHundredMicros)) *
            LinuxV4l2Camera._nanosPerHundredMicros,
        isoVal ?? _v4l2DefaultMeteredIso,
      );
    } on Object catch (err, st) {
      debugPrint(
        'LinuxV4l2Camera: _queryRawExposureControls error: $err\n$st',
      );
      return null;
    }
  }

  Future<bool> _setControls(String controlSpec) async {
    try {
      final result = await _runV4l2Ctl('$_v4l2SetCtrlFlag=$controlSpec');
      if (result.exitCode != LinuxV4l2Camera._exitCodeSuccess) {
        debugPrint(
          'LinuxV4l2Camera: _setControls "$controlSpec" failed (${result.exitCode}): ${result.stderr}',
        );
      }
      return result.exitCode == LinuxV4l2Camera._exitCodeSuccess;
    } on Object catch (err, st) {
      debugPrint(
          'LinuxV4l2Camera: _setControls "$controlSpec" error: $err\n$st');
      return false;
    }
  }
}
