import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import '../theme/filmic_colors.dart';

const double _minEffectiveBlurSigma = 0.05;

/// Shared subtle translucent smoked-glass surface (`BackdropFilter` blur
/// + `alpha ~ 0.42–0.68` `FilmicColors.obsidianChassis`, borderless by default)
/// used across floating Viewfinder, Darkroom, and Film Lab overlays so the
/// real live camera image or photo stays clearly recognizable underneath.
class FilmicFrostedOverlaySurface extends StatelessWidget {
  const FilmicFrostedOverlaySurface({
    super.key,
    required this.child,
    this.borderRadius = const BorderRadius.all(
      Radius.circular(LayoutConstants.frostedOverlayCardRadius),
    ),
    this.surfaceAlpha = LayoutConstants.frostedOverlaySurfaceAlpha,
    this.blurSigma = LayoutConstants.frostedOverlayBlurSigma,
    this.useBlur = true,
    this.border,
    this.padding,
    this.absorbInertTaps = true,
  });

  final Widget child;
  final BorderRadius borderRadius;
  final double surfaceAlpha;
  final double blurSigma;

  /// When `false` (live Viewfinder HUD rails/pills over a hardware camera
  /// `Texture`), skips `BackdropFilter` offscreen `saveLayer` + 2-pass blur
  /// and renders a clean translucent matte `obsidianChassis` fill instead.
  final bool useBlur;
  final BoxBorder? border;
  final EdgeInsetsGeometry? padding;
  final bool absorbInertTaps;

  static void _noopSurfaceTap() {}

  @override
  Widget build(BuildContext context) {
    final paddedChild =
        padding != null ? Padding(padding: padding!, child: child) : child;
    final decoratedInterior = DecoratedBox(
      decoration: BoxDecoration(
        color: FilmicColors.obsidianChassis.withValues(
          alpha: surfaceAlpha,
        ),
        borderRadius: borderRadius,
        border: border,
      ),
      child: paddedChild,
    );
    final body = RepaintBoundary(
      child: absorbInertTaps
          ? GestureDetector(
              behavior: HitTestBehavior.opaque,
              excludeFromSemantics: true,
              onTap: _noopSurfaceTap,
              child: decoratedInterior,
            )
          : decoratedInterior,
    );

    final applyBlur = useBlur && blurSigma > _minEffectiveBlurSigma;
    if (!applyBlur && borderRadius == BorderRadius.zero) {
      return body;
    }
    return ClipRRect(
      borderRadius: borderRadius,
      child: applyBlur
          ? BackdropFilter(
              filter: ui.ImageFilter.blur(
                sigmaX: blurSigma,
                sigmaY: blurSigma,
                tileMode: ui.TileMode.clamp,
              ),
              child: body,
            )
          : body,
    );
  }
}

/// Smooth `180ms` slide + opacity + `IgnorePointer` wrapper for hidable studio
/// overlays in `DarkroomWorkspace` and `FilmLabWorkspace`.
class FilmicAnimatedStudioChrome extends StatelessWidget {
  const FilmicAnimatedStudioChrome({
    super.key,
    required this.isHidden,
    required this.child,
    this.hiddenSlideOffset = const Offset(
      0.0,
      LayoutConstants.studioChromeSlideFraction,
    ),
  });

  final bool isHidden;
  final Offset hiddenSlideOffset;
  final Widget child;

  static const Duration _animDuration = Duration(
    milliseconds: LayoutConstants.studioImmersiveChromeDurationMs,
  );

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      ignoring: isHidden,
      child: ExcludeSemantics(
        excluding: isHidden,
        child: AnimatedSlide(
          offset: isHidden ? hiddenSlideOffset : Offset.zero,
          duration: _animDuration,
          curve: Curves.easeOutCubic,
          child: AnimatedOpacity(
            opacity: isHidden ? 0.0 : 1.0,
            duration: _animDuration,
            curve: Curves.easeOutCubic,
            child: child,
          ),
        ),
      ),
    );
  }
}
