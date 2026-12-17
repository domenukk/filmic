part of 'photo_frame_swipe_picker.dart';

/// Realistic framed photo visual used in both the Settings miniature carousel
/// and the full-size swipeable `PageView` frame picker sheet.
class PhotoFramePreviewArtwork extends StatelessWidget {
  const PhotoFramePreviewArtwork({
    super.key,
    required this.preset,
    required this.frameConfig,
    this.samplePreviewBytes,
    this.sampleMetadata,
    required this.isLargePreview,
  });

  final PhotoFramePreset preset;
  final PhotoFrameConfig frameConfig;
  final Uint8List? samplePreviewBytes;
  final PhotoFrameSampleMetadata? sampleMetadata;
  final bool isLargePreview;

  PhotoFrameSampleMetadata get _resolvedMetadata =>
      sampleMetadata ??
      (samplePreviewBytes != null
          ? PhotoFrameSampleMetadata.fallback
              .withPreviewBytes(samplePreviewBytes)
          : PhotoFrameSampleMetadata.fallback);

  static const double _gallerySideInsetFrac = 0.11;
  static const double _galleryTopInsetFrac = 0.10;
  static const double _galleryBottomInsetFrac = 0.22;
  static const double _instantSideInsetFrac = 0.08;
  static const double _instantTopInsetFrac = 0.08;
  static const double _instantBottomInsetFrac = 0.28;
  static const double _rebateSideInsetFrac = 0.06;
  static const double _rebateTrackFrac = 0.17;
  static const double _rebateLargeBottomTrackFrac = 0.25;
  static const double _rebateBottomTextBandFrac = 0.44;
  static const double _largeTitleFontSize = 9.5;
  static const double _largeMetaFontSize = 7.5;
  static const double _rebateEdgeFontSize = 7.0;

  bool get _hasLargeRebateEdgeText =>
      isLargePreview &&
      preset == PhotoFramePreset.filmRebate35mm &&
      (frameConfig.showFilmSimulation || frameConfig.showCaptionLabel);

  EdgeInsets _photoWindowInsets(Size size) => switch (preset) {
        PhotoFramePreset.off => EdgeInsets.zero,
        PhotoFramePreset.galleryWhite ||
        PhotoFramePreset.obsidianMatte =>
          EdgeInsets.fromLTRB(
            size.width * _gallerySideInsetFrac,
            size.height * _galleryTopInsetFrac,
            size.width * _gallerySideInsetFrac,
            size.height * _galleryBottomInsetFrac,
          ),
        PhotoFramePreset.instantCaption => EdgeInsets.fromLTRB(
            size.width * _instantSideInsetFrac,
            size.height * _instantTopInsetFrac,
            size.width * _instantSideInsetFrac,
            size.height * _instantBottomInsetFrac,
          ),
        PhotoFramePreset.filmRebate35mm => EdgeInsets.fromLTRB(
            size.width * _rebateSideInsetFrac,
            size.height * _rebateTrackFrac,
            size.width * _rebateSideInsetFrac,
            size.height *
                (_hasLargeRebateEdgeText
                    ? _rebateLargeBottomTrackFrac
                    : _rebateTrackFrac),
          ),
      };

  Widget _buildPhotoWindowContent(PhotoFrameSampleMetadata metadata) {
    final bytes = metadata.previewBytes;
    if (bytes != null && bytes.isNotEmpty) {
      return GaplessBmpImage(
        bmpBytes: bytes,
        fit: BoxFit.cover,
        checkImageCache: true,
      );
    }
    return const CustomPaint(
      painter: _MonochromeHorizonSamplePainter(),
      child: SizedBox.expand(),
    );
  }

  Widget _buildLargeFooterMetadata({
    required PhotoFrameSampleMetadata metadata,
    required double footerHeight,
    required double horizontalInset,
  }) {
    final isLightPaper = preset == PhotoFramePreset.galleryWhite ||
        preset == PhotoFramePreset.instantCaption;
    final primaryInk =
        isLightPaper ? _galleryInkPrimary : FilmicColors.silverHalidePrimary;
    final secondaryInk =
        isLightPaper ? _galleryInkSecondary : FilmicColors.seleniumSecondary;
    final lines = <Widget>[
      if (frameConfig.showFilmSimulation)
        Text(
          metadata.stockName,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: primaryInk,
            fontSize: _largeTitleFontSize,
            fontWeight: FontWeight.w700,
          ),
        ),
      if (frameConfig.showExposureMetadata)
        Text(
          metadata.exifLine,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: secondaryInk,
            fontSize: _largeMetaFontSize,
          ),
        ),
      if (frameConfig.showCaptionLabel)
        Text(
          metadata.captionLine,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.microEngravedStyle.copyWith(
            color: secondaryInk,
            fontSize: _largeMetaFontSize,
          ),
        ),
    ];
    return Positioned(
      left: horizontalInset,
      right: horizontalInset,
      bottom: 0.0,
      height: footerHeight,
      child: Center(
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: lines,
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final metadata = _resolvedMetadata;
    final cornerRadius =
        isLargePreview ? _frameCornerRadiusLarge : _frameCornerRadiusMini;
    return LayoutBuilder(
      builder: (context, constraints) {
        final size = constraints.biggest;
        final insets = _photoWindowInsets(size);
        return ClipRRect(
          borderRadius: BorderRadius.circular(cornerRadius),
          child: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              CustomPaint(
                painter: _PhotoFrameBackingPainter(
                  preset: preset,
                  photoInsets: insets,
                  showFooterLines: !isLargePreview &&
                      (frameConfig.showFilmSimulation ||
                          frameConfig.showExposureMetadata ||
                          frameConfig.showCaptionLabel),
                  separateBottomRebateSprockets: _hasLargeRebateEdgeText,
                ),
              ),
              Positioned(
                left: insets.left,
                top: insets.top,
                right: insets.right,
                bottom: insets.bottom,
                child: ClipRect(child: _buildPhotoWindowContent(metadata)),
              ),
              CustomPaint(
                painter: _PhotoFrameOverlayDetailPainter(
                  preset: preset,
                  photoInsets: insets,
                  isLargePreview: isLargePreview,
                ),
              ),
              if (isLargePreview &&
                  (preset == PhotoFramePreset.galleryWhite ||
                      preset == PhotoFramePreset.obsidianMatte ||
                      preset == PhotoFramePreset.instantCaption))
                _buildLargeFooterMetadata(
                  metadata: metadata,
                  footerHeight: insets.bottom,
                  horizontalInset: insets.left,
                ),
              if (_hasLargeRebateEdgeText)
                Positioned(
                  left: insets.left,
                  right: insets.right,
                  top: size.height - insets.bottom,
                  height: insets.bottom * _rebateBottomTextBandFrac,
                  child: Align(
                    alignment: Alignment.center,
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: SizedBox(
                        width: math.max(
                          0.0,
                          size.width - insets.left - insets.right,
                        ),
                        child: Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: <Widget>[
                            Flexible(
                              child: frameConfig.showFilmSimulation
                                  ? Text(
                                      metadata.stockName.toUpperCase(),
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: FilmicTheme.microEngravedStyle
                                          .copyWith(
                                        color: _rebateEdgeAmber,
                                        fontSize: _rebateEdgeFontSize,
                                        fontWeight: FontWeight.w700,
                                        height: 1.0,
                                      ),
                                    )
                                  : const SizedBox.shrink(),
                            ),
                            if (frameConfig.showFilmSimulation &&
                                frameConfig.showCaptionLabel)
                              const SizedBox(width: LayoutConstants.space8),
                            Flexible(
                              child: frameConfig.showCaptionLabel
                                  ? Text(
                                      metadata.rebateEdgeLabel,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      textAlign: TextAlign.end,
                                      style: FilmicTheme.microEngravedStyle
                                          .copyWith(
                                        color: _rebateEdgeAmber,
                                        fontSize: _rebateEdgeFontSize,
                                        fontWeight: FontWeight.w700,
                                        height: 1.0,
                                      ),
                                    )
                                  : const SizedBox.shrink(),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          ),
        );
      },
    );
  }
}

class _PhotoFrameBackingPainter extends CustomPainter {
  const _PhotoFrameBackingPainter({
    required this.preset,
    required this.photoInsets,
    required this.showFooterLines,
    this.separateBottomRebateSprockets = false,
  });

  static const double _footerPrimaryRuleFrac = 0.42;
  static const double _footerSecondaryRuleFrac = 0.28;
  static const double _footerRuleStroke = 1.1;
  static const double _footerPrimaryYFrac = 0.38;
  static const double _footerSecondaryYFrac = 0.68;
  static const double _rebateSprocketRadius = 1.2;
  static const double _rebateSprocketTrackInsetFrac = 0.24;
  static const double _rebateSprocketHeightFrac = 0.46;
  static const double _rebateBottomSprocketBandStartFrac = 0.50;
  static const double _rebateBottomSprocketBandHeightFrac = 0.38;
  static const double _rebateSprocketWidthRatio = 1.35;
  static const int _rebateMinSprockets = 5;
  static const int _rebateMaxSprockets = 9;
  static const double _rebatePitchTargetPx = 22.0;

  final PhotoFramePreset preset;
  final EdgeInsets photoInsets;
  final bool showFooterLines;
  final bool separateBottomRebateSprockets;

  @override
  void paint(Canvas canvas, Size size) {
    final bgColor = switch (preset) {
      PhotoFramePreset.off => FilmicColors.obsidianChassis,
      PhotoFramePreset.galleryWhite => _galleryPaperColor,
      PhotoFramePreset.obsidianMatte => _obsidianBoardColor,
      PhotoFramePreset.instantCaption => _instantPaperColor,
      PhotoFramePreset.filmRebate35mm => _rebateBaseColor,
    };
    canvas.drawRect(Offset.zero & size, Paint()..color = bgColor);

    if (preset == PhotoFramePreset.filmRebate35mm) {
      _paintRebateSprockets(canvas, size);
      return;
    }
    if (!showFooterLines || preset == PhotoFramePreset.off) {
      return;
    }
    final footerTop = size.height - photoInsets.bottom;
    final footerH = photoInsets.bottom;
    final isLight = preset == PhotoFramePreset.galleryWhite ||
        preset == PhotoFramePreset.instantCaption;
    final primaryPaint = Paint()
      ..color =
          (isLight ? _galleryInkPrimary : FilmicColors.silverHalidePrimary)
              .withValues(alpha: 0.65)
      ..strokeWidth = _footerRuleStroke
      ..strokeCap = StrokeCap.round;
    final secondaryPaint = Paint()
      ..color =
          (isLight ? _galleryInkSecondary : FilmicColors.seleniumSecondary)
              .withValues(alpha: 0.45)
      ..strokeWidth = _footerRuleStroke
      ..strokeCap = StrokeCap.round;
    final cx = size.width * 0.5;
    final primaryHalf = size.width * _footerPrimaryRuleFrac * 0.5;
    final y1 = footerTop + footerH * _footerPrimaryYFrac;
    canvas.drawLine(
      Offset(cx - primaryHalf, y1),
      Offset(cx + primaryHalf, y1),
      primaryPaint,
    );
    if (preset != PhotoFramePreset.instantCaption) {
      final secondaryHalf = size.width * _footerSecondaryRuleFrac * 0.5;
      final y2 = footerTop + footerH * _footerSecondaryYFrac;
      canvas.drawLine(
        Offset(cx - secondaryHalf, y2),
        Offset(cx + secondaryHalf, y2),
        secondaryPaint,
      );
    }
  }

  void _paintRebateSprockets(Canvas canvas, Size size) {
    final trackH = photoInsets.top;
    if (trackH <= 0.0 || size.width <= 0.0) {
      return;
    }
    final holeH = trackH * _rebateSprocketHeightFrac;
    final holeW = holeH * _rebateSprocketWidthRatio;
    final holeTop = trackH * _rebateSprocketTrackInsetFrac;
    final bottomTrackH = photoInsets.bottom;
    final bottomBandTop = size.height - bottomTrackH;
    final bottomHoleH = separateBottomRebateSprockets
        ? math.min(holeH, bottomTrackH * _rebateBottomSprocketBandHeightFrac)
        : holeH;
    final bottomHoleW = bottomHoleH * _rebateSprocketWidthRatio;
    final holeBottomCenterY = separateBottomRebateSprockets
        ? bottomBandTop +
            bottomTrackH * _rebateBottomSprocketBandStartFrac +
            bottomHoleH * 0.5
        : size.height - trackH + holeTop + holeH * 0.5;
    final count = (size.width / _rebatePitchTargetPx)
        .round()
        .clamp(_rebateMinSprockets, _rebateMaxSprockets);
    final step = size.width / count;
    final holePaint = Paint()..color = _rebateSprocketColor;
    final radius = Radius.circular(_rebateSprocketRadius);

    for (var i = 0; i < count; i++) {
      final centerX = (i + 0.5) * step;
      final topRect = Rect.fromCenter(
        center: Offset(centerX, holeTop + holeH * 0.5),
        width: holeW,
        height: holeH,
      );
      final bottomRect = Rect.fromCenter(
        center: Offset(centerX, holeBottomCenterY),
        width: bottomHoleW,
        height: bottomHoleH,
      );
      canvas.drawRRect(RRect.fromRectAndRadius(topRect, radius), holePaint);
      canvas.drawRRect(RRect.fromRectAndRadius(bottomRect, radius), holePaint);
    }
  }

  @override
  bool shouldRepaint(covariant _PhotoFrameBackingPainter oldDelegate) =>
      oldDelegate.preset != preset ||
      oldDelegate.photoInsets != photoInsets ||
      oldDelegate.showFooterLines != showFooterLines ||
      oldDelegate.separateBottomRebateSprockets !=
          separateBottomRebateSprockets;
}

class _PhotoFrameOverlayDetailPainter extends CustomPainter {
  const _PhotoFrameOverlayDetailPainter({
    required this.preset,
    required this.photoInsets,
    required this.isLargePreview,
  });

  static const double _bevelStrokeWidth = 0.85;
  static const double _instantRecessAlpha = 0.14;
  static const double _miniEdgeTickWidth = 10.0;
  static const double _miniEdgeTickStroke = 1.2;

  final PhotoFramePreset preset;
  final EdgeInsets photoInsets;
  final bool isLargePreview;

  @override
  void paint(Canvas canvas, Size size) {
    final photoRect = Rect.fromLTRB(
      photoInsets.left,
      photoInsets.top,
      size.width - photoInsets.right,
      size.height - photoInsets.bottom,
    );
    switch (preset) {
      case PhotoFramePreset.off:
        return;
      case PhotoFramePreset.galleryWhite:
        canvas.drawRect(
          photoRect,
          Paint()
            ..color = _galleryInkPrimary.withValues(alpha: _instantRecessAlpha)
            ..style = PaintingStyle.stroke
            ..strokeWidth = _bevelStrokeWidth,
        );
      case PhotoFramePreset.obsidianMatte:
        canvas.drawRect(
          photoRect,
          Paint()
            ..color = _obsidianBevelColor
            ..style = PaintingStyle.stroke
            ..strokeWidth = _bevelStrokeWidth,
        );
      case PhotoFramePreset.instantCaption:
        canvas.drawRect(
          photoRect,
          Paint()
            ..color = _galleryInkPrimary.withValues(alpha: _instantRecessAlpha)
            ..style = PaintingStyle.stroke
            ..strokeWidth = _bevelStrokeWidth,
        );
      case PhotoFramePreset.filmRebate35mm:
        if (!isLargePreview) {
          final tickY = size.height - photoInsets.bottom * 0.22;
          canvas.drawLine(
            Offset(photoInsets.left + LayoutConstants.space2, tickY),
            Offset(
              math.min(
                size.width - photoInsets.right,
                photoInsets.left + LayoutConstants.space2 + _miniEdgeTickWidth,
              ),
              tickY,
            ),
            Paint()
              ..color = _rebateEdgeAmber
              ..strokeWidth = _miniEdgeTickStroke
              ..strokeCap = StrokeCap.round,
          );
        }
    }
  }

  @override
  bool shouldRepaint(covariant _PhotoFrameOverlayDetailPainter oldDelegate) =>
      oldDelegate.preset != preset ||
      oldDelegate.photoInsets != photoInsets ||
      oldDelegate.isLargePreview != isLargePreview;
}

/// Tasteful monochrome architectural & horizon darkroom study painted when no
/// captured roll preview is yet resident (never a blank gray placeholder).
class _MonochromeHorizonSamplePainter extends CustomPainter {
  const _MonochromeHorizonSamplePainter();

  static const double _horizonYFrac = 0.62;
  static const double _sunXFrac = 0.68;
  static const double _sunYFrac = 0.42;
  static const double _sunRadiusFrac = 0.14;
  static const double _archLeftFrac = 0.16;
  static const double _archWidthFrac = 0.20;
  static const double _archTopFrac = 0.36;
  static const double _reflectionAlpha = 0.22;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.width <= 0.0 || size.height <= 0.0) {
      return;
    }
    final horizonY = size.height * _horizonYFrac;

    // 1. Silver-halide sky tonal gradient.
    final skyRect = Rect.fromLTWH(0.0, 0.0, size.width, horizonY);
    canvas.drawRect(
      skyRect,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: <Color>[_sampleSkyTop, _sampleSkyMid, _sampleSkyHorizon],
        ).createShader(skyRect),
    );

    // 2. Soft low sun glow on the upper-right third.
    final sunCenter = Offset(size.width * _sunXFrac, size.height * _sunYFrac);
    final sunR = size.shortestSide * _sunRadiusFrac;
    canvas.drawCircle(
      sunCenter,
      sunR,
      Paint()
        ..shader = RadialGradient(
          colors: <Color>[
            _sampleSunHighlight,
            _sampleSunHighlight.withValues(alpha: 0.0),
          ],
        ).createShader(Rect.fromCircle(center: sunCenter, radius: sunR)),
    );

    // 3. Distant horizon ridge + minimalist architectural monolith silhouette.
    final farRidge = Path()
      ..moveTo(0.0, horizonY)
      ..lineTo(0.0, size.height * 0.56)
      ..lineTo(size.width * 0.28, size.height * 0.49)
      ..lineTo(size.width * 0.54, size.height * 0.55)
      ..lineTo(size.width * 0.80, size.height * 0.46)
      ..lineTo(size.width, size.height * 0.53)
      ..lineTo(size.width, horizonY)
      ..close();
    canvas.drawPath(farRidge, Paint()..color = _sampleFarRidge);

    final archRect = Rect.fromLTWH(
      size.width * _archLeftFrac,
      size.height * _archTopFrac,
      size.width * _archWidthFrac,
      horizonY - size.height * _archTopFrac,
    );
    canvas.drawRect(archRect, Paint()..color = _sampleNearRidge);

    // 4. Foreground tonal plane with soft reflected horizon shimmer.
    final waterRect = Rect.fromLTWH(
      0.0,
      horizonY,
      size.width,
      size.height - horizonY,
    );
    canvas.drawRect(
      waterRect,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: <Color>[_sampleNearRidge, _sampleWaterBase],
        ).createShader(waterRect),
    );
    canvas.drawLine(
      Offset(0.0, horizonY),
      Offset(size.width, horizonY),
      Paint()
        ..color = FilmicColors.silverHalidePrimary.withValues(
          alpha: _reflectionAlpha,
        )
        ..strokeWidth = LayoutConstants.fineHairlineThickness,
    );
  }

  @override
  bool shouldRepaint(covariant _MonochromeHorizonSamplePainter oldDelegate) =>
      false;
}
