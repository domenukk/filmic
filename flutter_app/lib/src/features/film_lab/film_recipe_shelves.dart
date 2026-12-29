import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/presets.dart';
import '../../services/filmic_recipe_io_service.dart';
import '../../services/photo_import_service.dart';
import '../../state/filmic_controller.dart';
import 'photo_look_match_sheet.dart';

part 'film_recipe_import_and_saved_rows.dart';

/// Mutually exclusive inline collapsible shelf shown at the top of `Stocks`.
enum FilmStockActiveShelf {
  none,
  saveRecipe,
  importRecipe,
}

const double _saveRecipeDialogMaxWidth = 360.0;
const int _statusMaxLines = 2;
const String _cubeExtension = '.cube';
const String _cubeLutSizeToken = 'lut_3d_size';
const String _cubeDomainMinToken = 'domain_min';
const String _cubeDomainMaxToken = 'domain_max';
const List<String> _recipeAndLutExtensions = <String>[
  'filmic',
  'json',
  'cube',
];
const String _textInputShowMethod = 'TextInput.show';

/// Returns `true` when [raw] looks like an Adobe/Iridas `.cube` 3D LUT body
/// rather than a `.filmic` JSON recipe or `filmic://` deep link.
bool looksLikeCubeLutPayload(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty || trimmed.startsWith('{')) {
    return false;
  }
  final lower = trimmed.toLowerCase();
  return lower.contains(_cubeLutSizeToken) ||
      lower.contains(_cubeDomainMinToken) ||
      lower.contains(_cubeDomainMaxToken);
}

/// Returns `true` when [entry] is a user-saved preset rather than an auto-seeded
/// built-in film stock file whose description or calibration drifted across releases.
bool isUserSavedFilmicRecipe(
  SavedFilmicRecipeEntry entry,
  List<FilmStockPreset> catalog,
) {
  final rawName = entry.recipe.name.trim();
  final label = rawName.isEmpty ? entry.fileName.trim() : rawName;
  final lower = label.toLowerCase();
  final matchingBuiltIn = catalog
      .where((preset) => preset.name.trim().toLowerCase() == lower)
      .firstOrNull;
  if (matchingBuiltIn == null) {
    return true;
  }
  return entry.customAccentArgb != null;
}

/// Borderless recessed tonal input decoration shared by `Save Preset` and
/// `Import` inline shelves inside `Stocks`.
InputDecoration buildBorderlessStocksFieldDecoration({
  required String hintText,
  TextStyle hintStyle = FilmicTheme.microEngravedStyle,
  EdgeInsetsGeometry contentPadding = const EdgeInsets.symmetric(
    horizontal: LayoutConstants.space10,
    vertical: LayoutConstants.space10,
  ),
}) {
  final border = OutlineInputBorder(
    borderRadius: BorderRadius.circular(LayoutConstants.radiusMedium),
    borderSide: BorderSide.none,
  );
  return InputDecoration(
    isDense: true,
    filled: true,
    fillColor: FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayTextFieldAlpha,
    ),
    hintText: hintText,
    hintStyle: hintStyle.copyWith(color: FilmicColors.seleniumSecondary),
    border: border,
    enabledBorder: border,
    focusedBorder: border,
    contentPadding: contentPadding,
  );
}

/// Borderless icon+text action button used inside inline preset shelves.
class BorderlessShelfActionButton extends StatelessWidget {
  const BorderlessShelfActionButton({
    super.key,
    required this.buttonKey,
    required this.label,
    required this.onTap,
    this.tooltip,
    this.icon,
    this.isPrimaryBrass = false,
  });

  final Key buttonKey;
  final String label;
  final VoidCallback? onTap;
  final String? tooltip;
  final Widget? icon;
  final bool isPrimaryBrass;

  @override
  Widget build(BuildContext context) {
    final effectiveTooltip = tooltip ?? label;
    final fgColor = isPrimaryBrass
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary;
    return Semantics(
      button: true,
      enabled: onTap != null,
      label: label,
      excludeSemantics: true,
      onTap: onTap,
      child: Tooltip(
        message: effectiveTooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: buttonKey,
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
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space8,
                    vertical: LayoutConstants.space6,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      if (icon != null) ...<Widget>[
                        icon!,
                        const SizedBox(width: LayoutConstants.space6),
                      ],
                      Text(
                        label,
                        maxLines: 1,
                        softWrap: false,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: fgColor,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Borderless `44x44dp` icon submit button for single-line inline shelf inputs.
class BorderlessShelfIconSubmitButton extends StatelessWidget {
  const BorderlessShelfIconSubmitButton({
    super.key,
    required this.buttonKey,
    required this.tooltip,
    required this.onTap,
  });

  final Key buttonKey;
  final String tooltip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      label: tooltip,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            key: buttonKey,
            canRequestFocus: false,
            customBorder: const CircleBorder(),
            onTap: onTap,
            child: const SizedBox.square(
              dimension: LayoutConstants.minTouchTargetSize,
              child: Center(
                child: HudAuxiliaryVectorIcon(
                  kind: HudAuxiliaryVectorKind.check,
                  size: LayoutConstants.toolbarIconSize,
                  color: FilmicColors.brassDialAccent,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Compact borderless `Save Preset` shelf: curated analog color swatches on
/// top, a preset-name input with inline cancel/checkmark actions, and an
/// optional single-line preset description input.
class FilmRecipeSaveShelf extends StatefulWidget {
  const FilmRecipeSaveShelf({
    super.key,
    required this.initialName,
    required this.fallbackName,
    required this.onSave,
    this.onSaveWithColor,
    this.onSaveWithMetadata,
    required this.onCancel,
    this.onCommitMetadata,
    this.initialDescription = '',
    this.initialAccentColorHex,
    this.showColorSwatches = true,
    this.showDescriptionInput = true,
    this.autofocusName = true,
    this.padding = const EdgeInsets.fromLTRB(
      LayoutConstants.space12,
      LayoutConstants.space4,
      LayoutConstants.space6,
      LayoutConstants.space6,
    ),
  });

  /// Custom preset name to prefill when renaming an already custom preset, or
  /// empty string when starting from a built-in stock so the field never
  /// repeats the selected stock's title.
  final String initialName;

  /// Fallback preset name used when the user submits without typing a title.
  final String fallbackName;

  /// Optional custom preset description to prefill when editing a saved preset.
  final String initialDescription;

  final ValueChanged<String> onSave;
  final void Function(String name, String? accentColorHex)? onSaveWithColor;
  final void Function(
    String name,
    String? description,
    String? accentColorHex,
  )? onSaveWithMetadata;
  final VoidCallback onCancel;
  final ValueChanged<String>? onCommitMetadata;
  final String? initialAccentColorHex;
  final bool showColorSwatches;
  final bool showDescriptionInput;
  final bool autofocusName;
  final EdgeInsetsGeometry padding;

  @override
  State<FilmRecipeSaveShelf> createState() => _FilmRecipeSaveShelfState();
}

class _FilmRecipeSaveShelfState extends State<FilmRecipeSaveShelf> {
  static const double _swatchTouchSize = 32.0;
  static const double _swatchDotDiameter = 12.0;
  static const double _swatchGapDiameter = 15.5;
  static const double _swatchRingDiameter = 18.0;

  late final TextEditingController _nameController;
  late final TextEditingController _descriptionController;
  late final FocusNode _nameFocusNode;
  late String _selectedColorHex;

  @override
  void initState() {
    super.initState();
    _nameController = TextEditingController(text: widget.initialName);
    _descriptionController = TextEditingController(
      text: widget.initialDescription,
    );
    _nameFocusNode = FocusNode();
    _selectedColorHex =
        FilmicPresetAccentSwatch.tryFromHex(widget.initialAccentColorHex)
                ?.hex ??
            FilmicPresetAccentSwatch.gold.hex;
    if (_nameController.text.isNotEmpty) {
      _nameController.selection = TextSelection(
        baseOffset: 0,
        extentOffset: _nameController.text.length,
      );
    }
    if (widget.autofocusName) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) {
          return;
        }
        _nameFocusNode.requestFocus();
        unawaited(_requestSoftKeyboard());
      });
    }
  }

  Future<void> _requestSoftKeyboard() async {
    try {
      await SystemChannels.textInput.invokeMethod<void>(_textInputShowMethod);
    } on Object catch (error) {
      debugPrint('[FilmRecipeSaveShelf] Soft keyboard show skipped: $error');
    }
  }

  @override
  void didUpdateWidget(covariant FilmRecipeSaveShelf oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.initialName != widget.initialName &&
        _nameController.text == oldWidget.initialName) {
      _nameController.text = widget.initialName;
    }
    if (oldWidget.initialDescription != widget.initialDescription &&
        _descriptionController.text == oldWidget.initialDescription) {
      _descriptionController.text = widget.initialDescription;
    }
  }

  @override
  void dispose() {
    _nameFocusNode.dispose();
    _nameController.dispose();
    _descriptionController.dispose();
    super.dispose();
  }

  String _resolvedName() {
    final typed = _nameController.text.trim();
    if (typed.isNotEmpty) {
      return typed;
    }
    return widget.fallbackName.trim();
  }

  String? _resolvedDescription() {
    final typed = _descriptionController.text.trim();
    return typed.isEmpty ? null : typed;
  }

  void _handleCommitMetadata() {
    final typed = _nameController.text.trim();
    if (typed.isNotEmpty) {
      widget.onCommitMetadata?.call(typed);
    }
  }

  void _handleSave() {
    final name = _resolvedName();
    final withMetadata = widget.onSaveWithMetadata;
    if (withMetadata != null) {
      withMetadata(name, _resolvedDescription(), _selectedColorHex);
      return;
    }
    final withColor = widget.onSaveWithColor;
    if (withColor != null) {
      withColor(name, _selectedColorHex);
      return;
    }
    widget.onSave(name);
  }

  Widget _buildColorSwatchRow() {
    return Padding(
      padding: const EdgeInsets.only(
        right: LayoutConstants.space6,
        bottom: LayoutConstants.space4,
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final minWidth =
              constraints.hasBoundedWidth ? constraints.maxWidth : 0.0;
          return HorizontalEdgeFadeMask(
            stops: LayoutConstants.horizontalEdgeFadeShaderStops,
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              physics: const BouncingScrollPhysics(),
              child: ConstrainedBox(
                constraints: BoxConstraints(minWidth: minWidth),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: <Widget>[
                    for (final swatch in FilmicPresetAccentSwatch.values)
                      Semantics(
                        button: true,
                        selected: _selectedColorHex == swatch.hex,
                        label:
                            '${FilmicFilmLabStrings.presetColorSwatchTooltipPrefix}${swatch.label}',
                        excludeSemantics: true,
                        child: Tooltip(
                          message: swatch.label,
                          excludeFromSemantics: true,
                          preferBelow: false,
                          child: InkWell(
                            key: FilmicFilmLabKeys.savedPresetColorSwatch(
                              swatch.hex,
                            ),
                            canRequestFocus: false,
                            customBorder: const CircleBorder(),
                            onTap: () =>
                                setState(() => _selectedColorHex = swatch.hex),
                            child: SizedBox.square(
                              dimension: _swatchTouchSize,
                              child: Center(
                                child: Container(
                                  width: _swatchRingDiameter,
                                  height: _swatchRingDiameter,
                                  alignment: Alignment.center,
                                  decoration: BoxDecoration(
                                    shape: BoxShape.circle,
                                    color: _selectedColorHex == swatch.hex
                                        ? FilmicColors.silverHalidePrimary
                                        : Colors.transparent,
                                  ),
                                  child: Container(
                                    width: _swatchGapDiameter,
                                    height: _swatchGapDiameter,
                                    alignment: Alignment.center,
                                    decoration: BoxDecoration(
                                      shape: BoxShape.circle,
                                      color: _selectedColorHex == swatch.hex
                                          ? FilmicColors.obsidianChassis
                                          : Colors.transparent,
                                    ),
                                    child: Container(
                                      width: _swatchDotDiameter,
                                      height: _swatchDotDiameter,
                                      decoration: BoxDecoration(
                                        shape: BoxShape.circle,
                                        color: Color(swatch.argb),
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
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

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: widget.padding,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          if (widget.showColorSwatches) _buildColorSwatchRow(),
          Row(
            children: <Widget>[
              Expanded(
                child: TextField(
                  key: FilmicFilmLabKeys.recipeNameInput,
                  controller: _nameController,
                  focusNode: _nameFocusNode,
                  autofocus: widget.autofocusName,
                  textInputAction: TextInputAction.done,
                  style: FilmicTheme.captionMonoStyle.copyWith(
                    color: FilmicColors.silverHalidePrimary,
                    fontWeight: FontWeight.w500,
                  ),
                  decoration: buildBorderlessStocksFieldDecoration(
                    hintText: FilmicFilmLabStrings.recipeNameHint,
                    hintStyle: FilmicTheme.captionMonoStyle,
                  ),
                  onEditingComplete: _handleCommitMetadata,
                  onSubmitted: (_) => _handleSave(),
                ),
              ),
              const SizedBox(width: LayoutConstants.space4),
              Semantics(
                button: true,
                label: FilmicFilmLabStrings.recipeCancelLabel,
                child: Tooltip(
                  message: FilmicFilmLabStrings.recipeCancelTooltip,
                  excludeFromSemantics: true,
                  preferBelow: false,
                  child: InkWell(
                    key: FilmicFilmLabKeys.cancelSaveRecipeButton,
                    canRequestFocus: false,
                    customBorder: const CircleBorder(),
                    onTap: widget.onCancel,
                    child: const SizedBox.square(
                      dimension: LayoutConstants.minTouchTargetSize,
                      child: Center(
                        child: ClosePanelVectorIcon(
                          size: LayoutConstants.inlineIconSize,
                          color: FilmicColors.seleniumSecondary,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              BorderlessShelfIconSubmitButton(
                buttonKey: FilmicFilmLabKeys.saveFilmicRecipeButton,
                tooltip: FilmicFilmLabStrings.recipeSaveTooltip,
                onTap: _handleSave,
              ),
            ],
          ),
          if (widget.showDescriptionInput)
            Padding(
              padding: const EdgeInsets.only(
                top: LayoutConstants.space6,
                right: LayoutConstants.space6,
              ),
              child: TextField(
                key: FilmicFilmLabKeys.recipeDescriptionInput,
                controller: _descriptionController,
                textInputAction: TextInputAction.done,
                style: FilmicTheme.captionMonoStyle.copyWith(
                  color: FilmicColors.silverHalidePrimary,
                ),
                decoration: buildBorderlessStocksFieldDecoration(
                  hintText: FilmicFilmLabStrings.recipeDescriptionHint,
                  hintStyle: FilmicTheme.captionMonoStyle,
                  contentPadding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space10,
                    vertical: LayoutConstants.space8,
                  ),
                ),
                onSubmitted: (_) => _handleSave(),
              ),
            ),
        ],
      ),
    );
  }
}

/// Shows a clean borderless smoked-glass modal dialog to name and save a photo
/// or video's look as a reusable preset.
Future<String?> showSaveRecipeDialog(
  BuildContext context, {
  required String initialName,
  required String fallbackName,
}) {
  return showDialog<String>(
    context: context,
    barrierColor: FilmicColors.obsidianChassis.withValues(
      alpha: LayoutConstants.frostedOverlayRailAlpha,
    ),
    builder: (dialogContext) {
      return Dialog(
        key: FilmicFilmLabKeys.saveRecipeDialog,
        backgroundColor: Colors.transparent,
        elevation: 0.0,
        insetPadding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space16,
          vertical: LayoutConstants.space24,
        ),
        child: ConstrainedBox(
          constraints:
              const BoxConstraints(maxWidth: _saveRecipeDialogMaxWidth),
          child: FilmicFrostedOverlaySurface(
            padding: const EdgeInsets.fromLTRB(
              LayoutConstants.space14,
              LayoutConstants.space12,
              LayoutConstants.space8,
              LayoutConstants.space10,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Padding(
                  padding: const EdgeInsets.only(left: LayoutConstants.space2),
                  child: Text(
                    FilmicFilmLabStrings.stocksSaveRecipeLabel,
                    style: FilmicTheme.captionMonoStyle.copyWith(
                      color: FilmicColors.silverHalidePrimary,
                      fontWeight: FontWeight.w700,
                      letterSpacing: LayoutConstants.titleLetterSpacing,
                    ),
                  ),
                ),
                const SizedBox(height: LayoutConstants.space8),
                FilmRecipeSaveShelf(
                  initialName: initialName,
                  fallbackName: fallbackName,
                  padding: EdgeInsets.zero,
                  onCancel: () => Navigator.of(dialogContext).pop(),
                  onSave: (name) => Navigator.of(dialogContext).pop(name),
                ),
              ],
            ),
          ),
        ),
      );
    },
  );
}
