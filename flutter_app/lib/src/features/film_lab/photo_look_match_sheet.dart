import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/filmic_bridge_grading_tools.dart';
import '../../services/filmic_bridge_service.dart';
import '../../services/photo_import_service.dart';
import '../../state/filmic_controller.dart';
import 'film_recipe_shelves.dart';

const List<String> _referencePhotoExtensions = <String>[
  'jpg',
  'jpeg',
  'png',
  'webp',
  'jxl',
  'bmp',
  'tif',
  'tiff',
];

const String _hexHashPrefix = '#';
const int _hexRgbLength = 6;
const int _hexRadix = 16;
const int _opaqueAlphaMask = 0xFF000000;
const int _statusMaxLines = 2;
const double _paletteSwatchDiameter = LayoutConstants.space14;
const double _paletteSwatchTrailingGap = 5.0;

Color _parseHexSwatch(String hex) {
  final clean = hex.replaceFirst(_hexHashPrefix, '').trim();
  if (clean.length != _hexRgbLength) {
    return FilmicColors.seleniumSecondary;
  }
  final parsed = int.tryParse(clean, radix: _hexRadix);
  if (parsed == null) {
    return FilmicColors.seleniumSecondary;
  }
  return Color(_opaqueAlphaMask | parsed);
}

/// Inline borderless reference-photo look matcher (`Match Look` single photo +
/// `Before / After` 33³ `.cube` 3D LUT fitter) mounted inside `Import`.
class PhotoLookMatchControls extends ConsumerStatefulWidget {
  const PhotoLookMatchControls({
    super.key,
    required this.onApplied,
    this.onImportCustomCubeLut,
    this.initialExtractedLook,
    this.leadingButtons = const <Widget>[],
  });

  final VoidCallback onApplied;
  final ValueChanged<String>? onImportCustomCubeLut;
  final ExtractedPhotoLook? initialExtractedLook;
  final List<Widget> leadingButtons;

  @override
  ConsumerState<PhotoLookMatchControls> createState() =>
      _PhotoLookMatchControlsState();
}

class _PhotoLookMatchControlsState
    extends ConsumerState<PhotoLookMatchControls> {
  ExtractedPhotoLook? _extracted;
  String? _statusMessage;
  bool _isError = false;
  bool _isBusy = false;

  @override
  void initState() {
    super.initState();
    _extracted = widget.initialExtractedLook;
  }

  Future<void> _pickAndExtractReferencePhoto() async {
    if (_isBusy) {
      return;
    }
    setState(() {
      _isBusy = true;
      _statusMessage = null;
      _isError = false;
    });
    try {
      final picked = await const PhotoImportService().pickFileWithExtensions(
        allowedExtensions: _referencePhotoExtensions,
      );
      if (!mounted) {
        return;
      }
      if (picked == null || picked.bytes.isEmpty) {
        setState(() => _isBusy = false);
        return;
      }
      final look = await const FilmicBridgeService()
          .extractLookFromReferencePhoto(photoBytes: picked.bytes);
      if (!mounted) {
        return;
      }
      setState(() {
        _extracted = look;
        _statusMessage = null;
        _isError = false;
        _isBusy = false;
      });
    } on Object catch (err, st) {
      debugPrint(
        'PhotoLookMatchControls: reference look extraction failed: $err\n$st',
      );
      if (!mounted) {
        return;
      }
      setState(() {
        _statusMessage = FilmicErrorSanitizer.sanitize(err);
        _isError = true;
        _isBusy = false;
      });
    }
  }

  Future<void> _pickAndFitBeforeAfterPair() async {
    if (_isBusy) {
      return;
    }
    setState(() {
      _isBusy = true;
      _statusMessage = GradingToolsStrings.pickBeforePhotoHint;
      _isError = false;
    });
    try {
      const picker = PhotoImportService();
      final before = await picker.pickFileWithExtensions(
        allowedExtensions: _referencePhotoExtensions,
      );
      if (!mounted) {
        return;
      }
      if (before == null || before.bytes.isEmpty) {
        setState(() {
          _statusMessage = null;
          _isBusy = false;
        });
        return;
      }
      setState(() => _statusMessage = GradingToolsStrings.pickAfterPhotoHint);
      final after = await picker.pickFileWithExtensions(
        allowedExtensions: _referencePhotoExtensions,
      );
      if (!mounted) {
        return;
      }
      if (after == null || after.bytes.isEmpty) {
        setState(() {
          _statusMessage = null;
          _isBusy = false;
        });
        return;
      }
      final cubeText = await const FilmicBridgeService()
          .fitCubeLutFromBeforeAfterPhotos(
            beforeBytes: before.bytes,
            afterBytes: after.bytes,
            title: GradingToolsStrings.matchedPairLookDefaultTitle,
          );
      if (!mounted) {
        return;
      }
      await _applyCubeLutText(cubeText);
    } on Object catch (err, st) {
      debugPrint(
        'PhotoLookMatchControls: before/after pair LUT fit failed: $err\n$st',
      );
      if (!mounted) {
        return;
      }
      setState(() {
        _statusMessage = FilmicErrorSanitizer.sanitize(err);
        _isError = true;
        _isBusy = false;
      });
    }
  }

  Future<void> _applyCubeLutText(String cubeText) async {
    if (widget.onImportCustomCubeLut != null) {
      widget.onImportCustomCubeLut!(cubeText);
      if (mounted) {
        setState(() {
          _extracted = null;
          _statusMessage = null;
          _isBusy = false;
        });
        widget.onApplied();
      }
      return;
    }
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final applied = await controller.saveAndApplyCustomCubeLut(cubeText);
    if (!mounted) {
      return;
    }
    setState(() {
      _extracted = null;
      _statusMessage = null;
      _isBusy = false;
    });
    if (applied != null) {
      widget.onApplied();
    }
  }

  void _applyExtractedRecipe(ExtractedPhotoLook look) {
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final current = ref.read(filmicStudioControllerProvider).activeRecipe;
    controller.updateRecipe(
      look.recipe.applyFilmSimPreservingRawDevelop(current),
    );
    setState(() {
      _extracted = null;
      _statusMessage = null;
    });
    widget.onApplied();
  }

  @override
  Widget build(BuildContext context) {
    final extracted = _extracted;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        HorizontalEdgeFadeMask(
          stops: LayoutConstants.horizontalEdgeFadeShaderStops,
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const BouncingScrollPhysics(),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                ...widget.leadingButtons,
                BorderlessShelfActionButton(
                  buttonKey: GradingToolsKeys.matchPhotoLookButton,
                  label: GradingToolsStrings.matchPhotoLookLabel,
                  tooltip: GradingToolsStrings.matchPhotoLookTooltip,
                  icon: const PhotoLookMatchVectorIcon(
                    size: LayoutConstants.menuIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  onTap: _isBusy
                      ? null
                      : () => unawaited(_pickAndExtractReferencePhoto()),
                ),
                BorderlessShelfActionButton(
                  buttonKey: GradingToolsKeys.matchPairLutButton,
                  label: GradingToolsStrings.matchPairLutLabel,
                  tooltip: GradingToolsStrings.matchPairLutTooltip,
                  icon: const BeforeAfterPairVectorIcon(
                    size: LayoutConstants.menuIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  onTap: _isBusy
                      ? null
                      : () => unawaited(_pickAndFitBeforeAfterPair()),
                ),
              ],
            ),
          ),
        ),
        if (_statusMessage != null)
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space6,
              vertical: LayoutConstants.space2,
            ),
            child: Text(
              _statusMessage!,
              maxLines: _statusMaxLines,
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: _isError
                    ? FilmicColors.safelightRedAccent
                    : FilmicColors.brassDialAccent,
              ),
            ),
          ),
        if (extracted != null) _buildExtractedPreview(extracted),
      ],
    );
  }

  Widget _buildExtractedPreview(ExtractedPhotoLook look) {
    final swatches = look.paletteHexes.isNotEmpty
        ? look.paletteHexes
        : <String>[
            look.shadowSwatchHex,
            look.midtoneSwatchHex,
            look.highlightSwatchHex,
          ];
    return Padding(
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space6,
        LayoutConstants.space4,
        LayoutConstants.space6,
        LayoutConstants.space4,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              for (final hex in swatches) ...<Widget>[
                Container(
                  width: _paletteSwatchDiameter,
                  height: _paletteSwatchDiameter,
                  margin: const EdgeInsets.only(
                    right: _paletteSwatchTrailingGap,
                  ),
                  decoration: BoxDecoration(
                    color: _parseHexSwatch(hex),
                    shape: BoxShape.circle,
                  ),
                ),
              ],
              const SizedBox(width: LayoutConstants.space4),
              Expanded(
                child: Text(
                  look.summary,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: LayoutConstants.space4),
          Wrap(
            spacing: LayoutConstants.space8,
            runSpacing: LayoutConstants.space2,
            children: <Widget>[
              BorderlessShelfActionButton(
                buttonKey: GradingToolsKeys.matchLookApplyRecipeButton,
                label: GradingToolsStrings.applyExtractedRecipeLabel,
                isPrimaryBrass: true,
                onTap: () => _applyExtractedRecipe(look),
              ),
              BorderlessShelfActionButton(
                buttonKey: GradingToolsKeys.matchLookApplyLutButton,
                label: GradingToolsStrings.applyExtractedLutLabel,
                onTap: () => unawaited(_applyCubeLutText(look.cubeLutText)),
              ),
              BorderlessShelfActionButton(
                buttonKey: GradingToolsKeys.matchLookDismissButton,
                label: GradingToolsStrings.dismissLabel,
                onTap: () => setState(() => _extracted = null),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
