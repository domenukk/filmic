import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/s79_grading_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../../core/widgets/mount_count_notifier.dart';
import '../../state/filmic_controller.dart';
import 'histogram_painter.dart';
import 'rgb_parade_painter.dart';
import 'vectorscope_painter.dart';
import 'waveform_painter.dart';

/// Compact Scopes & Telemetry panel for Viewfinder and Darkroom Info drawer.
class ScopesHudPanel extends StatefulWidget {
  const ScopesHudPanel({
    super.key,
    required this.scopes,
    required this.displayMode,
    required this.onSelectDisplayMode,
    required this.onCalibrateOneShotAwb,
    this.onToggleFalseColor,
    this.onCycleGamutWarning,
    this.onCycleChannelIsolation,
    this.activeRecipe,
    this.onClose,
    this.compact = false,
    this.paradeDensityBins,
    this.vectorscopeDensityBins,
    this.vectorscopeGridDim = LayoutConstants.vectorscopeDefaultGridDim,
  });

  /// Count of currently mounted live [ScopesHudPanel] widgets so
  /// `ViewfinderTopRightOverlays` auto-suppresses the corner mini-histogram
  /// whenever live scopes are open.
  static final MountCountNotifier openLivePanelCount = MountCountNotifier();

  /// Three core non-overlapping scope modes in live Viewfinder (Hist + Wave,
  /// RGB Parade, Vectorscope); compact Darkroom `Details` separates full-width
  /// `Histogram` and `Waveform` so neither graph is squeezed to half width.
  static const List<ScopeDisplayMode> coreModes = <ScopeDisplayMode>[
    ScopeDisplayMode.dualScopes,
    ScopeDisplayMode.rgbParade,
    ScopeDisplayMode.vectorscope,
  ];

  static const List<ScopeDisplayMode> compactDetailModes = <ScopeDisplayMode>[
    ScopeDisplayMode.rgbParadeHistogram,
    ScopeDisplayMode.lumaWaveformIre,
    ScopeDisplayMode.rgbParade,
    ScopeDisplayMode.vectorscope,
  ];

  final FrameScopes scopes;
  final FilmRecipe? activeRecipe;
  final ScopeDisplayMode displayMode;
  final ValueChanged<ScopeDisplayMode> onSelectDisplayMode;

  /// One-shot white balance lock for live frames. `null` hides the WB lock
  /// button, e.g. in the Darkroom where the frame is already captured.
  final VoidCallback? onCalibrateOneShotAwb;

  /// Optional False Color exposure-map toggle shown in live Viewfinder scopes.
  /// When omitted on a live [ScopesHudPanel] backed by a [ProviderScope],
  /// delegates directly to [FilmicStudioController.toggleFalseColor].
  final VoidCallback? onToggleFalseColor;

  /// Optional callback cycling out-of-gamut warning space in live monitoring HUD.
  final VoidCallback? onCycleGamutWarning;

  /// Optional callback cycling monochrome RGB/Luma channel isolation in live monitoring HUD.
  final VoidCallback? onCycleChannelIsolation;

  /// Optional callback invoked when `ScopeDisplayMode.minimalHud` (`×`) is
  /// tapped in Live Viewfinder. When `null` (Darkroom Info drawer), `minimalHud`
  /// is omitted completely.
  final VoidCallback? onClose;
  final bool compact;

  /// Optional GPU/SIMD parade and vectorscope normalized `[0..1]` density bins.
  final List<double>? paradeDensityBins;
  final List<double>? vectorscopeDensityBins;
  final int vectorscopeGridDim;

  @override
  State<ScopesHudPanel> createState() => _ScopesHudPanelState();
}

class _ScopesHudPanelState extends State<ScopesHudPanel> {
  static const double _modeIconSize = 18.0;
  static const double _metricGlyphSize = 12.0;
  static const double _frostedSecondaryAlpha = 0.84;
  static const double _frostedShadowAlpha = 0.72;
  static const double _frostedShadowBlur = 2.5;
  static const double _frostedShadowOffsetY = 0.5;

  bool _registeredLivePanel = false;

  FrameScopes get scopes => widget.scopes;
  FilmRecipe? get activeRecipe => widget.activeRecipe;
  ScopeDisplayMode get displayMode => widget.displayMode;
  ValueChanged<ScopeDisplayMode> get onSelectDisplayMode =>
      widget.onSelectDisplayMode;
  VoidCallback? get onCalibrateOneShotAwb => widget.onCalibrateOneShotAwb;
  VoidCallback? get onClose => widget.onClose;
  bool get compact => widget.compact;
  List<double>? get paradeDensityBins => widget.paradeDensityBins;
  List<double>? get vectorscopeDensityBins => widget.vectorscopeDensityBins;
  int get vectorscopeGridDim => widget.vectorscopeGridDim;

  bool get _isLiveViewfinderPanel =>
      widget.onCalibrateOneShotAwb != null ||
      widget.onToggleFalseColor != null ||
      widget.onClose != null;

  void _syncLiveRegistration({required bool active}) {
    if (active == _registeredLivePanel) {
      return;
    }
    _registeredLivePanel = active;
    if (active) {
      ScopesHudPanel.openLivePanelCount.increment();
    } else {
      ScopesHudPanel.openLivePanelCount.decrement();
    }
  }

  @override
  void initState() {
    super.initState();
    _syncLiveRegistration(active: _isLiveViewfinderPanel);
  }

  @override
  void didUpdateWidget(covariant ScopesHudPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncLiveRegistration(active: _isLiveViewfinderPanel);
  }

  @override
  void dispose() {
    _syncLiveRegistration(active: false);
    super.dispose();
  }

  FilmicStudioController? _resolveControllerIfLive(BuildContext context) {
    if (onCalibrateOneShotAwb == null || activeRecipe == null) {
      return null;
    }
    final hasScope =
        context.findAncestorWidgetOfExactType<UncontrolledProviderScope>() !=
                null ||
            context.findAncestorWidgetOfExactType<ProviderScope>() != null;
    if (!hasScope) {
      return null;
    }
    return ProviderScope.containerOf(context, listen: false)
        .read(filmicStudioControllerProvider.notifier);
  }

  VoidCallback? _resolveToggleFalseColor(BuildContext context) {
    final explicit = widget.onToggleFalseColor;
    if (explicit != null) {
      return explicit;
    }
    return _resolveControllerIfLive(context)?.toggleFalseColor;
  }

  VoidCallback? _resolveCycleGamutWarning(BuildContext context) {
    final explicit = widget.onCycleGamutWarning;
    if (explicit != null) {
      return explicit;
    }
    return _resolveControllerIfLive(context)?.cycleGamutWarningSpace;
  }

  VoidCallback? _resolveCycleChannelIsolation(BuildContext context) {
    final explicit = widget.onCycleChannelIsolation;
    if (explicit != null) {
      return explicit;
    }
    return _resolveControllerIfLive(context)?.cycleChannelIsolationMode;
  }

  List<double>? get _effectiveParadeDensityBins {
    final explicit = paradeDensityBins;
    if (explicit != null && explicit.isNotEmpty) {
      return explicit;
    }
    return scopes.rgbParadeBins.isNotEmpty ? scopes.rgbParadeBins : null;
  }

  List<double>? get _effectiveVectorscopeDensityBins {
    final explicit = vectorscopeDensityBins;
    if (explicit != null && explicit.isNotEmpty) {
      return explicit;
    }
    return scopes.vectorscopeBins.isNotEmpty ? scopes.vectorscopeBins : null;
  }

  Widget _buildHistogramCanvas() {
    return RepaintBoundary(
      child: CustomPaint(
        painter: HistogramPainter(scopes: scopes),
        child: const SizedBox.expand(),
      ),
    );
  }

  Widget _buildWaveformCanvas() {
    return RepaintBoundary(
      child: CustomPaint(
        painter: WaveformPainter(columns: scopes.waveformColumns),
        child: const SizedBox.expand(),
      ),
    );
  }

  Widget _buildRgbParadeCanvas() {
    return RepaintBoundary(
      child: CustomPaint(
        painter: RgbParadePainter(
          columns: scopes.waveformColumns,
          densityBins: _effectiveParadeDensityBins,
        ),
        child: const SizedBox.expand(),
      ),
    );
  }

  Widget _buildVectorscopeCanvas() {
    return RepaintBoundary(
      child: CustomPaint(
        painter: VectorscopePainter(
          scopes: scopes,
          densityBins: _effectiveVectorscopeDensityBins,
          gridDim: vectorscopeGridDim,
        ),
        child: const SizedBox.expand(),
      ),
    );
  }

  Widget _buildPaddedScopeRow({
    required double height,
    required Widget child,
  }) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
      ),
      child: SizedBox(
        height: height,
        child: child,
      ),
    );
  }

  List<Widget> _buildScopeCanvasRows() {
    final histHeight = compact
        ? LayoutConstants.histogramCanvasHeightCompact
        : LayoutConstants.histogramCanvasHeight;
    final waveHeight = compact
        ? LayoutConstants.waveformCanvasHeightCompact
        : LayoutConstants.waveformCanvasHeight;
    final paradeHeight = compact
        ? LayoutConstants.rgbParadeCanvasHeightCompact
        : LayoutConstants.rgbParadeCanvasHeight;
    final vectorHeight = compact
        ? LayoutConstants.vectorscopeCanvasHeightCompact
        : LayoutConstants.vectorscopeCanvasHeight;

    return switch (displayMode) {
      ScopeDisplayMode.dualScopes => compact
          ? <Widget>[
              _buildPaddedScopeRow(
                height: histHeight,
                child: _buildHistogramCanvas(),
              ),
            ]
          : <Widget>[
              _buildPaddedScopeRow(
                height: histHeight,
                child: _buildHistogramCanvas(),
              ),
              const SizedBox(height: LayoutConstants.space4),
              _buildPaddedScopeRow(
                height: waveHeight,
                child: _buildWaveformCanvas(),
              ),
            ],
      ScopeDisplayMode.rgbParadeHistogram => <Widget>[
          _buildPaddedScopeRow(
            height: histHeight,
            child: _buildHistogramCanvas(),
          ),
        ],
      ScopeDisplayMode.lumaWaveformIre => <Widget>[
          _buildPaddedScopeRow(
            height: waveHeight,
            child: _buildWaveformCanvas(),
          ),
        ],
      ScopeDisplayMode.rgbParade => <Widget>[
          _buildPaddedScopeRow(
            height: paradeHeight,
            child: _buildRgbParadeCanvas(),
          ),
        ],
      ScopeDisplayMode.vectorscope => <Widget>[
          _buildPaddedScopeRow(
            height: vectorHeight,
            child: _buildVectorscopeCanvas(),
          ),
        ],
      ScopeDisplayMode.minimalHud => const <Widget>[],
    };
  }

  @override
  Widget build(BuildContext context) {
    return Container(
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          _buildHeaderRow(),
          ..._buildScopeCanvasRows(),
          const SizedBox(height: LayoutConstants.space2),
          _buildTelemetryMetricsRow(context),
        ],
      ),
    );
  }

  ScopeDisplayMode get _effectiveCompactSelectedMode =>
      compact && displayMode == ScopeDisplayMode.dualScopes
          ? ScopeDisplayMode.rgbParadeHistogram
          : displayMode;

  ScopeDisplayMode get _effectiveLiveSelectedMode =>
      displayMode == ScopeDisplayMode.rgbParadeHistogram ||
              displayMode == ScopeDisplayMode.lumaWaveformIre
          ? ScopeDisplayMode.dualScopes
          : displayMode;

  List<ScopeDisplayMode> get _visibleModes => <ScopeDisplayMode>[
        ...(compact && !_isLiveViewfinderPanel
            ? ScopesHudPanel.compactDetailModes
            : ScopesHudPanel.coreModes),
        if (onClose != null) ScopeDisplayMode.minimalHud,
      ];

  String _activeScopeHeaderLabel() {
    if (compact && !_isLiveViewfinderPanel) {
      return switch (_effectiveCompactSelectedMode) {
        ScopeDisplayMode.rgbParadeHistogram ||
        ScopeDisplayMode.dualScopes ||
        ScopeDisplayMode.minimalHud =>
          ScopeDisplayMode.rgbParadeHistogram.label,
        ScopeDisplayMode.lumaWaveformIre =>
          ScopeDisplayMode.lumaWaveformIre.label,
        ScopeDisplayMode.rgbParade => ScopeDisplayMode.rgbParade.label,
        ScopeDisplayMode.vectorscope => ScopeDisplayMode.vectorscope.label,
      };
    }
    final dr = scopes.dynamicRangeStops;
    if (dr.isFinite && dr > 0.0) {
      return '${displayMode.label}'
          '${StringConstants.readoutSeparator}'
          '${dr.toStringAsFixed(1)}'
          '${StringConstants.scopesEvSuffix}';
    }
    return displayMode.label;
  }

  Widget _buildHeaderTitleText() {
    return Text(
      _activeScopeHeaderLabel(),
      maxLines: 1,
      softWrap: false,
      overflow: TextOverflow.ellipsis,
      style: FilmicTheme.captionMonoStyle.copyWith(
        color: FilmicColors.silverHalidePrimary,
        fontWeight: FontWeight.w600,
        fontFeatures: const <FontFeature>[
          FontFeature.tabularFigures(),
        ],
      ),
    );
  }

  Widget _buildHeaderRow() {
    final modes = _visibleModes;
    final buttonsWidth = modes.length * LayoutConstants.minTouchTargetSize;
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final canFitSingleRow = constraints.maxWidth >=
              buttonsWidth + LayoutConstants.scopesHeaderMinInlineLabelWidth;
          if (canFitSingleRow) {
            return Row(
              children: <Widget>[
                Expanded(
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    alignment: Alignment.centerLeft,
                    child: _buildHeaderTitleText(),
                  ),
                ),
                const SizedBox(width: LayoutConstants.space4),
                for (final mode in modes) _buildScopeModeButton(mode),
              ],
            );
          }
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Padding(
                padding: const EdgeInsets.only(top: LayoutConstants.space2),
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: _buildHeaderTitleText(),
                ),
              ),
              Wrap(
                alignment: WrapAlignment.end,
                children: <Widget>[
                  for (final mode in modes) _buildScopeModeButton(mode),
                ],
              ),
            ],
          );
        },
      ),
    );
  }

  static const double _clippingVisibleThresholdPct = 0.05;
  static const String _gamutCompactP3Label = 'P3';
  static const String _gamutCompactRec2020Label = '2020';
  static const String _gamutCompactSpectralLabel = 'CIE';
  static const String _channelCompactLumaLabel = 'Y';

  static String _compactGamutBadge(GamutWarningSpace space) => switch (space) {
        GamutWarningSpace.off => '',
        GamutWarningSpace.rec709 => S79GradingStrings.gamutSrgbLabel,
        GamutWarningSpace.displayP3 => _gamutCompactP3Label,
        GamutWarningSpace.rec2020 => _gamutCompactRec2020Label,
        GamutWarningSpace.spectralLocus => _gamutCompactSpectralLabel,
      };

  static String _compactChannelBadge(ChannelIsolationMode mode) =>
      switch (mode) {
        ChannelIsolationMode.off => '',
        ChannelIsolationMode.red => S79GradingStrings.channelRedLabel,
        ChannelIsolationMode.green => S79GradingStrings.channelGreenLabel,
        ChannelIsolationMode.blue => S79GradingStrings.channelBlueLabel,
        ChannelIsolationMode.luminance => _channelCompactLumaLabel,
      };

  Widget _buildScopeModeButton(ScopeDisplayMode mode) {
    final activeMode = compact && !_isLiveViewfinderPanel
        ? _effectiveCompactSelectedMode
        : _effectiveLiveSelectedMode;
    final isSelected = activeMode == mode;
    return Semantics(
      button: true,
      selected: isSelected,
      label: mode.label,
      child: Tooltip(
        message: mode.label,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicViewfinderKeys.scopeModePill(mode.name),
          customBorder: const CircleBorder(),
          onTap: () {
            onSelectDisplayMode(mode);
            if (mode == ScopeDisplayMode.minimalHud) {
              onClose?.call();
            }
          },
          child: SizedBox.square(
            dimension: LayoutConstants.minTouchTargetSize,
            child: Center(
              child: FilmicTallyChoice(
                isSelected: isSelected,
                child: ScopeModeVectorIcon(
                  mode: mode,
                  size: _modeIconSize,
                  color: isSelected
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildMetricGlyphItem({
    required DialParameterIconKind kind,
    required String valueText,
    required String semanticsLabel,
    required TextStyle metricStyle,
    required double minValueWidth,
  }) {
    return Semantics(
      container: true,
      excludeSemantics: true,
      label: semanticsLabel,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          DialParameterVectorIcon(
            kind: kind,
            size: _metricGlyphSize,
            color: FilmicColors.seleniumSecondary,
          ),
          const SizedBox(width: LayoutConstants.space4),
          ConstrainedBox(
            constraints: BoxConstraints(minWidth: minValueWidth),
            child: Text(valueText, style: metricStyle),
          ),
        ],
      ),
    );
  }

  String _formatAlignedWhiteBalanceReadout() {
    final recipe = activeRecipe;
    if (recipe == null) {
      return '${scopes.estimatedTemperatureK.round()}${StringConstants.kelvinUnitSuffix}';
    }
    if (recipe.smartAwb) {
      final shiftK = recipe.awbShiftKelvin.round();
      if (shiftK == 0) {
        return StringConstants.modeAutoWhiteBalanceShort;
      }
      final signed = shiftK > 0 ? '+$shiftK' : '$shiftK';
      return '${StringConstants.awbShiftPrefix}$signed${StringConstants.kelvinUnitSuffix}';
    }
    return '${recipe.effectiveTemperatureK.round()}${StringConstants.kelvinUnitSuffix}';
  }

  Widget _buildTelemetryMetricsRow(BuildContext context) {
    final shadowPct =
        '${(scopes.shadowClippingRatio * LayoutConstants.percentScale).toStringAsFixed(1)}${StringConstants.percentSuffix}';
    final highlightPct =
        '${(scopes.highlightClippingRatio * LayoutConstants.percentScale).toStringAsFixed(1)}${StringConstants.percentSuffix}';
    final estK = scopes.estimatedTemperatureK.round();
    final wbText = _formatAlignedWhiteBalanceReadout();
    final isWbLocked = activeRecipe != null && !activeRecipe!.smartAwb;
    final lockLabel = isWbLocked
        ? StringConstants.scopesUnlockWbTooltip
        : '${StringConstants.scopesLockWbPrefix}$estK${StringConstants.scopesLockWbSuffix}';
    final toggleFalseColor = _resolveToggleFalseColor(context);
    final cycleGamut = _resolveCycleGamutWarning(context);
    final cycleChannel = _resolveCycleChannelIsolation(context);
    final isFalseColorActive = activeRecipe?.falseColorEnabled ?? false;
    final gamutSpace = activeRecipe?.gamutWarningSpace ?? GamutWarningSpace.off;
    final channelMode =
        activeRecipe?.channelIsolationMode ?? ChannelIsolationMode.off;

    final metricStyle = FilmicTheme.microEngravedStyle.copyWith(
      color: FilmicColors.silverHalidePrimary.withValues(
        alpha: _frostedSecondaryAlpha,
      ),
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
      shadows: <Shadow>[
        Shadow(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: _frostedShadowAlpha,
          ),
          blurRadius: _frostedShadowBlur,
          offset: const Offset(0.0, _frostedShadowOffsetY),
        ),
      ],
    );

    if (compact && !_isLiveViewfinderPanel) {
      final shadowVal =
          scopes.shadowClippingRatio * LayoutConstants.percentScale;
      final hiVal =
          scopes.highlightClippingRatio * LayoutConstants.percentScale;
      final parts = <String>[
        if (shadowVal >= _clippingVisibleThresholdPct)
          '${StringConstants.scopesShadowsPrefix}$shadowPct',
        if (hiVal >= _clippingVisibleThresholdPct)
          '${StringConstants.scopesHighlightsPrefix}$highlightPct',
        if (shadowVal < _clippingVisibleThresholdPct &&
            hiVal < _clippingVisibleThresholdPct)
          StringConstants.scopesNoClippingLabel,
        if (scopes.dynamicRangeStops.isFinite && scopes.dynamicRangeStops > 0.0)
          '${scopes.dynamicRangeStops.toStringAsFixed(1)}${StringConstants.scopesEvSuffix}',
      ];
      return Padding(
        padding: const EdgeInsets.fromLTRB(
          LayoutConstants.space12,
          LayoutConstants.space2,
          LayoutConstants.space12,
          LayoutConstants.space2,
        ),
        child: Text(
          parts.join(StringConstants.readoutSeparator),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: FilmicTheme.captionMonoStyle.copyWith(
            color: FilmicColors.seleniumSecondary,
            fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
          ),
        ),
      );
    }

    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space2,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: FittedBox(
              fit: BoxFit.scaleDown,
              alignment: Alignment.centerLeft,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  _buildMetricGlyphItem(
                    kind: DialParameterIconKind.shadow,
                    valueText: shadowPct,
                    semanticsLabel:
                        '${StringConstants.scopesShadowsPrefix}$shadowPct',
                    metricStyle: metricStyle,
                    minValueWidth: LayoutConstants.scopesPercentMetricMinWidth,
                  ),
                  const SizedBox(width: LayoutConstants.space8),
                  _buildMetricGlyphItem(
                    kind: DialParameterIconKind.exposure,
                    valueText: highlightPct,
                    semanticsLabel:
                        '${StringConstants.scopesHighlightsPrefix}$highlightPct',
                    metricStyle: metricStyle,
                    minValueWidth: LayoutConstants.scopesPercentMetricMinWidth,
                  ),
                  const SizedBox(width: LayoutConstants.space8),
                  _buildMetricGlyphItem(
                    kind: DialParameterIconKind.temperature,
                    valueText: wbText,
                    semanticsLabel:
                        '${StringConstants.scopesWhiteBalancePrefix}$wbText',
                    metricStyle: metricStyle,
                    minValueWidth: LayoutConstants.scopesWbMetricMinWidth,
                  ),
                ],
              ),
            ),
          ),
          if (cycleGamut != null) ...<Widget>[
            const SizedBox(width: LayoutConstants.space2),
            _buildMonitoringCycleButton(
              buttonKey: S79GradingKeys.scopesGamutCheckButton,
              icon: GamutCheckVectorIcon(
                size: gamutSpace.isActive
                    ? LayoutConstants.inlineIconSize
                    : _modeIconSize,
                isActive: gamutSpace.isActive,
                color: gamutSpace.isActive
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.seleniumSecondary,
              ),
              activeBadge: _compactGamutBadge(gamutSpace),
              tooltip:
                  '${S79GradingStrings.gamutCheckLabel}: ${gamutSpace.shortLabel}',
              isActive: gamutSpace.isActive,
              onTap: cycleGamut,
            ),
          ],
          if (cycleChannel != null) ...<Widget>[
            const SizedBox(width: LayoutConstants.space2),
            _buildMonitoringCycleButton(
              buttonKey: S79GradingKeys.scopesChannelViewButton,
              icon: ChannelViewVectorIcon(
                size: channelMode.isActive
                    ? LayoutConstants.inlineIconSize
                    : _modeIconSize,
                isActive: channelMode.isActive,
                color: channelMode.isActive
                    ? FilmicColors.brassDialAccent
                    : FilmicColors.seleniumSecondary,
              ),
              activeBadge: _compactChannelBadge(channelMode),
              tooltip:
                  '${S79GradingStrings.channelViewLabel}: ${channelMode.shortLabel}',
              isActive: channelMode.isActive,
              onTap: cycleChannel,
            ),
          ],
          if (toggleFalseColor != null) ...<Widget>[
            const SizedBox(width: LayoutConstants.space2),
            _buildFalseColorToggleButton(
              isActive: isFalseColorActive,
              onToggle: toggleFalseColor,
            ),
          ],
          if (onCalibrateOneShotAwb case final onLockWhiteBalance?) ...<Widget>[
            const SizedBox(width: LayoutConstants.space2),
            _buildLockWhiteBalanceButton(
              onLockWhiteBalance: onLockWhiteBalance,
              lockLabel: lockLabel,
              isWbLocked: isWbLocked,
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildMonitoringCycleButton({
    required Key buttonKey,
    required Widget icon,
    required String activeBadge,
    required String tooltip,
    required bool isActive,
    required VoidCallback onTap,
  }) {
    final content = isActive && activeBadge.isNotEmpty
        ? Row(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              icon,
              const SizedBox(width: LayoutConstants.space2),
              Text(
                activeBadge,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  color: FilmicColors.brassDialAccent,
                  fontWeight: FontWeight.w700,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ],
          )
        : icon;
    return Semantics(
      button: true,
      toggled: isActive,
      label: tooltip,
      child: Tooltip(
        message: tooltip,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: buttonKey,
          canRequestFocus: false,
          customBorder: isActive ? null : const CircleBorder(),
          borderRadius: isActive
              ? BorderRadius.circular(LayoutConstants.radiusPill)
              : null,
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minWidth: LayoutConstants.minTouchTargetSize,
              minHeight: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: LayoutConstants.unscaledCropFactor,
              child: Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: isActive ? LayoutConstants.space4 : 0.0,
                ),
                child: FilmicTallyChoice(
                  isSelected: isActive,
                  child: content,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildFalseColorToggleButton({
    required bool isActive,
    required VoidCallback onToggle,
  }) {
    return Semantics(
      button: true,
      toggled: isActive,
      label: StringConstants.proToolFalseColorSemantics,
      child: Tooltip(
        message: StringConstants.proToolFalseColorSemantics,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicSettingsKeys.scopesToggleFalseColorButton,
          customBorder: const CircleBorder(),
          onTap: onToggle,
          child: SizedBox.square(
            dimension: LayoutConstants.minTouchTargetSize,
            child: Center(
              child: FilmicTallyChoice(
                isSelected: isActive,
                child: ProToolChipVectorIcon(
                  kind: ProToolVectorKind.falseColor,
                  size: _modeIconSize,
                  isActive: isActive,
                  color: isActive
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildLockWhiteBalanceButton({
    required VoidCallback onLockWhiteBalance,
    required String lockLabel,
    required bool isWbLocked,
  }) {
    return Semantics(
      button: true,
      toggled: isWbLocked,
      label: lockLabel,
      child: Tooltip(
        message: lockLabel,
        excludeFromSemantics: true,
        preferBelow: false,
        child: InkWell(
          key: FilmicViewfinderKeys.scopesLockWhiteBalanceButton,
          customBorder: const CircleBorder(),
          onTap: onLockWhiteBalance,
          child: SizedBox.square(
            dimension: LayoutConstants.minTouchTargetSize,
            child: Center(
              child: FilmicTallyChoice(
                isSelected: isWbLocked,
                child: ProToolChipVectorIcon(
                  kind: ProToolVectorKind.wbLock,
                  size: _modeIconSize,
                  isActive: isWbLocked,
                  color: isWbLocked
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
