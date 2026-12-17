import 'dart:async';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s91_lut_and_spectral_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/api/lut_export.dart';
import '../../rust/color_science/aces_cct.dart';
import '../../rust/color_science/working_space.dart';
import '../../services/display_posture_service.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../dials/tactile_dial_row.dart';

/// Immutable configuration selected inside [ProLutExportSheet].
class ProLutExportSelection {
  const ProLutExportSelection({
    required this.format,
    required this.inputSpace,
    required this.outputSpace,
    required this.dimension,
    required this.haldLevel,
    required this.headerProfile,
    required this.sdrHeadroomStops,
    required this.runQa,
  });

  final FrbLutExportFormat format;
  final LutInputSpace inputSpace;
  final OutputColorSpace outputSpace;
  final int dimension;
  final int haldLevel;
  final LutHeaderProfile headerProfile;
  final double? sdrHeadroomStops;
  final bool runQa;
}

typedef ProLutExportRunner = Future<ExportedLutBundleOutcome?> Function(
  ProLutExportSelection selection,
);

/// Opens the borderless, SVG-first Pro 3D LUT Export sheet.
Future<ExportedLutBundleOutcome?> showProLutExportSheet({
  required BuildContext context,
  required String recipeTitle,
  required ProLutExportRunner onExport,
  OutputColorSpace initialOutputSpace = OutputColorSpace.srgb,
}) {
  final callerHasHorizontalHinge = hasHorizontalFoldHinge(context);
  return showModalBottomSheet<ExportedLutBundleOutcome>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    backgroundColor: Colors.transparent,
    barrierColor: FilmicColors.modalBarrierColor,
    builder: (sheetCtx) => ProLutExportSheet(
      recipeTitle: recipeTitle,
      initialOutputSpace: initialOutputSpace,
      callerHasHorizontalHinge: callerHasHorizontalHinge,
      onExport: onExport,
      onClose: (outcome) => Navigator.of(sheetCtx).pop(outcome),
    ),
  );
}

/// Borderless, monochrome-first darkroom Pro 3D LUT Export sheet supporting
/// `.cube`, 12-bit `.3dl`, 16-bit PNG Hald-CLUT, `OCIO v2`, and split 2-LUT
/// Negative+Print bundles across all 13 input spaces with inline QA metrics.
class ProLutExportSheet extends StatefulWidget {
  const ProLutExportSheet({
    super.key = S91LutAndSpectralKeys.proLutExportSheet,
    required this.recipeTitle,
    required this.onExport,
    this.initialOutputSpace = OutputColorSpace.srgb,
    this.callerHasHorizontalHinge = false,
    this.onClose,
  });

  final String recipeTitle;
  final OutputColorSpace initialOutputSpace;
  final bool callerHasHorizontalHinge;
  final ProLutExportRunner onExport;
  final ValueChanged<ExportedLutBundleOutcome?>? onClose;

  @override
  State<ProLutExportSheet> createState() => _ProLutExportSheetState();
}

class _ProLutExportSheetState extends State<ProLutExportSheet> {
  static const double _maxSheetWidth = 520.0;
  static const double _formatIconSize = 18.0;
  static const double _tileRadius = 10.0;
  static const double _qaIconSize = 14.0;
  static const double _maxSheetHeightFactor = 0.88;
  static const Duration _tileAnimDuration = Duration(milliseconds: 140);
  static const Duration _chipAnimDuration = Duration(milliseconds: 120);
  static const List<FontFeature> _tabularDigits = <FontFeature>[
    FontFeature.tabularFigures(),
  ];

  FrbLutExportFormat _format = FrbLutExportFormat.cube;
  LutInputSpace _inputSpace = LutInputSpace.acesCct;
  late OutputColorSpace _outputSpace = widget.initialOutputSpace;
  int _dimension = S91LutAndSpectralBounds.defaultCubeDimension;
  int _haldLevel = S91LutAndSpectralBounds.defaultHaldLevel;
  bool _useLumixHeader = false;
  double _sdrHeadroomStops = 0.0;
  bool _runQa = true;
  bool _exporting = false;
  ExportedLutBundleOutcome? _outcome;

  bool get _isHald => _format == FrbLutExportFormat.haldPng16;

  bool get _isSplit =>
      _format == FrbLutExportFormat.cubeSplitNegPrint ||
      _format == FrbLutExportFormat.ocioV2SplitNegPrint;

  bool get _supportsLumixHeader =>
      _inputSpace == LutInputSpace.panasonicVLog &&
      (_format == FrbLutExportFormat.cube ||
          _format == FrbLutExportFormat.ocioV2Single);

  bool get _supportsSdrHeadroom =>
      _inputSpace == LutInputSpace.srgb ||
      _inputSpace == LutInputSpace.linearRec2020;

  bool get _showLowSplitDimWarning =>
      _isSplit &&
      _dimension < S91LutAndSpectralBounds.minRecommendedSplitDimension;

  static String _formatLabel(FrbLutExportFormat fmt) => switch (fmt) {
        FrbLutExportFormat.cube => S91LutAndSpectralStrings.fmtCubeLabel,
        FrbLutExportFormat.autodesk3Dl => S91LutAndSpectralStrings.fmt3dlLabel,
        FrbLutExportFormat.haldPng16 => S91LutAndSpectralStrings.fmtHaldLabel,
        FrbLutExportFormat.ocioV2Single =>
          S91LutAndSpectralStrings.fmtOcioLabel,
        FrbLutExportFormat.cubeSplitNegPrint =>
          S91LutAndSpectralStrings.fmtSplitCubeLabel,
        FrbLutExportFormat.ocioV2SplitNegPrint =>
          S91LutAndSpectralStrings.fmtOcioSplitLabel,
      };

  static String _formatSvgPath(FrbLutExportFormat fmt) => switch (fmt) {
        FrbLutExportFormat.cube => FilmicSpectralAndLutSvgPaths.formatCubePath,
        FrbLutExportFormat.autodesk3Dl =>
          FilmicSpectralAndLutSvgPaths.format3dlPath,
        FrbLutExportFormat.haldPng16 =>
          FilmicSpectralAndLutSvgPaths.formatHaldPngPath,
        FrbLutExportFormat.ocioV2Single =>
          FilmicSpectralAndLutSvgPaths.formatOcioSinglePath,
        FrbLutExportFormat.cubeSplitNegPrint =>
          FilmicSpectralAndLutSvgPaths.formatSplitPairPath,
        FrbLutExportFormat.ocioV2SplitNegPrint =>
          FilmicSpectralAndLutSvgPaths.formatOcioSplitPath,
      };

  static String _inputSpaceLabel(LutInputSpace space) => switch (space) {
        LutInputSpace.srgb => S91LutAndSpectralStrings.spaceSrgbLabel,
        LutInputSpace.linearRec2020 =>
          S91LutAndSpectralStrings.spaceLinear2020Label,
        LutInputSpace.acesCct => S91LutAndSpectralStrings.spaceAcesCctLabel,
        LutInputSpace.appleLog => S91LutAndSpectralStrings.spaceAppleLogLabel,
        LutInputSpace.hlgBt2408 => S91LutAndSpectralStrings.spaceHlgLabel,
        LutInputSpace.sonySLog3 => S91LutAndSpectralStrings.spaceSLog3Label,
        LutInputSpace.fujiFLog2 => S91LutAndSpectralStrings.spaceFLog2Label,
        LutInputSpace.panasonicVLog => S91LutAndSpectralStrings.spaceVLogLabel,
        LutInputSpace.arriLogC3 => S91LutAndSpectralStrings.spaceLogC3Label,
        LutInputSpace.arriLogC4 => S91LutAndSpectralStrings.spaceLogC4Label,
        LutInputSpace.redLog3G10 => S91LutAndSpectralStrings.spaceLog3G10Label,
        LutInputSpace.daVinciIntermediate =>
          S91LutAndSpectralStrings.spaceDwgLabel,
        LutInputSpace.filmLightTLog => S91LutAndSpectralStrings.spaceTLogLabel,
      };

  static String _outputSpaceLabel(OutputColorSpace space) => switch (space) {
        OutputColorSpace.srgb => S91LutAndSpectralStrings.proLutOutputSrgbLabel,
        OutputColorSpace.displayP3 =>
          S91LutAndSpectralStrings.proLutOutputP3Label,
      };

  static String _formatHeadroom(double stops) =>
      stops <= S91LutAndSpectralBounds.sdrHeadroomActiveEpsilon
          ? S91LutAndSpectralStrings.proLutHeadroomOff
          : AppConstants.formatSignedEv(stops);

  Future<void> _submit() async {
    if (_exporting) {
      return;
    }
    setState(() => _exporting = true);
    final selection = ProLutExportSelection(
      format: _format,
      inputSpace: _inputSpace,
      outputSpace: _outputSpace,
      dimension: _dimension,
      haldLevel: _haldLevel,
      headerProfile: _supportsLumixHeader && _useLumixHeader
          ? LutHeaderProfile.lumixRealTimeVLog
          : LutHeaderProfile.standard,
      sdrHeadroomStops: _supportsSdrHeadroom &&
              _sdrHeadroomStops >
                  S91LutAndSpectralBounds.sdrHeadroomActiveEpsilon
          ? _sdrHeadroomStops
          : null,
      runQa: _runQa,
    );
    try {
      final result = await widget.onExport(selection);
      if (!mounted) {
        return;
      }
      setState(() {
        _exporting = false;
        _outcome = result;
      });
    } on Object {
      if (!mounted) {
        return;
      }
      setState(() => _exporting = false);
      rethrow;
    }
  }

  Widget _buildSectionTitle(String title, {bool isFirst = false}) {
    return Padding(
      padding: EdgeInsets.only(
        top: isFirst ? LayoutConstants.space2 : LayoutConstants.space8,
        bottom: LayoutConstants.space2,
      ),
      child: Text(
        title,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: FilmicTheme.microEngravedStyle.copyWith(
          color: FilmicColors.engravingMuted,
          letterSpacing: LayoutConstants.headerLetterSpacing,
        ),
      ),
    );
  }

  Widget _buildFormatGrid() {
    const formats = FrbLutExportFormat.values;
    const cols = 3;
    final rowCount = (formats.length + cols - 1) ~/ cols;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        for (var r = 0; r < rowCount; r++) ...<Widget>[
          if (r > 0) const SizedBox(height: LayoutConstants.space4),
          Row(
            children: <Widget>[
              for (var c = 0; c < cols; c++) ...<Widget>[
                if (c > 0) const SizedBox(width: LayoutConstants.space6),
                Expanded(
                  child: r * cols + c < formats.length
                      ? _buildFormatTile(
                          formats[r * cols + c],
                          isSelected: _format == formats[r * cols + c],
                        )
                      : const SizedBox.shrink(),
                ),
              ],
            ],
          ),
        ],
      ],
    );
  }

  Widget _buildFormatTile(
    FrbLutExportFormat fmt, {
    required bool isSelected,
  }) {
    final fg = isSelected
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    return InkWell(
      key: S91LutAndSpectralKeys.proLutFormatChip(fmt.name),
      canRequestFocus: false,
      borderRadius: BorderRadius.circular(_tileRadius),
      onTap: () => setState(() {
        _format = fmt;
        _outcome = null;
      }),
      child: AnimatedContainer(
        duration: _tileAnimDuration,
        constraints: const BoxConstraints(
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        alignment: Alignment.center,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space8,
        ),
        decoration: BoxDecoration(
          color: isSelected ? FilmicColors.dialDeckSurface : Colors.transparent,
          borderRadius: BorderRadius.circular(_tileRadius),
        ),
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: <Widget>[
              FilmicHairlineSvgGlyph(
                svgPathData: _formatSvgPath(fmt),
                size: _formatIconSize,
                color: fg,
              ),
              const SizedBox(width: LayoutConstants.space6),
              Text(
                _formatLabel(fmt),
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: isSelected
                      ? FilmicColors.silverHalidePrimary
                      : FilmicColors.seleniumSecondary,
                  fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildChoiceChip({
    required Key chipKey,
    required String label,
    required bool isSelected,
    required VoidCallback onTap,
  }) {
    return InkWell(
      key: chipKey,
      canRequestFocus: false,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: onTap,
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Center(
          widthFactor: LayoutConstants.unscaledCropFactor,
          heightFactor: LayoutConstants.unscaledCropFactor,
          child: AnimatedContainer(
            duration: _chipAnimDuration,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space8,
              vertical: LayoutConstants.space6,
            ),
            decoration: BoxDecoration(
              color: isSelected
                  ? FilmicColors.dialDeckSurface
                  : Colors.transparent,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            ),
            child: Text(
              label,
              maxLines: 1,
              softWrap: false,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: isSelected
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.seleniumSecondary,
                fontWeight: isSelected ? FontWeight.w600 : FontWeight.w400,
                fontFeatures: _tabularDigits,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildToggleRow({
    required Key toggleKey,
    required String label,
    required bool value,
    required ValueChanged<bool> onChanged,
  }) {
    return Semantics(
      toggled: value,
      button: true,
      label: label,
      child: InkWell(
        key: toggleKey,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(_tileRadius),
        onTap: () => onChanged(!value),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: value
                        ? FilmicColors.silverHalidePrimary
                        : FilmicColors.seleniumSecondary,
                  ),
                ),
              ),
              const SizedBox(width: LayoutConstants.space8),
              FilmicCheckWell(isChecked: value),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildQaReadout(ExportedLutBundleOutcome outcome) {
    final qa = outcome.qa;
    final hasNotice =
        qa != null && (qa.neutralReversals > 0 || qa.lowSplitDimensionWarning);
    final accent = hasNotice
        ? FilmicColors.brassDialAccent
        : FilmicColors.rangefinderGreenOk;
    final primaryName = outcome.artifactRelativePaths.isNotEmpty
        ? outcome.artifactRelativePaths.first
        : outcome.summary;
    final extraCount = outcome.artifactRelativePaths.length - 1;
    final fileCaption =
        extraCount > 0 ? '$primaryName (+$extraCount)' : primaryName;
    return Container(
      key: S91LutAndSpectralKeys.proLutQaBadge,
      margin: const EdgeInsets.only(top: LayoutConstants.space10),
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space10,
        vertical: LayoutConstants.space8,
      ),
      decoration: BoxDecoration(
        color: FilmicColors.dialDeckSurface,
        borderRadius: BorderRadius.circular(_tileRadius),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Padding(
            padding: const EdgeInsets.only(top: LayoutConstants.space2),
            child: FilmicHairlineSvgGlyph(
              svgPathData: hasNotice
                  ? FilmicSpectralAndLutSvgPaths.qaWarnPath
                  : FilmicSpectralAndLutSvgPaths.qaPassPath,
              size: _qaIconSize,
              color: accent,
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Text(
                  fileCaption,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                if (qa != null) ...<Widget>[
                  const SizedBox(height: LayoutConstants.space2),
                  Text(
                    '${qa.dimension}³ · ΔE₀₀ ${qa.meanDeltaE00.toStringAsFixed(2)} avg / ${qa.maxDeltaE00.toStringAsFixed(2)} max · ${qa.negativeJacobianCells} folds',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                      fontFeatures: _tabularDigits,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildActionRow() {
    return Row(
      mainAxisAlignment: MainAxisAlignment.end,
      children: <Widget>[
        if (_outcome != null) ...<Widget>[
          InkWell(
            canRequestFocus: false,
            borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
            onTap: () => widget.onClose?.call(_outcome),
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                widthFactor: LayoutConstants.unscaledCropFactor,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space12,
                  ),
                  child: Text(
                    S91LutAndSpectralStrings.proLutDoneAction,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(width: LayoutConstants.space8),
        ],
        InkWell(
          key: S91LutAndSpectralKeys.proLutSubmitButton,
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(_tileRadius),
          onTap: _exporting ? null : () => unawaited(_submit()),
          child: Container(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            alignment: Alignment.center,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space16,
              vertical: LayoutConstants.space10,
            ),
            decoration: BoxDecoration(
              color: _exporting
                  ? FilmicColors.dialDeckSurface
                  : FilmicColors.brassDialAccent,
              borderRadius: BorderRadius.circular(_tileRadius),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                FilmicHairlineSvgGlyph(
                  svgPathData: FilmicSpectralAndLutSvgPaths.proLutExportPath,
                  size: LayoutConstants.menuIconSize,
                  color: _exporting
                      ? FilmicColors.seleniumSecondary
                      : FilmicColors.obsidianChassis,
                ),
                const SizedBox(width: LayoutConstants.space6),
                Text(
                  _exporting
                      ? S91LutAndSpectralStrings.proLutExportingAction
                      : S91LutAndSpectralStrings.proLutExportAction,
                  maxLines: 1,
                  softWrap: false,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: _exporting
                        ? FilmicColors.seleniumSecondary
                        : FilmicColors.obsidianChassis,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final media = MediaQuery.of(context);
    final hasHorizontalHinge =
        widget.callerHasHorizontalHinge || hasHorizontalFoldHinge(context);
    final bottomInset = hasHorizontalHinge ? 0.0 : media.padding.bottom;
    final cleanTitle = widget.recipeTitle.trim();
    final sheetBorderRadius = hasHorizontalHinge
        ? BorderRadius.circular(LayoutConstants.frostedOverlayCardRadius)
        : const BorderRadius.vertical(
            top: Radius.circular(LayoutConstants.frostedOverlayCardRadius),
          );
    return Padding(
      padding: hasHorizontalHinge
          ? const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space12,
              vertical: LayoutConstants.space8,
            )
          : EdgeInsets.zero,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final availableHeight = constraints.maxHeight.isFinite
              ? constraints.maxHeight
              : media.size.height;
          final maxSheetHeight = hasHorizontalHinge
              ? availableHeight
              : availableHeight * _maxSheetHeightFactor;
          return Align(
            alignment: Alignment.bottomCenter,
            heightFactor:
                hasHorizontalHinge ? LayoutConstants.unscaledCropFactor : null,
            child: ConstrainedBox(
              constraints: BoxConstraints(
                maxWidth: _maxSheetWidth,
                maxHeight: maxSheetHeight,
              ),
              child: Material(
                color: FilmicColors.vulcaniteSurface,
                borderRadius: sheetBorderRadius,
                clipBehavior: Clip.antiAlias,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Padding(
                      padding: const EdgeInsets.fromLTRB(
                        LayoutConstants.space16,
                        LayoutConstants.space8,
                        LayoutConstants.space8,
                        0.0,
                      ),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          Center(
                            child: Container(
                              key: S91LutAndSpectralKeys.proLutDragHandle,
                              width:
                                  LayoutConstants.darkroomSheetDragHandleWidth,
                              height:
                                  LayoutConstants.darkroomSheetDragHandleHeight,
                              decoration: BoxDecoration(
                                color:
                                    FilmicColors.silverHalidePrimary.withValues(
                                  alpha: LayoutConstants
                                      .darkroomSheetDragHandleAlpha,
                                ),
                                borderRadius: BorderRadius.circular(
                                  LayoutConstants.radiusPill,
                                ),
                              ),
                            ),
                          ),
                          const SizedBox(height: LayoutConstants.space2),
                          Row(
                            children: <Widget>[
                              const FilmicHairlineSvgGlyph(
                                svgPathData: FilmicSpectralAndLutSvgPaths
                                    .proLutExportPath,
                                size: _formatIconSize,
                                color: FilmicColors.silverHalidePrimary,
                              ),
                              const SizedBox(width: LayoutConstants.space8),
                              Expanded(
                                child: Text(
                                  cleanTitle.isEmpty
                                      ? S91LutAndSpectralStrings
                                          .proLutSheetTitle
                                      : '${S91LutAndSpectralStrings.proLutSheetTitle} · $cleanTitle',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style:
                                      FilmicTheme.microEngravedStyle.copyWith(
                                    color: FilmicColors.silverHalidePrimary,
                                    fontWeight: FontWeight.w600,
                                    letterSpacing:
                                        LayoutConstants.headerLetterSpacing,
                                  ),
                                ),
                              ),
                              Semantics(
                                button: true,
                                label: StringConstants.shortcutsDismissLabel,
                                child: InkWell(
                                  key: S91LutAndSpectralKeys.proLutCloseButton,
                                  canRequestFocus: false,
                                  customBorder: const CircleBorder(),
                                  onTap: () => widget.onClose?.call(_outcome),
                                  child: const SizedBox.square(
                                    dimension:
                                        LayoutConstants.minTouchTargetSize,
                                    child: Center(
                                      child: ClosePanelVectorIcon(
                                        size: LayoutConstants.inlineIconSize,
                                        color: FilmicColors.seleniumSecondary,
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                    Flexible(
                      child: VerticalEdgeFadeMask(
                        child: SingleChildScrollView(
                          primary: false,
                          padding: const EdgeInsets.fromLTRB(
                            LayoutConstants.space16,
                            LayoutConstants.space2,
                            LayoutConstants.space16,
                            LayoutConstants.space8,
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              _buildSectionTitle(
                                S91LutAndSpectralStrings.proLutFormatLabel,
                                isFirst: true,
                              ),
                              _buildFormatGrid(),
                              _buildSectionTitle(
                                S91LutAndSpectralStrings.proLutInputLabel,
                              ),
                              Wrap(
                                spacing: LayoutConstants.space4,
                                runSpacing: 0.0,
                                children: <Widget>[
                                  for (final space in LutInputSpace.values)
                                    _buildChoiceChip(
                                      chipKey: S91LutAndSpectralKeys
                                          .proLutInputSpaceChip(
                                        space.name,
                                      ),
                                      label: _inputSpaceLabel(space),
                                      isSelected: _inputSpace == space,
                                      onTap: () => setState(() {
                                        _inputSpace = space;
                                        _outcome = null;
                                      }),
                                    ),
                                ],
                              ),
                              Row(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: <Widget>[
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      mainAxisSize: MainAxisSize.min,
                                      children: <Widget>[
                                        _buildSectionTitle(
                                          S91LutAndSpectralStrings
                                              .proLutOutputLabel,
                                        ),
                                        Wrap(
                                          spacing: LayoutConstants.space4,
                                          runSpacing: 0.0,
                                          children: <Widget>[
                                            for (final out
                                                in OutputColorSpace.values)
                                              _buildChoiceChip(
                                                chipKey: S91LutAndSpectralKeys
                                                    .proLutOutputSpaceChip(
                                                  out.name,
                                                ),
                                                label: _outputSpaceLabel(out),
                                                isSelected: _outputSpace == out,
                                                onTap: () => setState(() {
                                                  _outputSpace = out;
                                                  _outcome = null;
                                                }),
                                              ),
                                          ],
                                        ),
                                      ],
                                    ),
                                  ),
                                  const SizedBox(
                                      width: LayoutConstants.space12),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      mainAxisSize: MainAxisSize.min,
                                      children: <Widget>[
                                        _buildSectionTitle(
                                          _isHald
                                              ? S91LutAndSpectralStrings
                                                  .proLutHaldLevelLabel
                                              : S91LutAndSpectralStrings
                                                  .proLutSizeLabel,
                                        ),
                                        Wrap(
                                          spacing: LayoutConstants.space4,
                                          runSpacing: 0.0,
                                          children: _isHald
                                              ? <Widget>[
                                                  for (final lvl
                                                      in S91LutAndSpectralBounds
                                                          .haldLevels)
                                                    _buildChoiceChip(
                                                      chipKey:
                                                          S91LutAndSpectralKeys
                                                              .proLutHaldLevelChip(
                                                        lvl,
                                                      ),
                                                      label:
                                                          'L$lvl (${lvl * lvl}³)',
                                                      isSelected:
                                                          _haldLevel == lvl,
                                                      onTap: () => setState(() {
                                                        _haldLevel = lvl;
                                                        _outcome = null;
                                                      }),
                                                    ),
                                                ]
                                              : <Widget>[
                                                  for (final dim
                                                      in S91LutAndSpectralBounds
                                                          .cubeDimensions)
                                                    _buildChoiceChip(
                                                      chipKey:
                                                          S91LutAndSpectralKeys
                                                              .proLutDimensionChip(
                                                        dim,
                                                      ),
                                                      label: '$dim³',
                                                      isSelected:
                                                          _dimension == dim,
                                                      onTap: () => setState(() {
                                                        _dimension = dim;
                                                        _outcome = null;
                                                      }),
                                                    ),
                                                ],
                                        ),
                                      ],
                                    ),
                                  ),
                                ],
                              ),
                              if (_showLowSplitDimWarning)
                                Padding(
                                  key: S91LutAndSpectralKeys
                                      .proLutSplitDimWarning,
                                  padding: const EdgeInsets.only(
                                    top: LayoutConstants.space8,
                                  ),
                                  child: Row(
                                    children: <Widget>[
                                      const FilmicHairlineSvgGlyph(
                                        svgPathData:
                                            FilmicSpectralAndLutSvgPaths
                                                .qaWarnPath,
                                        size: _qaIconSize,
                                        color: FilmicColors.brassDialAccent,
                                      ),
                                      const SizedBox(
                                        width: LayoutConstants.space6,
                                      ),
                                      Expanded(
                                        child: Text(
                                          S91LutAndSpectralStrings
                                              .proLutSplitLowDimWarning,
                                          maxLines: 2,
                                          overflow: TextOverflow.ellipsis,
                                          style: FilmicTheme.microEngravedStyle
                                              .copyWith(
                                            color: FilmicColors.brassDialAccent,
                                          ),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              if (_supportsSdrHeadroom)
                                Padding(
                                  padding: const EdgeInsets.only(
                                    top: LayoutConstants.space8,
                                  ),
                                  child: TactileDialRow(
                                    dialKey: S91LutAndSpectralKeys
                                        .proLutSdrHeadroomDial,
                                    label: S91LutAndSpectralStrings
                                        .proLutHeadroomLabel,
                                    iconKind: DialParameterIconKind.headroom,
                                    value: _sdrHeadroomStops,
                                    min: S91LutAndSpectralBounds
                                        .minSdrHeadroomStops,
                                    max: S91LutAndSpectralBounds
                                        .maxSdrHeadroomStops,
                                    step:
                                        S91LutAndSpectralBounds.sdrHeadroomStep,
                                    defaultValue: 0.0,
                                    accentColor: _sdrHeadroomStops >
                                            S91LutAndSpectralBounds
                                                .sdrHeadroomActiveEpsilon
                                        ? FilmicColors.brassDialAccent
                                        : FilmicColors.silverHalidePrimary,
                                    formatted:
                                        _formatHeadroom(_sdrHeadroomStops),
                                    formatValue: _formatHeadroom,
                                    onChanged: (v) => setState(() {
                                      _sdrHeadroomStops = v;
                                      _outcome = null;
                                    }),
                                  ),
                                ),
                              if (_supportsLumixHeader)
                                _buildToggleRow(
                                  toggleKey: S91LutAndSpectralKeys
                                      .proLutLumixHeaderToggle,
                                  label: S91LutAndSpectralStrings
                                      .proLutLumixHeaderLabel,
                                  value: _useLumixHeader,
                                  onChanged: (next) => setState(() {
                                    _useLumixHeader = next;
                                    _outcome = null;
                                  }),
                                ),
                              _buildToggleRow(
                                toggleKey:
                                    S91LutAndSpectralKeys.proLutRunQaToggle,
                                label: S91LutAndSpectralStrings
                                    .proLutVerifyQaLabel,
                                value: _runQa,
                                onChanged: (next) =>
                                    setState(() => _runQa = next),
                              ),
                              if (_outcome != null) _buildQaReadout(_outcome!),
                              const SizedBox(height: LayoutConstants.space8),
                            ],
                          ),
                        ),
                      ),
                    ),
                    const Divider(
                      height: LayoutConstants.fineHairlineThickness,
                      thickness: LayoutConstants.fineHairlineThickness,
                      color: FilmicColors.subtleRule,
                    ),
                    Padding(
                      padding: EdgeInsets.fromLTRB(
                        LayoutConstants.space16,
                        LayoutConstants.space8,
                        LayoutConstants.space16,
                        LayoutConstants.space12 + bottomInset,
                      ),
                      child: _buildActionRow(),
                    ),
                  ],
                ),
              ),
            ),
          );
        },
      ),
    );
  }
}
