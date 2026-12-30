part of 'video_timeline_scrubber.dart';

/// Height of [_VideoMotionAndSpeedDrawer] when expanded below the video ruler.
const double kVideoMotionDrawerHeight = LayoutConstants.minTouchTargetSize;

/// Tracks whether [_VideoMotionAndSpeedDrawer] is currently expanded so phone
/// portrait Film Lab can reserve exact canvas clearance above the sheet.
final ValueNotifier<bool> videoMotionDrawerOpenNotifier = ValueNotifier<bool>(
  false,
);

/// Active single-row submode inside [_VideoMotionAndSpeedDrawer] so the control
/// strip stays a clean single row over the preview.
enum _VideoMotionSubmode { speed, crop }

/// Compact single-row (`44dp`) borderless drawer below
/// [VideoTimelineScrubberBar] for non-destructive playback speed (`0.5×`..`2×`),
/// compact `[`/`]` trim buttons, and keyframable Vernier crop/pan motion.
class _VideoMotionAndSpeedDrawer extends StatefulWidget {
  const _VideoMotionAndSpeedDrawer({
    required this.clip,
    this.onSelectSpeed,
    this.onUpdateReframe,
    this.onScrubbingChanged,
    this.compactTrimActions = const <Widget>[],
  });

  final VideoRollItem clip;
  final ValueChanged<double>? onSelectSpeed;
  final void Function({double? cropZoom, double? panX, double? panY})?
  onUpdateReframe;
  final ValueChanged<bool>? onScrubbingChanged;
  final List<Widget> compactTrimActions;

  @override
  State<_VideoMotionAndSpeedDrawer> createState() =>
      _VideoMotionAndSpeedDrawerState();
}

class _VideoMotionAndSpeedDrawerState
    extends State<_VideoMotionAndSpeedDrawer> {
  static const double _stripRowHeight = kVideoMotionDrawerHeight;
  static const double _compactZoomLabelWidth = 46.0;
  static const double _minPillTouchHeight = 40.0;

  _VideoMotionSubmode _submode = _VideoMotionSubmode.speed;
  bool _isSliderScrubbing = false;

  void _setSliderScrubbing(bool active) {
    if (_isSliderScrubbing == active) return;
    _isSliderScrubbing = active;
    widget.onScrubbingChanged?.call(active);
  }

  void _endSliderScrubIfActive() => _setSliderScrubbing(false);

  void _handleActiveDialScrubChanged() {
    final active = activeDialScrubNotifier.value;
    final canCrop =
        widget.onUpdateReframe != null &&
        (_submode == _VideoMotionSubmode.crop || widget.onSelectSpeed == null);
    final isZoomScrubbing =
        canCrop && active?.label == FilmicFilmLabStrings.videoZoomRowLabel;
    _setSliderScrubbing(isZoomScrubbing);
  }

  void _selectSubmode(_VideoMotionSubmode mode) {
    if (_submode == mode) return;
    _endSliderScrubIfActive();
    setState(() => _submode = mode);
  }

  @override
  void initState() {
    super.initState();
    if (widget.onSelectSpeed == null && widget.onUpdateReframe != null) {
      _submode = _VideoMotionSubmode.crop;
    }
    activeDialScrubNotifier.addListener(_handleActiveDialScrubChanged);
  }

  @override
  void didUpdateWidget(covariant _VideoMotionAndSpeedDrawer oldWidget) {
    super.didUpdateWidget(oldWidget);
    final canShowCrop =
        widget.onUpdateReframe != null &&
        (_submode == _VideoMotionSubmode.crop || widget.onSelectSpeed == null);
    if (!canShowCrop) {
      _endSliderScrubIfActive();
    }
  }

  @override
  void dispose() {
    activeDialScrubNotifier.removeListener(_handleActiveDialScrubChanged);
    _endSliderScrubIfActive();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final canSpeed = widget.onSelectSpeed != null;
    final canCrop = widget.onUpdateReframe != null;
    final hasSpeedOrCrop = canSpeed || canCrop;
    final effectiveMode = (_submode == _VideoMotionSubmode.speed && canSpeed)
        ? _VideoMotionSubmode.speed
        : _VideoMotionSubmode.crop;
    final reframe = widget.clip.reframe;
    final hasNonIdentityReframe = !reframe.isIdentity;
    final clampedZoom = reframe.cropZoom.clamp(
      VideoFrameReframe.minZoom,
      VideoFrameReframe.maxZoom,
    );

    return Padding(
      key: FilmicFilmLabKeys.videoMotionSpeedStrip,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space8),
      child: SizedBox(
        height: _stripRowHeight,
        child: Row(
          children: <Widget>[
            if (canSpeed && canCrop) ...<Widget>[
              _buildModeTab(
                tabKey: FilmicFilmLabKeys.videoSpeedModeTab,
                label: FilmicFilmLabStrings.videoSpeedRowLabel,
                selected: effectiveMode == _VideoMotionSubmode.speed,
                hasModification: widget.clip.hasCustomSpeed,
                onTap: () => _selectSubmode(_VideoMotionSubmode.speed),
              ),
              const SizedBox(width: LayoutConstants.space4),
              _buildModeTab(
                tabKey: FilmicFilmLabKeys.videoZoomModeTab,
                label: FilmicFilmLabStrings.videoZoomRowLabel,
                selected: effectiveMode == _VideoMotionSubmode.crop,
                hasModification: hasNonIdentityReframe,
                onTap: () => _selectSubmode(_VideoMotionSubmode.crop),
              ),
              const SizedBox(width: LayoutConstants.space6),
            ] else if (canSpeed)
              Padding(
                padding: const EdgeInsets.only(right: LayoutConstants.space8),
                child: Text(
                  FilmicFilmLabStrings.videoSpeedRowLabel,
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
              ),
            if (hasSpeedOrCrop)
              Expanded(
                child: effectiveMode == _VideoMotionSubmode.speed
                    ? LayoutBuilder(
                        builder: (context, speedConstraints) => FittedBox(
                          fit: BoxFit.scaleDown,
                          alignment: Alignment.centerLeft,
                          child: ConstrainedBox(
                            constraints: BoxConstraints(
                              minWidth: speedConstraints.maxWidth,
                            ),
                            child: Row(
                              mainAxisAlignment: MainAxisAlignment.spaceBetween,
                              children: <Widget>[
                                for (final preset
                                    in VideoPlaybackSpeedPreset.values)
                                  _buildSpeedChoice(preset),
                              ],
                            ),
                          ),
                        ),
                      )
                    : Row(
                        children: <Widget>[
                          Expanded(
                            child: TactileDialRow(
                              dialKey: FilmicFilmLabKeys.videoCropZoomSlider,
                              label: FilmicFilmLabStrings.videoZoomRowLabel,
                              iconKind: DialParameterIconKind.cropZoom,
                              labelWidth: _compactZoomLabelWidth,
                              value: clampedZoom,
                              min: VideoFrameReframe.minZoom,
                              max: VideoFrameReframe.maxZoom,
                              step: LayoutConstants.editCropSliderStep,
                              defaultValue: VideoFrameReframe.minZoom,
                              accentColor: hasNonIdentityReframe
                                  ? FilmicColors.brassDialAccent
                                  : FilmicColors.silverHalidePrimary,
                              showsAlignmentGridOnScrub: true,
                              formatted: DialReadoutFormat.multiplier(
                                clampedZoom,
                              ),
                              formatValue: DialReadoutFormat.multiplier,
                              onChanged: (v) =>
                                  widget.onUpdateReframe?.call(cropZoom: v),
                            ),
                          ),
                          if (hasNonIdentityReframe)
                            Semantics(
                              button: true,
                              label:
                                  FilmicFilmLabStrings.videoReframeResetTooltip,
                              child: Tooltip(
                                message: FilmicFilmLabStrings
                                    .videoReframeResetTooltip,
                                excludeFromSemantics: true,
                                preferBelow: false,
                                child: InkWell(
                                  key:
                                      FilmicFilmLabKeys.videoReframeResetButton,
                                  canRequestFocus: false,
                                  customBorder: const CircleBorder(),
                                  onTap: () {
                                    unawaited(
                                      FilmicHapticService.instance
                                          .triggerDetent(),
                                    );
                                    widget.onUpdateReframe?.call(
                                      cropZoom: VideoFrameReframe.minZoom,
                                      panX: 0.0,
                                      panY: 0.0,
                                    );
                                  },
                                  child: const SizedBox.square(
                                    dimension:
                                        LayoutConstants.minTouchTargetSize,
                                    child: Center(
                                      child: ResetRecipeVectorIcon(
                                        size: LayoutConstants.inlineIconSize,
                                        color: FilmicColors.seleniumSecondary,
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                        ],
                      ),
              ),
            if (widget.compactTrimActions.isNotEmpty &&
                (!hasSpeedOrCrop ||
                    effectiveMode == _VideoMotionSubmode.speed)) ...<Widget>[
              if (hasSpeedOrCrop) const SizedBox(width: LayoutConstants.space2),
              ...widget.compactTrimActions,
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildModeTab({
    required Key tabKey,
    required String label,
    required bool selected,
    required bool hasModification,
    required VoidCallback onTap,
  }) {
    final color = hasModification
        ? FilmicColors.brassDialAccent
        : (selected
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary);
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      excludeSemantics: true,
      child: InkWell(
        key: tabKey,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: () {
          unawaited(FilmicHapticService.instance.triggerDetent());
          onTap();
        },
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: _minPillTouchHeight),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Text(
                    label,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: color,
                      fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(isActive: selected),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildSpeedChoice(VideoPlaybackSpeedPreset preset) {
    final isSelected =
        (widget.clip.playbackSpeed - preset.multiplier).abs() <=
        VideoPlaybackSpeedPreset.identityEpsilon;
    return Semantics(
      button: true,
      selected: isSelected,
      label: '${FilmicFilmLabStrings.videoSpeedRowLabel} ${preset.label}',
      excludeSemantics: true,
      child: InkWell(
        key: FilmicFilmLabKeys.videoSpeedPresetButton(preset.name),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: () {
          unawaited(FilmicHapticService.instance.triggerDetent());
          widget.onSelectSpeed?.call(preset.multiplier);
        },
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: _minPillTouchHeight),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space4,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              child: Text(
                preset.label,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: isSelected
                      ? (preset == VideoPlaybackSpeedPreset.normal
                            ? FilmicColors.silverHalidePrimary
                            : FilmicColors.brassDialAccent)
                      : FilmicColors.seleniumSecondary,
                  fontWeight: isSelected ? FontWeight.w700 : FontWeight.w500,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Minimal monochrome frame-motion / speed vector icon matching the Film Lab bar.
class _VideoMotionIconPainter extends CustomPainter {
  const _VideoMotionIconPainter({required this.color});

  static const double _strokeWidth = 1.4;
  static const double _cornerRadius = 2.0;
  static const double _outerInset = 1.6;
  static const double _innerScale = 0.56;

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final outer = Rect.fromLTWH(
      _outerInset,
      _outerInset,
      size.width - 2.0 * _outerInset,
      size.height - 2.0 * _outerInset,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(outer, const Radius.circular(_cornerRadius)),
      paint,
    );
    final innerW = outer.width * _innerScale;
    final innerH = outer.height * _innerScale;
    final inner = Rect.fromLTWH(
      outer.right - innerW,
      outer.top,
      innerW,
      innerH,
    );
    canvas.drawLine(inner.bottomLeft, inner.bottomRight, paint);
    canvas.drawLine(inner.topLeft, inner.bottomLeft, paint);
  }

  @override
  bool shouldRepaint(covariant _VideoMotionIconPainter oldDelegate) =>
      oldDelegate.color != color;
}

class _KeyframeDiamondIconPainter extends CustomPainter {
  const _KeyframeDiamondIconPainter({
    required this.isPinned,
    required this.hasAnyKeyframes,
  });

  static const double _radiusFactor = 0.36;
  static const double _strokeWidth = 1.45;
  static const double _plusHalfLen = 2.2;

  final bool isPinned;
  final bool hasAnyKeyframes;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final c = Offset(size.width * 0.5, size.height * 0.5);
    final r = size.shortestSide * _radiusFactor;
    final diamond = Path()
      ..moveTo(c.dx, c.dy - r)
      ..lineTo(c.dx + r, c.dy)
      ..lineTo(c.dx, c.dy + r)
      ..lineTo(c.dx - r, c.dy)
      ..close();

    if (isPinned) {
      canvas.drawPath(
        diamond,
        Paint()
          ..color = FilmicColors.brassDialAccent
          ..style = PaintingStyle.fill,
      );
      return;
    }
    final strokeColor = hasAnyKeyframes
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    final strokePaint = Paint()
      ..color = strokeColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = _strokeWidth
      ..strokeJoin = StrokeJoin.round
      ..strokeCap = StrokeCap.round;
    canvas.drawPath(diamond, strokePaint);
    canvas.drawLine(
      Offset(c.dx - _plusHalfLen, c.dy),
      Offset(c.dx + _plusHalfLen, c.dy),
      strokePaint,
    );
    canvas.drawLine(
      Offset(c.dx, c.dy - _plusHalfLen),
      Offset(c.dx, c.dy + _plusHalfLen),
      strokePaint,
    );
  }

  @override
  bool shouldRepaint(covariant _KeyframeDiamondIconPainter oldDelegate) =>
      oldDelegate.isPinned != isPinned ||
      oldDelegate.hasAnyKeyframes != hasAnyKeyframes;
}

/// Compact borderless single-row (`28dp`) per-keyframe easing selector
/// (`Linear`, `Step`, `Ease In`, `Ease Out`, `Smooth`) shown when the playhead
/// is parked on a pinned `◆` keyframe.
class _KeyframeEasingSelectorStrip extends StatelessWidget {
  const _KeyframeEasingSelectorStrip({
    required this.selectedEasing,
    required this.onSelectEasing,
  });

  static const double _rowHeight = 40.0;

  final KeyframeEasing selectedEasing;
  final ValueChanged<KeyframeEasing> onSelectEasing;

  @override
  Widget build(BuildContext context) {
    return Padding(
      key: S79GradingKeys.videoKeyframeEasingRow,
      padding: const EdgeInsets.symmetric(horizontal: LayoutConstants.space10),
      child: SizedBox(
        height: _rowHeight,
        child: Row(
          children: <Widget>[
            Text(
              S79GradingStrings.keyframeEaseRowLabel,
              maxLines: 1,
              softWrap: false,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.seleniumSecondary,
              ),
            ),
            const SizedBox(width: LayoutConstants.space8),
            Expanded(
              child: LayoutBuilder(
                builder: (context, constraints) => FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: ConstrainedBox(
                    constraints: BoxConstraints(minWidth: constraints.maxWidth),
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: <Widget>[
                        for (final easing in KeyframeEasing.values)
                          _buildEasingChoice(easing),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildEasingChoice(KeyframeEasing easing) {
    final isSelected = easing == selectedEasing;
    return Semantics(
      button: true,
      selected: isSelected,
      label: '${S79GradingStrings.keyframeEaseRowLabel} ${easing.shortLabel}',
      excludeSemantics: true,
      child: InkWell(
        key: S79GradingKeys.videoKeyframeEasingChip(easing.name),
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: () {
          unawaited(FilmicHapticService.instance.triggerDetent());
          onSelectEasing(easing);
        },
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: _rowHeight),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Text(
                    easing.shortLabel,
                    maxLines: 1,
                    softWrap: false,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: isSelected
                          ? FilmicColors.silverHalidePrimary
                          : FilmicColors.seleniumSecondary,
                      fontWeight: isSelected
                          ? FontWeight.w700
                          : FontWeight.w500,
                    ),
                  ),
                  const SizedBox(height: LayoutConstants.proToolsTallyGap),
                  FilmicBrassTally(isActive: isSelected),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Minimal monochrome cut-in (`[`) or cut-out (`]`) film-splice bracket icon.
class _TrimBracketIconPainter extends CustomPainter {
  const _TrimBracketIconPainter({
    required this.isStartBracket,
    required this.color,
  });

  static const double _verticalInsetFactor = 0.20;
  static const double _horizontalInsetFactor = 0.30;
  static const double _armFactor = 0.24;

  final bool isStartBracket;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final top = size.height * _verticalInsetFactor;
    final bottom = size.height * (1.0 - _verticalInsetFactor);
    final arm = size.width * _armFactor;
    final spineX = isStartBracket
        ? size.width * _horizontalInsetFactor
        : size.width * (1.0 - _horizontalInsetFactor);
    final tipX = isStartBracket ? spineX + arm : spineX - arm;
    final path = Path()
      ..moveTo(tipX, top)
      ..lineTo(spineX, top)
      ..lineTo(spineX, bottom)
      ..lineTo(tipX, bottom);
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = LayoutConstants.vectorIconStrokeWidth
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(covariant _TrimBracketIconPainter oldDelegate) =>
      oldDelegate.isStartBracket != isStartBracket ||
      oldDelegate.color != color;
}

class _VideoTimelineRulerPainter extends CustomPainter {
  const _VideoTimelineRulerPainter({
    required this.fraction,
    required this.keyframeFractions,
    this.trimStartFraction = 0.0,
    this.trimEndFraction = 1.0,
  });

  static const int _tickCount = 24;
  static const double _minorTickHalfHeight = 3.0;
  static const double _majorTickHalfHeight = 5.5;
  static const double _needleHalfHeight = 9.0;
  static const double _needleStrokeWidth = 2.0;
  static const double _trackStrokeWidth = 1.5;
  static const double _tickStrokeWidth = 1.0;
  static const double _unplayedTickAlpha = 0.28;
  static const double _playedTickAlpha = 0.70;
  static const double _trimmedOutTickAlpha = 0.12;
  static const double _trimBandFillAlpha = 0.14;
  static const double _trimBracketHalfHeight = 7.0;
  static const double _trimBracketWidth = 3.5;
  static const double _trimBracketStroke = 1.7;
  static const double _trimEndpointEpsilon = 0.005;
  static const double _diamondRadius = 4.2;

  final double fraction;
  final List<double> keyframeFractions;
  final double trimStartFraction;
  final double trimEndFraction;

  bool get _hasTrim =>
      trimStartFraction > _trimEndpointEpsilon ||
      trimEndFraction < 1.0 - _trimEndpointEpsilon;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0 || size.height <= 0) {
      return;
    }
    final midY = size.height * 0.5;
    final playX = (size.width * fraction.clamp(0.0, 1.0)).clamp(
      0.0,
      size.width,
    );
    final trimIn = trimStartFraction.clamp(0.0, 1.0);
    final trimOut = trimEndFraction.clamp(trimIn, 1.0);

    if (_hasTrim) {
      final inX = (size.width * trimIn).clamp(0.0, size.width);
      final outX = (size.width * trimOut).clamp(inX, size.width);
      canvas.drawRect(
        Rect.fromLTRB(
          inX,
          midY - _trimBracketHalfHeight,
          outX,
          midY + _trimBracketHalfHeight,
        ),
        Paint()
          ..color = FilmicColors.brassDialAccent.withValues(
            alpha: _trimBandFillAlpha,
          ),
      );
    }

    final basePaint = Paint()
      ..color = FilmicColors.matteHairlineBorder
      ..strokeWidth = _trackStrokeWidth
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(Offset(0.0, midY), Offset(size.width, midY), basePaint);

    final tickPaint = Paint()
      ..strokeWidth = _tickStrokeWidth
      ..strokeCap = StrokeCap.round;
    for (var i = 0; i <= _tickCount; i++) {
      final t = i / _tickCount;
      final x = t * size.width;
      final isMajor = i % 6 == 0;
      final halfH = isMajor ? _majorTickHalfHeight : _minorTickHalfHeight;
      final outsideTrim = _hasTrim && (t < trimIn || t > trimOut);
      tickPaint.color = FilmicColors.silverHalidePrimary.withValues(
        alpha: outsideTrim
            ? _trimmedOutTickAlpha
            : (t <= fraction ? _playedTickAlpha : _unplayedTickAlpha),
      );
      canvas.drawLine(
        Offset(x, midY - halfH),
        Offset(x, midY + halfH),
        tickPaint,
      );
    }

    if (playX > 0.0) {
      canvas.drawLine(
        Offset(0.0, midY),
        Offset(playX, midY),
        Paint()
          ..color = FilmicColors.silverHalidePrimary
          ..strokeWidth = _trackStrokeWidth
          ..strokeCap = StrokeCap.round,
      );
    }

    if (_hasTrim) {
      final inX = (size.width * trimIn).clamp(0.0, size.width);
      final outX = (size.width * trimOut).clamp(inX, size.width);
      final bracketPaint = Paint()
        ..color = FilmicColors.brassDialAccent
        ..strokeWidth = _trimBracketStroke
        ..style = PaintingStyle.stroke
        ..strokeCap = StrokeCap.round;
      final inBracket = Path()
        ..moveTo(inX + _trimBracketWidth, midY - _trimBracketHalfHeight)
        ..lineTo(inX, midY - _trimBracketHalfHeight)
        ..lineTo(inX, midY + _trimBracketHalfHeight)
        ..lineTo(inX + _trimBracketWidth, midY + _trimBracketHalfHeight);
      final outBracket = Path()
        ..moveTo(outX - _trimBracketWidth, midY - _trimBracketHalfHeight)
        ..lineTo(outX, midY - _trimBracketHalfHeight)
        ..lineTo(outX, midY + _trimBracketHalfHeight)
        ..lineTo(outX - _trimBracketWidth, midY + _trimBracketHalfHeight);
      canvas
        ..drawPath(inBracket, bracketPaint)
        ..drawPath(outBracket, bracketPaint);
    }

    // Draw brass keyframe crossfade diamonds along the timeline ruler.
    final kfFill = Paint()
      ..color = FilmicColors.brassDialAccent
      ..style = PaintingStyle.fill;
    final kfOutline = Paint()
      ..color = FilmicColors.obsidianChassis
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.2;
    for (final kf in keyframeFractions) {
      final kx = (size.width * kf.clamp(0.0, 1.0)).clamp(0.0, size.width);
      final diamond = Path()
        ..moveTo(kx, midY - _diamondRadius)
        ..lineTo(kx + _diamondRadius, midY)
        ..lineTo(kx, midY + _diamondRadius)
        ..lineTo(kx - _diamondRadius, midY)
        ..close();
      canvas.drawPath(diamond, kfFill);
      canvas.drawPath(diamond, kfOutline);
    }

    canvas.drawLine(
      Offset(playX, midY - _needleHalfHeight),
      Offset(playX, midY + _needleHalfHeight),
      Paint()
        ..color = FilmicColors.brassDialAccent
        ..strokeWidth = _needleStrokeWidth
        ..strokeCap = StrokeCap.round,
    );
  }

  @override
  bool shouldRepaint(covariant _VideoTimelineRulerPainter oldDelegate) =>
      oldDelegate.fraction != fraction ||
      oldDelegate.trimStartFraction != trimStartFraction ||
      oldDelegate.trimEndFraction != trimEndFraction ||
      oldDelegate.keyframeFractions.length != keyframeFractions.length;
}
