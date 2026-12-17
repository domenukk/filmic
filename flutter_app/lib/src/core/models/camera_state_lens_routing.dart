part of 'camera_state.dart';

/// Physical lens-stop routing, streaming camera crop factor, and hardware
/// aperture resolution extensions on [FilmicStudioState].
extension FilmicStudioStateLensRoutingX on FilmicStudioState {
  /// Device-specific lens-selector stops planned in Rust (`plan_focal_stops`) from
  /// [availablePhysicalCameras]: every physical camera at its native field of view plus a 2×
  /// crop where that doesn't collide with the next longer camera. Never a fixed focal list.
  /// Each stop's framed focal is `framedFocalMm`; `isNativeStop` tells optics from crops.
  List<LensRoute> get focalStops =>
      FilmicStudioState.focalStopsFor(availablePhysicalCameras);

  /// The stop nearest [focalMm] in zoom-ratio (log) space, [defaultFocalStop] when [focalMm]
  /// is `null`, or `null` when no stop exists.
  LensRoute? focalStopNearest(double? focalMm) {
    final stops = focalStops;
    if (stops.isEmpty) {
      return null;
    }
    if (focalMm == null || !focalMm.isFinite || focalMm <= 0.0) {
      return defaultFocalStop;
    }
    LensRoute best = stops.first;
    var bestDistance = double.infinity;
    for (final stop in stops) {
      final distance = math.log(stop.framedFocalMm / focalMm).abs();
      if (distance < bestDistance) {
        bestDistance = distance;
        best = stop;
      }
    }
    return best;
  }

  /// Native stop of [cameraId], or `null` when no stop frames it natively.
  LensRoute? nativeStopForCamera(String? cameraId) {
    if (cameraId == null) {
      return null;
    }
    for (final stop in focalStops) {
      if (stop.physicalCameraId == cameraId && stop.isNativeStop) {
        return stop;
      }
    }
    return null;
  }

  /// Stop framing the viewfinder before the user picks one: the native stop of the camera the
  /// platform opens by default, else the native stop of the highest-resolution camera (ties go
  /// to the longer focal, i.e. the main camera rather than the ultra-wide).
  LensRoute? get defaultFocalStop {
    final stops = focalStops;
    if (stops.isEmpty) {
      return null;
    }
    final platformDefault = nativeStopForCamera(hardwareCapabilities.cameraId);
    if (platformDefault != null) {
      return platformDefault;
    }
    LensRoute? best;
    for (final stop in stops) {
      if (!stop.isNativeStop) {
        continue;
      }
      if (best == null ||
          stop.effectiveMegapixels > best.effectiveMegapixels ||
          (stop.effectiveMegapixels == best.effectiveMegapixels &&
              stop.equivalentFocalMm > best.equivalentFocalMm)) {
        best = stop;
      }
    }
    return best ?? stops.first;
  }

  /// Discrete stop nearest [lensFocalMm].
  LensRoute? get activeFocalStop => focalStopNearest(lensFocalMm);

  /// Resolves the continuous or stop-matched [LensRoute] delivering [focalMm].
  LensRoute? continuousRouteFor(
    double? focalMm, {
    String? preferredCameraId,
    double? minAllowedFocalMm,
  }) =>
      resolveContinuousLensRoute(
        focalStops: focalStops,
        defaultStop: defaultFocalStop,
        focalMm: focalMm,
        preferredCameraId: preferredCameraId,
        minAllowedFocalMm: minAllowedFocalMm,
      );

  /// Camera and crop delivering [lensFocalMm] (continuous or discrete stop).
  LensRoute? get activeLensRoute => continuousRouteFor(lensFocalMm);

  /// Whether [activeLensRoute] is a digital crop rather than native optics.
  bool get isCropStopActive {
    final route = activeLensRoute;
    return route != null && !route.isNativeStop;
  }

  /// 35 mm-equivalent focal length currently framed.
  double get effectiveLensFocalMm {
    final route = activeLensRoute ??
        FilmicStudioState.focalStopsFor(
          FilmicStudioState.defaultPhysicalCameras,
        ).firstOrNull;
    return route != null ? route.framedFocalMm : (lensFocalMm ?? 0.0);
  }

  /// `true` iff the active camera module genuinely reports calibrated optical focal length (`mm`)
  /// rather than a webcam/browser/UVC placeholder (where UI shows `.7x`, `1x`, `5x` instead).
  bool get hasCalibratedFocalLength {
    if (feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      return true;
    }
    final specs = hardwareCapabilities.physicalCameras;
    if (specs.isEmpty) {
      return !hardwareCapabilities.hasCameraHardware;
    }
    final activeId = activeLensRoute?.physicalCameraId ??
        focusExposureHud.activePhysicalCameraId ??
        hardwareCapabilities.activePhysicalCameraId ??
        hardwareCapabilities.cameraId;
    for (final spec in specs) {
      if (spec.cameraId == activeId) {
        return spec.hasCalibratedFocalLength;
      }
    }
    return specs.every((spec) => spec.hasCalibratedFocalLength);
  }

  /// Hardware-reported maximum aperture of the camera behind [stop], or `null`.
  double? apertureFNumberForStop(LensRoute stop) {
    final direct = cameraApertureFNumbers[stop.physicalCameraId];
    if (direct != null && direct.isFinite && direct > 0.0) {
      return direct;
    }
    if (stop.physicalCameraId == hardwareCapabilities.cameraId ||
        stop.physicalCameraId == hardwareCapabilities.activePhysicalCameraId) {
      final capAperture = hardwareCapabilities.apertureFNumber;
      if (capAperture != null && capAperture.isFinite && capAperture > 0.0) {
        return capAperture;
      }
    }
    if (feedSourceMode == CameraFeedSourceMode.calibrationBench &&
        stop.physicalCameraId == StringConstants.defaultMainCameraId) {
      return AppConstants.defaultBenchApertureFNumber;
    }
    return null;
  }

  /// Active aperture f-number of the streaming lens/constituent or Calibration Bench (`B1`, `B6`, `B7`, `B10`).
  double? get activeLensApertureF {
    final live = liveApertureFNumber;
    if (live != null && live.isFinite && live > 0.0) {
      return live;
    }
    final activeId = focusExposureHud.activePhysicalCameraId;
    if (activeId != null) {
      final byActiveId = cameraApertureFNumbers[activeId];
      if (byActiveId != null && byActiveId.isFinite && byActiveId > 0.0) {
        return byActiveId;
      }
    }
    final route = activeLensRoute;
    if (route != null) {
      final byRoute = apertureFNumberForStop(route);
      if (byRoute != null && byRoute.isFinite && byRoute > 0.0) {
        return byRoute;
      }
    }
    final capAperture = hardwareCapabilities.apertureFNumber;
    if (capAperture != null && capAperture.isFinite && capAperture > 0.0) {
      return capAperture;
    }
    if (feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      return AppConstants.defaultBenchApertureFNumber;
    }
    return null;
  }

  /// Returns the 35mm-equivalent focal length of [cameraId] computed by Rust `route_lens`.
  double? equivalentFocalMmForCamera(String? cameraId) {
    if (cameraId == null) {
      return null;
    }
    final nativeStop = nativeStopForCamera(cameraId);
    if (nativeStop != null) {
      return nativeStop.equivalentFocalMm;
    }
    const double probeTargetFocalMm = 100000.0;
    for (final cam in availablePhysicalCameras) {
      if (cam.cameraId == cameraId) {
        return routeLens(
          targetFocalMm: probeTargetFocalMm,
          cameras: <PhysicalCamera>[cam],
        )?.equivalentFocalMm;
      }
    }
    return null;
  }

  /// The 35mm-equivalent focal length of the physical camera currently
  /// streaming into the viewfinder (`focusExposureHud.activePhysicalCameraId`),
  /// falling back to `activeLensRoute.equivalentFocalMm`.
  double get streamingCameraEquivalentFocalMm {
    final activeId = focusExposureHud.activePhysicalCameraId;
    final fromActiveCam = equivalentFocalMmForCamera(activeId);
    if (fromActiveCam != null && fromActiveCam > 0.0) {
      return fromActiveCam;
    }
    final route = activeLensRoute;
    if (route != null && route.equivalentFocalMm > 0.0) {
      return route.equivalentFocalMm;
    }
    return effectiveLensFocalMm;
  }

  /// Viewfinder crop factor relative to the currently streaming physical camera:
  /// while a hardware camera switch is in flight (`activePhysicalCameraId != activeRoute.physicalCamera`),
  /// computes the crop on the streaming sensor so the outer lens zooms IN first
  /// (when zooming in) or the inner lens zooms OUT to 1.0x (when zooming out)
  /// before the new camera's frames arrive.
  double get effectiveViewfinderCropFactor {
    final route = activeLensRoute;
    if (route == null) {
      return LayoutConstants.unscaledCropFactor;
    }
    final activeId = focusExposureHud.activePhysicalCameraId;
    if (activeId != null && activeId != route.physicalCamera) {
      final streamingEquivMm = equivalentFocalMmForCamera(activeId);
      if (streamingEquivMm != null && streamingEquivMm > 0.0) {
        return (effectiveLensFocalMm / streamingEquivMm).clamp(
          LayoutConstants.unscaledCropFactor,
          LayoutConstants.maxViewfinderCropScale,
        );
      }
    }
    return route.cropFactor;
  }

  /// 35mm-equivalent focal length of the physical sensor that produced [liveFrame]
  /// (`liveFrameCameraId` when tagged by the native HAL, else [streamingCameraEquivalentFocalMm]).
  double get displayedViewfinderSensorEquivalentFocalMm {
    if (liveFrame != null && liveFrameCameraId != null) {
      final fromDisplayed = equivalentFocalMmForCamera(liveFrameCameraId);
      if (fromDisplayed != null && fromDisplayed > 0.0) {
        return fromDisplayed;
      }
    }
    return streamingCameraEquivalentFocalMm;
  }

  /// Viewfinder crop factor relative to the physical sensor that produced [liveFrame]
  /// (`liveFrameCameraId` when tagged by the native HAL, else [effectiveViewfinderCropFactor]).
  double get displayedViewfinderCropFactor {
    final route = activeLensRoute;
    if (route == null) {
      return LayoutConstants.unscaledCropFactor;
    }
    final displayedId = (liveFrame != null && liveFrameCameraId != null)
        ? liveFrameCameraId
        : focusExposureHud.activePhysicalCameraId;
    if (displayedId != null && displayedId != route.physicalCamera) {
      final streamingEquivMm = equivalentFocalMmForCamera(displayedId);
      if (streamingEquivMm != null && streamingEquivMm > 0.0) {
        return (effectiveLensFocalMm / streamingEquivMm).clamp(
          LayoutConstants.unscaledCropFactor,
          LayoutConstants.maxViewfinderCropScale,
        );
      }
    }
    return route.cropFactor;
  }
}
