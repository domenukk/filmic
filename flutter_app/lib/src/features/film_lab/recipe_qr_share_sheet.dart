import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../services/display_posture_service.dart';
import '../../state/filmic_controller.dart';

const int _qrQuietZoneModules = 4;
const Color _qrPaperPlateBackground = Color(0xFFF7F4EC);
const Color _qrInkModuleColor = Color(0xFF101012);
const double _qrSheetMaxWidthDp = 440.0;
const double _qrSheetMaxHeightFactor = 0.88;
const double _qrPlateMaxSideDp = 216.0;
const double _qrPlateMinSideDp = 152.0;
const double _qrPlateHorizontalMarginDp = 96.0;
const double _qrPlateCornerRadiusDp = 14.0;
const double _qrPlateInnerPaddingDp = 12.0;
const double _qrDragHandleWidthDp = 36.0;
const double _qrDragHandleHeightDp = 3.5;
const double _qrActionIconSizeDp = 16.0;
const double _qrActionTileRadiusDp = 12.0;
const double _qrSheetCornerRadiusDp = 20.0;
const Duration _copiedBadgeResetDuration = Duration(milliseconds: 1400);

/// Opens the borderless Film Sim QR Share modal sheet with live scannable
/// vector QR code, Dark/Light Recipe Card sharing, clickable URL sharing/copy,
/// and portable `.filmic` file export.
Future<void> showRecipeQrShareSheet(
  BuildContext context, {
  required FilmicStudioController controller,
  FilmRecipe? recipeOverride,
  bool preferSelectedRollItem = false,
}) {
  final callerHasHorizontalHinge = hasHorizontalFoldHinge(context);
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    backgroundColor: Colors.transparent,
    barrierColor: FilmicColors.modalBarrierColor,
    builder: (sheetCtx) => RecipeQrShareSheet(
      controller: controller,
      recipeOverride: recipeOverride,
      preferSelectedRollItem: preferSelectedRollItem,
      callerHasHorizontalHinge: callerHasHorizontalHinge,
      onClose: () => Navigator.of(sheetCtx).pop(),
    ),
  );
}

/// Crisp integer-scaled QR code painter with canonical 4-module quiet zone.
class QrMatrixPainter extends CustomPainter {
  const QrMatrixPainter({
    required this.matrix,
    this.moduleColor = _qrInkModuleColor,
    this.backgroundColor = _qrPaperPlateBackground,
  });

  final QrMatrix matrix;
  final Color moduleColor;
  final Color backgroundColor;

  @override
  void paint(Canvas canvas, Size size) {
    final bgPaint = Paint()
      ..color = backgroundColor
      ..style = PaintingStyle.fill;
    canvas.drawRect(Offset.zero & size, bgPaint);

    final gridWidth = matrix.width;
    if (gridWidth <= 0 || matrix.modules.length < gridWidth * gridWidth) {
      return;
    }
    final totalModules = gridWidth + _qrQuietZoneModules * 2;
    final available = math.min(size.width, size.height);
    if (available <= 0.0) {
      return;
    }
    final modulePx = available / totalModules;
    final contentExtent = modulePx * totalModules;
    final originX =
        (size.width - contentExtent) * 0.5 + _qrQuietZoneModules * modulePx;
    final originY =
        (size.height - contentExtent) * 0.5 + _qrQuietZoneModules * modulePx;
    final darkPaint = Paint()
      ..color = moduleColor
      ..style = PaintingStyle.fill
      ..isAntiAlias = false;

    for (var y = 0; y < gridWidth; y++) {
      final rowOffset = y * gridWidth;
      for (var x = 0; x < gridWidth; x++) {
        if (matrix.modules[rowOffset + x] != 0) {
          canvas.drawRect(
            Rect.fromLTWH(
              originX + x * modulePx,
              originY + y * modulePx,
              modulePx + 0.25,
              modulePx + 0.25,
            ),
            darkPaint,
          );
        }
      }
    }
  }

  @override
  bool shouldRepaint(covariant QrMatrixPainter oldDelegate) =>
      oldDelegate.matrix != matrix ||
      oldDelegate.moduleColor != moduleColor ||
      oldDelegate.backgroundColor != backgroundColor;
}

/// Borderless darkroom share sheet showcasing a live scannable Film Sim QR
/// code alongside 1-tap Share Link, Copy Link, PNG Recipe Card, and `.filmic`
/// file actions.
class RecipeQrShareSheet extends StatefulWidget {
  const RecipeQrShareSheet({
    super.key = FilmicQrAndExposureKeys.shareRecipeQrSheet,
    required this.controller,
    this.recipeOverride,
    this.preferSelectedRollItem = false,
    this.callerHasHorizontalHinge = false,
    this.onClose,
  });

  final FilmicStudioController controller;
  final FilmRecipe? recipeOverride;
  final bool preferSelectedRollItem;
  final bool callerHasHorizontalHinge;
  final VoidCallback? onClose;

  @override
  State<RecipeQrShareSheet> createState() => _RecipeQrShareSheetState();
}

class _RecipeQrShareSheetState extends State<RecipeQrShareSheet> {
  late final FilmRecipe _recipe;
  late final String _shareUrl;
  QrMatrix? _qrMatrix;
  RecipeQrCardStyle _cardStyle = RecipeQrCardStyle.obsidian;
  bool _isRenderingCard = false;
  bool _recentlyCopied = false;
  Timer? _copiedResetTimer;

  @override
  void initState() {
    super.initState();
    _recipe = widget.controller.resolveShareableRecipeForQr(
      recipeOverride: widget.recipeOverride,
      preferSelectedRollItem: widget.preferSelectedRollItem,
    );
    _shareUrl = widget.controller.buildPreferredShareLinkForRecipe(_recipe);
    try {
      _qrMatrix = widget.controller.encodeQrMatrixForPayload(_shareUrl);
    } on Object catch (err) {
      debugPrint('RecipeQrShareSheet: QR encode failed: $err');
      _qrMatrix = null;
    }
  }

  @override
  void dispose() {
    _copiedResetTimer?.cancel();
    super.dispose();
  }

  Future<void> _handleCopyLink() async {
    await widget.controller.copyRecipeShareLink(
      recipeOverride: _recipe,
      preferSelectedRollItem: widget.preferSelectedRollItem,
    );
    if (!mounted) {
      return;
    }
    setState(() => _recentlyCopied = true);
    _copiedResetTimer?.cancel();
    _copiedResetTimer = Timer(_copiedBadgeResetDuration, () {
      if (mounted) {
        setState(() => _recentlyCopied = false);
      }
    });
  }

  Future<void> _handleShareLink() async {
    await widget.controller.shareRecipeLink(
      recipeOverride: _recipe,
      preferSelectedRollItem: widget.preferSelectedRollItem,
    );
  }

  Future<void> _handleShareCard() async {
    if (_isRenderingCard) {
      return;
    }
    setState(() => _isRenderingCard = true);
    try {
      await widget.controller.shareRecipeQrCard(
        recipeOverride: _recipe,
        preferSelectedRollItem: widget.preferSelectedRollItem,
        style: _cardStyle,
      );
    } finally {
      if (mounted) {
        setState(() => _isRenderingCard = false);
      }
    }
  }

  Future<void> _handleShareFilmicFile() async {
    await widget.controller.shareRecipeFilmicFile(
      recipeOverride: _recipe,
      preferSelectedRollItem: widget.preferSelectedRollItem,
    );
  }

  Widget _buildHeader(String title) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space16,
        LayoutConstants.space4,
        LayoutConstants.space8,
        LayoutConstants.space8,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Text(
                  FilmicQrAndExposureStrings.shareSheetTitle,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
                const SizedBox(height: LayoutConstants.space2),
                Text(
                  title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.dialValueReadoutStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                  ),
                ),
              ],
            ),
          ),
          if (widget.onClose != null)
            Semantics(
              button: true,
              label: StringConstants.shortcutsDismissLabel,
              excludeSemantics: true,
              onTap: widget.onClose,
              child: InkWell(
                canRequestFocus: false,
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: widget.onClose,
                child: const SizedBox(
                  width: LayoutConstants.minTouchTargetSize,
                  height: LayoutConstants.minTouchTargetSize,
                  child: Center(
                    child: HudAuxiliaryVectorIcon(
                      kind: HudAuxiliaryVectorKind.close,
                      size: LayoutConstants.menuIconSize,
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildQrPlate(double maxWidth) {
    final side = (maxWidth - _qrPlateHorizontalMarginDp).clamp(
      _qrPlateMinSideDp,
      _qrPlateMaxSideDp,
    );
    final matrix = _qrMatrix;
    return Center(
      child: Container(
        key: FilmicQrAndExposureKeys.shareRecipeQrCode,
        width: side,
        height: side,
        padding: const EdgeInsets.all(_qrPlateInnerPaddingDp),
        decoration: BoxDecoration(
          color: _qrPaperPlateBackground,
          borderRadius: BorderRadius.circular(_qrPlateCornerRadiusDp),
        ),
        child: matrix != null
            ? CustomPaint(
                size: Size.square(side - _qrPlateInnerPaddingDp * 2),
                painter: QrMatrixPainter(matrix: matrix),
              )
            : Center(
                child: Text(
                  FilmicQrAndExposureStrings.shareSheetQrUnavailableLabel,
                  textAlign: TextAlign.center,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: _qrInkModuleColor,
                  ),
                ),
              ),
      ),
    );
  }

  Widget _buildCardStyleToggle() {
    Widget buildStyleOption({
      required Key optionKey,
      required String label,
      required RecipeQrCardStyle style,
    }) {
      final selected = _cardStyle == style;
      return InkWell(
        key: optionKey,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: () {
          if (_cardStyle != style) {
            setState(() => _cardStyle = style);
          }
        },
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
            minWidth: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space12,
              vertical: LayoutConstants.space6,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: <Widget>[
                Text(
                  label,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: selected
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                    fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                  ),
                ),
                const SizedBox(height: LayoutConstants.proToolsTallyGap),
                FilmicBrassTally(isActive: selected),
              ],
            ),
          ),
        ),
      );
    }

    return Row(
      mainAxisAlignment: MainAxisAlignment.center,
      children: <Widget>[
        buildStyleOption(
          optionKey: FilmicQrAndExposureKeys.shareRecipeQrDarkCardChip,
          label: FilmicQrAndExposureStrings.shareSheetDarkCardLabel,
          style: RecipeQrCardStyle.obsidian,
        ),
        const SizedBox(width: LayoutConstants.space8),
        buildStyleOption(
          optionKey: FilmicQrAndExposureKeys.shareRecipeQrLightCardChip,
          label: FilmicQrAndExposureStrings.shareSheetLightCardLabel,
          style: RecipeQrCardStyle.galleryWhite,
        ),
      ],
    );
  }

  Widget _buildActionTile({
    required Key buttonKey,
    required String label,
    required Widget icon,
    required VoidCallback? onTap,
    bool highlightBrass = false,
  }) {
    final labelColor = highlightBrass
        ? FilmicColors.brassDialAccent
        : FilmicColors.silverHalidePrimary;
    return Expanded(
      child: Material(
        color: FilmicColors.dialDeckSurface,
        borderRadius: BorderRadius.circular(_qrActionTileRadiusDp),
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(_qrActionTileRadiusDp),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: LayoutConstants.space10,
                vertical: LayoutConstants.space12,
              ),
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  icon,
                  const SizedBox(width: LayoutConstants.space8),
                  Flexible(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: FilmicTheme.captionMonoStyle.copyWith(
                        color: labelColor,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final isHorizontalHinge =
        widget.callerHasHorizontalHinge || hasHorizontalFoldHinge(context);
    final cornerRadius = isHorizontalHinge
        ? BorderRadius.circular(_qrSheetCornerRadiusDp)
        : const BorderRadius.vertical(
            top: Radius.circular(_qrSheetCornerRadiusDp),
          );
    final viewportSize = MediaQuery.sizeOf(context);
    final displayTitle = _recipe.name.trim().isNotEmpty
        ? _recipe.name.trim()
        : FilmicQrAndExposureStrings.shareSheetTitle;

    return Align(
      alignment: Alignment.bottomCenter,
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: _qrSheetMaxWidthDp,
          maxHeight: viewportSize.height * _qrSheetMaxHeightFactor,
        ),
        child: Material(
          color: FilmicColors.vulcaniteSurface,
          borderRadius: cornerRadius,
          clipBehavior: Clip.antiAlias,
          child: SafeArea(
            top: false,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                const SizedBox(height: LayoutConstants.space8),
                Center(
                  child: Container(
                    width: _qrDragHandleWidthDp,
                    height: _qrDragHandleHeightDp,
                    decoration: BoxDecoration(
                      color: FilmicColors.engravingMuted,
                      borderRadius: BorderRadius.circular(
                        LayoutConstants.radiusPill,
                      ),
                    ),
                  ),
                ),
                _buildHeader(displayTitle),
                Flexible(
                  child: SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(
                      LayoutConstants.space16,
                      LayoutConstants.space4,
                      LayoutConstants.space16,
                      LayoutConstants.space16,
                    ),
                    child: LayoutBuilder(
                      builder: (context, constraints) => Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          _buildQrPlate(constraints.maxWidth),
                          const SizedBox(height: LayoutConstants.space10),
                          Text(
                            FilmicQrAndExposureStrings.shareSheetScanHint,
                            textAlign: TextAlign.center,
                            style: FilmicTheme.captionMonoStyle.copyWith(
                              color: FilmicColors.seleniumSecondary,
                            ),
                          ),
                          const SizedBox(height: LayoutConstants.space8),
                          _buildCardStyleToggle(),
                          const SizedBox(height: LayoutConstants.space12),
                          Row(
                            children: <Widget>[
                              _buildActionTile(
                                buttonKey: FilmicQrAndExposureKeys
                                    .shareRecipeQrLinkButton,
                                label: FilmicQrAndExposureStrings
                                    .shareSheetShareLinkLabel,
                                icon: const ExportShareVectorIcon(
                                  size: _qrActionIconSizeDp,
                                  color: FilmicColors.silverHalidePrimary,
                                ),
                                onTap: () => unawaited(_handleShareLink()),
                              ),
                              const SizedBox(width: LayoutConstants.space8),
                              _buildActionTile(
                                buttonKey: FilmicQrAndExposureKeys
                                    .shareRecipeQrCopyLinkButton,
                                label: FilmicQrAndExposureStrings
                                    .shareSheetCopyLinkLabel,
                                highlightBrass: _recentlyCopied,
                                icon: _recentlyCopied
                                    ? const HudAuxiliaryVectorIcon(
                                        kind: HudAuxiliaryVectorKind.check,
                                        size: _qrActionIconSizeDp,
                                        color: FilmicColors.brassDialAccent,
                                      )
                                    : const CopyEditsVectorIcon(
                                        size: _qrActionIconSizeDp,
                                        color: FilmicColors.silverHalidePrimary,
                                      ),
                                onTap: () => unawaited(_handleCopyLink()),
                              ),
                            ],
                          ),
                          const SizedBox(height: LayoutConstants.space8),
                          Row(
                            children: <Widget>[
                              _buildActionTile(
                                buttonKey: FilmicQrAndExposureKeys
                                    .shareRecipeQrCardButton,
                                label: _isRenderingCard
                                    ? FilmicQrAndExposureStrings
                                          .shareSheetRenderingCardLabel
                                    : FilmicQrAndExposureStrings
                                          .shareSheetRecipeCardLabel,
                                icon: const ExportShareVectorIcon(
                                  size: _qrActionIconSizeDp,
                                  color: FilmicColors.silverHalidePrimary,
                                ),
                                onTap: _isRenderingCard
                                    ? null
                                    : () => unawaited(_handleShareCard()),
                              ),
                              const SizedBox(width: LayoutConstants.space8),
                              _buildActionTile(
                                buttonKey: FilmicQrAndExposureKeys
                                    .shareRecipeQrFileButton,
                                label: FilmicQrAndExposureStrings
                                    .shareSheetFilmicFileLabel,
                                icon: const RecipeSaveVectorIcon(
                                  size: _qrActionIconSizeDp,
                                  color: FilmicColors.silverHalidePrimary,
                                ),
                                onTap: () =>
                                    unawaited(_handleShareFilmicFile()),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
