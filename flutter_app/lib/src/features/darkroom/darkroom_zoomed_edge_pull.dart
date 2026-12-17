import '../../core/constants/layout_constants.dart';

/// Direction of a page turn through the roll.
enum DarkroomPageTurn {
  /// Advance to the next frame; the new frame slides in from the right.
  next(-1),

  /// Go back to the previous frame; the new frame slides in from the left.
  previous(1);

  const DarkroomPageTurn(this.swipeSign);

  /// Sign of the horizontal swipe that asks for this turn (`-1` = swipe to the left).
  final int swipeSign;
}

/// Measures how far a single-finger pan on a zoomed photo is pulled past the photo's left or
/// right edge, and decides when that pull turns to the neighbouring frame.
class ZoomedEdgePull {
  double _pullDx = 0.0;
  double _lastTranslationX = 0.0;

  /// Signed pull in logical pixels: `> 0` past the left edge (towards the previous frame),
  /// `< 0` past the right edge (towards the next frame).
  double get pullDx => _pullDx;

  /// Whether the current pull is long enough to turn the page on release.
  bool get isArmed =>
      _pullDx.abs() >= LayoutConstants.zoomedEdgePageTurnDistance;

  /// Starts measuring a gesture at the photo's current horizontal translation.
  void begin(double translationX) {
    _pullDx = 0.0;
    _lastTranslationX = translationX;
  }

  /// Accounts for one pan update. The part of [fingerDx] the photo did not follow because it is
  /// pinned at an edge extends the pull; moving back towards the photo relaxes the pull first.
  void update({required double fingerDx, required double translationX}) {
    final followedDx = translationX - _lastTranslationX;
    _lastTranslationX = translationX;
    if (_pullDx != 0.0 && fingerDx * _pullDx < 0.0) {
      final relaxed = _pullDx.abs() - fingerDx.abs();
      _pullDx = relaxed > 0.0 ? _pullDx.sign * relaxed : 0.0;
      return;
    }
    final pinnedDx = fingerDx - followedDx;
    if (pinnedDx * fingerDx > 0.0) {
      _pullDx += pinnedDx;
    }
  }

  /// Ends the gesture and returns the page turn it asks for: a long enough pull, or a shorter
  /// pull released with a flick in the same direction. Returns `null` otherwise.
  DarkroomPageTurn? end({required double velocityX}) {
    final pull = _pullDx;
    _pullDx = 0.0;
    final distance = pull.abs();
    final pulledFarEnough =
        distance >= LayoutConstants.zoomedEdgePageTurnDistance;
    final flicked =
        distance >= LayoutConstants.zoomedEdgePageTurnFlickDistance &&
            velocityX * pull > 0.0 &&
            velocityX.abs() >= LayoutConstants.swipeVelocityThreshold;
    if (!pulledFarEnough && !flicked) {
      return null;
    }
    return pull < 0.0 ? DarkroomPageTurn.next : DarkroomPageTurn.previous;
  }
}
