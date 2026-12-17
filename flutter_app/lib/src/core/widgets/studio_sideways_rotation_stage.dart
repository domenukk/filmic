import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../rust/api.dart';
import '../constants/app_constants.dart';
import '../constants/filmic_widget_keys.dart';
import '../constants/layout_constants.dart';
import '../models/camera_enums.dart';

/// Ambient quarter-turn rotation scope so Darkroom & Film Lab zoom HUD pills
/// stay clear of physical punch-hole cutouts and rounded screen corners.
class DarkroomViewportQuarterTurnsScope extends InheritedWidget {
  const DarkroomViewportQuarterTurnsScope({
    super.key,
    required this.quarterTurns,
    required super.child,
  });

  final int quarterTurns;

  static int quarterTurnsOf(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<
              DarkroomViewportQuarterTurnsScope>()
          ?.quarterTurns ??
      0;

  @override
  bool updateShouldNotify(
    covariant DarkroomViewportQuarterTurnsScope oldWidget,
  ) =>
      oldWidget.quarterTurns != quarterTurns;
}

/// Shared layout geometry helpers for unified landscape & sideways studios
/// across portrait-locked phones held sideways, landscape windows/web, and tablets.
abstract final class StudioLayoutGeometry {
  /// Returns `true` whenever a studio workspace should arrange its preview and
  /// inspector/controls side-by-side (`width > height && width >= 560` or `width >= 840`).
  static bool isLandscapeStudio(BoxConstraints constraints) {
    final w = constraints.maxWidth;
    final h = constraints.maxHeight;
    if (!w.isFinite || !h.isFinite || w <= 0.0 || h <= 0.0) {
      return false;
    }
    return (w > h && w >= AppConstants.landscapeStudioMinWidth) ||
        w >= LayoutConstants.tabletLandscapeBreakpoint;
  }

  /// Returns `true` for short-height landscape studios (`height < 500dp`),
  /// including sideways-rotated phones (`640x360`, `844x390`, `932x430`) and
  /// compact landscape browser/desktop windows.
  static bool isCompactLandscape(BoxConstraints constraints) =>
      isLandscapeStudio(constraints) &&
      constraints.maxHeight < AppConstants.compactLandscapeMaxHeight;

  /// Computes the right-docked inspector/sidebar width (`280..380dp`), snapping
  /// to `tabletFloatingPanelWidth` (`380.0`) at `>= 840dp`.
  static double resolveSideDockWidth(double maxWidth) {
    if (maxWidth >= LayoutConstants.tabletLandscapeBreakpoint) {
      return LayoutConstants.tabletFloatingPanelWidth;
    }
    return (maxWidth * AppConstants.landscapeSideDockWidthFactor).clamp(
      AppConstants.landscapeSideDockMinWidth,
      LayoutConstants.tabletFloatingPanelWidth,
    );
  }

  /// Bounds floating `MenuAnchor` popup height so menus remain scrollable and
  /// unclipped down to `340dp` compact landscape viewports.
  static double maxPopupMenuHeight(BuildContext context) {
    final viewHeight = MediaQuery.sizeOf(context).height;
    if (!viewHeight.isFinite || viewHeight <= 0.0) {
      return LayoutConstants.darkroomInfoSheetMaxHeight;
    }
    return math.max(
      AppConstants.minPopupMenuMaxHeight,
      viewHeight - AppConstants.menuViewportVerticalClearance,
    );
  }
}

/// Smoothly rotates portrait-locked phone Darkroom, Film Lab, and Settings
/// workspaces when held sideways (`CaptureOrientation.deg90` / `deg270`), using
/// `Overlay.wrap` + rotated `MediaQuery` + local `ScaffoldMessenger` without
/// introducing a nested `Navigator` (preserving root `ModalRoute` `PopScope`).
class StudioSidewaysRotationStage extends StatefulWidget {
  const StudioSidewaysRotationStage({
    super.key,
    required this.quarterTurns,
    required this.child,
    this.messengerKey,
  });

  static const Key rotationBoxKey =
      FilmicDarkroomKeys.darkroomSidewaysRotationBox;

  /// Single-source rotation predicate preventing double-rotation on OS-rotating
  /// tablets (`shortestSide >= 600dp`) and native landscape windows (`w >= h`).
  static int resolveSidewaysQuarterTurns({
    required BoxConstraints hostConstraints,
    required CaptureOrientation captureOrientation,
  }) {
    final w = hostConstraints.maxWidth;
    final h = hostConstraints.maxHeight;
    if (!w.isFinite || !h.isFinite || w <= 0.0 || h <= 0.0) {
      return 0;
    }
    final isPortraitLockedPhone =
        h > w && math.min(w, h) < LayoutConstants.tabletViewportBreakpoint;
    return isPortraitLockedPhone
        ? captureOrientation.sidewaysGalleryQuarterTurns
        : 0;
  }

  /// Rotates [insets] from parent screen coordinates into the local coordinate
  /// system of `RotatedBox(quarterTurns: quarterTurns)`.
  static EdgeInsets rotateEdgeInsets(EdgeInsets insets, int quarterTurns) {
    final normalized = ((quarterTurns % 4) + 4) % 4;
    return switch (normalized) {
      0 => insets,
      // +90° CW (`quarterTurns == 1`): local left=top, top=right, right=bottom, bottom=left.
      1 => EdgeInsets.fromLTRB(
          insets.top,
          insets.right,
          insets.bottom,
          insets.left,
        ),
      2 => EdgeInsets.fromLTRB(
          insets.right,
          insets.bottom,
          insets.left,
          insets.top,
        ),
      // -90° CCW (`quarterTurns == -1` / `3`): local left=bottom, top=left, right=top, bottom=right.
      _ => EdgeInsets.fromLTRB(
          insets.bottom,
          insets.left,
          insets.top,
          insets.right,
        ),
    };
  }

  final int quarterTurns;
  final Widget child;
  final GlobalKey<ScaffoldMessengerState>? messengerKey;

  @override
  State<StudioSidewaysRotationStage> createState() =>
      _StudioSidewaysRotationStageState();
}

/// Backwards-compatible alias for `DarkroomSidewaysRotationStage`.
typedef DarkroomSidewaysRotationStage = StudioSidewaysRotationStage;

class _StudioSidewaysRotationStageState
    extends State<StudioSidewaysRotationStage>
    with SingleTickerProviderStateMixin {
  static const int _quarterTurnModulo = 4;
  static const int _halfTurnQuarterCount = 2;
  static const double _quarterTurnRadians = math.pi / 2.0;

  late final AnimationController _controller;
  double _startAngleOffsetRadians = 0.0;

  @override
  void initState() {
    super.initState();
    _controller = AnimationController(
      vsync: this,
      duration: const Duration(
        milliseconds: LayoutConstants.darkroomSidewaysRotateDurationMs,
      ),
      value: 1.0,
    );
  }

  double get _currentAngleRadians {
    final progress = Curves.easeOutCubic.transform(_controller.value);
    return _startAngleOffsetRadians * (1.0 - progress);
  }

  @override
  void didUpdateWidget(covariant StudioSidewaysRotationStage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.quarterTurns != widget.quarterTurns) {
      var deltaQuarters =
          (oldWidget.quarterTurns - widget.quarterTurns) % _quarterTurnModulo;
      if (deltaQuarters > _halfTurnQuarterCount) {
        deltaQuarters -= _quarterTurnModulo;
      }
      _startAngleOffsetRadians =
          _currentAngleRadians + deltaQuarters * _quarterTurnRadians;
      _controller.forward(from: 0.0);
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final rotatedChild = RotatedBox(
      key: StudioSidewaysRotationStage.rotationBoxKey,
      quarterTurns: widget.quarterTurns,
      child: _SidewaysTurnAnimationScope(
        animation: _controller,
        residualAngleRadians: () => _currentAngleRadians,
        child: _rotatedStageContent(),
      ),
    );
    return AnimatedBuilder(
      animation: _controller,
      child: rotatedChild,
      builder: (context, child) {
        final angle = _currentAngleRadians;
        if (angle == 0.0) {
          return child!;
        }
        return ClipRect(
          child: Transform.rotate(
            angle: angle,
            child: child,
          ),
        );
      },
    );
  }

  Widget _rotatedStageContent() => _RotatedMediaQuery(
        quarterTurns: widget.quarterTurns,
        child: DarkroomViewportQuarterTurnsScope(
          quarterTurns: widget.quarterTurns,
          child: Overlay.wrap(
            child: ScaffoldMessenger(
              key: widget.messengerKey,
              child: Scaffold(
                backgroundColor: Colors.transparent,
                resizeToAvoidBottomInset: false,
                body: widget.child,
              ),
            ),
          ),
        ),
      );
}

/// Exposes the stage's turn animation to [StudioSidewaysWorldLockedBox].
class _SidewaysTurnAnimationScope extends InheritedWidget {
  const _SidewaysTurnAnimationScope({
    required this.animation,
    required this.residualAngleRadians,
    required super.child,
  });

  final Listenable animation;

  /// Angle the stage still has to turn before it rests, zero when settled.
  final double Function() residualAngleRadians;

  @override
  bool updateShouldNotify(_SidewaysTurnAnimationScope oldWidget) =>
      animation != oldWidget.animation;
}

/// Keeps [child] registered with the real world inside a
/// [StudioSidewaysRotationStage]: [quarterTurns] undoes the stage's resting
/// rotation, and while the stage animates between postures the remaining angle
/// is undone too, so a live camera image never appears to spin.
class StudioSidewaysWorldLockedBox extends StatelessWidget {
  const StudioSidewaysWorldLockedBox({
    super.key,
    required this.quarterTurns,
    required this.child,
    this.rotatedBoxKey,
  });

  final int quarterTurns;
  final Widget child;
  final Key? rotatedBoxKey;

  @override
  Widget build(BuildContext context) {
    final rotated = RotatedBox(
      key: rotatedBoxKey,
      quarterTurns: quarterTurns,
      child: child,
    );
    final scope = context
        .dependOnInheritedWidgetOfExactType<_SidewaysTurnAnimationScope>();
    if (scope == null) {
      return rotated;
    }
    return AnimatedBuilder(
      animation: scope.animation,
      child: rotated,
      builder: (context, child) => Transform.rotate(
        angle: -scope.residualAngleRadians(),
        child: child,
      ),
    );
  }
}

class _RotatedMediaQuery extends StatelessWidget {
  const _RotatedMediaQuery({
    required this.quarterTurns,
    required this.child,
  });

  final int quarterTurns;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final mq = MediaQuery.maybeOf(context);
    if (mq == null || quarterTurns == 0) {
      return child;
    }
    final isOddQuarter = quarterTurns.abs().isOdd;
    final rotatedSize =
        isOddQuarter ? Size(mq.size.height, mq.size.width) : mq.size;
    return MediaQuery(
      data: mq.copyWith(
        size: rotatedSize,
        padding: StudioSidewaysRotationStage.rotateEdgeInsets(
            mq.padding, quarterTurns),
        viewPadding: StudioSidewaysRotationStage.rotateEdgeInsets(
          mq.viewPadding,
          quarterTurns,
        ),
        viewInsets: StudioSidewaysRotationStage.rotateEdgeInsets(
          mq.viewInsets,
          quarterTurns,
        ),
        systemGestureInsets: StudioSidewaysRotationStage.rotateEdgeInsets(
          mq.systemGestureInsets,
          quarterTurns,
        ),
      ),
      child: child,
    );
  }
}
