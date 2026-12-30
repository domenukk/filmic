import 'package:flutter/foundation.dart';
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

  /// Maximum number of haptic events retained in history.
  static const int maxHistoryCapacity = 100;

  /// Minimum duration between consecutive dial detent vibrations to prevent motor stalling and event channel flooding.
  static const Duration minDetentInterval = Duration(milliseconds: 28);

  DateTime _lastDetentTrigger = DateTime.fromMillisecondsSinceEpoch(0);
  bool _enabled = true;
  final List<HapticPattern> _history = <HapticPattern>[];

  /// Whether haptic feedback is currently enabled (`true` by default).
  bool get isEnabled => _enabled;

  /// Enables or disables all [trigger] vibrations and history recording.
  void setEnabled(bool enabled) {
    _enabled = enabled;
  }

  /// Immutable chronological history of triggered [HapticPattern]s.
  List<HapticPattern> get history => List<HapticPattern>.unmodifiable(_history);

  /// Most recently triggered [HapticPattern], or `null` if none has fired.
  HapticPattern? get lastPattern => _history.isEmpty ? null : _history.last;

  /// Clears the recorded haptic history between tests.
  void clearHistory() {
    _history.clear();
    _lastDetentTrigger = DateTime.fromMillisecondsSinceEpoch(0);
  }

  /// Convenience shortcut for triggering a [HapticPattern.dialDetent] tick.
  Future<void> triggerDetent() => trigger(HapticPattern.dialDetent);

  /// Records [pattern] and dispatches the matching platform [HapticFeedback].
  Future<void> trigger(HapticPattern pattern) async {
    if (!_enabled) {
      return;
    }
    if (pattern == HapticPattern.dialDetent) {
      final now = DateTime.now();
      if (now.difference(_lastDetentTrigger) < minDetentInterval) {
        return;
      }
      _lastDetentTrigger = now;
    }

    if (_history.length >= maxHistoryCapacity) {
      _history.removeAt(0);
    }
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
    } on PlatformException catch (e, stackTrace) {
      debugPrint(
        'FilmicHapticService: PlatformException triggering $pattern: ${e.message}\n$stackTrace',
      );
    } on MissingPluginException catch (e, stackTrace) {
      debugPrint(
        'FilmicHapticService: MissingPluginException for $pattern: ${e.message}\n$stackTrace',
      );
    }
  }
}
