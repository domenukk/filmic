import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/optical_enums.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../rust/api.dart';
import '../../services/gps_location_service.dart';

/// Borderless metadata table displaying verified camera, lens, resolution,
/// human-readable file sizes (`KB` / `MB` / `GB`), white balance, focus, and
/// parsed RAW sensor pattern (`RawMetadataInfo`) — omitting any field whose
/// underlying measurement is absent rather than substituting hardcoded values.
class RawMetadataInspector extends StatelessWidget {
  const RawMetadataInspector({
    super.key,
    required this.capture,
    required this.fallbackDngMetadata,
    this.videoClip,
    this.videoStockLabel,
    this.isCompact = true,
    this.showLocationRow = true,
    this.showExposureSummary = true,
    this.showDynamicRangeInFocus = true,
  });

  static const Key nonRawTableKey = FilmicDarkroomKeys.nonRawPhotoMetadataTable;
  static const Key videoTableKey = FilmicDarkroomKeys.videoClipMetadataTable;

  final CapturedFrameRecord? capture;
  final RawMetadataInfo? fallbackDngMetadata;
  final VideoRollItem? videoClip;
  final String? videoStockLabel;
  final bool isCompact;
  final bool showLocationRow;
  final bool showExposureSummary;
  final bool showDynamicRangeInFocus;

  static const int _wbMinRgbChannels = 3;
  static const int _wbFractionDigits = 2;
  static const int _mpFractionDigits = 1;
  static const int _drFractionDigits = 1;
  static const int _aspectDecimalDigits = 2;
  static const int _maxSimpleAspectTerm = 32;
  static const double _knownAspectMatchRelativeTolerance = 0.015;
  static const double _unitaryWbEpsilon = 0.01;
  static const String _aspectRatioSeparator = ':';
  static const double _pixelsPerMegapixel = 1000000.0;
  static const double _minDisplayedMegapixels = 0.1;
  static const int _wideValueCharThreshold = 16;
  static const int _leftPairValueFlex = 14;
  static const int _rightPairValueFlex = 11;
  static const double _leftLabelMinWidth = 88.0;
  static const double _rightLabelMinWidth = 74.0;
  static const Set<String> _syntheticCameraPlaceholders = <String>{
    'Filmic Digital Negative',
    'Filmic DNG',
    'Filmic',
    'Generic',
    'Linear / ProRAW DNG',
    'X-Trans DNG',
    'fake_device_0',
  };
  static const Set<String> _bayerQuadPatterns = <String>{
    'RGGB',
    'BGGR',
    'GRBG',
    'GBRG',
  };
  static const String _bayerSensorLabel = 'Bayer';
  static const String _xTransMatchToken = 'X-TRANS';
  static const String _xTransSensorLabel = 'X-Trans';
  static const String _dngFormatPrefix = 'DNG ';
  static const String _plusDngInfix = ' + DNG ';
  static const String _secondsUnitSuffix = 's';
  static const String _kelvinUnitSuffix = ' K';
  static const String _shutterQuoteSuffix = '"';
  static const String _wbRedPrefix = 'R ';
  static const String _wbBluePrefix = 'B ';
  static const String _wbMultiplierSuffix = '×';
  static const String _labelSensor = 'Sensor';
  static const String _labelStock = 'Preset';
  static const String _labelWb = 'WB';
  static const String _labelFiles = 'Files';
  static const String _labelLocation = 'Location';
  static const String _labelFormat = 'Format';
  static const String _labelLens = StringConstants.rawInspectorLensLabel;
  static const String _labelCamera =
      FilmicDarkroomStrings.rawInspectorCameraLabel;
  static const String _labelExposure =
      StringConstants.rawInspectorExposureLabel;
  static const String _labelExposureBias =
      StringConstants.rawInspectorExposureBiasLabel;
  static const String _labelFocus = StringConstants.rawInspectorFocusLabel;
  static const String _labelResolution =
      FilmicDarkroomStrings.rawInspectorResolutionLabel;
  static const String _labelTiming =
      FilmicDarkroomStrings.rawInspectorTimingLabel;
  static const String _labelPipeline =
      FilmicDarkroomStrings.rawInspectorPipelineLabel;
  static const String _labelDropped =
      FilmicDarkroomStrings.rawInspectorDroppedLabel;

  static int _gcd(int a, int b) {
    var x = a.abs();
    var y = b.abs();
    while (y != 0) {
      final t = x % y;
      x = y;
      y = t;
    }
    return x == 0 ? 1 : x;
  }

  static String? _matchKnownRatioLabel(
    double actualAspect,
    FramingAspectRatio ratio,
  ) {
    final target = ratio.targetAspect;
    if (ratio == FramingAspectRatio.openGate || target <= 0.0) {
      return null;
    }
    if ((actualAspect - target).abs() / target <=
        _knownAspectMatchRelativeTolerance) {
      return ratio.shortLabel.contains(_aspectRatioSeparator)
          ? ratio.shortLabel
          : '${ratio.shortLabel}$_aspectRatioSeparator${1}';
    }
    final inverse = 1.0 / target;
    if (ratio.shortLabel.contains(_aspectRatioSeparator) &&
        (actualAspect - inverse).abs() / inverse <=
            _knownAspectMatchRelativeTolerance) {
      final parts = ratio.shortLabel.split(_aspectRatioSeparator);
      if (parts.length == 2) {
        return '${parts[1]}$_aspectRatioSeparator${parts[0]}';
      }
    }
    return null;
  }

  static String _formatAspectRatio(
    int width,
    int height, {
    FramingAspectRatio? framingMask,
  }) {
    if (width <= 0 || height <= 0) {
      return '';
    }
    final actualAspect = width / height;
    if (framingMask != null) {
      final matchedActive = _matchKnownRatioLabel(actualAspect, framingMask);
      if (matchedActive != null) {
        return matchedActive;
      }
    }
    final divisor = _gcd(width, height);
    final rw = width ~/ divisor;
    final rh = height ~/ divisor;
    if (rw <= _maxSimpleAspectTerm && rh <= _maxSimpleAspectTerm) {
      return '$rw$_aspectRatioSeparator$rh';
    }
    for (final preset in FramingAspectRatio.values) {
      if (!preset.shortLabel.contains(_aspectRatioSeparator)) {
        continue;
      }
      final matchedPreset = _matchKnownRatioLabel(actualAspect, preset);
      if (matchedPreset != null) {
        return matchedPreset;
      }
    }
    return '${actualAspect.toStringAsFixed(_aspectDecimalDigits)}$_aspectRatioSeparator${1}';
  }

  static String _formatDimensionsSummary(
    int width,
    int height, {
    FramingAspectRatio? framingMask,
  }) {
    if (width <= 0 || height <= 0) {
      return '';
    }
    final mp = (width * height) / _pixelsPerMegapixel;
    final aspect = _formatAspectRatio(width, height, framingMask: framingMask);
    if (mp >= _minDisplayedMegapixels) {
      return '${mp.toStringAsFixed(_mpFractionDigits)} '
          '${FilmicDarkroomStrings.megapixelUnitSuffix}'
          '${StringConstants.readoutSeparator}$width×$height'
          '${aspect.isNotEmpty ? '${StringConstants.readoutSeparator}$aspect' : ''}';
    }
    return aspect.isNotEmpty
        ? '$width×$height${StringConstants.readoutSeparator}$aspect'
        : '$width×$height';
  }

  static String _formatSensorPattern(String rawPattern) {
    final trimmed = rawPattern.trim();
    if (trimmed.isEmpty) {
      return '';
    }
    final upper = trimmed.toUpperCase();
    if (_bayerQuadPatterns.contains(upper)) {
      return _bayerSensorLabel;
    }
    if (upper.startsWith(_xTransMatchToken)) {
      return _xTransSensorLabel;
    }
    return trimmed;
  }

  static String _cleanMakeModel(String rawMake, String rawModel) {
    final make = rawMake.trim();
    final model = rawModel.trim();
    final cleanMake = _syntheticCameraPlaceholders.contains(make) ? '' : make;
    final cleanModel = _syntheticCameraPlaceholders.contains(model)
        ? ''
        : model;
    if (cleanMake.isEmpty && cleanModel.isEmpty) {
      return '';
    }
    if (cleanMake.isEmpty) {
      return cleanModel;
    }
    if (cleanModel.isEmpty) {
      return cleanMake;
    }
    if (cleanModel.toLowerCase().startsWith(cleanMake.toLowerCase())) {
      return cleanModel;
    }
    final combined = '$cleanMake $cleanModel';
    return _syntheticCameraPlaceholders.contains(combined) ? '' : combined;
  }

  String _formatExposureSummary(CapturedFrameRecord rec) {
    final ev = rec.recipeSnapshot.exposureCompensation;
    final hasEv =
        ev.isFinite &&
        ev.abs() >= LayoutConstants.exposureCompVisibleThresholdEv;
    if (!showExposureSummary) {
      return hasEv ? AppConstants.formatSignedEv(ev) : '';
    }
    final parts = <String>[];
    if (rec.shutterSpeedS.isFinite && rec.shutterSpeedS > 0.0) {
      final rawSs = AppConstants.formatShutterSpeed(rec.shutterSpeedS);
      parts.add(
        rawSs.endsWith(_shutterQuoteSuffix)
            ? rawSs
            : '$rawSs$_secondsUnitSuffix',
      );
    }
    if (rec.recipeSnapshot.iso > 0) {
      parts.add('${StringConstants.isoPrefix}${rec.recipeSnapshot.iso}');
    }
    if (hasEv) {
      parts.add(AppConstants.formatSignedEv(ev));
    }
    return parts.join(StringConstants.readoutSeparator);
  }

  String _formatFocusAndDrSummary(CapturedFrameRecord rec) {
    final hasFocus = rec.focusDistanceM.isFinite && rec.focusDistanceM > 0.0;
    final focusText = hasFocus
        ? AppConstants.formatHudFocusDistance(rec.focusDistanceM)
        : '';
    final dr = showDynamicRangeInFocus
        ? rec.summary.scopes.dynamicRangeStops
        : 0.0;
    final hasDr = dr.isFinite && dr > 0.0;
    if (focusText.isNotEmpty && hasDr) {
      return '$focusText${StringConstants.readoutSeparator}'
          '${dr.toStringAsFixed(_drFractionDigits)}'
          '${StringConstants.rangefinderTopPlateStopsSuffix}';
    }
    if (focusText.isNotEmpty) {
      return focusText;
    }
    if (hasDr) {
      return '${dr.toStringAsFixed(_drFractionDigits)}'
          '${StringConstants.rangefinderTopPlateStopsSuffix}';
    }
    return '';
  }

  static double _effectiveWbKelvin(CapturedFrameRecord? rec) {
    if (rec == null) {
      return 0.0;
    }
    final temp = rec.recipeSnapshot.smartAwb
        ? rec.summary.scopes.estimatedTemperatureK
        : rec.recipeSnapshot.temperature;
    return temp.isFinite && temp > 0.0 ? temp : 0.0;
  }

  static String _formatWbSummary(
    RawMetadataInfo? rawMeta,
    CapturedFrameRecord? rec,
  ) {
    final kelvin = _effectiveWbKelvin(rec);
    if (kelvin > 0.0) {
      final kLabel = '${kelvin.round()}$_kelvinUnitSuffix';
      if (rec != null && rec.recipeSnapshot.smartAwb) {
        return '${StringConstants.modeAutoWhiteBalanceShort}'
            '${StringConstants.readoutSeparator}$kLabel';
      }
      return kLabel;
    }
    if (rawMeta != null && rawMeta.wbCoeffs.length >= _wbMinRgbChannels) {
      final r = rawMeta.wbCoeffs[0];
      final g = rawMeta.wbCoeffs[1];
      final b = rawMeta.wbCoeffs[2];
      if (r.isFinite &&
          g.isFinite &&
          b.isFinite &&
          r > 0.0 &&
          g > 0.0 &&
          b > 0.0) {
        final rn = r / g;
        final bn = b / g;
        final isUnitary =
            (rn - 1.0).abs() <= _unitaryWbEpsilon &&
            (bn - 1.0).abs() <= _unitaryWbEpsilon;
        if (!isUnitary) {
          return '$_wbRedPrefix${rn.toStringAsFixed(_wbFractionDigits)}$_wbMultiplierSuffix'
              '${StringConstants.readoutSeparator}'
              '$_wbBluePrefix${bn.toStringAsFixed(_wbFractionDigits)}$_wbMultiplierSuffix';
        }
      }
    }
    return '';
  }

  static String _formatLensSummary(CapturedFrameRecord? rec) {
    if (rec == null) {
      return '';
    }
    final apertureText = FmcExposureFormat.tryFormatAperture(rec.lensApertureF);
    final hasFocal = rec.hasKnownLensFocalMm;
    if (hasFocal && apertureText != null) {
      return '${rec.lensLabel}${StringConstants.readoutSeparator}$apertureText';
    }
    if (apertureText != null) {
      return apertureText;
    }
    return hasFocal ? rec.lensLabel : '';
  }

  static String _formatFilesSummary(CapturedFrameRecord? rec) {
    if (rec == null) {
      return '';
    }
    final hasPhoto = !rec.isRawOnly && rec.jpegSizeBytes > 0;
    final hasDng = rec.dngSizeBytes > 0;
    if (hasPhoto && hasDng) {
      return '${rec.photoFormat.code} ${FmcByteFormat.formatBytes(rec.jpegSizeBytes)}'
          '$_plusDngInfix${FmcByteFormat.formatBytes(rec.dngSizeBytes)}';
    }
    if (hasDng) {
      return '$_dngFormatPrefix${FmcByteFormat.formatBytes(rec.dngSizeBytes)}';
    }
    if (hasPhoto) {
      return '${rec.photoFormat.code} ${FmcByteFormat.formatBytes(rec.jpegSizeBytes)}';
    }
    return '';
  }

  static List<(String, String, String, String)> _packFieldsIntoRows(
    List<(String, String)> fields, {
    String? fullWidthLocation,
  }) {
    final rows = <(String, String, String, String)>[];
    (String, String)? pendingNarrow;
    for (final entry in fields) {
      final value = entry.$2.trim();
      if (value.isEmpty) {
        continue;
      }
      final isWide = value.length > _wideValueCharThreshold;
      if (isWide) {
        rows.add((entry.$1, value, '', ''));
        continue;
      }
      if (pendingNarrow == null) {
        pendingNarrow = (entry.$1, value);
      } else {
        rows.add((pendingNarrow.$1, pendingNarrow.$2, entry.$1, value));
        pendingNarrow = null;
      }
    }
    if (pendingNarrow != null) {
      rows.add((pendingNarrow.$1, pendingNarrow.$2, '', ''));
    }
    if (fullWidthLocation != null && fullWidthLocation.trim().isNotEmpty) {
      rows.add((_labelLocation, fullWidthLocation.trim(), '', ''));
    }
    return rows;
  }

  List<(String, String, String, String)> _buildVideoRowSpecs(
    VideoRollItem clip,
  ) {
    final resStr = _formatDimensionsSummary(clip.width, clip.height);
    final timingParts = <String>[
      clip.durationLabel,
      if (clip.fps > 0)
        '${clip.fps}${FilmicDarkroomStrings.videoFpsUnitSuffix}',
    ];
    final pipelineStr = clip.is10BitLog
        ? (clip.logSourceLabel.isNotEmpty
              ? '${FilmicDarkroomStrings.videoPipeline10BitLogPrefix} (${clip.logSourceLabel})'
              : FilmicDarkroomStrings.videoPipeline10BitLogPrefix)
        : FilmicDarkroomStrings.videoPipeline8BitSdrLabel;
    final baseStock = videoStockLabel ?? clip.stockId.name;
    final stockStr = clip.pushPullStop == FilmPushPullStop.boxSpeed
        ? baseStock
        : '$baseStock${StringConstants.readoutSeparator}${clip.pushPullStop.label}';
    final gps = showLocationRow ? clip.gps : null;
    final fields = <(String, String)>[
      (_labelResolution, resStr.isNotEmpty ? resStr : clip.resolutionLabel),
      (_labelTiming, timingParts.join(StringConstants.readoutSeparator)),
      (_labelPipeline, pipelineStr),
      (_labelStock, stockStr),
      if (clip.droppedFrames > 0) (_labelDropped, '${clip.droppedFrames}'),
    ];
    return _packFieldsIntoRows(
      fields,
      fullWidthLocation: gps != null ? formatGpsDms(gps) : null,
    );
  }

  @override
  Widget build(BuildContext context) {
    final rec = capture;
    final clip = videoClip;
    final meta = rec != null
        ? rec.rawMetadata
        : (clip == null ? fallbackDngMetadata : null);

    if (meta == null && rec == null && clip == null) {
      return const SizedBox.shrink();
    }

    final baseStyle = isCompact
        ? FilmicTheme.captionMonoStyle
        : FilmicTheme.bodyMonoStyle;
    final labelStyle = baseStyle.copyWith(
      color: FilmicColors.seleniumSecondary,
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
    );
    final valueStyle = baseStyle.copyWith(
      color: FilmicColors.silverHalidePrimary,
      fontWeight: FontWeight.w600,
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
    );
    final cellVerticalPad = isCompact
        ? LayoutConstants.space2
        : LayoutConstants.space6;
    final exposureLabel = showExposureSummary
        ? _labelExposure
        : _labelExposureBias;

    if (rec == null && clip != null) {
      final rows = _buildVideoRowSpecs(clip);
      if (rows.isEmpty) {
        return const SizedBox.shrink();
      }
      return _buildTableContainer(
        tableKey: videoTableKey,
        rowSpecs: rows,
        labelStyle: labelStyle,
        valueStyle: valueStyle,
        cellVerticalPad: cellVerticalPad,
      );
    }

    if (meta == null && rec != null) {
      final dimensionsStr = _formatDimensionsSummary(
        rec.summary.width,
        rec.summary.height,
        framingMask: rec.showFullNegative
            ? null
            : rec.recipeSnapshot.typedFramingMask,
      );
      final gps = showLocationRow ? rec.gps : null;
      final nonRawRows = _packFieldsIntoRows(<(String, String)>[
        (
          _labelCamera,
          _cleanMakeModel(rec.cameraMake ?? '', rec.cameraModel ?? ''),
        ),
        (_labelLens, _formatLensSummary(rec)),
        (_labelResolution, dimensionsStr),
        (_labelFiles, _formatFilesSummary(rec)),
        (exposureLabel, _formatExposureSummary(rec)),
        (_labelWb, _formatWbSummary(null, rec)),
        (_labelFocus, _formatFocusAndDrSummary(rec)),
        (_labelFormat, rec.photoFormat.label),
      ], fullWidthLocation: gps != null ? formatGpsDms(gps) : null);
      if (nonRawRows.isEmpty) {
        return const SizedBox.shrink();
      }
      return _buildTableContainer(
        tableKey: nonRawTableKey,
        rowSpecs: nonRawRows,
        labelStyle: labelStyle,
        valueStyle: valueStyle,
        cellVerticalPad: cellVerticalPad,
      );
    }

    final rawMeta = meta!;
    final cameraFromRaw = _cleanMakeModel(rawMeta.make, rawMeta.model);
    final cameraStr = cameraFromRaw.isNotEmpty
        ? cameraFromRaw
        : (rec != null
              ? _cleanMakeModel(rec.cameraMake ?? '', rec.cameraModel ?? '')
              : '');
    final hasRenderedDims =
        rec != null &&
        !rec.isRawOnly &&
        rec.summary.width > 0 &&
        rec.summary.height > 0;
    final displayWidth = hasRenderedDims ? rec.summary.width : rawMeta.width;
    final displayHeight = hasRenderedDims ? rec.summary.height : rawMeta.height;
    final resStr = _formatDimensionsSummary(
      displayWidth,
      displayHeight,
      framingMask: rec != null && !rec.showFullNegative
          ? rec.recipeSnapshot.typedFramingMask
          : null,
    );
    final gps = showLocationRow ? rec?.gps : null;
    final rowSpecs = _packFieldsIntoRows(<(String, String)>[
      (_labelCamera, cameraStr),
      (_labelLens, _formatLensSummary(rec)),
      (_labelResolution, resStr),
      (_labelFiles, _formatFilesSummary(rec)),
      (_labelWb, _formatWbSummary(rawMeta, rec)),
      if (rec != null) (_labelFocus, _formatFocusAndDrSummary(rec)),
      if (rec != null) (exposureLabel, _formatExposureSummary(rec)),
      (_labelSensor, _formatSensorPattern(rawMeta.cfaPattern)),
    ], fullWidthLocation: gps != null ? formatGpsDms(gps) : null);
    if (rowSpecs.isEmpty) {
      return const SizedBox.shrink();
    }
    return _buildTableContainer(
      rowSpecs: rowSpecs,
      labelStyle: labelStyle,
      valueStyle: valueStyle,
      cellVerticalPad: cellVerticalPad,
    );
  }

  Widget _buildTableContainer({
    Key? tableKey,
    required List<(String, String, String, String)> rowSpecs,
    required TextStyle labelStyle,
    required TextStyle valueStyle,
    required double cellVerticalPad,
  }) {
    return Container(
      color: Colors.transparent,
      padding: EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        isCompact ? LayoutConstants.space4 : LayoutConstants.space6,
        LayoutConstants.space12,
        LayoutConstants.space4,
      ),
      child: Column(
        key: tableKey,
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          for (final (lKey, lVal, rKey, rVal) in rowSpecs)
            _buildAlignedMetadataRow(
              leftLabel: lKey,
              leftValue: lVal,
              rightLabel: rKey,
              rightValue: rVal,
              labelStyle: labelStyle,
              valueStyle: valueStyle,
              verticalPadding: cellVerticalPad,
            ),
        ],
      ),
    );
  }

  Widget _buildAlignedMetadataRow({
    required String leftLabel,
    required String leftValue,
    required String rightLabel,
    required String rightValue,
    required TextStyle labelStyle,
    required TextStyle valueStyle,
    required double verticalPadding,
  }) {
    final hasRightColumn = rightLabel.isNotEmpty || rightValue.isNotEmpty;
    return Padding(
      padding: EdgeInsets.symmetric(vertical: verticalPadding),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: <Widget>[
          ConstrainedBox(
            constraints: const BoxConstraints(minWidth: _leftLabelMinWidth),
            child: Padding(
              padding: const EdgeInsets.only(right: LayoutConstants.space10),
              child: Text(leftLabel, maxLines: 1, style: labelStyle),
            ),
          ),
          if (!hasRightColumn)
            Expanded(
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.centerLeft,
                child: Text(leftValue, maxLines: 1, style: valueStyle),
              ),
            )
          else ...<Widget>[
            Expanded(
              flex: _leftPairValueFlex,
              child: Padding(
                padding: const EdgeInsets.only(right: LayoutConstants.space16),
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: Text(leftValue, maxLines: 1, style: valueStyle),
                ),
              ),
            ),
            if (rightLabel.isNotEmpty)
              SizedBox(
                width: _rightLabelMinWidth,
                child: Padding(
                  padding: const EdgeInsets.only(right: LayoutConstants.space8),
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    alignment: Alignment.centerLeft,
                    child: Text(rightLabel, maxLines: 1, style: labelStyle),
                  ),
                ),
              ),
            if (rightValue.isNotEmpty)
              Expanded(
                flex: _rightPairValueFlex,
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerRight,
                  child: Text(
                    rightValue,
                    maxLines: 1,
                    textAlign: TextAlign.right,
                    style: valueStyle,
                  ),
                ),
              ),
          ],
        ],
      ),
    );
  }
}
