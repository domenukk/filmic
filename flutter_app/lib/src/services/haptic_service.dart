import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

/// Canonical tactile feedback patterns across the Filmic viewfinder, dials,
/// rangefinder focus lock, film advance lever, and shutter release.
enum HapticPattern {
  /// Fine mechanical detent click when stepping or dragging a manual dial.
  dialDetent,

  /// Distinct 1/3-stop exposure compensation tick.
  evThird,

  /// Crisp confirmation pulse when AF/AE focus locks.
  afLock,

  /// Progressive ratchet click along the film-advance thumb lever stroke.
  filmLeverTensionRamp,

  /// Heavy mechanical curtain thump when the shutter fires.
  shutterThump,
}

/// Riverpod provider for the shared [FilmicHapticService].
final filmicHapticServiceProvider = Provider<FilmicHapticService>(
  (ref) => FilmicHapticService.instance,
);

/// Alias for [filmicHapticServiceProvider].
final hapticServiceProvider = filmicHapticServiceProvider;

/// Centralized haptic feedback dispatcher that maps each [HapticPattern] to
/// platform haptics and records triggered patterns for deterministic tests.
class FilmicHapticService {
  factory FilmicHapticService() => instance;

  FilmicHapticService._();

  /// Shared singleton instance used across widgets, controllers, and tests.
  static final FilmicHapticService instance = FilmicHapticService._();

  final List<HapticPattern> _history = <HapticPattern>[];

  /// Immutable chronological history of triggered [HapticPattern]s.
  List<HapticPattern> get history => List<HapticPattern>.unmodifiable(_history);

  /// Most recently triggered [HapticPattern], or `null` if none has fired.
  HapticPattern? get lastPattern => _history.isEmpty ? null : _history.last;

  /// Clears the recorded haptic history between tests.
  void clearHistory() {
    _history.clear();
  }

  /// Records [pattern] and dispatches the matching platform [HapticFeedback].
  Future<void> trigger(HapticPattern pattern) async {
    _history.add(pattern);
    try {
      switch (pattern) {
        case HapticPattern.dialDetent:
          await HapticFeedback.selectionClick();
        case HapticPattern.evThird:
          await HapticFeedback.lightImpact();
        case HapticPattern.afLock:
          await HapticFeedback.mediumImpact();
        case HapticPattern.filmLeverTensionRamp:
          await HapticFeedback.selectionClick();
        case HapticPattern.shutterThump:
          await HapticFeedback.heavyImpact();
      }
    } on Object {
      // Headless desktop / unit test environments without a platform channel
      // still record the pattern in [history].
    }
  }
}
