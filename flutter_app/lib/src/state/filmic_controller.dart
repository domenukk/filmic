import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/constants/app_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../core/models/recipe_extensions.dart';
import 'filmic_dial_stepper.dart';
import 'filmic_recipe_studio_ops.dart';
import 'filmic_shutter_ops.dart';
import '../rust/api.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import '../services/cross_platform_camera_service.dart';
import '../services/filmic_bridge_service.dart';
import '../services/filmic_recipe_io_service.dart';
import '../services/native_share_service.dart';

/// Provider for the underlying Rust FFI bridge service.
final filmicBridgeServiceProvider = Provider<FilmicBridgeService>(
  (ref) => const FilmicBridgeService(),
);

/// Provider for the cross-platform `.filmic` recipe & capture bundle I/O service.
final filmicRecipeIoServiceProvider = Provider<FilmicRecipeIoService>(
  (ref) => const FilmicRecipeIoService(),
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
class FilmicStudioController extends Notifier<FilmicStudioState> {
  late FilmicBridgeService _bridge;
  late FilmicRecipeIoService _recipeIo;
  late CrossPlatformCameraService _cameraService;
  final NativeShareService _shareService = const NativeShareService();
  int _captureCounter = 1;
  Timer? _liveCameraTicker;

  @override
  FilmicStudioState build() {
    _bridge = ref.watch(filmicBridgeServiceProvider);
    _recipeIo = ref.watch(filmicRecipeIoServiceProvider);
    _cameraService = ref.watch(crossPlatformCameraServiceProvider);

    final engineInfo = _bridge.queryEngineInfo();
    final catalog = _bridge.loadFilmStockCatalog();
    const initialStockId = FilmStockId.kodachrome64;
    final initialPreset = _bridge.presetForStock(initialStockId);
    final sanitizedRecipe = _bridge.syncActiveRecipe(initialPreset.recipe);
    final toneCurves = _bridge.evaluateToneCurves(sanitizedRecipe);

    const initialScene = SyntheticScenePreset.colorCheckerStudio;
    const initialShutterS = AppConstants.defaultShutterSpeedS;
    const initialFocusM = AppConstants.defaultFocusDistanceM;

    final liveFrame = _bridge.renderSimulatedViewfinderFrame(
      scene: initialScene,
      width: AppConstants.viewfinderDefaultWidth,
      height: AppConstants.viewfinderDefaultHeight,
      recipe: sanitizedRecipe,
      stockId: initialStockId,
      iso: sanitizedRecipe.iso,
      shutterSpeedS: initialShutterS,
      focusDistanceM: initialFocusM,
      timeSec: 0.0,
      useBayerRawPipeline: true,
    );

    // Generate an initial 16-bit synthetic DNG and develop it so the Darkroom roll
    // has an archival RAW+DNG capture ready to inspect immediately.
    final initialDngBytes = _bridge.exportSyntheticDng(
      scene: initialScene,
      width: AppConstants.viewfinderDefaultWidth,
      height: AppConstants.viewfinderDefaultHeight,
      iso: sanitizedRecipe.iso,
      shutterSpeedS: initialShutterS,
      focusDistanceM: initialFocusM,
    );
    final dngMetadata = _bridge.inspectDngMetadata(initialDngBytes);
    final initialDeveloped = _bridge.developDngFileBytes(
      dngBytes: initialDngBytes,
      recipe: sanitizedRecipe,
      stockId: initialStockId,
    );
    final initialCapture = CapturedFrameRecord(
      id: 'FRM-0001',
      timestampIso: 'RAW+JPG · DNG-16',
      captureMode: CaptureMode.singleRawDng,
      stockPreset: initialPreset,
      recipeSnapshot: sanitizedRecipe,
      developedResult: initialDeveloped,
      shutterSpeedS: initialShutterS,
      focusDistanceM: initialFocusM,
      lensPreset: FocalLensPreset.reportage35mm,
      rawMetadata: dngMetadata,
    );
    _captureCounter = 2;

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
      } on Object {
        // Ignore if read-only filesystem in restricted test sandboxes.
      }
    } else {
      initialSavedPath = savedFilmicRecipes.first.filePath;
    }

    if (!kIsWeb &&
        (Platform.isIOS || Platform.isAndroid) &&
        !Platform.environment.containsKey('FLUTTER_TEST')) {
      Future<void>.microtask(() async {
        await selectFeedSourceMode(CameraFeedSourceMode.webOrDeviceCamera);
      });
    }

    return FilmicStudioState(
      engineInfo: engineInfo,
      filmStockCatalog: catalog,
      activeStockId: initialStockId,
      activeRecipe: sanitizedRecipe,
      toneCurveSamples: toneCurves,
      liveFrame: liveFrame,
      activeWorkspace: WorkspaceTab.viewfinder,
      activeFilmLabSection: FilmLabSection.filmStocks,
      activeDial: ManualDialParameter.shutterSpeed,
      captureMode: CaptureMode.singleRawDng,
      gridMode: ViewfinderGridMode.ruleOfThirds,
      lensPreset: FocalLensPreset.reportage35mm,
      scopeDisplayMode: ScopeDisplayMode.dualScopes,
      feedSourceMode: CameraFeedSourceMode.rustSensorSimulator,
      scenePreset: initialScene,
      awbAlgorithm: AwbAlgorithm.weightedGrayWorld,
      shutterSpeedS: initialShutterS,
      focusDistanceM: initialFocusM,
      isAutoFocus: true,
      useBayerRawPipeline: true,
      splitCompareEnabled: false,
      splitCompareRatio: AppConstants.defaultSplitCompareRatio,
      captureStatus: const CaptureStatusIdle(),
      capturedRoll: <CapturedFrameRecord>[initialCapture],
      selectedCaptureIndex: 0,
      simulationTimeSec: 0.0,
      webCameraActive: false,
      savedFilmicRecipes: savedFilmicRecipes,
      lastSavedFilmicPath: initialSavedPath,
      inspectedDngMetadata: dngMetadata,
      lastExportedDeepLink: _bridge.encodeDeepLink(sanitizedRecipe),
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
    state = state.copyWith(captureMode: mode);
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

  /// Selects a prime lens focal length preset on the rangefinder turret.
  void selectLensPreset(FocalLensPreset lens) {
    state = state.copyWith(lensPreset: lens);
    _cameraService.setZoomFactor(lens.zoomFactor);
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

  /// Switches between the Rust 16-bit Bayer Sensor Simulator and Live Web/Hardware Camera API.
  Future<void> selectFeedSourceMode(CameraFeedSourceMode mode) async {
    if (mode == CameraFeedSourceMode.webOrDeviceCamera) {
      _cameraService.setFrameCallback(() {
        if (state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
            state.webCameraActive) {
          _refreshViewfinder();
        }
      });
      final started = await _cameraService.enableLiveCamera(
        width: AppConstants.viewfinderDefaultWidth,
        height: AppConstants.viewfinderDefaultHeight,
      );
      state = state.copyWith(
        feedSourceMode: mode,
        webCameraActive: started,
      );
      if (started) {
        _startLiveCameraTicker();
        _cameraService.setZoomFactor(state.lensPreset.zoomFactor);
      }
      _refreshViewfinder();
    } else {
      _stopLiveCameraTicker();
      _cameraService.disableLiveCamera();
      state = state.copyWith(
        feedSourceMode: CameraFeedSourceMode.rustSensorSimulator,
        webCameraActive: false,
      );
      _refreshViewfinder();
    }
  }

  /// Toggles between Live Camera and Built-in Test Scenes.
  Future<void> toggleFeedSourceMode() async {
    final nextMode =
        state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
            ? CameraFeedSourceMode.rustSensorSimulator
            : CameraFeedSourceMode.webOrDeviceCamera;
    await selectFeedSourceMode(nextMode);
  }

  void _startLiveCameraTicker() {
    _liveCameraTicker?.cancel();
    _liveCameraTicker = Timer.periodic(const Duration(milliseconds: 33), (_) {
      if (state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
          state.webCameraActive) {
        _refreshViewfinder();
      }
    });
  }

  void _stopLiveCameraTicker() {
    _liveCameraTicker?.cancel();
    _liveCameraTicker = null;
    _cameraService.setFrameCallback(null);
  }

  /// Loads a canonical [FilmStockId] preset from Rust, preserving current exposure settings.
  void selectFilmStock(FilmStockId stockId) {
    if (state.customLutSummary != null) {
      try {
        _bridge.parseCustomCubeLut('');
      } on Object {
        // Ignore clear notifications.
      }
    }
    final preset = _bridge.presetForStock(stockId);
    final mergedRecipe = preset.recipe.copyWith(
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

  /// Sets the manual shutter speed in seconds and updates `exposureTimeNs` in [FilmRecipe].
  void setShutterSpeed(double seconds) {
    final clamped = seconds.clamp(1.0 / 8000.0, 1.0);
    final exposureNs = BigInt.from((clamped * 1e9).round());
    final updatedRecipe =
        state.activeRecipe.copyWith(exposureTimeNs: exposureNs);
    final sanitized = _bridge.syncActiveRecipe(updatedRecipe);
    state = state.copyWith(
      shutterSpeedS: clamped,
      activeRecipe: sanitized,
    );
    _refreshViewfinder();
  }

  /// Sets the manual ISO sensitivity stop.
  void setIso(int isoValue) {
    final clamped = isoValue.clamp(AppConstants.minIso, AppConstants.maxIso);
    updateRecipe(state.activeRecipe.copyWith(iso: clamped));
  }

  /// Sets the exposure compensation in EV (`[-3.0, +3.0]`).
  void setExposureCompensation(double ev) {
    final clamped = ev.clamp(
      AppConstants.minExposureCompEv,
      AppConstants.maxExposureCompEv,
    );
    updateRecipe(state.activeRecipe.copyWith(exposureCompensation: clamped));
  }

  /// Sets the manual white balance color temperature in Kelvin (`[2200, 10000]`).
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

  /// Sets the manual green/magenta tint offset (`[-80, +80]`).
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
    final scopes = state.liveFrame.scopes;
    updateRecipe(
      state.activeRecipe.copyWith(
        temperature: scopes.estimatedTemperatureK,
        tint: scopes.estimatedTint,
        smartAwb: true,
      ),
    );
  }

  /// Sets the manual focus distance in meters (`[0.3, 10.0]`) and positions camera optics.
  void setFocusDistance(double meters) {
    final clamped = meters.clamp(
      AppConstants.minFocusDistanceM,
      AppConstants.maxFocusDistanceM,
    );
    state = state.copyWith(focusDistanceM: clamped, isAutoFocus: false);
    _cameraService.setFocusDistance(clamped);
    _refreshViewfinder();
  }

  /// Restores continuous autofocus and autoexposure tracking on hardware camera.
  void setAutoFocus() {
    state = state.copyWith(isAutoFocus: true);
    _cameraService.setAutoFocus();
    _refreshViewfinder();
  }

  /// Sets point-of-interest focus and exposure coordinates from a viewfinder tap (`[0.0, 1.0]`).
  void setFocusPoint(double x, double y) {
    state = state.copyWith(isAutoFocus: true);
    _cameraService.setFocusPoint(x: x, y: y);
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

  /// Sets the master tone contrast (`[0.5, 1.8]`).
  void setContrast(double contrast) {
    final clamped = contrast.clamp(0.5, 1.8);
    updateRecipe(state.activeRecipe.copyWith(contrast: clamped));
  }

  /// Sets the master color saturation (`[0.0, 2.0]`).
  void setSaturation(double saturation) {
    final clamped = saturation.clamp(0.0, 2.0);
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
    final dial = state.activeDial;
    final currentVal = switch (dial) {
      ManualDialParameter.shutterSpeed => state.shutterSpeedS,
      ManualDialParameter.isoSensitivity => state.activeRecipe.iso.toDouble(),
      ManualDialParameter.exposureComp =>
        state.activeRecipe.exposureCompensation,
      ManualDialParameter.grainAmount => state.activeRecipe.grainAmount,
      ManualDialParameter.grainRoughness => state.activeRecipe.grainRoughness,
      ManualDialParameter.halationAmount => state.activeRecipe.halationAmount,
      ManualDialParameter.contrast => state.activeRecipe.contrast,
      ManualDialParameter.saturation => state.activeRecipe.saturation,
      ManualDialParameter.vignetteAmount => state.activeRecipe.vignetteAmount,
      ManualDialParameter.whiteBalanceK => state.activeRecipe.temperature,
      ManualDialParameter.whiteBalanceTint => state.activeRecipe.tint,
      ManualDialParameter.focusDistance => state.focusDistanceM,
    };
    final nextVal = FilmicDialStepper.stepValue(
      dial: dial,
      currentValue: currentVal,
      deltaSteps: deltaSteps,
    );
    _applyDialValue(dial, nextVal);
  }

  /// Sets the currently active [ManualDialParameter] from a normalized `[0.0, 1.0]` Vernier scale position.
  void setActiveManualDialNormalized(double normalized) {
    final dial = state.activeDial;
    final value = FilmicDialStepper.normalizedToValue(dial, normalized);
    _applyDialValue(dial, value);
  }

  /// Resets the specified [ManualDialParameter] to its canonical stock preset or camera default.
  void resetManualDial(ManualDialParameter parameter) {
    if (parameter == ManualDialParameter.focusDistance) {
      setAutoFocus();
      return;
    }
    final resetVal = FilmicDialStepper.resetValue(
      parameter,
      state.activeStockPreset.recipe,
    );
    _applyDialValue(parameter, resetVal);
  }

  void _applyDialValue(ManualDialParameter dial, double value) {
    switch (dial) {
      case ManualDialParameter.shutterSpeed:
        setShutterSpeed(value);
      case ManualDialParameter.isoSensitivity:
        setIso(value.round());
      case ManualDialParameter.exposureComp:
        setExposureCompensation(value);
      case ManualDialParameter.grainAmount:
        setGrainAmount(value);
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(value);
      case ManualDialParameter.halationAmount:
        setHalationAmount(value);
      case ManualDialParameter.contrast:
        setContrast(value);
      case ManualDialParameter.saturation:
        setSaturation(value);
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(value);
      case ManualDialParameter.whiteBalanceK:
        setWhiteBalanceTemperature(value);
      case ManualDialParameter.whiteBalanceTint:
        setWhiteBalanceTint(value);
      case ManualDialParameter.focusDistance:
        setFocusDistance(value);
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
  void triggerShutterCapture() {
    unawaited(FilmicShutterOps.executeShutterCapture(
      bridge: _bridge,
      cameraService: _cameraService,
      state: state,
      updateState: (fn) => state = fn(state),
      recordCapture: _recordCapture,
    ));
  }

  /// Re-develops the currently selected capture in the Darkroom using the active [FilmRecipe].
  ///
  /// Uses the archival 16-bit Bayer RAW DNG buffer (`dngBytes`) whenever available so
  /// pre-demosaic RAW sensor adjustments (black level, DPC, GIC, lens shading, color matrix,
  /// log profile, and tonemapping) take full effect.
  void redevelopSelectedCaptureWithActiveRecipe() {
    final current = state.selectedCapture;
    if (current == null) {
      return;
    }
    try {
      final dngBytes = current.developedResult.dngBytes;
      final redeveloped = (dngBytes != null && dngBytes.isNotEmpty)
          ? _bridge.developDngFileBytes(
              dngBytes: dngBytes,
              recipe: state.activeRecipe,
              stockId: state.activeStockId,
            )
          : _bridge.developEncodedPhoto(
              encodedBytes: current.developedResult.ungradedBmpBytes,
              recipe: state.activeRecipe,
              stockId: state.activeStockId,
            );
      final updatedRecord = CapturedFrameRecord(
        id: current.id,
        timestampIso: '${current.timestampIso} [RE-GRADED]',
        captureMode: current.captureMode,
        stockPreset: state.activeStockPreset,
        recipeSnapshot: state.activeRecipe,
        developedResult: redeveloped,
        shutterSpeedS: current.shutterSpeedS,
        focusDistanceM: current.focusDistanceM,
        lensPreset: current.lensPreset,
        rawMetadata: current.rawMetadata,
      );
      final updatedRoll = List<CapturedFrameRecord>.of(state.capturedRoll);
      final idx = state.selectedCaptureIndex.clamp(0, updatedRoll.length - 1);
      updatedRoll[idx] = updatedRecord;
      state = state.copyWith(
        capturedRoll: updatedRoll,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Re-developed ${current.id} (${dngBytes != null ? "16-bit DNG" : "RGB"}) with ${state.activeRecipe.name} in ${redeveloped.processingTimeMs.toStringAsFixed(1)} ms',
          processingTimeMs: redeveloped.processingTimeMs,
        ),
      );
    } on Object catch (err) {
      state = state.copyWith(
        captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
      );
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
      inspectedDngMetadata: record.rawMetadata ?? state.inspectedDngMetadata,
    );
  }

  /// Parses, validates, and activates a custom `.cube` 3D LUT in Rust
  /// and refreshes the live viewfinder immediately.
  CustomLutSummary? importCustomCubeLut(String cubeText) =>
      FilmicRecipeStudioOps.importCustomCubeLut(
        cubeText: cubeText,
        bridge: _bridge,
        state: state,
        updateState: (fn) => state = fn(state),
        refreshViewfinder: _refreshViewfinder,
      );

  /// Loads a `.cube` 3D LUT file from disk and applies it to the grading pipeline.
  CustomLutSummary? importCustomCubeLutFromFile(String filePath) {
    try {
      final text = _recipeIo.readTextFile(filePath);
      return importCustomCubeLut(text);
    } on Object catch (err) {
      state = state.copyWith(
        captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
      );
      return null;
    }
  }

  /// Clears any active custom `.cube` 3D LUT and restores the selected stock's 33³ LUT.
  void clearCustomCubeLut() {
    importCustomCubeLut('');
  }

  /// Serializes the active [FilmRecipe] into the canonical `.filmic` JSON document format.
  String serializeActiveRecipeAsFilmicJson() {
    return _bridge.toJson(state.activeRecipe);
  }

  /// Saves/exports the active [FilmRecipe] to a `.filmic` file on disk (or browser download)
  /// and refreshes the saved `.filmic` recipe library.
  String? saveActiveRecipeAsFilmicFile({String? customPath}) =>
      FilmicRecipeStudioOps.saveActiveRecipeAsFilmicFile(
        bridge: _bridge,
        recipeIo: _recipeIo,
        state: state,
        updateState: (fn) => state = fn(state),
        customPath: customPath,
      );

  /// Copies the active `.filmic` recipe document JSON to the clipboard for sharing.
  Future<String> copyActiveRecipeFilmicJsonToClipboard() async {
    final json = _bridge.toJson(state.activeRecipe);
    await _recipeIo.copyTextToClipboard(json);
    state = state.copyWith(
      captureStatus: CaptureStatusSucceeded(
        summary:
            'Copied "${state.activeRecipe.name}${AppConstants.filmicFileExtension}" recipe to clipboard',
        processingTimeMs: 0.2,
      ),
    );
    return json;
  }

  /// Copies the `filmic://recipe?json=...` share link for the active recipe to the clipboard.
  Future<String> copyActiveRecipeDeepLinkToClipboard() async {
    final link = _bridge.encodeDeepLink(state.activeRecipe);
    await _recipeIo.copyTextToClipboard(link);
    state = state.copyWith(
      lastExportedDeepLink: link,
      captureStatus: CaptureStatusSucceeded(
        summary:
            'Copied filmic:// share link for "${state.activeRecipe.name}" to clipboard',
        processingTimeMs: 0.2,
      ),
    );
    return link;
  }

  /// Loads a saved [SavedFilmicRecipeEntry] from the `.filmic` library into the active studio.
  void loadSavedFilmicRecipe(SavedFilmicRecipeEntry entry) {
    updateRecipe(entry.recipe);
    state = state.copyWith(
      lastSavedFilmicPath: entry.filePath,
      captureStatus: CaptureStatusSucceeded(
        summary: 'Loaded ${entry.fileName} ("${entry.recipe.name}")',
        processingTimeMs: 0.3,
      ),
    );
  }

  /// Deletes a saved `.filmic` recipe file from disk and refreshes the library list.
  bool deleteSavedFilmicRecipe(String filePath) {
    try {
      final deleted = _recipeIo.deleteSavedFilmicRecipe(filePath);
      final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      state = state.copyWith(
        savedFilmicRecipes: updatedList,
        captureStatus: CaptureStatusSucceeded(
          summary: deleted
              ? 'Removed $filePath from .filmic library'
              : 'Refreshed .filmic library',
          processingTimeMs: 0.2,
        ),
      );
      return deleted;
    } on Object catch (err) {
      state = state.copyWith(
        captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
      );
      return false;
    }
  }

  /// Reloads the list of `.filmic` recipe files from disk.
  void refreshSavedFilmicRecipes() {
    final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
    state = state.copyWith(savedFilmicRecipes: updatedList);
  }

  /// Imports a `.filmic` file path on disk, `.filmic` JSON payload, or `filmic://recipe?json=...`
  /// deep-link URL and applies it immediately.
  bool importRecipeDeepLinkOrJson(
    String input, {
    bool saveToLibrary = false,
  }) =>
      FilmicRecipeStudioOps.importRecipeDeepLinkOrJson(
        input: input,
        bridge: _bridge,
        recipeIo: _recipeIo,
        state: state,
        onApplyRecipe: updateRecipe,
        updateState: (fn) => state = fn(state),
        saveToLibrary: saveToLibrary,
      );

  /// Exports the currently selected Darkroom capture as a `.jpg` + `.filmic` sidecar (+ `.dng` if RAW)
  /// and opens the native iOS / Android Share Sheet & Photos export.
  ExportedPhotoBundle? exportSelectedCaptureBundle(
          {String? exportDirOverride}) =>
      FilmicRecipeStudioOps.exportSelectedCaptureBundle(
        bridge: _bridge,
        recipeIo: _recipeIo,
        shareService: _shareService,
        state: state,
        updateState: (fn) => state = fn(state),
        exportDirOverride: exportDirOverride,
      );

  /// Shares the currently selected photo and its film recipe via the native Share Sheet.
  Future<bool> shareSelectedCapture() =>
      FilmicRecipeStudioOps.shareSelectedCapture(
        bridge: _bridge,
        recipeIo: _recipeIo,
        shareService: _shareService,
        state: state,
        updateState: (fn) => state = fn(state),
      );

  /// Shares the active recipe deep link and metadata via the native Share Sheet.
  Future<bool> shareActiveRecipe() => FilmicRecipeStudioOps.shareActiveRecipe(
        bridge: _bridge,
        recipeIo: _recipeIo,
        shareService: _shareService,
        state: state,
      );

  /// Imports an external `.dng`, `.jpg`, `.png`, or `.bmp` file from disk into the Darkroom roll
  /// and develops it with the active [FilmRecipe].
  bool importExternalPhotoFile(String filePath) =>
      FilmicRecipeStudioOps.importExternalPhotoFile(
        filePath: filePath,
        bridge: _bridge,
        recipeIo: _recipeIo,
        state: state,
        recordCapture: _recordCapture,
        updateState: (fn) => state = fn(state),
      );

  void _recordCapture({
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required DevelopedPhotoResult developed,
    required String summary,
    RawMetadataInfo? rawMetadata,
  }) {
    final frameId = 'FRM-${_captureCounter.toString().padLeft(4, '0')}';
    _captureCounter += 1;
    final record = CapturedFrameRecord(
      id: frameId,
      timestampIso:
          '${mode.code} · ${stockPreset.code} · ISO ${recipe.iso}',
      captureMode: mode,
      stockPreset: stockPreset,
      recipeSnapshot: recipe,
      developedResult: developed,
      shutterSpeedS: state.shutterSpeedS,
      focusDistanceM: state.focusDistanceM,
      lensPreset: state.lensPreset,
      rawMetadata: rawMetadata ?? state.inspectedDngMetadata,
    );
    final updatedRoll = <CapturedFrameRecord>[record, ...state.capturedRoll];
    state = state.copyWith(
      capturedRoll: updatedRoll,
      selectedCaptureIndex: 0,
      inspectedDngMetadata: record.rawMetadata,
      captureStatus: CaptureStatusSucceeded(
        summary: summary,
        processingTimeMs: developed.processingTimeMs,
      ),
    );
  }

  void _refreshViewfinder() {
    final nextTime = state.simulationTimeSec + 0.08;
    if (state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        state.webCameraActive) {
      final cameraFrame = _cameraService.pollLiveCameraRgbFrame();
      if (cameraFrame != null) {
        final developed = _bridge.developRgbFrame(
          rgbBytes: cameraFrame.rgbBytes,
          width: cameraFrame.width,
          height: cameraFrame.height,
          recipe: state.activeRecipe,
          stockId: state.activeStockId,
        );
        state = state.copyWith(
          simulationTimeSec: nextTime,
          liveFrame: LiveViewfinderFrame(
            width: developed.width,
            height: developed.height,
            gradedBmpBytes: developed.previewBmpBytes,
            ungradedBmpBytes: developed.ungradedBmpBytes,
            scopes: developed.scopes,
            executionBackend: developed.executionBackend,
            processingTimeMs: developed.processingTimeMs,
          ),
        );
        return;
      }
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
}
