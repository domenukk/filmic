import 'dart:math' as math;

import '../../rust/api/capture.dart';
import '../../rust/api/ssot_recipe.dart' as rust_ssot_recipe;
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/roll_character.dart';
import 'camera_enums.dart';
import 'recipe_extensions.dart';

/// Storage and JSON field keys for persistent S10 Film Roll Mode state.
abstract final class FilmRollSessionJsonKeys {
  static const String sessionFileName = 'film_roll_session.json';
  static const String rollNumber = 'rollNumber';
  static const String rollFrameNumber = 'rollFrameNumber';
  static const String rollCharacterBypassed = 'rollCharacterBypassed';
  static const String framePushPullStop = 'framePushPullStop';
  static const String capacity = 'capacity';
  static const String lockedStockId = 'lockedStockId';
  static const String lockedStockName = 'lockedStockName';
  static const String exposuresTaken = 'exposuresTaken';
  static const String phase = 'phase';
  static const String character = 'character';
  static const String noPeeking = 'noPeeking';
  static const String printWithBorders = 'printWithBorders';
  static const String batchSeed = 'batchSeed';
  static const String expiry = 'expiry';
  static const String pushPull = 'pushPull';
  static const String authenticLeader = 'authenticLeader';
}

/// Standard 35mm cassette exposure capacities for S10 Film Roll Mode.
enum FilmRollCapacity {
  exp24(exposures: 24, label: '24 EXP'),
  exp36(exposures: 36, label: '36 EXP');

  const FilmRollCapacity({
    required this.exposures,
    required this.label,
  });

  final int exposures;
  final String label;
}

/// Emulsion age tier for a loaded film roll (`S10`), matching Rust `FilmExpiry`.
enum FilmExpiryLevel {
  fresh(label: 'Fresh'),
  expired5y(label: 'Expired 5y'),
  expired15y(label: 'Expired 15y'),
  expired30y(label: 'Expired 30y');

  const FilmExpiryLevel({required this.label});

  final String label;
}

/// Lab push/pull development stop for per-image / live Film Lab editing and
/// S10 whole-roll development, matching Rust `roll_character::PushPull`.
enum FilmPushPullStop {
  pull1(
    label: 'Pull −1',
    tag: 'PULL −1',
    evDelta: -1.0,
    exposureEvOffset: -0.50,
    contrastOffset: -0.14,
    grainAmountOffset: -0.06,
    grainRoughnessOffset: -0.08,
    shadowLiftOffset: -0.02,
  ),
  boxSpeed(
    label: 'Normal',
    tag: 'NORMAL',
    evDelta: 0.0,
    exposureEvOffset: 0.0,
    contrastOffset: 0.0,
    grainAmountOffset: 0.0,
    grainRoughnessOffset: 0.0,
    shadowLiftOffset: 0.0,
  ),
  push1(
    label: 'Push +1',
    tag: 'PUSH +1',
    evDelta: 1.0,
    exposureEvOffset: 0.60,
    contrastOffset: 0.16,
    grainAmountOffset: 0.10,
    grainRoughnessOffset: 0.14,
    shadowLiftOffset: 0.03,
  ),
  push2(
    label: 'Push +2',
    tag: 'PUSH +2',
    evDelta: 2.0,
    exposureEvOffset: 1.15,
    contrastOffset: 0.32,
    grainAmountOffset: 0.22,
    grainRoughnessOffset: 0.28,
    shadowLiftOffset: 0.06,
  );

  const FilmPushPullStop({
    required this.label,
    required this.tag,
    required this.evDelta,
    required this.exposureEvOffset,
    required this.contrastOffset,
    required this.grainAmountOffset,
    required this.grainRoughnessOffset,
    required this.shadowLiftOffset,
  });

  final String label;
  final String tag;
  final double evDelta;
  final double exposureEvOffset;
  final double contrastOffset;
  final double grainAmountOffset;
  final double grainRoughnessOffset;
  final double shadowLiftOffset;

  static FilmPushPullStop fromNameOrBox(Object? raw) =>
      _enumByNameOrDefault(values, raw, boxSpeed);

  /// Applies this push/pull development profile onto an un-pushed [base] recipe in Rust.
  FilmRecipe applyToBaseRecipe(FilmRecipe base) =>
      rust_ssot_recipe.applyFilmPushPullStops(
        recipe: base,
        deltaStops: evDelta,
      );

  /// Removes this push/pull development profile from a [pushed] recipe.
  FilmRecipe removeFromRecipe(FilmRecipe pushed) => pushed.copyWith(
        shadowLift: pushed.shadowLift - shadowLiftOffset,
        contrast: pushed.contrast - contrastOffset,
        grainAmount: pushed.grainAmount - grainAmountOffset,
        grainRoughness: pushed.grainRoughness - grainRoughnessOffset,
        exposureCompensation: pushed.exposureCompensation - exposureEvOffset,
      );
}

/// Lifecycle phase of an S10 film roll session.
enum FilmRollPhase {
  unloaded,
  active,
  readyToRewind,
  rewinding,
  rewoundUndeveloped,
  developed,
}

T _enumByNameOrDefault<T extends Enum>(
  List<T> values,
  Object? raw,
  T fallback,
) {
  if (raw is String) {
    for (final candidate in values) {
      if (candidate.name == raw) {
        return candidate;
      }
    }
  }
  return fallback;
}

/// Deterministic emulsion batch, expiry, push/pull, and authentic leader
/// configuration for a loaded film roll (`S10`).
final class FilmRollCharacterConfig {
  const FilmRollCharacterConfig({
    this.batchSeed = 1,
    this.expiry = FilmExpiryLevel.fresh,
    this.pushPull = FilmPushPullStop.boxSpeed,
    this.authenticLeader = false,
  });

  factory FilmRollCharacterConfig.fromJson(Map<String, Object?> json) {
    final seedRaw = json[FilmRollSessionJsonKeys.batchSeed];
    final leaderRaw = json[FilmRollSessionJsonKeys.authenticLeader];
    return FilmRollCharacterConfig(
      batchSeed: seedRaw is int ? seedRaw : 1,
      expiry: _enumByNameOrDefault(
        FilmExpiryLevel.values,
        json[FilmRollSessionJsonKeys.expiry],
        FilmExpiryLevel.fresh,
      ),
      pushPull: _enumByNameOrDefault(
        FilmPushPullStop.values,
        json[FilmRollSessionJsonKeys.pushPull],
        FilmPushPullStop.boxSpeed,
      ),
      authenticLeader: leaderRaw == true,
    );
  }

  final int batchSeed;
  final FilmExpiryLevel expiry;
  final FilmPushPullStop pushPull;
  final bool authenticLeader;

  /// Converts this config into the FRB Rust [RollCharacter].
  RollCharacter toRustRollCharacter() => RollCharacter(
        batchSeed: BigInt.from(batchSeed).toUnsigned(64),
        expiry: switch (expiry) {
          FilmExpiryLevel.fresh => FilmExpiry.fresh,
          FilmExpiryLevel.expired5y => FilmExpiry.expired5Y,
          FilmExpiryLevel.expired15y => FilmExpiry.expired15Y,
          FilmExpiryLevel.expired30y => FilmExpiry.expired30Y,
        },
        pushPull: switch (pushPull) {
          FilmPushPullStop.pull1 => PushPull.pull1,
          FilmPushPullStop.boxSpeed => PushPull.boxSpeed,
          FilmPushPullStop.push1 => PushPull.push1,
          FilmPushPullStop.push2 => PushPull.push2,
        },
        authenticLeader: authenticLeader,
      );

  /// Applies this roll character for [frameNumberOneBased] (`1..=N`) to [base]
  /// via Rust `roll_character::apply_roll_character`.
  FilmRecipe applyToRecipe(
    FilmRecipe base, {
    required int frameNumberOneBased,
  }) =>
      applyRollCharacter(
        base: base,
        character: toRustRollCharacter(),
        frameIndexOneBased: frameNumberOneBased < 1 ? 1 : frameNumberOneBased,
      );

  FilmRollCharacterConfig copyWith({
    int? batchSeed,
    FilmExpiryLevel? expiry,
    FilmPushPullStop? pushPull,
    bool? authenticLeader,
  }) {
    return FilmRollCharacterConfig(
      batchSeed: batchSeed ?? this.batchSeed,
      expiry: expiry ?? this.expiry,
      pushPull: pushPull ?? this.pushPull,
      authenticLeader: authenticLeader ?? this.authenticLeader,
    );
  }

  Map<String, Object?> toJson() => <String, Object?>{
        FilmRollSessionJsonKeys.batchSeed: batchSeed,
        FilmRollSessionJsonKeys.expiry: expiry.name,
        FilmRollSessionJsonKeys.pushPull: pushPull.name,
        FilmRollSessionJsonKeys.authenticLeader: authenticLeader,
      };

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is FilmRollCharacterConfig &&
          batchSeed == other.batchSeed &&
          expiry == other.expiry &&
          pushPull == other.pushPull &&
          authenticLeader == other.authenticLeader;

  @override
  int get hashCode => Object.hash(batchSeed, expiry, pushPull, authenticLeader);
}

/// Complete immutable state of an S10 Film Roll Mode session.
final class FilmRollSession {
  const FilmRollSession({
    required this.rollNumber,
    required this.capacity,
    required this.lockedStockId,
    required this.lockedStockName,
    required this.exposuresTaken,
    required this.phase,
    required this.character,
    this.noPeeking = false,
    this.printWithBorders = false,
  });

  static const String defaultLockedStockName = 'Chrome 64';

  const FilmRollSession.unloaded({
    this.rollNumber = 0,
    this.capacity = FilmRollCapacity.exp24,
    this.lockedStockId = FilmStockId.chrome64,
    this.lockedStockName = defaultLockedStockName,
    this.exposuresTaken = 0,
    this.character = const FilmRollCharacterConfig(),
    this.noPeeking = false,
    this.printWithBorders = false,
  }) : phase = FilmRollPhase.unloaded;

  factory FilmRollSession.fromJson(Map<String, Object?> json) {
    final rollNumberRaw = json[FilmRollSessionJsonKeys.rollNumber];
    final stockNameRaw = json[FilmRollSessionJsonKeys.lockedStockName];
    final takenRaw = json[FilmRollSessionJsonKeys.exposuresTaken];
    final characterRaw = json[FilmRollSessionJsonKeys.character];
    final noPeekingRaw = json[FilmRollSessionJsonKeys.noPeeking];
    final bordersRaw = json[FilmRollSessionJsonKeys.printWithBorders];

    return FilmRollSession(
      rollNumber: rollNumberRaw is int ? rollNumberRaw : 0,
      capacity: _enumByNameOrDefault(
        FilmRollCapacity.values,
        json[FilmRollSessionJsonKeys.capacity],
        FilmRollCapacity.exp24,
      ),
      lockedStockId: tryParseFilmStockId(
            json[FilmRollSessionJsonKeys.lockedStockId],
          ) ??
          FilmStockId.chrome64,
      lockedStockName:
          stockNameRaw is String ? stockNameRaw : defaultLockedStockName,
      exposuresTaken: takenRaw is int ? math.max(0, takenRaw) : 0,
      phase: _enumByNameOrDefault(
        FilmRollPhase.values,
        json[FilmRollSessionJsonKeys.phase],
        FilmRollPhase.unloaded,
      ),
      character: characterRaw is Map<String, Object?>
          ? FilmRollCharacterConfig.fromJson(characterRaw)
          : const FilmRollCharacterConfig(),
      noPeeking: noPeekingRaw == true,
      printWithBorders: bordersRaw == true,
    );
  }

  final int rollNumber;
  final FilmRollCapacity capacity;
  final FilmStockId lockedStockId;
  final String lockedStockName;
  final int exposuresTaken;
  final FilmRollPhase phase;
  final FilmRollCharacterConfig character;
  final bool noPeeking;
  final bool printWithBorders;

  /// Remaining unexposed frames on the loaded roll (`>= 0`).
  int get remainingExposures =>
      math.max(0, capacity.exposures - exposuresTaken);

  /// Whether a film roll is currently loaded or developed in the session.
  bool get isLoaded => phase != FilmRollPhase.unloaded;

  /// Whether the film stock is locked for the duration of the active roll.
  bool get isStockLocked =>
      phase == FilmRollPhase.active || phase == FilmRollPhase.readyToRewind;

  /// Whether the loaded roll has reached its capacity and awaits rewind or development.
  bool get isRollFinished =>
      phase == FilmRollPhase.readyToRewind ||
      phase == FilmRollPhase.rewinding ||
      phase == FilmRollPhase.rewoundUndeveloped;

  /// Whether Darkroom and contact-sheet image previews are hidden ("No peeking").
  bool get arePreviewsHidden =>
      noPeeking &&
      (phase == FilmRollPhase.active ||
          phase == FilmRollPhase.readyToRewind ||
          phase == FilmRollPhase.rewinding ||
          phase == FilmRollPhase.rewoundUndeveloped);

  FilmRollSession copyWith({
    int? rollNumber,
    FilmRollCapacity? capacity,
    FilmStockId? lockedStockId,
    String? lockedStockName,
    int? exposuresTaken,
    FilmRollPhase? phase,
    FilmRollCharacterConfig? character,
    bool? noPeeking,
    bool? printWithBorders,
  }) {
    return FilmRollSession(
      rollNumber: rollNumber ?? this.rollNumber,
      capacity: capacity ?? this.capacity,
      lockedStockId: lockedStockId ?? this.lockedStockId,
      lockedStockName: lockedStockName ?? this.lockedStockName,
      exposuresTaken: exposuresTaken ?? this.exposuresTaken,
      phase: phase ?? this.phase,
      character: character ?? this.character,
      noPeeking: noPeeking ?? this.noPeeking,
      printWithBorders: printWithBorders ?? this.printWithBorders,
    );
  }

  Map<String, Object?> toJson() => <String, Object?>{
        FilmRollSessionJsonKeys.rollNumber: rollNumber,
        FilmRollSessionJsonKeys.capacity: capacity.name,
        FilmRollSessionJsonKeys.lockedStockId: lockedStockId.name,
        FilmRollSessionJsonKeys.lockedStockName: lockedStockName,
        FilmRollSessionJsonKeys.exposuresTaken: exposuresTaken,
        FilmRollSessionJsonKeys.phase: phase.name,
        FilmRollSessionJsonKeys.character: character.toJson(),
        FilmRollSessionJsonKeys.noPeeking: noPeeking,
        FilmRollSessionJsonKeys.printWithBorders: printWithBorders,
      };

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is FilmRollSession &&
          rollNumber == other.rollNumber &&
          capacity == other.capacity &&
          lockedStockId == other.lockedStockId &&
          lockedStockName == other.lockedStockName &&
          exposuresTaken == other.exposuresTaken &&
          phase == other.phase &&
          character == other.character &&
          noPeeking == other.noPeeking &&
          printWithBorders == other.printWithBorders;

  @override
  int get hashCode => Object.hash(
        rollNumber,
        capacity,
        lockedStockId,
        lockedStockName,
        exposuresTaken,
        phase,
        character,
        noPeeking,
        printWithBorders,
      );
}
