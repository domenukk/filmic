import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../constants/layout_constants.dart';

/// Canonical hinge state shared across iOS dual-screen foldables (`UIHinge.Status` on
/// iOS 27.1+) and Android foldables (`DisplayFeatureState` via Jetpack
/// WindowManager).
enum DisplayHingeStatus {
  unknown,
  closed,
  partiallyOpen,
  fullyOpen;

  static DisplayHingeStatus fromWire(Object? raw) {
    if (raw is! String) {
      return DisplayHingeStatus.unknown;
    }
    return switch (raw) {
      'closed' => DisplayHingeStatus.closed,
      'partiallyOpen' => DisplayHingeStatus.partiallyOpen,
      'fullyOpen' => DisplayHingeStatus.fullyOpen,
      _ => DisplayHingeStatus.unknown,
    };
  }
}

/// High-level adaptive foldable layout resolved from the active hinge state,
/// division crease geometry, and viewport dimensions.
enum DisplayFoldLayoutMode {
  /// Flat phone, folded outer display, flat unfolded inner display, or tablet.
  standard,

  /// Half-open horizontal crease (propped on a flat surface / Flex Mode):
  /// live viewfinder or preview sits strictly above the crease while tactile
  /// camera/grading controls sit strictly below it.
  tabletop,

  /// Half-open vertical crease (book posture): preview sits cleanly on the
  /// left pane while controls sit on the right pane without straddling the fold.
  book,
}

/// Immutable display posture combining hardware hinge state, fold division
/// crease rectangles, and hardware occlusion rectangles (such as corner camera
/// cutouts or system vertical bars) in logical pixels.
@immutable
final class DisplayPosture {
  const DisplayPosture({
    this.hingeStatus = DisplayHingeStatus.unknown,
    this.hingeAngleDegrees,
    this.divisionRects = const <Rect>[],
    this.occlusionRects = const <Rect>[],
    this.isFoldableDevice = false,
  });

  static const DisplayPosture neutral = DisplayPosture();

  final DisplayHingeStatus hingeStatus;
  final double? hingeAngleDegrees;
  final List<Rect> divisionRects;
  final List<Rect> occlusionRects;
  final bool isFoldableDevice;

  /// Decodes a channel payload from iOS `FilmicDisplayPosturePlugin`.
  factory DisplayPosture.fromChannelMap(Map<Object?, Object?> raw) {
    final status = DisplayHingeStatus.fromWire(raw['hingeStatus']);
    final rawAngle = raw['hingeAngleDegrees'];
    final angle =
        rawAngle is num && rawAngle.isFinite ? rawAngle.toDouble() : null;
    final divisions = _decodeRectList(raw['divisionRects']);
    final occlusions = _decodeRectList(raw['occlusionRects']);
    final isFoldable = raw['isFoldableDevice'] == true ||
        divisions.isNotEmpty ||
        status != DisplayHingeStatus.unknown;
    return DisplayPosture(
      hingeStatus: status,
      hingeAngleDegrees: angle,
      divisionRects: divisions,
      occlusionRects: occlusions,
      isFoldableDevice: isFoldable,
    );
  }

  /// Resolves the effective display posture by merging Flutter's platform
  /// `MediaQueryData.displayFeatures` (populated by Jetpack WindowManager on
  /// Android foldables and widget tests) with any native overlay (such as
  /// iOS 27.1+ `UIHingeInteraction` & `UIView.reservedRegions`).
  factory DisplayPosture.fromMediaQuery(
    MediaQueryData? media, {
    DisplayPosture nativeOverlay = DisplayPosture.neutral,
  }) {
    final mediaFeatures = media?.displayFeatures ?? const <ui.DisplayFeature>[];
    final mediaDivisions = <Rect>[];
    final mediaOcclusions = <Rect>[];
    var mediaStatus = DisplayHingeStatus.unknown;
    var mediaIsFoldable = false;

    for (final feature in mediaFeatures) {
      if (feature.type == ui.DisplayFeatureType.fold ||
          feature.type == ui.DisplayFeatureType.hinge) {
        mediaIsFoldable = true;
        if (_isUsableRect(feature.bounds)) {
          mediaDivisions.add(feature.bounds);
        }
        if (feature.state == ui.DisplayFeatureState.postureHalfOpened) {
          mediaStatus = DisplayHingeStatus.partiallyOpen;
        } else if (feature.state == ui.DisplayFeatureState.postureFlat &&
            mediaStatus == DisplayHingeStatus.unknown) {
          mediaStatus = DisplayHingeStatus.fullyOpen;
        }
      } else if (feature.type == ui.DisplayFeatureType.cutout &&
          _isUsableRect(feature.bounds)) {
        mediaOcclusions.add(feature.bounds);
      }
    }

    final resolvedStatus =
        nativeOverlay.hingeStatus != DisplayHingeStatus.unknown
            ? nativeOverlay.hingeStatus
            : mediaStatus;
    final resolvedDivisions = nativeOverlay.divisionRects.isNotEmpty
        ? nativeOverlay.divisionRects
        : mediaDivisions;
    final resolvedOcclusions = <Rect>[
      ...nativeOverlay.occlusionRects,
      ...mediaOcclusions,
    ];
    final resolvedIsFoldable = nativeOverlay.isFoldableDevice ||
        mediaIsFoldable ||
        resolvedDivisions.isNotEmpty;

    return DisplayPosture(
      hingeStatus: resolvedStatus,
      hingeAngleDegrees: nativeOverlay.hingeAngleDegrees,
      divisionRects: List<Rect>.unmodifiable(resolvedDivisions),
      occlusionRects: List<Rect>.unmodifiable(resolvedOcclusions),
      isFoldableDevice: resolvedIsFoldable,
    );
  }

  /// Returns the primary horizontal fold crease dividing [viewport] into an
  /// upper and lower pane, or `null` when none qualifies.
  Rect? primaryHorizontalCrease(Size viewport) {
    if (viewport.isEmpty || divisionRects.isEmpty) {
      return null;
    }
    for (final rect in divisionRects) {
      final clipped = rect.intersect(Offset.zero & viewport);
      if (clipped.width <
          viewport.width * LayoutConstants.foldableMinCreaseSpanFraction) {
        continue;
      }
      if (clipped.width <= clipped.height) {
        continue;
      }
      final upperHeight = clipped.top;
      final lowerHeight = viewport.height - clipped.bottom;
      if (upperHeight >= LayoutConstants.foldableMinTabletopPaneHeight &&
          lowerHeight >= LayoutConstants.foldableMinTabletopPaneHeight) {
        return clipped;
      }
    }
    return null;
  }

  /// Returns the primary vertical fold crease dividing [viewport] into a left
  /// and right pane, or `null` when none qualifies.
  Rect? primaryVerticalCrease(Size viewport) {
    if (viewport.isEmpty || divisionRects.isEmpty) {
      return null;
    }
    for (final rect in divisionRects) {
      final clipped = rect.intersect(Offset.zero & viewport);
      if (clipped.height <
          viewport.height * LayoutConstants.foldableMinCreaseSpanFraction) {
        continue;
      }
      if (clipped.height <= clipped.width) {
        continue;
      }
      final leftWidth = clipped.left;
      final rightWidth = viewport.width - clipped.right;
      if (leftWidth >= LayoutConstants.foldableMinBookPaneWidth &&
          rightWidth >= LayoutConstants.foldableMinBookPaneWidth) {
        return clipped;
      }
    }
    return null;
  }

  /// Resolves whether [viewport] should render in tabletop mode, book mode,
  /// or standard edge-to-edge layout.
  DisplayFoldLayoutMode resolveFoldLayoutMode(Size viewport) {
    if (hingeStatus != DisplayHingeStatus.partiallyOpen || viewport.isEmpty) {
      return DisplayFoldLayoutMode.standard;
    }
    if (primaryHorizontalCrease(viewport) != null) {
      return DisplayFoldLayoutMode.tabletop;
    }
    if (primaryVerticalCrease(viewport) != null) {
      return DisplayFoldLayoutMode.book;
    }
    return DisplayFoldLayoutMode.standard;
  }

  /// Expands [mediaPadding] so edge-adjacent hardware occlusions (such as
  /// dual-screen foldable corner punch-hole cameras or Android display cutouts)
  /// stay clear of HUD bars and controls without collapsing interior space.
  EdgeInsets mergeOcclusionInsets(EdgeInsets mediaPadding, Size viewport) {
    if (occlusionRects.isEmpty || viewport.isEmpty) {
      return mediaPadding;
    }
    var left = mediaPadding.left;
    var top = mediaPadding.top;
    var right = mediaPadding.right;
    var bottom = mediaPadding.bottom;
    final maxHorizontalInset =
        viewport.width * LayoutConstants.foldableMaxOcclusionFraction;
    final maxVerticalInset =
        viewport.height * LayoutConstants.foldableMaxOcclusionFraction;
    const edgeTol = LayoutConstants.foldableOcclusionEdgeTolerance;

    for (final raw in occlusionRects) {
      final rect = raw.intersect(Offset.zero & viewport);
      if (rect.width <= 0.0 || rect.height <= 0.0) {
        continue;
      }
      final touchesTop = rect.top <= edgeTol;
      final touchesBottom = viewport.height - rect.bottom <= edgeTol;
      final touchesLeft = rect.left <= edgeTol;
      final touchesRight = viewport.width - rect.right <= edgeTol;
      final isCorner =
          (touchesTop || touchesBottom) && (touchesLeft || touchesRight);

      // For a small corner camera punch-hole, prefer pushing the shorter axis
      // (typically the top/bottom status bar edge on portrait or side edge on
      // landscape) instead of consuming both horizontal and vertical strips.
      if (isCorner) {
        if (viewport.height >= viewport.width) {
          if (touchesTop && rect.bottom <= maxVerticalInset) {
            top = math.max(top, rect.bottom);
          } else if (touchesBottom &&
              (viewport.height - rect.top) <= maxVerticalInset) {
            bottom = math.max(bottom, viewport.height - rect.top);
          }
        } else {
          if (touchesLeft && rect.right <= maxHorizontalInset) {
            left = math.max(left, rect.right);
          } else if (touchesRight &&
              (viewport.width - rect.left) <= maxHorizontalInset) {
            right = math.max(right, viewport.width - rect.left);
          }
        }
        continue;
      }
      if (touchesTop && rect.bottom <= maxVerticalInset) {
        top = math.max(top, rect.bottom);
      }
      if (touchesBottom && (viewport.height - rect.top) <= maxVerticalInset) {
        bottom = math.max(bottom, viewport.height - rect.top);
      }
      if (touchesLeft && rect.right <= maxHorizontalInset) {
        left = math.max(left, rect.right);
      }
      if (touchesRight && (viewport.width - rect.left) <= maxHorizontalInset) {
        right = math.max(right, viewport.width - rect.left);
      }
    }
    return EdgeInsets.fromLTRB(left, top, right, bottom);
  }

  static List<Rect> _decodeRectList(Object? rawList) {
    if (rawList is! List<Object?>) {
      return const <Rect>[];
    }
    final decoded = <Rect>[];
    for (final entry in rawList) {
      if (entry is! Map<Object?, Object?>) {
        continue;
      }
      final left = entry['left'];
      final top = entry['top'];
      final width = entry['width'];
      final height = entry['height'];
      if (left is num && top is num && width is num && height is num) {
        final rect = Rect.fromLTWH(
          left.toDouble(),
          top.toDouble(),
          width.toDouble(),
          height.toDouble(),
        );
        if (_isUsableRect(rect)) {
          decoded.add(rect);
        }
      }
    }
    return decoded;
  }

  static bool _isUsableRect(Rect rect) =>
      rect.left.isFinite &&
      rect.top.isFinite &&
      rect.width.isFinite &&
      rect.height.isFinite &&
      rect.width >= 0.0 &&
      rect.height >= 0.0 &&
      (rect.width > 0.0 || rect.height > 0.0);

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is DisplayPosture &&
          other.hingeStatus == hingeStatus &&
          other.hingeAngleDegrees == hingeAngleDegrees &&
          other.isFoldableDevice == isFoldableDevice &&
          listEquals(other.divisionRects, divisionRects) &&
          listEquals(other.occlusionRects, occlusionRects);

  @override
  int get hashCode => Object.hash(
        hingeStatus,
        hingeAngleDegrees,
        isFoldableDevice,
        Object.hashAll(divisionRects),
        Object.hashAll(occlusionRects),
      );
}
