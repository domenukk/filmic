import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../rust/api/ssot_recipe.dart'
    show FrbInteractiveLodKind, FrbInteractiveLodMode;
import '../../rust/recipe.dart';
import '../../services/filmic_bridge_service.dart';
import '../dials/vernier_track_painter.dart';

export '../../rust/api/ssot_recipe.dart'
    show FrbInteractiveLodKind, FrbInteractiveLodMode;

/// Strongly-typed continuous interactive gesture source inside Film Lab.
enum FilmLabInteractiveEditKind {
  vernierDial,
  colorWheel,
  lumaVernier,
  toneCurve,
  hueRangeBar,
  videoTimeline,
  speedKey,
}

/// Currently active continuous interactive edit kind, or `null` when idle.
final ValueNotifier<FilmLabInteractiveEditKind?> activeFilmLabEditKindNotifier =
    _createActiveEditKindNotifier();

ValueNotifier<FilmLabInteractiveEditKind?> _createActiveEditKindNotifier() {
  final notifier = ValueNotifier<FilmLabInteractiveEditKind?>(
    activeDialScrubNotifier.value != null
        ? FilmLabInteractiveEditKind.vernierDial
        : null,
  );
  activeDialScrubNotifier.addListener(FilmLabInteractiveEditTracker._syncKind);
  return notifier;
}

/// Unified edge-triggered notifier firing only on `idle <-> active` transitions
/// across all [FilmLabInteractiveEditKind] gesture sources.
ValueNotifier<bool> get isFilmLabActivelyEditingNotifier =>
    isDialScrubbingNotifier;

/// Refcounted coordinator for continuous Film Lab edits so overlapping gestures
/// never stomp each other's ghost-fade state and `dispose()` releases safely
/// even during an active widget-tree teardown phase.
abstract final class FilmLabInteractiveEditTracker {
  static final Map<FilmLabInteractiveEditKind, int> _refCounts =
      <FilmLabInteractiveEditKind, int>{};
  static final List<FilmLabInteractiveEditKind> _order =
      <FilmLabInteractiveEditKind>[];
  static int _totalExternalCount = 0;
  static int _nextExternalScrubSessionId = 1000000;
  static int? _ownedScrubSessionId;

  static const FrbInteractiveLodMode fullLodMode = FrbInteractiveLodMode(
    kind: FrbInteractiveLodKind.full,
    scrubbingDivisor: S79GradingBounds.scrubbingLodDivisor,
  );

  static const FrbInteractiveLodMode scrubbingLodMode = FrbInteractiveLodMode(
    kind: FrbInteractiveLodKind.scrubbing,
    scrubbingDivisor: S79GradingBounds.scrubbingLodDivisor,
  );

  /// Current Rust SSOT interactive LOD mode (`Scrubbing` while any Film Lab
  /// slider, wheel, or curve is actively dragged; `Full` on release/idle).
  static FrbInteractiveLodMode get activeInteractiveLodMode =>
      isFilmLabActivelyEditingNotifier.value ? scrubbingLodMode : fullLodMode;

  /// Resolves target preview dimensions `(width, height)` via the Rust SSOT
  /// (`resolveInteractiveLodPreviewDims`) for the active or overridden LOD mode.
  static (int, int) resolvePreviewDims({
    required int fullWidth,
    required int fullHeight,
    int targetMaxEdge = 0,
    FrbInteractiveLodMode? modeOverride,
  }) {
    final mode = modeOverride ?? activeInteractiveLodMode;
    if (FilmicBridgeService.isInitialized) {
      return const FilmicBridgeService().resolveInteractiveLodPreviewDims(
        fullWidth: fullWidth,
        fullHeight: fullHeight,
        mode: mode,
        targetMaxEdge: targetMaxEdge,
      );
    }
    final div = mode.kind == FrbInteractiveLodKind.scrubbing
        ? mode.scrubbingDivisor.clamp(2, 8)
        : 1;
    final scaledW = (fullWidth ~/ div).clamp(1, fullWidth > 0 ? fullWidth : 1);
    final scaledH = (fullHeight ~/ div).clamp(
      1,
      fullHeight > 0 ? fullHeight : 1,
    );
    return (scaledW, scaledH);
  }

  /// Normalizes [recipe] for the active or overridden [FrbInteractiveLodMode]
  /// via the Rust SSOT (`applyInteractiveLodMode`).
  static FilmRecipe resolvePreviewRecipe(
    FilmRecipe recipe, {
    FrbInteractiveLodMode? modeOverride,
  }) {
    final mode = modeOverride ?? activeInteractiveLodMode;
    if (FilmicBridgeService.isInitialized) {
      return const FilmicBridgeService().applyInteractiveLodMode(
        recipe: recipe,
        mode: mode,
      );
    }
    return recipe;
  }

  /// Active reference count for [kind] (0 when idle).
  static int activeCountFor(FilmLabInteractiveEditKind kind) {
    if (kind == FilmLabInteractiveEditKind.vernierDial) {
      return activeDialScrubNotifier.value != null ? 1 : 0;
    }
    return _refCounts[kind] ?? 0;
  }

  /// Acquires an active ghost-fade edit reference for [kind].
  static void begin(FilmLabInteractiveEditKind kind) {
    if (kind == FilmLabInteractiveEditKind.vernierDial) {
      _syncKind();
      return;
    }
    final nextCount = (_refCounts[kind] ?? 0) + 1;
    _refCounts[kind] = nextCount;
    _order.remove(kind);
    _order.add(kind);
    _totalExternalCount += 1;
    if (currentDialScrubSessionId == null) {
      final sessionId = ++_nextExternalScrubSessionId;
      _ownedScrubSessionId = sessionId;
      currentDialScrubSessionId = sessionId;
    }
    _publishSafely();
  }

  /// Releases one active ghost-fade edit reference for [kind].
  static void end(FilmLabInteractiveEditKind kind) {
    if (kind == FilmLabInteractiveEditKind.vernierDial) {
      _syncKind();
      return;
    }
    final current = _refCounts[kind] ?? 0;
    if (current <= 0) {
      return;
    }
    final next = current - 1;
    if (next == 0) {
      _refCounts.remove(kind);
      _order.remove(kind);
    } else {
      _refCounts[kind] = next;
    }
    _totalExternalCount = _totalExternalCount > 0 ? _totalExternalCount - 1 : 0;
    if (_totalExternalCount == 0 &&
        _ownedScrubSessionId != null &&
        currentDialScrubSessionId == _ownedScrubSessionId) {
      currentDialScrubSessionId = null;
      _ownedScrubSessionId = null;
    }
    _publishSafely();
  }

  /// Clears all non-dial interactive edit counts (for teardown or tests).
  static void resetAll() {
    _refCounts.clear();
    _order.clear();
    _totalExternalCount = 0;
    if (_ownedScrubSessionId != null &&
        currentDialScrubSessionId == _ownedScrubSessionId) {
      currentDialScrubSessionId = null;
    }
    _ownedScrubSessionId = null;
    _publishSafely();
  }

  static void _publishSafely() {
    final phase = SchedulerBinding.instance.schedulerPhase;
    if (phase == SchedulerPhase.persistentCallbacks ||
        phase == SchedulerPhase.midFrameMicrotasks) {
      SchedulerBinding.instance.addPostFrameCallback((_) => _applyNow());
      return;
    }
    _applyNow();
  }

  static void _applyNow() {
    if (externalScrubEditCountNotifier.value != _totalExternalCount) {
      externalScrubEditCountNotifier.value = _totalExternalCount;
    }
    _syncKind();
  }

  static void _syncKind() {
    final FilmLabInteractiveEditKind? nextKind;
    if (activeDialScrubNotifier.value != null) {
      nextKind = FilmLabInteractiveEditKind.vernierDial;
    } else if (_order.isNotEmpty) {
      nextKind = _order.last;
    } else {
      nextKind = null;
    }
    if (activeFilmLabEditKindNotifier.value != nextKind) {
      activeFilmLabEditKindNotifier.value = nextKind;
    }
  }
}

/// Smoothly fades secondary Film Lab sheet chrome (grabber, pinned stocks dock,
/// footer bars, or inactive timeline scrubber) to
/// [LayoutConstants.filmLabScrubChromeOpacity] while any continuous edit control
/// is actively dragged, keeping [stayOpaqueFor] at full `1.0` opacity.
class FilmLabScrubGhostChrome extends StatelessWidget {
  const FilmLabScrubGhostChrome({
    super.key,
    required this.child,
    this.stayOpaqueFor,
  });

  final Widget child;
  final FilmLabInteractiveEditKind? stayOpaqueFor;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        isFilmLabActivelyEditingNotifier,
        activeFilmLabEditKindNotifier,
      ]),
      builder: (context, innerChild) {
        final isEditing = isFilmLabActivelyEditingNotifier.value;
        final keepOpaque =
            stayOpaqueFor != null &&
            activeFilmLabEditKindNotifier.value == stayOpaqueFor;
        final targetOpacity = isEditing && !keepOpaque
            ? LayoutConstants.filmLabScrubChromeOpacity
            : 1.0;
        return AnimatedOpacity(
          opacity: targetOpacity,
          duration: const Duration(
            milliseconds: LayoutConstants.filmLabScrubFadeDurationMs,
          ),
          curve: Curves.easeOutCubic,
          child: innerChild,
        );
      },
      child: child,
    );
  }
}
