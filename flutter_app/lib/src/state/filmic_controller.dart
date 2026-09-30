import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/layout_constants.dart';
import '../core/constants/string_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../core/models/recipe_extensions.dart';
import '../rust/api.dart' hide GravitySource, GravityVector, TiffOrientation;
import '../rust/capture/orientation.dart' as rust_orientation;
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import '../services/capture_roll_blobs.dart';
import '../services/capture_roll_index.dart';
import '../services/capture_roll_store.dart';
import '../services/cross_platform_camera_service.dart';
import '../services/filmic_bridge_service.dart';
import '../services/filmic_recipe_io_service.dart';
import '../services/haptic_service.dart';
import '../services/native_share_service.dart';
import '../services/storage_locations.dart';
import '../services/system_photo_library_io.dart'
    if (dart.library.js_interop) '../services/system_photo_library_web.dart';

part 'filmic_controller_focus_exposure.dart';
part 'filmic_controller_io.dart';
part 'filmic_controller_live.dart';
part 'filmic_controller_optics.dart';
part 'filmic_controller_roll.dart';
part 'filmic_controller_roll_mode.dart';
part 'filmic_controller_video.dart';

/// Provider for the underlying Rust FFI bridge service.
final filmicBridgeServiceProvider = Provider<FilmicBridgeService>(
  (ref) => const FilmicBridgeService(),
);

/// Provider for the cross-platform `.filmic` recipe & capture bundle I/O service.
final filmicRecipeIoServiceProvider = Provider<FilmicRecipeIoService>(
  (ref) => FilmicRecipeIoService(
    locations: ref.watch(storageLocationsProvider),
  ),
);

/// Provider for the cross-platform camera / Web `getUserMedia` service.
final crossPlatformCameraServiceProvider = Provider<CrossPlatformCameraService>(
  (ref) => CrossPlatformCameraService(),
);

/// Global Riverpod provider for the Filmic Camera & Darkroom Studio state.
final filmicStudioControllerProvider =
    NotifierProvider<FilmicStudioController, FilmicStudioState>(
  FilmicStudioController.new,
);

/// Central state controller for the Filmic Rangefinder & RAW Darkroom UI.
///
/// Delegates all recipe defaults, sanitization, `.filmic` serialization,
/// 3D LUT parsing, tone curve math, AWB calculation, scope generation,
/// and RAW/DNG/Burst development to Rust.
///
/// Boots into the live device camera ([CameraFeedSourceMode.webOrDeviceCamera]).
/// The Calibration Bench is only entered through [selectFeedSourceMode].
class FilmicStudioController extends Notifier<FilmicStudioState> {
  late FilmicBridgeService _bridge;
  late FilmicRecipeIoService _recipeIo;
  late CrossPlatformCameraService _cameraService;
  late CaptureRollStore _rollStore;
  int _captureCounter = 1;

  /// Identity of the current `build()` session; cleared on dispose so async
  /// camera work that finishes late never writes into a disposed notifier.
  Object? _session;

  /// Incremented per camera connect attempt so a stale attempt's result is
  /// ignored when a newer Retry / mode switch has started.
  int _connectAttempt = 0;

  /// Subscription to the live camera's preview frames while streaming.
  StreamSubscription<CapturedRgbCameraFrame>? _previewSubscription;

  /// Subscription to the device gravity stream for S4 orientation & horizon roll.
  StreamSubscription<GravityVector>? _gravitySubscription;

  @override
  FilmicStudioState build() {
    _bridge = ref.watch(filmicBridgeServiceProvider);
    _recipeIo = ref.watch(filmicRecipeIoServiceProvider);
    _cameraService = ref.watch(crossPlatformCameraServiceProvider);
    _rollStore = ref.watch(captureRollStoreProvider);
    final session = Object();
    _session = session;
    ref.onDispose(() {
      if (identical(_session, session)) {
        _session = null;
        _stopPreviewSubscription();
        _cameraService.disableLiveCamera();
      }
    });

    final engineInfo = _bridge.queryEngineInfo();
    final catalog = _bridge.loadFilmStockCatalog();
    var initialStockId = FilmStockId.kodachrome64;
    var initialPreset = _bridge.presetForStock(initialStockId);
    var sanitizedRecipe = _bridge.syncActiveRecipe(initialPreset.recipe);
    var toneCurves = _bridge.evaluateToneCurves(sanitizedRecipe);

    var savedFilmicRecipes = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
    String? initialSavedPath;
    if (savedFilmicRecipes.isEmpty) {
      try {
        initialSavedPath = _recipeIo.saveRecipeToFilmicFile(
          recipe: sanitizedRecipe,
          serializedFilmicJson: _bridge.toJson(sanitizedRecipe),
        );
        final cinePreset = _bridge.presetForStock(FilmStockId.cinestill800T);
        _recipeIo.saveRecipeToFilmicFile(
          recipe: cinePreset.recipe,
          serializedFilmicJson: _bridge.toJson(cinePreset.recipe),
        );
        savedFilmicRecipes = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: initial .filmic seed skipped (sandbox/read-only): $err',
        );
      }
    } else {
      initialSavedPath = savedFilmicRecipes.first.filePath;
    }

    var restoredFrames = const <CapturedFrameRecord>[];
    var damagedEntries = const <DamagedRollEntry>[];
    var initialRollRestore = const RollRestoring() as RollRestoreStatus;
    var initialFilmRollSession = const FilmRollSession.unloaded();
    var restoredSynchronously = false;
    unawaited(
      _rollStore.load().then(
        (restoredRoll) {
          if (!identical(_session, session)) {
            return;
          }
          _captureCounter = restoredRoll.nextFrameNumber;
          if (!restoredSynchronously) {
            restoredFrames = restoredRoll.frames;
            damagedEntries = restoredRoll.damaged;
            initialRollRestore = const RollRestored();
            initialFilmRollSession = restoredRoll.filmRollSession;
            if (initialFilmRollSession.isStockLocked) {
              initialStockId = initialFilmRollSession.lockedStockId;
              initialPreset = _bridge.presetForStock(initialStockId);
              sanitizedRecipe = _bridge.syncActiveRecipe(initialPreset.recipe);
              toneCurves = _bridge.evaluateToneCurves(sanitizedRecipe);
            }
          } else {
            final restoredSession = restoredRoll.filmRollSession;
            final lockedId = restoredSession.isStockLocked
                ? restoredSession.lockedStockId
                : _currentState.activeStockId;
            _setState(
              _currentState.copyWith(
                activeStockId: lockedId,
                capturedRoll: restoredRoll.frames,
                damagedRollEntries: restoredRoll.damaged,
                rollRestore: const RollRestored(),
                filmRollSession: restoredSession,
                inspectedDngMetadata: restoredRoll.frames.isNotEmpty
                    ? restoredRoll.frames.first.rawMetadata
                    : null,
                clearInspectedDngMetadata: restoredRoll.frames.isEmpty ||
                    restoredRoll.frames.first.rawMetadata == null,
              ),
            );
          }
        },
        onError: (Object err, StackTrace stack) {
          if (!identical(_session, session)) {
            return;
          }
          final failed = RollRestoreFailed(reason: err.toString());
          if (!restoredSynchronously) {
            initialRollRestore = failed;
          } else {
            _setState(_currentState.copyWith(rollRestore: failed));
          }
        },
      ),
    );
    restoredSynchronously = true;

    Future<void>.microtask(() => _connectLiveCameraOnBoot(session));

    return FilmicStudioState(
      engineInfo: engineInfo,
      filmStockCatalog: catalog,
      activeStockId: initialStockId,
      activeRecipe: sanitizedRecipe,
      toneCurveSamples: toneCurves,
      activeWorkspace: WorkspaceTab.viewfinder,
      activeFilmLabSection: FilmLabSection.filmStocks,
      activeDial: ManualDialParameter.shutterSpeed,
      captureMode: CaptureMode.photo,
      gridMode: ViewfinderGridMode.ruleOfThirds,
      lensPreset: FocalLensPreset.reportage35mm,
      scopeDisplayMode: ScopeDisplayMode.dualScopes,
      feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
      liveCameraStatus: const LiveCameraConnecting(),
      scenePreset: SyntheticScenePreset.colorCheckerStudio,
      awbAlgorithm: AwbAlgorithm.weightedGrayWorld,
      shutterSpeedS: AppConstants.defaultShutterSpeedS,
      focusDistanceM: AppConstants.defaultFocusDistanceM,
      isAutoFocus: true,
      useBayerRawPipeline: true,
      splitCompareEnabled: false,
      splitCompareRatio: AppConstants.defaultSplitCompareRatio,
      captureStatus: const CaptureStatusIdle(),
      capturedRoll: restoredFrames,
      damagedRollEntries: damagedEntries,
      rollRestore: initialRollRestore,
      filmRollSession: initialFilmRollSession,
      selectedCaptureIndex: 0,
      simulationTimeSec: 0.0,
      savedFilmicRecipes: savedFilmicRecipes,
      lastSavedFilmicPath: initialSavedPath,
      lastExportedDeepLink: _bridge.encodeDeepLink(sanitizedRecipe),
      inspectedDngMetadata: restoredFrames.isNotEmpty
          ? restoredFrames.first.rawMetadata
          : null,
    );
  }

  /// Switches the active top-level workspace tab.
  void selectWorkspace(WorkspaceTab tab) {
    state = state.copyWith(activeWorkspace: tab);
  }

  /// Switches the active section in the Film Lab workspace.
  void selectFilmLabSection(FilmLabSection section) {
    state = state.copyWith(activeFilmLabSection: section);
  }

  /// Selects which physical manual dial is focused on the rotary wheel.
  void selectManualDial(ManualDialParameter dial) {
    state = state.copyWith(activeDial: dial);
  }

  /// Selects the shutter capture / drive mode.
  void selectCaptureMode(CaptureMode mode) {
    setCaptureMode(mode);
  }

  /// Cycles the optical viewfinder framing grid overlay.
  void cycleGridMode() {
    const modes = ViewfinderGridMode.values;
    final nextIndex = (state.gridMode.index + 1) % modes.length;
    state = state.copyWith(gridMode: modes[nextIndex]);
  }

  /// Sets a specific viewfinder grid overlay mode.
  void selectGridMode(ViewfinderGridMode mode) {
    state = state.copyWith(gridMode: mode);
  }

  /// Selects a prime lens focal length preset on the rangefinder turret (`S3`).
  void selectLensPreset(FocalLensPreset lens) {
    unawaited(selectLensPresetWithRouting(lens));
  }

  /// Selects the scope HUD display mode (`DUAL`, `HIST`, `WAVE`, `MINI`).
  void selectScopeDisplayMode(ScopeDisplayMode mode) {
    state = state.copyWith(scopeDisplayMode: mode);
  }

  /// Selects the synthetic optical test scene and refreshes the viewfinder.
  void selectScenePreset(SyntheticScenePreset scene) {
    state = state.copyWith(scenePreset: scene);
    _refreshViewfinder();
  }

  /// Selects the Auto White Balance algorithm and re-evaluates AWB from the live frame.
  void selectAwbAlgorithm(AwbAlgorithm algorithm) {
    state = state.copyWith(awbAlgorithm: algorithm);
    if (state.activeRecipe.smartAwb) {
      triggerOneShotAwbCalibration();
    } else {
      _refreshViewfinder();
    }
  }

  /// Toggles between Live Camera and Calibration Bench.
  Future<void> toggleFeedSourceMode() async {
    final nextMode =
        state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
            ? CameraFeedSourceMode.calibrationBench
            : CameraFeedSourceMode.webOrDeviceCamera;
    await selectFeedSourceMode(nextMode);
  }

  /// Loads a canonical [FilmStockId] preset from Rust, preserving current exposure settings.
  ///
  /// When an S10 film roll is active (`state.filmRollSession.isStockLocked`),
  /// switching to a different stock is a no-op because the stock is locked for the roll.
  void selectFilmStock(FilmStockId stockId) {
    if (state.filmRollSession.isStockLocked &&
        stockId != state.filmRollSession.lockedStockId) {
      return;
    }
    if (state.customLutSummary != null) {
      try {
        _bridge.parseCustomCubeLut('');
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: clearing custom LUT on stock switch failed: $err',
        );
      }
    }
    final preset = _bridge.presetForStock(stockId);
    final mergedRecipe = preset.recipe.copyWith(
      iso: state.activeRecipe.iso,
      falseColorEnabled: state.activeRecipe.falseColorEnabled,
      zebraStripesEnabled: state.activeRecipe.zebraStripesEnabled,
      peakingSensitivity: state.activeRecipe.peakingSensitivity,
      peakingColor: state.activeRecipe.peakingColor,
    );
    final sanitized = _bridge.syncActiveRecipe(mergedRecipe);
    final toneCurves = _bridge.evaluateToneCurves(sanitized);
    state = state.copyWith(
      activeStockId: stockId,
      activeRecipe: sanitized,
      toneCurveSamples: toneCurves,
      clearCustomLutSummary: true,
      lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
    );
    _refreshViewfinder();
  }

  /// Updates the active [FilmRecipe], sanitizes it in Rust, recomputes tone curves, and re-grades.
  void updateRecipe(FilmRecipe updated) {
    final sanitized = _bridge.syncActiveRecipe(updated);
    final toneCurves = _bridge.evaluateToneCurves(sanitized);
    state = state.copyWith(
      activeRecipe: sanitized,
      toneCurveSamples: toneCurves,
      lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
    );
    _refreshViewfinder();
  }

  /// Resets the active recipe to the canonical parameters of the currently selected [FilmStockId].
  void resetRecipeToActiveStockDefault() {
    selectFilmStock(state.activeStockId);
  }

  /// Sets the manual shutter speed in seconds and drives the hardware sensor (`S5`).
  void setShutterSpeed(double seconds) {
    unawaited(setManualSensorExposure(shutterSpeedSeconds: seconds));
  }

  /// Sets the manual ISO sensitivity stop and drives the hardware sensor (`S5`).
  void setIso(int isoValue) {
    unawaited(setManualSensorExposure(iso: isoValue));
  }

  /// Sets the exposure compensation in EV (`[-4.0, +4.0]`).
  void setExposureCompensation(double ev) {
    final clamped = ev.clamp(
      AppConstants.minExposureCompEv,
      AppConstants.maxExposureCompEv,
    );
    state = state.copyWith(
      focusExposureHud: state.focusExposureHud.copyWith(
        exposureBiasEv: clamped.clamp(minHudExposureBiasEv, maxHudExposureBiasEv),
      ),
    );
    updateRecipe(state.activeRecipe.copyWith(exposureCompensation: clamped));
    unawaited(_cameraService.setExposureBias(clamped));
  }

  /// Sets the manual white balance color temperature in Kelvin (`[2000, 12000]`).
  void setWhiteBalanceTemperature(double kelvin) {
    final clamped = kelvin.clamp(
      AppConstants.minTemperatureK,
      AppConstants.maxTemperatureK,
    );
    updateRecipe(
      state.activeRecipe.copyWith(
        temperature: clamped,
        smartAwb: false,
      ),
    );
  }

  /// Sets the manual green/magenta tint offset (`[-100, +100]`).
  void setWhiteBalanceTint(double tint) {
    final clamped = tint.clamp(AppConstants.minTint, AppConstants.maxTint);
    updateRecipe(
      state.activeRecipe.copyWith(
        tint: clamped,
        smartAwb: false,
      ),
    );
  }

  /// Calibrates White Balance from the current viewfinder frame's Rust AWB telemetry.
  void triggerOneShotAwbCalibration() {
    final frame = state.liveFrame;
    if (frame == null) {
      state = state.copyWith(
        captureStatus: const CaptureStatusFailed(
          errorMessage: StringConstants.noLiveFrameForAwb,
        ),
      );
      return;
    }
    final scopes = frame.scopes;
    updateRecipe(
      state.activeRecipe.copyWith(
        temperature: scopes.estimatedTemperatureK,
        tint: scopes.estimatedTint,
        smartAwb: true,
      ),
    );
  }

  /// Sets the manual focus distance in meters (`[0.3, 10.0]`) and activates the S5 focus loupe & DoF zone.
  void setFocusDistance(double meters) {
    final clamped = meters.clamp(
      AppConstants.minFocusDistanceM,
      AppConstants.maxFocusDistanceM,
    );
    state = state.copyWith(focusDistanceM: clamped, isAutoFocus: false);
    unawaited(setManualFocusWithLoupe(clamped));
  }

  /// Restores continuous autofocus and autoexposure tracking on hardware camera.
  void setAutoFocus() {
    state = state.copyWith(isAutoFocus: true);
    unawaited(_cameraService.setAutoFocus());
    unawaited(_cameraService.setAeAfLock(locked: false));
    _refreshViewfinder();
  }

  /// Sets point-of-interest focus and exposure coordinates from a viewfinder tap (`[0.0, 1.0]`).
  void setFocusPoint(double x, double y) {
    state = state.copyWith(isAutoFocus: true);
    unawaited(tapFocusAndMeterAt(Offset(x, y), viewportSize: const Size(640, 480)));
  }

  /// Sets the silver-halide film grain strength (`[0.0, 1.0]`).
  void setGrainAmount(double amount) {
    final clamped = amount.clamp(0.0, 1.0);
    updateRecipe(state.activeRecipe.copyWith(grainAmount: clamped));
  }

  /// Sets the film grain crystal clump size / roughness (`[0.0, 2.0]`).
  void setGrainRoughness(double roughness) {
    final clamped = roughness.clamp(0.0, 2.0);
    updateRecipe(state.activeRecipe.copyWith(grainRoughness: clamped));
  }

  /// Sets the highlight halation bloom strength (`[0.0, 1.0]`).
  void setHalationAmount(double amount) {
    final clamped = amount.clamp(0.0, 1.0);
    updateRecipe(state.activeRecipe.copyWith(halationAmount: clamped));
  }

  /// Sets the master tone contrast (`[0.2, 2.5]`).
  void setContrast(double contrast) {
    final clamped = contrast.clamp(
      AppConstants.minContrast,
      AppConstants.maxContrast,
    );
    updateRecipe(state.activeRecipe.copyWith(contrast: clamped));
  }

  /// Sets the master color saturation (`[0.0, 2.5]`).
  void setSaturation(double saturation) {
    final clamped = saturation.clamp(
      AppConstants.minSaturation,
      AppConstants.maxSaturation,
    );
    updateRecipe(state.activeRecipe.copyWith(saturation: clamped));
  }

  /// Sets the optical corner vignette amount (`[0.0, 1.0]`).
  void setVignetteAmount(double amount) {
    final clamped = amount.clamp(0.0, 1.0);
    updateRecipe(state.activeRecipe.copyWith(vignetteAmount: clamped));
  }

  /// Steps the currently focused [ManualDialParameter] by `deltaSteps` detents.
  void stepActiveManualDial(int deltaSteps) {
    if (deltaSteps == 0) {
      return;
    }
    unawaited(
      FilmicHapticService.instance.trigger(
        state.activeDial == ManualDialParameter.exposureComp
            ? HapticPattern.evThird
            : HapticPattern.dialDetent,
      ),
    );
    switch (state.activeDial) {
      case ManualDialParameter.shutterSpeed:
        const stops = AppConstants.standardShutterSeconds;
        var closestIdx = 0;
        var bestDiff = double.infinity;
        for (var i = 0; i < stops.length; i++) {
          final diff = (stops[i] - state.shutterSpeedS).abs();
          if (diff < bestDiff) {
            bestDiff = diff;
            closestIdx = i;
          }
        }
        final nextIdx = (closestIdx + deltaSteps).clamp(0, stops.length - 1);
        setShutterSpeed(stops[nextIdx]);
      case ManualDialParameter.isoSensitivity:
        const stops = AppConstants.standardIsoStops;
        var closestIdx = 0;
        var bestDiff = 999999;
        for (var i = 0; i < stops.length; i++) {
          final diff = (stops[i] - state.activeRecipe.iso).abs();
          if (diff < bestDiff) {
            bestDiff = diff;
            closestIdx = i;
          }
        }
        final nextIdx = (closestIdx + deltaSteps).clamp(0, stops.length - 1);
        setIso(stops[nextIdx]);
      case ManualDialParameter.exposureComp:
        setExposureCompensation(
          state.activeRecipe.exposureCompensation + deltaSteps * 0.1,
        );
      case ManualDialParameter.grainAmount:
        setGrainAmount(state.activeRecipe.grainAmount + deltaSteps * 0.02);
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(
          state.activeRecipe.grainRoughness + deltaSteps * 0.05,
        );
      case ManualDialParameter.halationAmount:
        setHalationAmount(
          state.activeRecipe.halationAmount + deltaSteps * 0.02,
        );
      case ManualDialParameter.contrast:
        setContrast(state.activeRecipe.contrast + deltaSteps * 0.02);
      case ManualDialParameter.saturation:
        setSaturation(state.activeRecipe.saturation + deltaSteps * 0.02);
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(
          state.activeRecipe.vignetteAmount + deltaSteps * 0.02,
        );
      case ManualDialParameter.whiteBalanceK:
        setWhiteBalanceTemperature(
          state.activeRecipe.temperature + deltaSteps * 100.0,
        );
      case ManualDialParameter.whiteBalanceTint:
        setWhiteBalanceTint(
          state.activeRecipe.tint + deltaSteps * 2.0,
        );
      case ManualDialParameter.focusDistance:
        setFocusDistance(state.focusDistanceM + deltaSteps * 0.10);
    }
  }

  /// Sets the currently active [ManualDialParameter] from a normalized `[0.0, 1.0]` Vernier scale position.
  void setActiveManualDialNormalized(double normalized) {
    final t = normalized.clamp(0.0, 1.0);
    switch (state.activeDial) {
      case ManualDialParameter.shutterSpeed:
        const stops = AppConstants.standardShutterSeconds;
        final idx = (t * (stops.length - 1)).round().clamp(0, stops.length - 1);
        setShutterSpeed(stops[idx]);
      case ManualDialParameter.isoSensitivity:
        const stops = AppConstants.standardIsoStops;
        final idx = (t * (stops.length - 1)).round().clamp(0, stops.length - 1);
        setIso(stops[idx]);
      case ManualDialParameter.exposureComp:
        setExposureCompensation(
          AppConstants.minExposureCompEv +
              t *
                  (AppConstants.maxExposureCompEv -
                      AppConstants.minExposureCompEv),
        );
      case ManualDialParameter.grainAmount:
        setGrainAmount(t);
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(t * 2.0);
      case ManualDialParameter.halationAmount:
        setHalationAmount(t);
      case ManualDialParameter.contrast:
        setContrast(
          AppConstants.minContrast +
              t * (AppConstants.maxContrast - AppConstants.minContrast),
        );
      case ManualDialParameter.saturation:
        setSaturation(
          AppConstants.minSaturation +
              t * (AppConstants.maxSaturation - AppConstants.minSaturation),
        );
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(t);
      case ManualDialParameter.whiteBalanceK:
        setWhiteBalanceTemperature(
          AppConstants.minTemperatureK +
              t * (AppConstants.maxTemperatureK - AppConstants.minTemperatureK),
        );
      case ManualDialParameter.whiteBalanceTint:
        setWhiteBalanceTint(
          AppConstants.minTint +
              t * (AppConstants.maxTint - AppConstants.minTint),
        );
      case ManualDialParameter.focusDistance:
        setFocusDistance(
          AppConstants.minFocusDistanceM +
              t *
                  (AppConstants.maxFocusDistanceM -
                      AppConstants.minFocusDistanceM),
        );
    }
  }

  /// Resets the specified [ManualDialParameter] to its canonical stock preset or camera default.
  void resetManualDial(ManualDialParameter parameter) {
    if (parameter == ManualDialParameter.focusDistance) {
      setAutoFocus();
      return;
    }
    final defaultRecipe = state.activeStockPreset.recipe;
    switch (parameter) {
      case ManualDialParameter.shutterSpeed:
        setShutterSpeed(1.0 / 125.0);
      case ManualDialParameter.isoSensitivity:
        setIso(defaultRecipe.iso);
      case ManualDialParameter.exposureComp:
        setExposureCompensation(0.0);
      case ManualDialParameter.grainAmount:
        setGrainAmount(defaultRecipe.grainAmount);
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(defaultRecipe.grainRoughness);
      case ManualDialParameter.halationAmount:
        setHalationAmount(defaultRecipe.halationAmount);
      case ManualDialParameter.contrast:
        setContrast(defaultRecipe.contrast);
      case ManualDialParameter.saturation:
        setSaturation(defaultRecipe.saturation);
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(defaultRecipe.vignetteAmount);
      case ManualDialParameter.whiteBalanceK:
        setWhiteBalanceTemperature(defaultRecipe.temperature);
      case ManualDialParameter.whiteBalanceTint:
        setWhiteBalanceTint(defaultRecipe.tint);
      case ManualDialParameter.focusDistance:
        setAutoFocus();
    }
  }

  /// Toggles the 16-bit Bayer RAW vs 8-bit RGB viewfinder pipeline.
  void toggleBayerRawPipeline() {
    state = state.copyWith(useBayerRawPipeline: !state.useBayerRawPipeline);
    _refreshViewfinder();
  }

  /// Toggles the Before/After split-curtain viewfinder comparison.
  void toggleSplitCompare() {
    state = state.copyWith(splitCompareEnabled: !state.splitCompareEnabled);
  }

  /// Adjusts the Before/After split-curtain position (`[0.05, 0.95]`).
  void setSplitCompareRatio(double ratio) {
    state = state.copyWith(
      splitCompareRatio: ratio.clamp(
        AppConstants.minSplitCompareRatio,
        AppConstants.maxSplitCompareRatio,
      ),
    );
  }

  /// Toggles the False Color IRE zone diagnostic overlay.
  void toggleFalseColor() {
    updateRecipe(
      state.activeRecipe.copyWith(
        falseColorEnabled: !state.activeRecipe.falseColorEnabled,
      ),
    );
  }

  /// Toggles the Highlight Clipping Zebra Stripes diagnostic overlay.
  void toggleZebraStripes() {
    updateRecipe(
      state.activeRecipe.copyWith(
        zebraStripesEnabled: !state.activeRecipe.zebraStripesEnabled,
      ),
    );
  }

  /// Toggles or updates Sobel Focus Peaking sensitivity (`[0.0, 1.0]`).
  void setFocusPeakingSensitivity(double sensitivity) {
    updateRecipe(
      state.activeRecipe.copyWith(
        peakingSensitivity: sensitivity.clamp(0.0, 1.0),
      ),
    );
  }

  /// Selects the Focus Peaking edge highlight color.
  void setFocusPeakingColor(FocusPeakingColor color) {
    updateRecipe(state.activeRecipe.copyWith(peakingColor: color.id));
  }

  /// Releases the shutter and executes the selected [CaptureMode] in Rust.
  ///
  /// When [CameraFeedSourceMode.webOrDeviceCamera] is active, captures from the
  /// device's real 16-bit `RAW_SENSOR` / DNG stack (`DngCreator`) first and
  /// automatically falls back to the hardware JPEG / RGB pipeline when the phone
  /// or selected lens does not support `RAW_SENSOR`.
  Future<void> triggerShutterCapture() async {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.shutterThump));
    if (state.filmRollSession.phase == FilmRollPhase.readyToRewind ||
        state.filmRollSession.phase == FilmRollPhase.rewinding ||
        state.filmRollSession.phase == FilmRollPhase.rewoundUndeveloped) {
      state = state.copyWith(
        captureStatus: const CaptureStatusFailed(
          errorMessage: 'Film roll finished — rewind roll before shooting',
        ),
      );
      return;
    }
    final mode = state.captureMode;
    final baseRecipe = state.activeRecipe;
    final session = state.filmRollSession;
    final recipe = session.phase == FilmRollPhase.active
        ? _bridge.syncActiveRecipe(
            session.character.applyToRecipe(
              baseRecipe,
              frameNumberOneBased: session.exposuresTaken + 1,
            ),
          )
        : baseRecipe;
    final stockId = state.activeStockId;
    final stockPreset = state.activeStockPreset;
    final scene = state.scenePreset;
    const width = AppConstants.darkroomRenderWidth;
    const height = AppConstants.darkroomRenderHeight;

    try {
      if (state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera) {
        if (!state.canReleaseShutter) {
          throw StateError(StringConstants.liveCameraNotStreaming);
        }
        await _captureFromActiveHardwareCamera(
          mode: mode == CaptureMode.photo || mode == CaptureMode.video
              ? CaptureMode.singleRawDng
              : mode,
          recipe: recipe,
          stockId: stockId,
          stockPreset: stockPreset,
        );
        return;
      }

      switch (mode) {
        case CaptureMode.singleRawDng:
        case CaptureMode.photo:
          final dngBytes = _bridge.exportSyntheticDng(
            scene: scene,
            width: width,
            height: height,
            iso: baseRecipe.iso,
            shutterSpeedS: state.shutterSpeedS,
            focusDistanceM: state.focusDistanceM,
          );
          final metadata = _bridge.inspectDngMetadata(dngBytes);
          final developed = _bridge.developDngFileBytes(
            dngBytes: dngBytes,
            recipe: recipe,
            stockId: stockId,
          );
          await _recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: recipe,
            baseRecipe: baseRecipe,
            developed: developed,
            rawMetadata: metadata,
            summary:
                'Developed 16-bit DNG (${width}x$height, ${metadata.cfaPattern}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
          );
        case CaptureMode.singleFilmJpeg:
        case CaptureMode.video:
          final simFrame = _bridge.renderSimulatedViewfinderFrame(
            scene: scene,
            width: width,
            height: height,
            recipe: recipe,
            stockId: stockId,
            iso: baseRecipe.iso,
            shutterSpeedS: state.shutterSpeedS,
            focusDistanceM: state.focusDistanceM,
            timeSec: state.simulationTimeSec,
            useBayerRawPipeline: false,
          );
          final developed = _bridge.developEncodedPhoto(
            encodedBytes: simFrame.ungradedBmpBytes,
            recipe: recipe,
            stockId: stockId,
          );
          await _recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: recipe,
            baseRecipe: baseRecipe,
            developed: developed,
            summary:
                'Encoded ICC-profiled Film JPEG (${(developed.jpegBytes.length / 1024).toStringAsFixed(1)} KB) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
          );
        case CaptureMode.burstStack4x:
          // Capture 4 temporal RAW DNG frames and merge them via Rust mergeAndDevelopBurst.
          final burstFrames = <Uint8List>[];
          for (var i = 0; i < AppConstants.burstFrameCount; i++) {
            final dng = _bridge.exportSyntheticDng(
              scene: scene,
              width: AppConstants.viewfinderDefaultWidth,
              height: AppConstants.viewfinderDefaultHeight,
              iso: baseRecipe.iso,
              shutterSpeedS: state.shutterSpeedS,
              focusDistanceM: state.focusDistanceM,
            );
            burstFrames.add(dng);
          }
          final mergedDeveloped = _bridge.mergeAndDevelopBurst(
            frames: burstFrames,
            width: AppConstants.viewfinderDefaultWidth,
            height: AppConstants.viewfinderDefaultHeight,
            recipe: recipe,
            stockId: stockId,
          );
          final dngMeta = mergedDeveloped.dngBytes != null
              ? _bridge.inspectDngMetadata(mergedDeveloped.dngBytes!)
              : null;
          await _recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: recipe,
            baseRecipe: baseRecipe,
            developed: mergedDeveloped,
            rawMetadata: dngMeta,
            summary:
                'Stacked & merged 4× 16-bit Bayer RAW frames (+6 dB SNR) in ${mergedDeveloped.processingTimeMs.toStringAsFixed(1)} ms',
          );
        case CaptureMode.bracketHdr3x:
          // Synthesize 3 bracketed 16-bit RAW DNG exposures (-1.5 EV, 0.0 EV, +1.5 EV)
          // and merge them through Rust's multi-frame RAW burst pipeline with AgX tonemapping.
          final hdrRecipe = recipe.copyWith(
            hdrIntensity: recipe.hdrIntensity > 0.05 ? recipe.hdrIntensity : 0.65,
            localTonemapStrength: recipe.localTonemapStrength > 0.05
                ? recipe.localTonemapStrength
                : 0.55,
            tonemapMode: TonemapCurveMode.agxDefault.id,
          );
          const bracketMultipliers = <double>[0.35355339, 1.0, 2.82842712];
          final bracketFrames = <Uint8List>[];
          for (final mult in bracketMultipliers) {
            final bracketShutter =
                (state.shutterSpeedS * mult).clamp(1.0 / 8000.0, 1.0);
            final dng = _bridge.exportSyntheticDng(
              scene: scene,
              width: AppConstants.viewfinderDefaultWidth,
              height: AppConstants.viewfinderDefaultHeight,
              iso: hdrRecipe.iso,
              shutterSpeedS: bracketShutter,
              focusDistanceM: state.focusDistanceM,
            );
            bracketFrames.add(dng);
          }
          final mergedHdr = _bridge.mergeAndDevelopBurst(
            frames: bracketFrames,
            width: AppConstants.viewfinderDefaultWidth,
            height: AppConstants.viewfinderDefaultHeight,
            recipe: hdrRecipe,
            stockId: stockId,
          );
          final metadata = mergedHdr.dngBytes != null
              ? _bridge.inspectDngMetadata(mergedHdr.dngBytes!)
              : null;
          await _recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: hdrRecipe,
            baseRecipe: baseRecipe,
            developed: mergedHdr,
            rawMetadata: metadata,
            summary:
                'Merged 3× (±1.5 EV) AgX HDR RAW bracket (${mergedHdr.scopes.dynamicRangeStops.toStringAsFixed(1)} stops DR) in ${mergedHdr.processingTimeMs.toStringAsFixed(1)} ms',
          );
      }
    } on Object catch (err) {
      debugPrint('FilmicStudioController: triggerShutterCapture failed: $err');
      state = state.copyWith(
        captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
      );
    }
  }

  /// Re-develops the currently selected capture in the Darkroom using the active [FilmRecipe].
  ///
  /// Loads the archival 16-bit Bayer RAW DNG negative (or ungraded preview BMP
  /// when the frame has no RAW negative) on demand from [CaptureRollStore].
  Future<void> redevelopSelectedCaptureWithActiveRecipe() {
    final current = state.selectedCapture;
    if (current == null) {
      return SynchronousFuture<void>(null);
    }
    try {
      final hasNegative = current.summary.hasNegative;
      final Future<DevelopedPhotoResult> developFuture = hasNegative
          ? _rollStore.readNegative(current.id).then((dngBytes) {
              if (dngBytes == null || dngBytes.isEmpty) {
                throw StateError(
                  'RAW negative for ${current.id} is missing from roll storage',
                );
              }
              return _bridge.developDngFileBytes(
                dngBytes: dngBytes,
                recipe: state.activeRecipe,
                stockId: state.activeStockId,
              );
            })
          : _rollStore.readUngradedPreview(current.id).then(
                (ungradedBytes) => _bridge.developEncodedPhoto(
                  encodedBytes: ungradedBytes,
                  recipe: state.activeRecipe,
                  stockId: state.activeStockId,
                ),
              );
      return developFuture.then<void>(
        (redeveloped) {
          final updatedRecord = current.copyWith(
            timestampIso: '${current.timestampIso} [RE-GRADED]',
            stockPreset: state.activeStockPreset,
            recipeSnapshot: state.activeRecipe,
            baseRecipeSnapshot: state.activeRecipe,
            developed: DevelopedFrameSummary.of(redeveloped),
          );
          final updatedRoll = List<CapturedFrameRecord>.of(state.capturedRoll);
          final idx =
              state.selectedCaptureIndex.clamp(0, updatedRoll.length - 1);
          updatedRoll[idx] = updatedRecord;
          state = state.copyWith(
            capturedRoll: updatedRoll,
            captureStatus: CaptureStatusSucceeded(
              summary:
                  'Re-developed ${current.id} (${hasNegative ? "16-bit DNG" : "RGB"}) with ${state.activeRecipe.name} in ${redeveloped.processingTimeMs.toStringAsFixed(1)} ms',
              processingTimeMs: redeveloped.processingTimeMs,
            ),
          );
          return _persistCapture(updatedRecord, redeveloped);
        },
        onError: (Object err, StackTrace _) {
          debugPrint(
            'FilmicStudioController: redevelopSelectedCaptureWithActiveRecipe failed: $err',
          );
          state = state.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          );
        },
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: redevelopSelectedCaptureWithActiveRecipe failed: $err',
      );
      state = state.copyWith(
        captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
      );
      return SynchronousFuture<void>(null);
    }
  }

  /// Selects a captured frame in the Darkroom contact sheet roll.
  void selectCapturedFrame(int index) {
    if (index < 0 || index >= state.capturedRoll.length) {
      return;
    }
    final record = state.capturedRoll[index];
    state = state.copyWith(
      selectedCaptureIndex: index,
      inspectedDngMetadata: record.rawMetadata,
      clearInspectedDngMetadata: record.rawMetadata == null,
    );
  }

  Future<void> _recordCapture({
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required DevelopedPhotoResult developed,
    required String summary,
    FilmRecipe? baseRecipe,
    RawMetadataInfo? rawMetadata,
    HardwareCameraCaptureTier? captureTier,
    String? fallbackReason,
    CaptureOrientation? captureOrientation,
  }) {
    final frameNumber = _captureCounter;
    final frameId = formatRollFrameId(frameNumber);
    _captureCounter += 1;
    final session = state.filmRollSession;
    final isRollActive = session.phase == FilmRollPhase.active;
    final rollNumber = isRollActive
        ? session.rollNumber
        : (session.rollNumber > 0 ? session.rollNumber : null);
    final rollFrameNumber =
        isRollActive ? (session.exposuresTaken + 1) : frameNumber;
    final updatedSession = isRollActive
        ? session.copyWith(
            exposuresTaken: session.exposuresTaken + 1,
            phase: (session.exposuresTaken + 1) >= session.capacity.exposures
                ? FilmRollPhase.readyToRewind
                : FilmRollPhase.active,
          )
        : session;
    final tierPrefix = captureTier != null ? '${captureTier.code} · ' : '';
    final record = CapturedFrameRecord(
      id: frameId,
      timestampIso:
          '$tierPrefix${mode.code} · ${stockPreset.code} · ISO ${recipe.iso}',
      captureMode: mode,
      stockPreset: stockPreset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: baseRecipe ?? stockPreset.recipe,
      developed: DevelopedFrameSummary.of(developed),
      shutterSpeedS: state.shutterSpeedS,
      focusDistanceM: state.focusDistanceM,
      lensPreset: state.lensPreset,
      capturedAt: DateTime.now().toUtc(),
      rawMetadata: rawMetadata,
      captureTier: captureTier,
      fallbackReason: fallbackReason,
      captureOrientation: captureOrientation ?? state.captureOrientation,
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
    );
    final updatedRoll = <CapturedFrameRecord>[record, ...state.capturedRoll];
    state = state.copyWith(
      capturedRoll: updatedRoll,
      filmRollSession: updatedSession,
      selectedCaptureIndex: 0,
      inspectedDngMetadata: rawMetadata,
      clearInspectedDngMetadata: rawMetadata == null,
      captureStatus: CaptureStatusSucceeded(
        summary: summary,
        processingTimeMs: developed.processingTimeMs,
      ),
    );
    final persistCaptureFuture = _persistCapture(record, developed);
    if (!identical(updatedSession, session)) {
      return persistCaptureFuture
          .then((_) => _rollStore.persistRollSession(updatedSession));
    }
    return persistCaptureFuture;
  }

  void _refreshViewfinder() {
    final nextTime = state.simulationTimeSec + AppConstants.viewfinderTimeStepS;
    if (state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera) {
      // Re-grade the latest camera frame (e.g. after a recipe change); new
      // frames arrive through the preview subscription.
      final cameraFrame = state.liveCameraStatus is LiveCameraStreaming
          ? _cameraService.pollLiveCameraRgbFrame()
          : null;
      if (cameraFrame != null) {
        _developLiveFrame(cameraFrame);
      }
      return;
    }

    final liveFrame = _bridge.renderSimulatedViewfinderFrame(
      scene: state.scenePreset,
      width: AppConstants.viewfinderDefaultWidth,
      height: AppConstants.viewfinderDefaultHeight,
      recipe: state.activeRecipe,
      stockId: state.activeStockId,
      iso: state.activeRecipe.iso,
      shutterSpeedS: state.shutterSpeedS,
      focusDistanceM: state.focusDistanceM,
      timeSec: nextTime,
      useBayerRawPipeline: state.useBayerRawPipeline,
    );
    state = state.copyWith(
      simulationTimeSec: nextTime,
      liveFrame: liveFrame,
    );
  }

  FilmicStudioState get _currentState => state;

  void _setState(FilmicStudioState next) {
    state = next;
  }
}
