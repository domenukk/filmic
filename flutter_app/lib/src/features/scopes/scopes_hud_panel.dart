import 'package:flutter/material.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/scopes.dart';
import 'histogram_painter.dart';
import 'waveform_painter.dart';

/// Compact Scopes & Telemetry panel for the Darkroom Info drawer.
class ScopesHudPanel extends StatelessWidget {
  const ScopesHudPanel({
    super.key,
    required this.scopes,
    required this.displayMode,
    required this.awbAlgorithm,
    required this.onSelectDisplayMode,
    required this.onSelectAwbAlgorithm,
    required this.onCalibrateOneShotAwb,
    this.compact = false,
  });

  final FrameScopes scopes;
  final ScopeDisplayMode displayMode;
  final AwbAlgorithm awbAlgorithm;
  final ValueChanged<ScopeDisplayMode> onSelectDisplayMode;
  final ValueChanged<AwbAlgorithm> onSelectAwbAlgorithm;
  final VoidCallback onCalibrateOneShotAwb;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final histHeight = compact
        ? LayoutConstants.histogramCanvasHeightCompact
        : LayoutConstants.histogramCanvasHeight;
    final waveHeight = compact
        ? LayoutConstants.waveformCanvasHeightCompact
        : LayoutConstants.waveformCanvasHeight;

    return Container(
      color: FilmicColors.vulcaniteSurface,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          _buildHeaderRow(),
          const Divider(height: 1),
          if (displayMode == ScopeDisplayMode.dualScopes ||
              displayMode == ScopeDisplayMode.rgbParadeHistogram) ...<Widget>[
            SizedBox(
              height: histHeight,
              child: CustomPaint(
                painter: HistogramPainter(scopes: scopes),
                child: const SizedBox.expand(),
              ),
            ),
            const Divider(height: 1),
          ],
          if (displayMode == ScopeDisplayMode.dualScopes ||
              displayMode == ScopeDisplayMode.lumaWaveformIre) ...<Widget>[
            SizedBox(
              height: waveHeight,
              child: CustomPaint(
                painter: WaveformPainter(columns: scopes.waveformColumns),
                child: const SizedBox.expand(),
              ),
            ),
            const Divider(height: 1),
          ],
          _buildTelemetryMetricsRow(),
        ],
      ),
    );
  }

  Widget _buildHeaderRow() {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space6,
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              'Scopes · ${scopes.dynamicRangeStops.toStringAsFixed(1)} EV',
              overflow: TextOverflow.ellipsis,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: FilmicColors.silverHalidePrimary,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          for (final mode in ScopeDisplayMode.values)
            Padding(
              padding: const EdgeInsets.only(left: LayoutConstants.space4),
              child: InkWell(
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: () => onSelectDisplayMode(mode),
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: LayoutConstants.space8,
                    vertical: LayoutConstants.space2,
                  ),
                  decoration: BoxDecoration(
                    color: displayMode == mode
                        ? FilmicColors.elevatedRowSurface
                        : Colors.transparent,
                    borderRadius:
                        BorderRadius.circular(LayoutConstants.radiusPill),
                    border: Border.all(
                      color: displayMode == mode
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.hairlineDivider,
                    ),
                  ),
                  child: Text(
                    mode.code,
                    style: FilmicTheme.microEngravedStyle.copyWith(
                      color: displayMode == mode
                          ? FilmicColors.brassDialAccent
                          : FilmicColors.seleniumSecondary,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildTelemetryMetricsRow() {
    final shadowPct = (scopes.shadowClippingRatio * 100.0).toStringAsFixed(1);
    final highlightPct =
        (scopes.highlightClippingRatio * 100.0).toStringAsFixed(1);
    final estK = scopes.estimatedTemperatureK.round();

    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space6,
      ),
      child: Wrap(
        spacing: LayoutConstants.space12,
        runSpacing: LayoutConstants.space4,
        alignment: WrapAlignment.spaceBetween,
        children: <Widget>[
          Text(
            'Shadows $shadowPct%',
            style: FilmicTheme.microEngravedStyle,
          ),
          Text(
            'Highlights $highlightPct%',
            style: FilmicTheme.microEngravedStyle,
          ),
          Text(
            'AWB ${estK}K',
            style: FilmicTheme.microEngravedStyle,
          ),
          InkWell(
            onTap: onCalibrateOneShotAwb,
            child: Text(
              'Lock WB',
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: FilmicColors.brassDialAccent,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
