import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/api.dart';

/// Compact flat table displaying parsed DNG/RAW sensor metadata (`RawMetadataInfo` from `rawloader`)
/// and capture file metrics.
class RawMetadataInspector extends StatelessWidget {
  const RawMetadataInspector({
    super.key,
    required this.capture,
    required this.fallbackDngMetadata,
  });

  final CapturedFrameRecord? capture;
  final RawMetadataInfo? fallbackDngMetadata;

  @override
  Widget build(BuildContext context) {
    final rec = capture;
    final meta = rec != null ? rec.rawMetadata : fallbackDngMetadata;

    return Container(
      color: FilmicColors.vulcaniteSurface,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          if (meta != null) ...<Widget>[
            _MetaRow(
              label: 'Sensor',
              value:
                  '${meta.model.startsWith(meta.make) ? meta.model : "${meta.make} ${meta.model}"} · ${meta.width}×${meta.height}',
            ),
            const Divider(height: 1),
            _MetaRow(
              label: 'Color Filter',
              value: meta.cfaPattern,
              valueColor: FilmicColors.brassDialAccent,
            ),
            const Divider(height: 1),
            _MetaRow(
              label: 'White Balance',
              value: meta.wbCoeffs
                  .take(3)
                  .map(
                    (c) =>
                        c.isFinite && c > 0.0 ? c.toStringAsFixed(2) : '1.00',
                  )
                  .join(' : '),
            ),
            const Divider(height: 1),
          ],
          if (rec != null) ...<Widget>[
            _MetaRow(
              label: 'Film Stock',
              value: rec.stockPreset.name,
            ),
            const Divider(height: 1),
            _MetaRow(
              label: 'Exposure',
              value:
                  '${AppConstants.formatShutterSpeed(rec.shutterSpeedS)} · ISO ${rec.recipeSnapshot.iso} · ${rec.lensPreset.code} · ${AppConstants.formatFocusDistance(rec.focusDistanceM)}',
            ),
            const Divider(height: 1),
            _MetaRow(
              label: 'Files',
              value:
                  'JPEG ${(rec.jpegSizeBytes / 1024).toStringAsFixed(0)} KB${rec.dngSizeBytes > 0 ? " + DNG ${(rec.dngSizeBytes / 1024).toStringAsFixed(0)} KB" : ""}',
            ),
            const Divider(height: 1),
          ],
        ],
      ),
    );
  }
}

class _MetaRow extends StatelessWidget {
  const _MetaRow({
    required this.label,
    required this.value,
    this.valueColor = FilmicColors.silverHalidePrimary,
  });

  final String label;
  final String value;
  final Color valueColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space12,
        vertical: LayoutConstants.space4,
      ),
      child: Row(
        children: <Widget>[
          SizedBox(
            width: 100.0,
            child: Text(label, style: FilmicTheme.captionMonoStyle),
          ),
          Expanded(
            child: Text(
              value,
              textAlign: TextAlign.right,
              style: FilmicTheme.captionMonoStyle.copyWith(
                color: valueColor,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
