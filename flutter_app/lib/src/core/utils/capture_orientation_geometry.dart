import 'dart:math' as math;

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, kIsWeb;
import 'package:flutter/widgets.dart' show Size;

import '../constants/layout_constants.dart';
import '../models/camera_enums.dart' show CaptureOrientationUiX;
import '../../rust/capture/orientation.dart' show CaptureOrientation;
import '../../services/hardware_camera_models.dart'
    show CameraLensFacing, SensorMountOrientation;

const int _quarterTurnDegrees = 90;
const int _halfQuarterTurnDegrees = 45;
const int _halfTurnDegrees = 180;
const int _threeQuarterTurnDegrees = 270;
const int _fullCircleDegrees = 360;
const int _quarterTurnsPerRevolution = 4;

/// Normalizes an arbitrary display rotation in degrees (CCW, matching Android
/// `Surface.ROTATION_* * 90` and iOS `UIInterfaceOrientation`) to one of
/// `0`, `90`, `180`, or `270`.
int normalizeDisplayRotationDegrees(int? degrees) {
  if (degrees == null) {
    return 0;
  }
  final mod =
      ((degrees % _fullCircleDegrees) + _fullCircleDegrees) %
      _fullCircleDegrees;
  final quarter =
      ((mod + _halfQuarterTurnDegrees) ~/ _quarterTurnDegrees) %
      _quarterTurnsPerRevolution;
  return quarter * _quarterTurnDegrees;
}

/// Resolves the canonical viewfinder UI counter-rotation turns for icons,
/// focal-stop pills, badges, toasts, banners, and EV swipe axes.
///
/// - **Android locked camera chassis** (both compact phones `< 600 dp` locked
///   to `SCREEN_ORIENTATION_PORTRAIT` and unfolded foldables/tablets `>= 600 dp`
///   locked to `SCREEN_ORIENTATION_NOSENSOR`, with `!hasFoldableSplit` and
///   `displayRotationDegrees == 0`): returns
///   [CaptureOrientationUiX.counterRotationTurns] so only on-screen HUD icons
///   and controls smoothly counter-rotate while the camera window stays fixed.
/// - **iOS portrait-locked compact phone chassis**
///   (`shortestSide < 600 dp && height >= width && displayRotationDegrees == 0`):
///   returns [CaptureOrientationUiX.counterRotationTurns], preserving
///   portrait-locked icon rotation while keeping [captureOrientation] untouched
///   for EXIF/TIFF/video metadata.
/// - **OS-rotating / split / desktop / web chassis**
///   (Book/Tabletop foldable split, iPad `shortestSide >= 600 dp`, landscape
///   iOS window `width > height`, desktop/web, or `displayRotationDegrees != 0`):
///   strictly returns `0.0` so adjacent viewfinder controls never disagree.
double resolveViewfinderUiCounterRotationTurns({
  required CaptureOrientation captureOrientation,
  required int displayRotationDegrees,
  required Size viewportSize,
  bool hasFoldableSplit = false,
  TargetPlatform? platform,
  bool isWeb = kIsWeb,
}) {
  final effectivePlatform = platform ?? defaultTargetPlatform;
  final isMobile =
      !isWeb &&
      (effectivePlatform == TargetPlatform.android ||
          effectivePlatform == TargetPlatform.iOS);
  if (!isMobile || hasFoldableSplit) {
    return 0.0;
  }
  if (normalizeDisplayRotationDegrees(displayRotationDegrees) != 0) {
    return 0.0;
  }
  if (!viewportSize.width.isFinite ||
      !viewportSize.height.isFinite ||
      viewportSize.width <= 0.0 ||
      viewportSize.height <= 0.0) {
    return 0.0;
  }
  if (effectivePlatform == TargetPlatform.android) {
    return captureOrientation.counterRotationTurns;
  }
  final shortestSideDp = math.min(viewportSize.width, viewportSize.height);
  if (shortestSideDp >= LayoutConstants.tabletViewportBreakpoint) {
    return 0.0;
  }
  if (viewportSize.width > viewportSize.height) {
    return 0.0;
  }
  return captureOrientation.counterRotationTurns;
}

/// Computes the exact residual world-to-window counter-rotation turns for the
/// electronic horizon and 2D plumb spirit level from physical gravity
/// [captureOrientation] (CW degrees) and OS [displayRotationDegrees] (CCW
/// degrees), preventing double-rotation on `90°`/`180°`/`270°` rotated or
/// unfolded windows.
double resolveResidualHorizonTurns({
  required CaptureOrientation captureOrientation,
  required int displayRotationDegrees,
  Size? viewportSize,
}) {
  final displayDeg = normalizeDisplayRotationDegrees(displayRotationDegrees);
  final windowCwDeg = (_fullCircleDegrees - displayDeg) % _fullCircleDegrees;
  final captureCwDeg = captureOrientation.degrees;
  final residualCwDeg =
      ((captureCwDeg - windowCwDeg) % _fullCircleDegrees + _fullCircleDegrees) %
      _fullCircleDegrees;
  if (displayDeg == 0 &&
      viewportSize != null &&
      viewportSize.width.isFinite &&
      viewportSize.height.isFinite &&
      viewportSize.width > viewportSize.height &&
      (residualCwDeg == _quarterTurnDegrees ||
          residualCwDeg == _threeQuarterTurnDegrees)) {
    return 0.0;
  }
  return switch (residualCwDeg) {
    _quarterTurnDegrees => -LayoutConstants.counterRotationQuarterTurn,
    _halfTurnDegrees => LayoutConstants.counterRotationHalfTurn,
    _threeQuarterTurnDegrees => LayoutConstants.counterRotationQuarterTurn,
    _ => 0.0,
  };
}

/// Resolves whether an upright captured frame or video clip is portrait
/// (`height > width`).
///
/// Prefers the live viewfinder frame dimensions ([liveFrameWidth] /
/// [liveFrameHeight]) captured right before the shutter or record trigger.
/// That frame is upright for the window, not for gravity: when the device is
/// held a quarter turn away from the window orientation ([captureOrientation]
/// versus [displayRotationDegrees], e.g. a portrait-locked phone held
/// sideways), the saved capture has the opposite aspect and the result is
/// flipped. External cameras never rotate with the device.
///
/// Falls back to physical sensor mount geometry ([sensorOrientation],
/// [lensFacing], [captureOrientation], and optional native
/// [sensorWidth]/[sensorHeight]) only when no valid live frame dimensions are
/// available.
bool expectUprightCaptureIsPortrait({
  int? liveFrameWidth,
  int? liveFrameHeight,
  required SensorMountOrientation sensorOrientation,
  required CameraLensFacing lensFacing,
  required CaptureOrientation captureOrientation,
  int displayRotationDegrees = 0,
  int sensorWidth = 0,
  int sensorHeight = 0,
}) {
  if (liveFrameWidth != null &&
      liveFrameHeight != null &&
      liveFrameWidth > 0 &&
      liveFrameHeight > 0) {
    final liveIsPortrait = liveFrameHeight > liveFrameWidth;
    if (lensFacing == CameraLensFacing.external) {
      return liveIsPortrait;
    }
    final displayDeg = normalizeDisplayRotationDegrees(displayRotationDegrees);
    final windowCwDeg = (_fullCircleDegrees - displayDeg) % _fullCircleDegrees;
    final residualCwDeg =
        ((captureOrientation.degrees - windowCwDeg) % _fullCircleDegrees +
            _fullCircleDegrees) %
        _fullCircleDegrees;
    final swapsAxes =
        residualCwDeg == _quarterTurnDegrees ||
        residualCwDeg == _threeQuarterTurnDegrees;
    return swapsAxes ? !liveIsPortrait : liveIsPortrait;
  }
  final sensorTurns =
      (sensorOrientation.degrees ~/ _quarterTurnDegrees) %
      _quarterTurnsPerRevolution;
  final deviceTurns = switch (captureOrientation) {
    CaptureOrientation.deg0 => 0,
    CaptureOrientation.deg90 => 1,
    CaptureOrientation.deg180 => 2,
    CaptureOrientation.deg270 => 3,
  };
  final totalTurns = switch (lensFacing) {
    CameraLensFacing.back =>
      (sensorTurns + deviceTurns) % _quarterTurnsPerRevolution,
    CameraLensFacing.front =>
      (sensorTurns + _quarterTurnsPerRevolution - deviceTurns) %
          _quarterTurnsPerRevolution,
    CameraLensFacing.external => sensorTurns,
  };
  final swapsAxes = totalTurns.isOdd;
  final nativeSensorIsPortrait =
      sensorWidth > 0 && sensorHeight > 0 && sensorHeight > sensorWidth;
  return nativeSensorIsPortrait ? !swapsAxes : swapsAxes;
}
