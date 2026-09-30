part of 'filmic_controller.dart';

/// S2 Output Resolution, S3 Real Lens Routing & Framing View Mode,
/// S4 Gravity Orientation & Horizon Roll, and S8 Tactile Focus/Haptics
/// extension methods for [FilmicStudioController].
extension FilmicStudioControllerOpticsX on FilmicStudioController {
  /// Selects the JPEG output resolution cap (`Native`, `24 MP`, `16 MP`, `12 MP`) (S2).
  void setOutputResolution(OutputResolution resolution) {
    _setState(_currentState.copyWith(outputResolution: resolution));
  }

  /// Alias for [setOutputResolution].
  void selectOutputResolution(OutputResolution resolution) {
    setOutputResolution(resolution);
  }

  /// Sets the viewfinder framing preview mode (`cropView` vs `frameLines`) (S3).
  void setFramingViewMode(FramingViewMode mode) {
    _setState(_currentState.copyWith(framingViewMode: mode));
  }

  /// Alias for [setFramingViewMode].
  void selectFramingViewMode(FramingViewMode mode) {
    setFramingViewMode(mode);
  }

  /// Toggles the viewfinder between [FramingViewMode.cropView] and
  /// [FramingViewMode.frameLines] (S3).
  void toggleFramingViewMode() {
    final nextMode = _currentState.framingViewMode == FramingViewMode.cropView
        ? FramingViewMode.frameLines
        : FramingViewMode.cropView;
    _setState(_currentState.copyWith(framingViewMode: nextMode));
  }

  /// Updates the physical camera inventory used by Rust `route_lens` (S3).
  void setAvailablePhysicalCameras(List<PhysicalCamera> cameras) {
    final immutableCameras = List<PhysicalCamera>.unmodifiable(cameras);
    var nextPreset = _currentState.lensPreset;
    final currentRoute = routeLens(
      targetFocalMm: nextPreset.focalLengthMm.toDouble(),
      cameras: immutableCameras,
    );
    if (currentRoute == null) {
      for (final candidate in FocalLensPreset.values) {
        final candidateRoute = routeLens(
          targetFocalMm: candidate.focalLengthMm.toDouble(),
          cameras: immutableCameras,
        );
        if (candidateRoute != null) {
          nextPreset = candidate;
          break;
        }
      }
    }
    _setState(
      _currentState.copyWith(
        availablePhysicalCameras: immutableCameras,
        lensPreset: nextPreset,
      ),
    );
  }

  /// Toggles the Darkroom "Full Negative" view on the currently selected
  /// [CapturedFrameRecord] so the photographer can inspect or re-develop the
  /// uncropped sensor negative (S3).
  void toggleSelectedCaptureFullNegative() {
    final current = _currentState.selectedCapture;
    if (current == null) {
      return;
    }
    final idx = _currentState.selectedCaptureIndex.clamp(
      0,
      _currentState.capturedRoll.length - 1,
    );
    final updatedRecord = current.copyWith(
      showFullNegative: !current.showFullNegative,
    );
    final updatedRoll =
        List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    updatedRoll[idx] = updatedRecord;
    _setState(
      _currentState.copyWith(
        capturedRoll: updatedRoll,
      ),
    );
  }

  /// Resolves device [CaptureOrientation] with hysteresis via Rust
  /// `resolve_capture_orientation` and updates the continuous electronic
  /// horizon roll angle from a [GravityVector] sample (S4).
  void updateGravity(Object gravity) {
    final rust_orientation.GravityVector rustGravity = switch (gravity) {
      final rust_orientation.GravityVector g => g,
      final GravityVector g => rust_orientation.GravityVector(
          x: g.x,
          y: g.y,
          z: g.z,
          source: switch (g.source) {
            GravitySource.gravity => rust_orientation.GravitySource.gravity,
            GravitySource.accelerometer =>
              rust_orientation.GravitySource.accelerometer,
            GravitySource.fixed => rust_orientation.GravitySource.fixed,
          },
        ),
      _ => throw ArgumentError.value(
          gravity,
          'gravity',
          'Expected a GravityVector',
        ),
    };
    final resolvedOrientation = resolveCaptureOrientation(
      gravity: rustGravity,
      previous: _currentState.captureOrientation,
    );
    final referenceY = rustGravity.y < 0.0 ? -rustGravity.y : rustGravity.y;
    final rawRollDegrees =
        -math.atan2(rustGravity.x, referenceY) * LayoutConstants.radiansToDegrees;
    final clampedRollDegrees = rawRollDegrees.clamp(
      -LayoutConstants.horizonRollClampDegrees,
      LayoutConstants.horizonRollClampDegrees,
    );
    _setState(
      _currentState.copyWith(
        captureOrientation: resolvedOrientation,
        horizonRollDegrees: clampedRollDegrees,
      ),
    );
  }

  /// Refreshes the live preview / synthetic viewfinder frame immediately.
  void refreshLivePreview() {
    _refreshViewfinder();
  }

  /// Selects a B&W optical contrast glass filter (`None`, `Yellow`, `Orange`, `Red`, `Green`) (S9).
  ///
  /// Updates [FilmicStudioState.monoContrastFilter] and, when the active recipe
  /// is in monochrome mode (`monochromeMode == true`), applies the filter's RGB
  /// spectral weights `[wr, wg, wb]` to the active recipe's 4×4 `colorMatrix`
  /// and refreshes the live viewfinder.
  void setMonoContrastFilter(MonoContrastGlassFilter filter) {
    final rustFilter = switch (filter) {
      MonoContrastGlassFilter.none => MonoContrastFilter.none,
      MonoContrastGlassFilter.yellow => MonoContrastFilter.yellow,
      MonoContrastGlassFilter.orange => MonoContrastFilter.orange,
      MonoContrastGlassFilter.red => MonoContrastFilter.red,
      MonoContrastGlassFilter.green => MonoContrastFilter.green,
    };
    final weights = filter.weights;
    final wr = weights[0];
    final wg = weights[1];
    final wb = weights[2];
    if (_currentState.activeRecipe.monochromeMode) {
      final filteredMatrix = Float32List.fromList(<double>[
        wr, wg, wb, 0.0,
        wr, wg, wb, 0.0,
        wr, wg, wb, 0.0,
        0.0, 0.0, 0.0, 1.0,
      ]);
      final updatedRecipe = _currentState.activeRecipe.copyWith(
        colorMatrix: filteredMatrix,
        monoContrastFilter: rustFilter,
      );
      final sanitized = _bridge.syncActiveRecipe(updatedRecipe);
      final toneCurves = _bridge.evaluateToneCurves(sanitized);
      _setState(
        _currentState.copyWith(
          monoContrastFilter: filter,
          activeRecipe: sanitized,
          toneCurveSamples: toneCurves,
          lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
        ),
      );
    } else {
      _setState(
        _currentState.copyWith(
          monoContrastFilter: filter,
          activeRecipe: _currentState.activeRecipe.copyWith(
            monoContrastFilter: rustFilter,
          ),
        ),
      );
    }
    refreshLivePreview();
  }

  /// Alias for [setMonoContrastFilter].
  void selectMonoContrastFilter(MonoContrastGlassFilter filter) {
    setMonoContrastFilter(filter);
  }

  /// Exports the active recipe look as a 33³ `.cube` 3D LUT file in `exportsDir` (S7b).
  Future<String?> exportActiveRecipeCubeLut() async {
    try {
      final activeRecipe = _currentState.activeRecipe;
      final exportedPath = await _recipeIo.exportLookCubeLutFile(
        recipe: activeRecipe,
        recipeName: activeRecipe.name,
      );
      _setState(
        _currentState.copyWith(
          lastSavedFilmicPath: exportedPath,
          captureStatus: CaptureStatusSucceeded(
            summary: 'Exported 33³ .cube LUT to $exportedPath',
            processingTimeMs: 1.2,
          ),
        ),
      );
      return exportedPath;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: exportActiveRecipeCubeLut failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return null;
    }
  }

  /// Triggers an autofocus / rangefinder focus lock action and dispatches
  /// [HapticPattern.afLock] (S8).
  void triggerFocusAction() {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusSucceeded(
          summary:
              '${StringConstants.focusLockedSummaryPrefix}${_currentState.focusDistanceM.toStringAsFixed(2)} m',
          processingTimeMs: 0.1,
        ),
      ),
    );
  }
}
