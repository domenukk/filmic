part of 'filmic_disclosure_and_toggle_widgets.dart';

const double _guideCardFillAlpha = 0.14;
const double _guideSelectedFillAlpha = 0.28;
const double _guideDiagramWidth = 48.0;
const double _guideDiagramHeight = 28.0;
const double _guidePreviewWidth = 80.0;
const double _guidePreviewHeight = 50.0;
const double _guideInlineGlyphWidth = 18.0;
const double _guideInlineGlyphHeight = 11.0;
const double _guideInlineIconSize = 13.0;
const double _guidePreviewRadius = 6.0;

/// Render passes over guide thumbnails (initial pass plus one retry).
const int _guidePreviewRenderPasses = 2;

const double _guideAxisAlpha = 0.24;
const double _guideCurveStrokeWidth = 1.75;
const double _guideAxisStrokeWidth = 0.9;
const double _guideBodyLineHeight = 1.35;
const double _guideOptionDescLineHeight = 1.3;

Offset? _globalCenterOf(BuildContext context) {
  final box = context.findRenderObject();
  if (box is! RenderBox || !box.hasSize) {
    return null;
  }
  return box.localToGlobal(box.size.center(Offset.zero));
}

class _ConceptGuideSheetContent<T> extends StatefulWidget {
  const _ConceptGuideSheetContent({
    required this.title,
    required this.subtitle,
    required this.items,
    required this.activeValue,
    required this.onClose,
    required this.onSelect,
    this.previewSource,
    this.fallbackPreviewScene,
  });

  final String title;
  final String subtitle;
  final List<FilmicConceptGuideItem<T>> items;
  final T activeValue;
  final VoidCallback onClose;
  final ValueChanged<T> onSelect;
  final FilmicConceptPreviewSource? previewSource;
  final SyntheticScenePreset? fallbackPreviewScene;

  @override
  State<_ConceptGuideSheetContent<T>> createState() =>
      _ConceptGuideSheetContentState<T>();
}

class _ConceptGuideSheetContentState<T>
    extends State<_ConceptGuideSheetContent<T>> {
  final Map<String, Uint8List> _previewBmps = <String, Uint8List>{};
  int _resolvedPreviewQuarterTurns = 0;
  bool _disposed = false;

  bool get _hasPreviewRecipes =>
      widget.previewSource != null &&
      widget.fallbackPreviewScene != null &&
      widget.items.any((item) => item.previewRecipe != null);

  @override
  void initState() {
    super.initState();
    if (_hasPreviewRecipes) {
      unawaited(_renderPreviews());
    }
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  Future<void> _renderPreviews() async {
    final fallbackScene = widget.fallbackPreviewScene;
    final previewSource = widget.previewSource;
    if (fallbackScene == null || previewSource == null) {
      return;
    }
    final rawSourceBytes = previewSource.resolvedSourceBytes;
    final candidateQuarterTurns = previewSource.resolvedSourceQuarterTurns;
    final sourceRgb = await FilmicConceptPreviewRenderer.decodeSourceRgb(
      rawSourceBytes,
    );
    if (_disposed || !mounted) {
      return;
    }
    _resolvedPreviewQuarterTurns = sourceRgb != null
        ? candidateQuarterTurns
        : 0;
    // A first-use shader specialization can outlast one worker job timeout on
    // mobile GPUs; the pipeline is cached afterwards, so one more pass fills
    // any thumbnail that missed.
    for (var pass = 0; pass < _guidePreviewRenderPasses; pass += 1) {
      for (final item in widget.items) {
        final recipe = item.previewRecipe;
        if (recipe == null || _previewBmps.containsKey(item.id)) {
          continue;
        }
        final bmp = await FilmicConceptPreviewRenderer.renderVariantBmp(
          worker: previewSource.worker,
          recipe: recipe,
          fallbackScene: fallbackScene,
          sourceRgb: sourceRgb,
        );
        if (_disposed || !mounted) {
          return;
        }
        if (bmp != null) {
          setState(() => _previewBmps[item.id] = bmp);
        }
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final showSubtitle = widget.subtitle.trim().isNotEmpty;
    final reserveThumbSlot = _hasPreviewRecipes;
    return Column(
      key: S92UiPolishKeys.conceptGuideSheet,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Center(
          child: Container(
            key: S92UiPolishKeys.conceptGuideDragHandle,
            width: LayoutConstants.darkroomSheetDragHandleWidth,
            height: LayoutConstants.darkroomSheetDragHandleHeight,
            decoration: BoxDecoration(
              color: FilmicColors.silverHalidePrimary.withValues(
                alpha: LayoutConstants.darkroomSheetDragHandleAlpha,
              ),
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            ),
          ),
        ),
        const SizedBox(height: LayoutConstants.space6),
        Row(
          children: <Widget>[
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Text(
                    widget.title,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontWeight: FontWeight.w700,
                      letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
                    ),
                  ),
                  if (showSubtitle) ...<Widget>[
                    const SizedBox(height: LayoutConstants.space2),
                    Text(
                      widget.subtitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.engravingMuted,
                        height: _guideBodyLineHeight,
                      ),
                    ),
                  ],
                ],
              ),
            ),
            InkWell(
              canRequestFocus: false,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
              onTap: widget.onClose,
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  minWidth: LayoutConstants.minTouchTargetSize,
                  minHeight: LayoutConstants.minTouchTargetSize,
                ),
                child: Center(
                  widthFactor: LayoutConstants.unscaledCropFactor,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: LayoutConstants.space8,
                    ),
                    child: Text(
                      S92UiPolishStrings.guideCloseLabel,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: FilmicColors.brassDialAccent,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: LayoutConstants.space8),
        Flexible(
          child: VerticalEdgeFadeMask(
            child: SingleChildScrollView(
              primary: false,
              padding: const EdgeInsets.symmetric(
                vertical: LayoutConstants.space4,
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  for (final (idx, item) in widget.items.indexed) ...<Widget>[
                    if (idx > 0) const SizedBox(height: LayoutConstants.space6),
                    _ConceptGuideOptionTile<T>(
                      item: item,
                      isSelected: item.value == widget.activeValue,
                      previewBmpBytes: _previewBmps[item.id],
                      previewQuarterTurns: _resolvedPreviewQuarterTurns,
                      reservePreviewSlot: reserveThumbSlot,
                      onTap: () => widget.onSelect(item.value),
                    ),
                  ],
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _ConceptGuideOptionTile<T> extends StatelessWidget {
  const _ConceptGuideOptionTile({
    required this.item,
    required this.isSelected,
    required this.onTap,
    this.previewBmpBytes,
    this.previewQuarterTurns = 0,
    this.reservePreviewSlot = false,
  });

  final FilmicConceptGuideItem<T> item;
  final bool isSelected;
  final VoidCallback onTap;
  final Uint8List? previewBmpBytes;

  /// See [FilmicConceptPreviewSource.sourceQuarterTurns].
  final int previewQuarterTurns;
  final bool reservePreviewSlot;

  @override
  Widget build(BuildContext context) {
    final thumbBytes = previewBmpBytes;
    final hasThumb = thumbBytes != null && thumbBytes.isNotEmpty;
    final curveColor = isSelected
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;
    final diagramPlaceholder = ColoredBox(
      color: FilmicColors.obsidianChassis,
      child: Center(
        child: SizedBox(
          width: _guideDiagramWidth,
          height: _guideDiagramHeight,
          child: CustomPaint(
            painter: _MiniSvgCurveDiagramPainter(
              curvePathData: item.diagramSvgPath,
              curveColor: curveColor,
              showAxes: item.showAxes,
            ),
          ),
        ),
      ),
    );
    return InkWell(
      key: S92UiPolishKeys.conceptGuideOption(item.id),
      canRequestFocus: false,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
      onTap: onTap,
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          color: isSelected
              ? FilmicColors.brassDialAccent.withValues(
                  alpha: _guideSelectedFillAlpha,
                )
              : FilmicColors.vulcaniteSurface.withValues(
                  alpha: _guideCardFillAlpha,
                ),
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space10,
            vertical: LayoutConstants.space8,
          ),
          child: Row(
            children: <Widget>[
              if (reservePreviewSlot)
                ClipRRect(
                  borderRadius: BorderRadius.circular(_guidePreviewRadius),
                  child: SizedBox(
                    width: _guidePreviewWidth,
                    height: _guidePreviewHeight,
                    child: hasThumb
                        ? RotatedBox(
                            quarterTurns: previewQuarterTurns,
                            child: Image.memory(
                              thumbBytes,
                              key: S92UiPolishKeys.conceptGuidePreviewThumb(
                                item.id,
                              ),
                              fit: BoxFit.cover,
                              gaplessPlayback: true,
                              filterQuality: FilterQuality.medium,
                              frameBuilder:
                                  (
                                    context,
                                    child,
                                    frame,
                                    wasSynchronouslyLoaded,
                                  ) => (wasSynchronouslyLoaded || frame != null)
                                  ? child
                                  : RotatedBox(
                                      quarterTurns: -previewQuarterTurns,
                                      child: diagramPlaceholder,
                                    ),
                            ),
                          )
                        : diagramPlaceholder,
                  ),
                )
              else
                SizedBox(
                  width: _guideDiagramWidth,
                  height: _guideDiagramHeight,
                  child: CustomPaint(
                    painter: _MiniSvgCurveDiagramPainter(
                      curvePathData: item.diagramSvgPath,
                      curveColor: curveColor,
                      showAxes: item.showAxes,
                    ),
                  ),
                ),
              const SizedBox(width: LayoutConstants.space12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Flexible(
                          child: Text(
                            item.title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: FilmicColors.silverHalidePrimary,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                        ),
                        if (hasThumb) ...<Widget>[
                          const SizedBox(width: LayoutConstants.space6),
                          if (item.showAxes)
                            SizedBox(
                              width: _guideInlineGlyphWidth,
                              height: _guideInlineGlyphHeight,
                              child: CustomPaint(
                                painter: _MiniSvgCurveDiagramPainter(
                                  curvePathData: item.diagramSvgPath,
                                  curveColor: curveColor,
                                  showAxes: false,
                                ),
                              ),
                            )
                          else
                            FilmicHairlineSvgGlyph(
                              svgPathData: item.diagramSvgPath,
                              size: _guideInlineIconSize,
                              color: curveColor,
                            ),
                        ],
                        if (item.isDefault) ...<Widget>[
                          const SizedBox(width: LayoutConstants.space6),
                          Text(
                            S92UiPolishStrings.defaultBadgeLabel,
                            style: FilmicTheme.microEngravedStyle.copyWith(
                              color: FilmicColors.brassDialAccent,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ],
                      ],
                    ),
                    const SizedBox(height: LayoutConstants.space2),
                    Text(
                      item.description,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: FilmicTheme.microEngravedStyle.copyWith(
                        color: FilmicColors.seleniumSecondary,
                        height: _guideOptionDescLineHeight,
                      ),
                    ),
                  ],
                ),
              ),
              if (isSelected) ...<Widget>[
                const SizedBox(width: LayoutConstants.space8),
                const FilmicHairlineSvgGlyph(
                  svgPathData: FilmicSpectralAndLutSvgPaths.qaPassPath,
                  size: _rowIconSize,
                  color: FilmicColors.brassDialAccent,
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _MiniSvgCurveDiagramPainter extends CustomPainter {
  const _MiniSvgCurveDiagramPainter({
    required this.curvePathData,
    required this.curveColor,
    required this.showAxes,
  });

  final String curvePathData;
  final Color curveColor;
  final bool showAxes;

  @override
  void paint(Canvas canvas, Size size) {
    if (showAxes) {
      final axisPath = FilmicSvgPathSpecs.parseToScaledPath(
        FilmicSpectralAndLutSvgPaths.guideAxesPath,
        size,
      );
      canvas.drawPath(
        axisPath,
        Paint()
          ..color = FilmicColors.silverHalidePrimary.withValues(
            alpha: _guideAxisAlpha,
          )
          ..style = PaintingStyle.stroke
          ..strokeWidth = _guideAxisStrokeWidth
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round
          ..isAntiAlias = true,
      );
    }
    final curvePath = FilmicSvgPathSpecs.parseToScaledPath(curvePathData, size);
    canvas.drawPath(
      curvePath,
      Paint()
        ..color = curveColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = _guideCurveStrokeWidth
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round
        ..isAntiAlias = true,
    );
  }

  @override
  bool shouldRepaint(_MiniSvgCurveDiagramPainter oldDelegate) =>
      oldDelegate.curvePathData != curvePathData ||
      oldDelegate.curveColor != curveColor ||
      oldDelegate.showAxes != showAxes;
}
