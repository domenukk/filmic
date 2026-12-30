part of 'film_stock_carousel.dart';

/// Unified borderless film preset tile used identically for both built-in
/// film stocks and user-saved or shared `.filmic` presets (`[color dot] Name ISO`).
class _FilmStockRow extends StatelessWidget {
  const _FilmStockRow({
    required this.tileKey,
    this.tooltipKey,
    required this.title,
    required this.tooltipMessage,
    required this.accentColor,
    required this.isMonochrome,
    required this.isoLabel,
    required this.isSelected,
    required this.onTap,
    this.thumbnailBmpBytes,
    this.thumbnailKeySlug,
    this.onLongPress,
  });

  factory _FilmStockRow.fromBuiltIn({
    required FilmStockPreset preset,
    required bool isSelected,
    required VoidCallback onTap,
    Uint8List? thumbnailBmpBytes,
  }) {
    final explanationText = preset.recipe.description.trim();
    return _FilmStockRow(
      tileKey: FilmicFilmLabKeys.filmStockCard(preset.slug),
      tooltipKey: FilmicFilmLabKeys.filmStockExplanation(preset.slug),
      title: preset.name,
      tooltipMessage: explanationText.isNotEmpty
          ? explanationText
          : preset.characteristicSummary,
      accentColor: preset.accentColor,
      isMonochrome: preset.recipe.monochromeMode,
      isoLabel: '${preset.isoNative}',
      isSelected: isSelected,
      thumbnailBmpBytes: thumbnailBmpBytes,
      thumbnailKeySlug: preset.slug,
      onTap: onTap,
    );
  }

  factory _FilmStockRow.fromSavedPreset({
    required SavedFilmicRecipeEntry entry,
    required List<FilmStockPreset> catalog,
    required bool isSelected,
    required VoidCallback onTap,
    Uint8List? thumbnailBmpBytes,
    VoidCallback? onLongPress,
  }) {
    final displayName = entry.recipe.name.trim().isEmpty
        ? entry.fileName
        : entry.recipe.name.trim();
    final baseStock = entry.recipe.filmStock != null
        ? catalog.where((p) => p.id == entry.recipe.filmStock).firstOrNull
        : null;
    final customArgb = entry.customAccentArgb;
    final accentColor = customArgb != null
        ? Color(customArgb)
        : (baseStock?.accentColor ?? FilmicColors.brassDialAccent);
    final isoLabel = baseStock != null ? '${baseStock.isoNative}' : '';
    final explanationText = entry.recipe.description.trim();
    return _FilmStockRow(
      tileKey: FilmicFilmLabKeys.loadSavedFilmic(entry.fileName),
      title: displayName,
      tooltipMessage: explanationText.isNotEmpty
          ? explanationText
          : displayName,
      accentColor: accentColor,
      isMonochrome: entry.recipe.monochromeMode && customArgb == null,
      isoLabel: isoLabel,
      isSelected: isSelected,
      thumbnailBmpBytes: thumbnailBmpBytes,
      thumbnailKeySlug: entry.fileName,
      onTap: onTap,
      onLongPress: onLongPress,
    );
  }

  final Key tileKey;
  final Key? tooltipKey;
  final String title;
  final String tooltipMessage;
  final Color accentColor;
  final bool isMonochrome;
  final String isoLabel;
  final bool isSelected;
  final Uint8List? thumbnailBmpBytes;
  final String? thumbnailKeySlug;
  final VoidCallback onTap;
  final VoidCallback? onLongPress;

  static const double _unselectedDotAlpha = 0.46;
  static const double _unselectedMonoRingAlpha = 0.56;
  static const double _stockThumbWidthDp = 32.0;
  static const double _stockThumbHeightDp = 22.0;
  static const double _stockThumbRadiusDp = 4.0;
  static const double _selectedRowTallyWidth =
      LayoutConstants.proToolsTallyWidth;

  bool get _hasThumbnail =>
      thumbnailBmpBytes != null && thumbnailBmpBytes!.isNotEmpty;

  Widget _buildEmulsionCategoryIndicator() {
    if (_hasThumbnail) {
      return ClipRRect(
        key: thumbnailKeySlug != null
            ? FilmicQrAndExposureKeys.stockCatalogThumbnail(thumbnailKeySlug!)
            : null,
        borderRadius: BorderRadius.circular(_stockThumbRadiusDp),
        child: SizedBox(
          width: _stockThumbWidthDp,
          height: _stockThumbHeightDp,
          child: Image.memory(
            thumbnailBmpBytes!,
            fit: BoxFit.cover,
            gaplessPlayback: true,
            filterQuality: FilterQuality.low,
          ),
        ),
      );
    }
    if (isMonochrome) {
      return Container(
        width: _stockCategoryDotDiameter,
        height: _stockCategoryDotDiameter,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          border: Border.all(
            color: isSelected
                ? FilmicColors.silverHalidePrimary
                : FilmicColors.seleniumSecondary.withValues(
                    alpha: _unselectedMonoRingAlpha,
                  ),
            width: _stockMonoRingStroke,
          ),
        ),
      );
    }
    return Container(
      width: _stockCategoryDotDiameter,
      height: _stockCategoryDotDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: isSelected
            ? accentColor
            : accentColor.withValues(alpha: _unselectedDotAlpha),
      ),
    );
  }

  Widget _buildRowContent() {
    return Column(
      mainAxisSize: MainAxisSize.min,
      mainAxisAlignment: MainAxisAlignment.center,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Row(
          children: <Widget>[
            _buildEmulsionCategoryIndicator(),
            const SizedBox(width: LayoutConstants.space6),
            Expanded(
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.centerLeft,
                child: Text(
                  title,
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500,
                    letterSpacing: LayoutConstants.tightLetterSpacing,
                    color: isSelected
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
              ),
            ),
            if (isoLabel.isNotEmpty) ...<Widget>[
              const SizedBox(width: LayoutConstants.space4),
              Text(
                isoLabel,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: isSelected
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                  fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ],
          ],
        ),
        const SizedBox(height: LayoutConstants.proToolsTallyGap),
        Padding(
          padding: EdgeInsets.only(
            left:
                (_hasThumbnail
                    ? _stockThumbWidthDp
                    : _stockCategoryDotDiameter) +
                LayoutConstants.space6,
          ),
          child: FilmicBrassTally(
            isActive: isSelected,
            width: _selectedRowTallyWidth,
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      key: tooltipKey,
      message: tooltipMessage,
      triggerMode: TooltipTriggerMode.manual,
      preferBelow: false,
      child: InkWell(
        key: tileKey,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
        onTap: onTap,
        onLongPress: onLongPress,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Container(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space8,
              vertical: LayoutConstants.space4,
            ),
            decoration: BoxDecoration(
              color: isSelected
                  ? FilmicColors.silverHalidePrimary.withValues(
                      alpha: LayoutConstants.borderlessChipSelectedNeutralAlpha,
                    )
                  : Colors.transparent,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
            ),
            child: _buildRowContent(),
          ),
        ),
      ),
    );
  }
}
