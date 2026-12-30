import 'dart:math' as math;

/// Physics calculation and velocity scaling parameters for Filmic tactile dials.
class FilmicDialPhysics {
  const FilmicDialPhysics._();

  /// Velocity threshold below which fine precision scrubbing is activated (pixels/sec).
  static const double slowScrubVelocityThreshold = 50.0;

  /// Velocity threshold above which acceleration boost is engaged (pixels/sec).
  static const double fastFlingVelocityThreshold = 300.0;

  /// Scaling factor applied during slow precision movements.
  static const double slowScrubScale = 0.55;

  /// Maximum scaling factor applied during high-velocity flings.
  static const double maxFlingScale = 2.4;

  /// Normal drag sensitivity coefficient.
  static const double standardSensitivity = 1.0;

  /// Kinetic friction coefficient for ballistic inertia deceleration (1/sec).
  static const double kineticFrictionCoefficient = 4.2;

  /// Minimum velocity below which inertial gliding halts (pixels/sec).
  static const double minGlidingVelocity = 12.0;

  /// Resistance stiffness coefficient for rubber-band over-scroll at dial endpoints.
  static const double endpointResistanceStiffness = 6.0;

  /// Damping factor applied to incremental drag displacement during step-only detent dragging.
  static const double stepDragDamping = 0.70;

  /// Velocity span used to ramp fling acceleration above [fastFlingVelocityThreshold].
  static const double flingAccelerationDivisor = 800.0;

  /// Extra normalized drag travel a dial rests on its default origin before releasing.
  static const double originDetentHoldNorm = 0.045;

  /// Normalized distance within which a dial counts as resting on its default origin.
  static const double originDetentEpsilonNorm = 1e-6;

  /// Perpendicular pointer excursion (px) within which horizontal scrubbing runs at 1.0x speed.
  static const double perpendicularFineDeadzonePx = 16.0;

  /// Additional perpendicular excursion (px) that halves horizontal scrubbing speed (0.5x).
  static const double perpendicularHalfSpeedSpanPx = 44.0;

  /// Minimum fine-grain vernier multiplier at large outward excursions (1/8x speed).
  static const double minPerpendicularPrecisionScale = 0.125;

  /// Computes a smooth `[minPerpendicularPrecisionScale, 1.0]` vernier gear ratio from the
  /// pointer's perpendicular distance (e.g. vertical upward/downward excursion from a
  /// horizontal slider). Sliding outward gears down horizontal movement for fine-grained tuning
  /// without any value jump during perpendicular motion.
  static double perpendicularPrecisionScale(double perpendicularDistancePx) {
    final excess = perpendicularDistancePx.abs() - perpendicularFineDeadzonePx;
    if (excess <= 0.0) {
      return 1.0;
    }
    return (1.0 / (1.0 + excess / perpendicularHalfSpeedSpanPx)).clamp(
      minPerpendicularPrecisionScale,
      1.0,
    );
  }

  /// Applies a magnetic detent at [originNorm] to a drag of [deltaNorm] from [currentNorm].
  ///
  /// A drag that reaches or crosses the origin stops on it, and a dial resting on the origin
  /// needs [originDetentHoldNorm] of accumulated travel ([holdNorm]) before it moves again.
  static ({double nextNorm, double holdNorm}) applyOriginDetent({
    required double currentNorm,
    required double deltaNorm,
    required double originNorm,
    required double holdNorm,
  }) {
    if ((currentNorm - originNorm).abs() <= originDetentEpsilonNorm) {
      final accumulated = holdNorm + deltaNorm;
      if (accumulated.abs() < originDetentHoldNorm) {
        return (nextNorm: originNorm, holdNorm: accumulated);
      }
      final released = accumulated - accumulated.sign * originDetentHoldNorm;
      return (nextNorm: originNorm + released, holdNorm: 0.0);
    }
    final nextNorm = currentNorm + deltaNorm;
    final reachesOrigin =
        (currentNorm - originNorm).sign != (nextNorm - originNorm).sign;
    return (nextNorm: reachesOrigin ? originNorm : nextNorm, holdNorm: 0.0);
  }

  /// Computes velocity-scaled drag displacement in normalized dial coordinates.
  ///
  /// Low-speed gestures gain fine micro-adjustment control, while fast flings
  /// rapidly sweep across the parameter range.
  static double scaleDisplacement({
    required double rawDeltaPx,
    required double velocityPxPerSec,
    required double trackWidth,
  }) {
    if (trackWidth <= 1.0) {
      return 0.0;
    }
    final absVelocity = velocityPxPerSec.abs();
    final double velocityMultiplier;

    if (absVelocity < slowScrubVelocityThreshold) {
      velocityMultiplier = slowScrubScale;
    } else if (absVelocity > fastFlingVelocityThreshold) {
      final excess =
          (absVelocity - fastFlingVelocityThreshold) / flingAccelerationDivisor;
      velocityMultiplier = (standardSensitivity + excess).clamp(
        standardSensitivity,
        maxFlingScale,
      );
    } else {
      velocityMultiplier = standardSensitivity;
    }

    return (rawDeltaPx * velocityMultiplier) / trackWidth;
  }

  /// Applies progressive rubber-band spring resistance when dragging past [0.0, 1.0] bounds.
  static double applyEndpointResistance({
    required double currentNorm,
    required double deltaNorm,
  }) {
    final double? overshoot = (currentNorm <= 0.0 && deltaNorm < 0.0)
        ? currentNorm.abs()
        : (currentNorm >= 1.0 && deltaNorm > 0.0)
        ? currentNorm - 1.0
        : null;
    if (overshoot != null) {
      return deltaNorm / (1.0 + overshoot * endpointResistanceStiffness);
    }
    return deltaNorm;
  }

  /// Calculates the number of discrete detent crossings between [previousNorm] and [nextNorm].
  ///
  /// Returns a signed integer representing the net detent steps crossed.
  static int countDetentCrossings({
    required double previousNorm,
    required double nextNorm,
    required int totalDetents,
  }) {
    if (totalDetents <= 1) {
      return 0;
    }
    final prevStep = (previousNorm * (totalDetents - 1)).round();
    final nextStep = (nextNorm * (totalDetents - 1)).round();
    return nextStep - prevStep;
  }

  /// Evaluates ballistic velocity at [elapsedSeconds] given [initialVelocity].
  static double evaluateInertialVelocity({
    required double initialVelocity,
    required double elapsedSeconds,
  }) {
    if (elapsedSeconds <= 0.0) {
      return initialVelocity;
    }
    final decayed =
        initialVelocity *
        math.exp(-kineticFrictionCoefficient * elapsedSeconds);
    return decayed.abs() < minGlidingVelocity ? 0.0 : decayed;
  }
}
