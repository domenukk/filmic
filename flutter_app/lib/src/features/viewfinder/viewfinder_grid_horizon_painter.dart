part of 'viewfinder_grid_painter.dart';

/// Rangefinder brightlines, coupled patch, and electronic horizon / plumb-bob
/// painters for [ViewfinderGridPainter].
extension ViewfinderGridHorizonPainterX on ViewfinderGridPainter {
  void _paintRangefinderBrightlines(Canvas canvas, Size size) {
    if (drawsOpticalCropMask) {
      return;
    }
    const inset = LayoutConstants.rangefinderBrightlineInset;
    const arm = LayoutConstants.rangefinderCornerBracketLength;
    const tick = LayoutConstants.rangefinderParallaxTickLength;

    final clampedCrop = cropFactor.clamp(
      LayoutConstants.unscaledCropFactor,
      LayoutConstants.maxViewfinderCropScale,
    );
    final frameScale = framingViewMode == FramingViewMode.frameLines
        ? (1.0 / clampedCrop).clamp(ViewfinderGridPainter._minFrameScale, 1.0)
        : 1.0;

    final isCroppedFrameLines =
        framingViewMode == FramingViewMode.frameLines &&
        frameScale < ViewfinderGridPainter._croppedFrameScaleThreshold;
    final activeAspectRect = _hasActiveFramingMask()
        ? _aspectGateRect(size)
        : null;
    final hasInsetAspectGate =
        activeAspectRect != null &&
        _isInsetInsideViewport(size, activeAspectRect);

    // Match Rust `display_crop_rect` 1:1 whenever brightlines depict an active
    // digital crop or inset scope/aspect gate (`A3`); apply bezel inset only to
    // uncropped 1.0x open-gate corner brackets.
    final Rect frameRect;
    if (isCroppedFrameLines || hasInsetAspectGate) {
      frameRect = framingGuideRect(size);
    } else {
      final clampedLeftInset = visibleSafeInsets.left.clamp(0.0, size.width);
      final clampedRightInset = visibleSafeInsets.right.clamp(
        0.0,
        math.max(0.0, size.width - clampedLeftInset),
      );
      final clampedTopInset = visibleSafeInsets.top.clamp(0.0, size.height);
      // Keep open-gate brightlines anchored to the true captured sensor frame;
      // never relocate corners upward above transient HUD overlays like Scopes.
      final clampedBottomInset = visibleSafeInsets.bottom.clamp(
        0.0,
        math.max(0.0, size.height - clampedTopInset),
      );
      final visibleRight = size.width - clampedRightInset;
      final visibleBottom = (size.height - clampedBottomInset).clamp(
        clampedTopInset + inset * 2.0 + 1.0,
        size.height,
      );
      final left = (clampedLeftInset + inset).clamp(0.0, size.width * 0.5);
      final top = (clampedTopInset + inset).clamp(0.0, visibleBottom * 0.5);
      final right = (visibleRight - inset).clamp(left + 1.0, size.width);
      final bottom = (visibleBottom - inset).clamp(top + 1.0, visibleBottom);
      frameRect = Rect.fromLTRB(left, top, right, bottom);
    }
    final dimsOutsideFrameLines =
        isCroppedFrameLines ||
        (framingViewMode == FramingViewMode.frameLines && hasInsetAspectGate);

    if (dimsOutsideFrameLines) {
      _paintCroppedFrameLinesOverlay(canvas, size, frameRect);
    }
    if (frameRect.width <
            arm * ViewfinderGridPainter._minBrightlineArmMultiplier ||
        frameRect.height <
            arm * ViewfinderGridPainter._minBrightlineArmMultiplier) {
      return;
    }

    final clampedBottomOverlay = visibleBottomInset.clamp(0.0, size.height);
    final bottomOccludedByOverlay =
        clampedBottomOverlay > LayoutConstants.floatComparisonEpsilon &&
        frameRect.bottom >
            size.height - clampedBottomOverlay - LayoutConstants.space4;
    final clampedLeftOverlay = visibleLeftInset.clamp(0.0, size.width);
    final clampedRightOverlay = visibleRightInset.clamp(0.0, size.width);
    final sideBandOverlaps = _sideBracketVerticallyOccluded(
      frameRect,
      arm,
      includeBottom: !bottomOccludedByOverlay,
    );
    final leftOccludedByOverlay =
        sideBandOverlaps &&
        clampedLeftOverlay > LayoutConstants.floatComparisonEpsilon &&
        frameRect.left < clampedLeftOverlay + LayoutConstants.space4;
    final rightOccludedByOverlay =
        sideBandOverlaps &&
        clampedRightOverlay > LayoutConstants.floatComparisonEpsilon &&
        frameRect.right >
            size.width - clampedRightOverlay - LayoutConstants.space4;

    RangefinderFramelinesPainter(
      color: FilmicColors.silverHalidePrimary.withValues(
        alpha: dimsOutsideFrameLines
            ? RangefinderFramelinesConstants.croppedBrightlineAlpha
            : RangefinderFramelinesConstants.defaultBrightlineAlpha,
      ),
      frameRect: frameRect,
      bracketLength: arm,
      parallaxTick: dimsOutsideFrameLines
          ? RangefinderFramelinesConstants.noParallaxTick
          : tick,
      strokeWidth: dimsOutsideFrameLines
          ? RangefinderFramelinesConstants.croppedStrokeWidth
          : RangefinderFramelinesConstants.defaultStrokeWidth,
      showCenterIndexTicks: true,
      showBottomCenterTick: showBottomCenterTick || dimsOutsideFrameLines,
      showBottomBrackets: !bottomOccludedByOverlay,
      showLeftBrackets: !leftOccludedByOverlay,
      showRightBrackets: !rightOccludedByOverlay,
    ).paint(canvas, size);
  }

  void _paintCroppedFrameLinesOverlay(
    Canvas canvas,
    Size size,
    Rect frameRect,
  ) {
    ViewfinderGridPainter._maskPath
      ..reset()
      ..fillType = PathFillType.evenOdd
      ..addRect(Offset.zero & size)
      ..addRect(frameRect);
    canvas.drawPath(
      ViewfinderGridPainter._maskPath,
      Paint()
        ..color = FilmicColors.obsidianChassis.withValues(
          alpha: LayoutConstants.frameLinesOutsideMaskAlpha,
        ),
    );
    canvas.drawRect(
      frameRect,
      ViewfinderGridPainter._strokePaint(
        FilmicColors.silverHalidePrimary,
        LayoutConstants.activeChipBorderAlpha,
        RangefinderFramelinesConstants.outerFrameStrokeWidth,
      ),
    );
  }

  void _paintActiveRangefinderPatch(
    Canvas canvas,
    Rect patchRect,
    double cx,
    double cy,
    double ghostShiftPx,
  ) {
    final patchRRect = RRect.fromRectAndRadius(
      patchRect,
      const Radius.circular(ViewfinderGridPainter._activePatchCornerRadius),
    );
    canvas.drawRRect(
      patchRRect,
      Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(
          alpha: ViewfinderGridPainter._activePatchFillAlpha,
        ),
    );
    canvas.drawRRect(
      patchRRect,
      ViewfinderGridPainter._strokePaint(
        FilmicColors.silverHalidePrimary,
        ViewfinderGridPainter._activePatchBorderAlpha,
        LayoutConstants.hairlineThickness,
      ),
    );
    canvas.drawLine(
      Offset(cx, patchRect.top + ViewfinderGridPainter._patchBarInset),
      Offset(cx, cy),
      ViewfinderGridPainter._strokePaint(
        FilmicColors.silverHalidePrimary,
        ViewfinderGridPainter._patchBarAlpha,
        ViewfinderGridPainter._patchBarStrokeWidth,
      ),
    );
    canvas.drawLine(
      Offset(cx + ghostShiftPx, cy),
      Offset(
        cx + ghostShiftPx,
        patchRect.bottom - ViewfinderGridPainter._patchBarInset,
      ),
      ViewfinderGridPainter._strokePaint(
        FilmicColors.seleniumSecondary,
        ViewfinderGridPainter._patchBarAlpha,
        ViewfinderGridPainter._patchBarStrokeWidth,
      ),
    );
    canvas.drawLine(
      Offset(patchRect.left + ViewfinderGridPainter._patchBarInset, cy),
      Offset(patchRect.right - ViewfinderGridPainter._patchBarInset, cy),
      ViewfinderGridPainter._strokePaint(
        FilmicColors.silverHalidePrimary,
        ViewfinderGridPainter._patchCenterRuleAlpha,
        ViewfinderGridPainter._patchCenterRuleStrokeWidth,
      ),
    );
  }

  bool get _hasActiveMisalignedRangefinderPatch =>
      showRangefinderBrightlines &&
      showCoupledRangefinderPatch &&
      rangefinderPatch != null &&
      !rangefinderPatch!.aligned;

  void _paintCoupledRangefinderPatch(Canvas canvas, Size size) {
    final patch = rangefinderPatch;
    if (patch == null) {
      return;
    }
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final patchRect = Rect.fromCenter(
      center: Offset(cx, cy),
      width: LayoutConstants.rangefinderPatchWidth,
      height: LayoutConstants.rangefinderPatchHeight,
    );

    if (patch.aligned) {
      if (!drawsActiveHorizonOrPlumb) {
        _drawRectCornerTicks(
          canvas,
          patchRect,
          ViewfinderGridPainter._restPatchCornerLength,
          ViewfinderGridPainter._strokePaint(
            FilmicColors.silverHalidePrimary,
            ViewfinderGridPainter._restPatchCornerAlpha,
            ViewfinderGridPainter._restPatchCornerStrokeWidth,
          ),
        );
      }
      return;
    }

    final ghostShiftPx =
        (patch.offsetNorm * ViewfinderGridPainter._maxGhostShiftPx).clamp(
          -ViewfinderGridPainter._maxGhostShiftPx,
          ViewfinderGridPainter._maxGhostShiftPx,
        );
    _paintActiveRangefinderPatch(canvas, patchRect, cx, cy, ghostShiftPx);
  }

  static CaptureOrientation? _inferCaptureOrientationFromTurns(double turns) {
    if (turns.abs() < LayoutConstants.floatComparisonEpsilon) {
      return CaptureOrientation.deg0;
    }
    if ((turns + LayoutConstants.counterRotationQuarterTurn).abs() <
        LayoutConstants.floatComparisonEpsilon) {
      return CaptureOrientation.deg90;
    }
    if ((turns.abs() - LayoutConstants.counterRotationHalfTurn).abs() <
        LayoutConstants.floatComparisonEpsilon) {
      return CaptureOrientation.deg180;
    }
    if ((turns - LayoutConstants.counterRotationQuarterTurn).abs() <
        LayoutConstants.floatComparisonEpsilon) {
      return CaptureOrientation.deg270;
    }
    return null;
  }

  /// Effective base orientation turns applied to the electronic horizon bar
  /// and 2D plumb spirit level.
  ///
  /// Computes the exact residual world-to-window rotation from gravity
  /// [captureOrientation] and OS [displayRotationDegrees] so rotated
  /// (`90°`/`180°`/`270°`) or unfolded tablet windows never double-rotate.
  double effectiveHorizonBaseTurns(Size size) {
    final orient = captureOrientation;
    if (orient != null) {
      return resolveResidualHorizonTurns(
        captureOrientation: orient,
        displayRotationDegrees: displayRotationDegrees,
        viewportSize: size,
      );
    }
    final displayDeg = normalizeDisplayRotationDegrees(displayRotationDegrees);
    if (displayDeg != 0) {
      final inferred = _inferCaptureOrientationFromTurns(baseOrientationTurns);
      if (inferred != null) {
        return resolveResidualHorizonTurns(
          captureOrientation: inferred,
          displayRotationDegrees: displayDeg,
          viewportSize: size,
        );
      }
    }
    final isQuarterTurn =
        (baseOrientationTurns.abs() -
                LayoutConstants.counterRotationQuarterTurn)
            .abs() <
        LayoutConstants.floatComparisonEpsilon;
    return (size.width > size.height && isQuarterTurn)
        ? 0.0
        : baseOrientationTurns;
  }

  void _paintElectronicHorizon(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final clampedRollDegrees = rollAngleDegrees.clamp(
      -LayoutConstants.horizonRollClampDegrees,
      LayoutConstants.horizonRollClampDegrees,
    );
    final effectiveIsLevel =
        isHorizonLevel ??
        (clampedRollDegrees.abs() <
            ViewfinderGridPainter._levelThresholdDegrees);
    final levelAlpha = effectiveIsLevel
        ? (isHorizonLevelSettled
              ? LayoutConstants.horizonLevelSettledAlpha
              : LayoutConstants.horizonLevelOkAlpha)
        : LayoutConstants.horizonLevelTiltedAlpha;
    final levelColor =
        (effectiveIsLevel
                ? FilmicColors.rangefinderGreenOk
                : FilmicColors.silverHalidePrimary)
            .withValues(alpha: levelAlpha);

    final refAlpha = effectiveIsLevel && isHorizonLevelSettled
        ? LayoutConstants.horizonRefSettledAlpha
        : LayoutConstants.horizonRefAlpha;
    final refPaint = ViewfinderGridPainter._strokePaint(
      FilmicColors.silverHalidePrimary,
      refAlpha,
      LayoutConstants.hairlineThickness,
      StrokeCap.round,
    );

    final horizonPaint = Paint()
      ..color = levelColor
      ..strokeWidth = effectiveIsLevel
          ? ViewfinderGridPainter._horizonLevelStrokeWidth
          : LayoutConstants.hairlineThickness
      ..strokeCap = StrokeCap.round;

    final effectiveBaseTurns = effectiveHorizonBaseTurns(size);
    canvas.save();
    canvas.translate(cx, cy);
    canvas.rotate(effectiveBaseTurns * LayoutConstants.fullCircleRadians);

    for (final sign in const <double>[-1.0, 1.0]) {
      canvas.drawLine(
        Offset(sign * ViewfinderGridPainter._horizonRefOuterHalfSpan, 0.0),
        Offset(sign * ViewfinderGridPainter._horizonRefInnerHalfSpan, 0.0),
        refPaint,
      );
    }

    canvas.rotate(clampedRollDegrees * ViewfinderGridPainter._degreesToRadians);

    final innerHalfSpan = _hasActiveMisalignedRangefinderPatch
        ? (LayoutConstants.rangefinderPatchWidth * 0.5) + LayoutConstants.space4
        : ViewfinderGridPainter._horizonWingInnerHalfSpan;
    final tickPaint = Paint()
      ..color = levelColor.withValues(
        alpha: levelAlpha * ViewfinderGridPainter._horizonInnerTickAlpha,
      )
      ..strokeWidth = ViewfinderGridPainter._horizonInnerTickStrokeWidth;
    for (final sign in const <double>[-1.0, 1.0]) {
      canvas.drawLine(
        Offset(sign * ViewfinderGridPainter._horizonWingOuterHalfSpan, 0.0),
        Offset(sign * innerHalfSpan, 0.0),
        horizonPaint,
      );
      canvas.drawLine(
        Offset(
          sign * innerHalfSpan,
          -ViewfinderGridPainter._horizonInnerTickHalfLen,
        ),
        Offset(
          sign * innerHalfSpan,
          ViewfinderGridPainter._horizonInnerTickHalfLen,
        ),
        tickPaint,
      );
    }
    canvas.restore();
  }

  void _paintPlumbSpiritLevel(Canvas canvas, Size size) {
    final cx = size.width * 0.5;
    final cy = size.height * 0.5;
    final effectiveIsLevel =
        isHorizonLevel ??
        (plumbXNorm.abs() < ViewfinderGridPainter._plumbFallbackThresholdNorm &&
            plumbYNorm.abs() <
                ViewfinderGridPainter._plumbFallbackThresholdNorm);
    const arm = LayoutConstants.plumbCrosshairHalfArm;

    final effectiveBaseTurns = effectiveHorizonBaseTurns(size);
    canvas.save();
    canvas.translate(cx, cy);
    canvas.rotate(effectiveBaseTurns * LayoutConstants.fullCircleRadians);

    if (!effectiveIsLevel) {
      final refPaint = ViewfinderGridPainter._strokePaint(
        FilmicColors.silverHalidePrimary,
        LayoutConstants.plumbRefAlpha,
        LayoutConstants.hairlineThickness,
        StrokeCap.round,
      );
      _drawCrosshairAt(canvas, Offset.zero, arm, refPaint);
    }

    final plumbAlpha = effectiveIsLevel
        ? (isHorizonLevelSettled
              ? LayoutConstants.plumbSettledAlpha
              : LayoutConstants.plumbOkAlpha)
        : LayoutConstants.horizonLevelTiltedAlpha;
    final plumbPaint = ViewfinderGridPainter._strokePaint(
      effectiveIsLevel
          ? FilmicColors.rangefinderGreenOk
          : FilmicColors.silverHalidePrimary,
      plumbAlpha,
      effectiveIsLevel
          ? ViewfinderGridPainter._horizonLevelStrokeWidth
          : LayoutConstants.hairlineThickness,
      StrokeCap.round,
    );
    final dx = effectiveIsLevel
        ? 0.0
        : plumbXNorm.clamp(-1.0, 1.0) * LayoutConstants.plumbMaxOffsetPx;
    final dy = effectiveIsLevel
        ? 0.0
        : plumbYNorm.clamp(-1.0, 1.0) * LayoutConstants.plumbMaxOffsetPx;
    _drawCrosshairAt(canvas, Offset(dx, dy), arm, plumbPaint);
    canvas.restore();
  }

  static void _drawCrosshairAt(
    Canvas canvas,
    Offset center,
    double halfArm,
    Paint paint,
  ) {
    canvas.drawLine(
      Offset(center.dx - halfArm, center.dy),
      Offset(center.dx + halfArm, center.dy),
      paint,
    );
    canvas.drawLine(
      Offset(center.dx, center.dy - halfArm),
      Offset(center.dx, center.dy + halfArm),
      paint,
    );
  }
}
