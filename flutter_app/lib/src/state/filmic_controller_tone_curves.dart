part of 'filmic_controller.dart';

const double _minHdGamma = 0.2;
const double _maxHdGamma = 5.0;
const double _defaultHdGamma = 1.0;

/// Sensitometry, Hurter & Driffield (H&D) Characteristic Curves,
/// Ansel Adams Zone System density mapping, and Chemical Darkroom Toners
/// extension methods for [FilmicStudioController].
extension FilmicStudioControllerToneCurvesX on FilmicStudioController {
  /// Sets the active classical chemical darkroom toner bath
  /// (None, Selenium, Sepia, Cyanotype, Platinum/Palladium, Gold).
  void setChemicalToner(ChemicalTonerType toner) {
    final updated = _currentState.activeRecipe.withChemicalToner(toner);
    updateRecipe(updated);
  }

  /// Cycles to the next available [ChemicalTonerType].
  void cycleChemicalToner() {
    final current = _currentState.activeRecipe.typedDarkroomToner;
    final nextIndex = (current.index + 1) % ChemicalTonerType.values.length;
    setChemicalToner(ChemicalTonerType.values[nextIndex]);
  }

  /// Sets the chemical toner replacement intensity (`[0.0, 1.0]`).
  void setTonerIntensity(double value) {
    final clamped = value.clamp(0.0, 1.0);
    final updated = _currentState.activeRecipe.withTonerIntensity(clamped);
    updateRecipe(updated);
  }

  /// Sets the split toning tonal balance pivot offset (`[-1.0, 1.0]`).
  void setTonerBalance(double value) {
    final clamped = value.clamp(-1.0, 1.0);
    final updated = _currentState.activeRecipe.withTonerBalance(clamped);
    updateRecipe(updated);
  }

  /// Sets the Hurter & Driffield straight-line developer gamma $\gamma$ (`[0.2, 5.0]`).
  void setHdGamma(double value) {
    final clamped = value.clamp(_minHdGamma, _maxHdGamma);
    final updated = _currentState.activeRecipe.withHdGamma(clamped);
    updateRecipe(updated);
  }

  /// Sets the Hurter & Driffield toe compression / shadow softness (`[-1.0, 1.0]`).
  void setHdToe(double value) {
    final clamped = value.clamp(-1.0, 1.0);
    final updated = _currentState.activeRecipe.withHdToe(clamped);
    updateRecipe(updated);
  }

  /// Sets the Hurter & Driffield shoulder saturation / highlight rolloff (`[-1.0, 1.0]`).
  void setHdShoulder(double value) {
    final clamped = value.clamp(-1.0, 1.0);
    final updated = _currentState.activeRecipe.withHdShoulder(clamped);
    updateRecipe(updated);
  }

  void _setBleachBypassMode(BleachBypassMode mode) {
    final updated = _currentState.activeRecipe.withBleachBypassMode(mode);
    updateRecipe(updated);
  }

  /// Cycles to the next available [BleachBypassMode].
  void cycleBleachBypassMode() {
    final current = _currentState.activeRecipe.typedBleachBypassMode;
    final nextIndex = (current.index + 1) % BleachBypassMode.values.length;
    _setBleachBypassMode(BleachBypassMode.values[nextIndex]);
  }

  /// Resets all sensitometry curve, chemical darkroom toner, and chemistry parameters to neutral defaults.
  void resetSensitometryAndToning() {
    final updated = _currentState.activeRecipe.copyWith(
      darkroomToner: ChemicalTonerType.none.toRust(),
      tonerIntensity: 0.0,
      tonerBalance: 0.0,
      hdGamma: _defaultHdGamma,
      hdToe: 0.0,
      hdShoulder: 0.0,
      crossProcessMode: CrossProcessMode.none.toRust(),
      solarizationMode: SolarizationMode.none.toRust(),
      solarizationIntensity: 0.0,
      solarizationThreshold: AppConstants.defaultSolarizationIntensity,
      bleachBypassMode: BleachBypassMode.none.toRust(),
      bleachBypassIntensity: 0.0,
      dirCouplerStrength: 0.0,
      negativeScanInversion: false,
    );
    updateRecipe(updated);
  }
}
