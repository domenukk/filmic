import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/focus_exposure_hud_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../core/widgets/mount_count_notifier.dart';
import '../../rust/api.dart';
import '../../rust/scopes.dart';
import 'viewfinder_rangefinder_top_plate_painters.dart';

export 'viewfinder_rangefinder_top_plate_painters.dart';

/// Optical vs. digital sensor crop metadata for one device focal stop in
/// `FloatingFocalLengthSelector` (`S22.4`).
final class LensOpticalCropDescriptor {
  const LensOpticalCropDescriptor({
    required this.stopFocalLabel,
    required this.isPrimaryForPhysicalCamera,
    required this.nativeFocalMm,
    required this.cropFactor,
    this.hasCalibratedFocalLength = true,
  });

  /// Describes [stop], a [LensRoute] planned by Rust `plan_focal_stops`.
  factory LensOpticalCropDescriptor.fromStop(
    LensRoute stop, {
    bool hasCalibratedFocalLength = true,
  }) =>
      LensOpticalCropDescriptor(
        stopFocalLabel: stop.focalLabel,
        isPrimaryForPhysicalCamera: stop.isNativeStop,
        nativeFocalMm: stop.equivalentFocalMm.round(),
        cropFactor: stop.cropFactor,
        hasCalibratedFocalLength: hasCalibratedFocalLength,
      );

  /// Rounded focal or zoom label framed by the stop (used in widget keys).
  final String stopFocalLabel;

  /// True when this stop is a physical camera at its native field of view
  /// (`OPT <nativeMm>`); false when it digitally crops into a camera (`<crop>×`).
  final bool isPrimaryForPhysicalCamera;

  /// 35mm-equivalent native focal length of the backing physical camera.
  final int nativeFocalMm;

  /// Linear sensor crop factor (`>= 1.0`).
  final double cropFactor;

  /// Whether [nativeFocalMm] was genuinely reported by camera hardware.
  final bool hasCalibratedFocalLength;

  /// True when this stop digitally crops into a physical camera.
  bool get isSensorCrop => !isPrimaryForPhysicalCamera;

  /// Compact micro-badge label (`OPT 24` for calibrated physical cameras, `OPT` for uncalibrated
  /// webcams, `2.0×` for digital crops).
  String get detailBadgeLabel => isPrimaryForPhysicalCamera
      ? (hasCalibratedFocalLength
          ? '${StringConstants.lensOpticalBadgePrefix}$nativeFocalMm'
          : StringConstants.lensOpticalBadgePrefix.trim())
      : '${cropFactor.toStringAsFixed(1)}${StringConstants.hslMultiplierSuffix}';
}

/// Tactile indicator beneath a focal-length stop distinguishing physical
/// optical cameras (1 dot when unselected, solid brass bar when active) from
/// digital/in-sensor crops (`N` dots matching the crop multiplier, e.g. 2 dots
/// for a `2×` crop) (`S22.4`).
class LensOpticalCropIndicatorBar extends StatelessWidget {
  const LensOpticalCropIndicatorBar({
    super.key,
    required this.isSelected,
    required this.isPrimaryForPhysicalCamera,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
  });

  final bool isSelected;
  final bool isPrimaryForPhysicalCamera;
  final double cropFactor;

  /// Number of dots rendered for a non-native crop stop (`2` for `2×`, up to `3`
  /// for `3×+`), exposed for tests and accessibility parity.
  int get cropDotCount => cropFactor.isFinite
      ? cropFactor.round().clamp(
            LayoutConstants.focalSelectorMinCropDotCount,
            LayoutConstants.focalSelectorMaxCropDotCount,
          )
      : LayoutConstants.focalSelectorMinCropDotCount;

  static Widget _buildOpticalBar({
    required double width,
    required Color color,
  }) =>
      Container(
        width: width,
        height: LayoutConstants.focalSelectorOpticalBarHeight,
        decoration: BoxDecoration(
          color: color,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSharp),
        ),
      );

  static Widget _buildDot({
    required double size,
    required Color color,
  }) =>
      Container(
        width: size,
        height: size,
        decoration: BoxDecoration(
          color: color,
          shape: BoxShape.circle,
        ),
      );

  @override
  Widget build(BuildContext context) {
    if (isPrimaryForPhysicalCamera) {
      if (isSelected) {
        return _buildOpticalBar(
          width: LayoutConstants.focalSelectorActiveOpticalBarWidth,
          color: FilmicColors.brassDialAccent,
        );
      }
      return _buildDot(
        size: LayoutConstants.focalSelectorOpticalDotSize,
        color: FilmicColors.silverHalidePrimary.withValues(
          alpha: LayoutConstants.rangefinderPlatePrimaryAlpha,
        ),
      );
    }

    final dotColor = isSelected
        ? FilmicColors.brassDialAccent
        : FilmicColors.seleniumSecondary.withValues(
            alpha: LayoutConstants.rangefinderPlateSecondaryAlpha,
          );
    final count = cropDotCount;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        for (var i = 0; i < count; i++) ...<Widget>[
          if (i > 0)
            const SizedBox(width: LayoutConstants.focalSelectorCropDotGap),
          _buildDot(
            size: LayoutConstants.focalSelectorCropDotSize,
            color: dotColor,
          ),
        ],
      ],
    );
  }
}

/// Expandable micro-badge beneath a focal-length stop showing `OPT <nativeMm>`
/// for physical cameras or `<crop>×` for digital sensor crops (`S22.4`).
class LensOpticalCropDetailBadge extends StatelessWidget {
  const LensOpticalCropDetailBadge({
    super.key,
    required this.descriptor,
    required this.isSelected,
  });

  final LensOpticalCropDescriptor descriptor;
  final bool isSelected;

  @override
  Widget build(BuildContext context) {
    final isOptical = descriptor.isPrimaryForPhysicalCamera;
    final textColor = isOptical
        ? FilmicColors.brassDialAccent
        : (isSelected
            ? FilmicColors.silverHalidePrimary
            : FilmicColors.seleniumSecondary);
    return Text(
      descriptor.detailBadgeLabel,
      key: FilmicViewfinderKeys.lensPillOpticalCropDetail(
          descriptor.stopFocalLabel),
      style: FilmicTheme.microEngravedStyle.copyWith(
        fontSize: LayoutConstants.focalSelectorDetailFontSize,
        height: 1.0,
        letterSpacing: LayoutConstants.tightLetterSpacing,
        fontWeight: isOptical ? FontWeight.w700 : FontWeight.w500,
        fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
        color: textColor,
      ),
    );
  }
}

/// Rangefinder-style lens engraving for the active device stop, built only from what the
/// hardware reports: framed focal, maximum aperture when known (`1:1.8`), and the digital crop
/// for crop stops, e.g. `24mm 1:1.8` or `48mm 1:1.8 · 2.0× CROP` (`S22.5`).
String lensEngravingForStop(
  LensRoute? stop, {
  double? apertureFNumber,
  bool hasCalibratedFocalLength = true,
  double? mainBaseFocalMm,
}) {
  if (stop == null) {
    return '';
  }
  final primaryLabel = hasCalibratedFocalLength
      ? '${stop.focalLabel}mm'
      : stop.relativeZoomLabel(mainBaseFocalMm ?? stop.equivalentFocalMm);
  final buffer = StringBuffer(primaryLabel);
  if (apertureFNumber != null &&
      apertureFNumber.isFinite &&
      apertureFNumber > 0) {
    buffer.write(' 1:${apertureFNumber.toStringAsFixed(1)}');
  }
  if (!stop.isNativeStop) {
    buffer
      ..write(StringConstants.lensEngravingCropSeparator)
      ..write(stop.cropFactor.toStringAsFixed(1))
      ..write(StringConstants.hslMultiplierSuffix)
      ..write(StringConstants.lensEngravingCropSuffix);
  }
  return buffer.toString();
}

/// Anodized rangefinder top plate & vulcanite grip accent with
/// tap-to-toggle live 64-bin luminance/RGB histogram and Ansel Adams Zone System
/// exposure scale (`S22.5`).
class ViewfinderRangefinderTopPlateBand extends StatefulWidget {
  const ViewfinderRangefinderTopPlateBand({
    super.key = FilmicViewfinderKeys.viewfinderRangefinderTopPlateBand,
    this.activeStop,
    this.apertureFNumber,
    this.scopes,
    this.showHistogramMode,
    this.showLiveScopes = false,
    this.onToggleMode,
  });

  /// Active optical/digital lens stop announced via screen-reader [Semantics].
  final LensRoute? activeStop;

  /// Hardware-reported maximum aperture (f-number) for [activeStop], when known.
  final double? apertureFNumber;

  final FrameScopes? scopes;

  /// Optional controlled histogram-mode flag persisted by `FilmicStudioState`.
  /// Falls back to internal widget state when `null`.
  final bool? showHistogramMode;

  /// When `true` (`ScopesHudPanel` is already open), hides the redundant `HIST`
  /// pill and keeps the top plate on optical engraving telemetry.
  final bool showLiveScopes;

  /// Optional callback invoked when the user taps the rangefinder window or
  /// `HIST` pill. Falls back to toggling internal widget state when `null`.
  final VoidCallback? onToggleMode;

  /// Count of currently mounted [ViewfinderRangefinderTopPlateBand] widgets
  /// actively displaying the zone histogram, used by `ViewfinderTopRightOverlays`
  /// so the corner mini-histogram never appears alongside the top-plate histogram.
  static final MountCountNotifier activeHistogramCount = MountCountNotifier();

  @override
  State<ViewfinderRangefinderTopPlateBand> createState() =>
      _ViewfinderRangefinderTopPlateBandState();
}

class _ViewfinderRangefinderTopPlateBandState
    extends State<ViewfinderRangefinderTopPlateBand> {
  static const double _defaultDynamicRangeStops = 11.4;
  static const double _defaultMeanLumaIre = 50.0;
  static const double _maxIreScale = 100.0;
  static const double _inactiveZoneAlpha = 0.72;
  static const double _engravedBrandMarkSize = 15.0;
  static const double _engravedBrandMarkAlpha = 0.42;

  bool _localShowHistogramMode = false;
  bool _registeredActiveHistogram = false;

  bool get _effectiveShowHistogramMode =>
      !widget.showLiveScopes &&
      (widget.showHistogramMode ?? _localShowHistogramMode);

  void _syncHistogramRegistration({required bool active}) {
    if (active == _registeredActiveHistogram) {
      return;
    }
    _registeredActiveHistogram = active;
    if (active) {
      ViewfinderRangefinderTopPlateBand.activeHistogramCount.increment();
    } else {
      ViewfinderRangefinderTopPlateBand.activeHistogramCount.decrement();
    }
  }

  @override
  void initState() {
    super.initState();
    _syncHistogramRegistration(active: _effectiveShowHistogramMode);
  }

  @override
  void didUpdateWidget(covariant ViewfinderRangefinderTopPlateBand oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncHistogramRegistration(active: _effectiveShowHistogramMode);
  }

  @override
  void dispose() {
    _syncHistogramRegistration(active: false);
    super.dispose();
  }

  void _toggleMode() {
    if (widget.showLiveScopes) {
      return;
    }
    if (widget.onToggleMode != null) {
      widget.onToggleMode!();
      return;
    }
    setState(() {
      _localShowHistogramMode = !_localShowHistogramMode;
      _syncHistogramRegistration(active: _effectiveShowHistogramMode);
    });
  }

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor:
          widget.showLiveScopes ? MouseCursor.defer : SystemMouseCursors.click,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: widget.showLiveScopes ? null : _toggleMode,
        child: ClipRect(
          // Paint the static vulcanite texture in its own RepaintBoundary layer
          // so per-frame viewfinder/histogram repaints never re-record its
          // ~500 knurl dots.
          child: Stack(
            children: <Widget>[
              const Positioned.fill(
                child: RepaintBoundary(
                  child: CustomPaint(
                    painter: RangefinderVulcaniteTexturePainter(),
                  ),
                ),
              ),
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal:
                      LayoutConstants.rangefinderTopPlateHorizontalInset,
                  vertical: LayoutConstants.rangefinderTopPlateVerticalInset,
                ),
                decoration: const BoxDecoration(
                  border: Border(
                    top: BorderSide(
                      color: FilmicColors.matteHairlineBorder,
                      width: LayoutConstants.fineHairlineThickness,
                    ),
                    bottom: BorderSide(
                      color: FilmicColors.hairlineDivider,
                      width: LayoutConstants.fineHairlineThickness,
                    ),
                  ),
                ),
                child: Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      maxHeight:
                          LayoutConstants.rangefinderTopPlateWindowMaxHeight,
                    ),
                    child: _buildRecessedRangefinderWindow(),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildRecessedRangefinderWindow() {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: LayoutConstants.space6,
        vertical: LayoutConstants.space4,
      ),
      child: _effectiveShowHistogramMode
          ? _buildHistogramModeContent()
          : _buildEngravingModeContent(),
    );
  }

  /// Icon-only resting state: the focal stop is already engraved on the focal
  /// selector, so the plate shows nothing but a histogram glyph. The lens
  /// engraving and measured dynamic range stay available to screen readers.
  Widget _buildEngravingModeContent() {
    final engraving = lensEngravingForStop(
      widget.activeStop,
      apertureFNumber: widget.apertureFNumber,
    );
    final drStops =
        widget.scopes?.dynamicRangeStops ?? _defaultDynamicRangeStops;
    final drLabel =
        '${StringConstants.rangefinderTopPlateDrPrefix}${drStops.toStringAsFixed(1)}${StringConstants.rangefinderTopPlateStopsSuffix}';
    return Semantics(
      key: FilmicViewfinderKeys.viewfinderRangefinderTopPlateEngravingMode,
      label: <String>[engraving, drLabel].where((s) => s.isNotEmpty).join(', '),
      child: Row(
        children: <Widget>[
          ExcludeSemantics(
            child: FilmicBrandMarkVectorIcon(
              size: _engravedBrandMarkSize,
              color: FilmicColors.seleniumSecondary.withValues(
                alpha: _engravedBrandMarkAlpha,
              ),
            ),
          ),
          const Spacer(),
          if (!widget.showLiveScopes) _buildHistToggleButton(active: false),
        ],
      ),
    );
  }

  Widget _buildHistogramModeContent() {
    final meanIre = (widget.scopes?.meanLumaIre ?? _defaultMeanLumaIre).clamp(
      0.0,
      _maxIreScale,
    );
    final activeZoneIndex = ((meanIre / _maxIreScale) *
            (StringConstants.anselAdamsZoneScaleLabels.length - 1))
        .round()
        .clamp(0, StringConstants.anselAdamsZoneScaleLabels.length - 1);
    return Row(
      key: FilmicViewfinderKeys.viewfinderRangefinderTopPlateHistogramMode,
      children: <Widget>[
        Expanded(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: <Widget>[
              RepaintBoundary(
                child: SizedBox(
                  height: LayoutConstants.rangefinderTopPlateHistogramHeight,
                  width: double.infinity,
                  child: CustomPaint(
                    painter: RangefinderTopPlateHistogramPainter(
                      scopes: widget.scopes,
                    ),
                  ),
                ),
              ),
              const SizedBox(height: LayoutConstants.space2),
              _buildAnselAdamsZoneScaleRow(activeZoneIndex),
            ],
          ),
        ),
        if (!widget.showLiveScopes) ...<Widget>[
          const SizedBox(width: LayoutConstants.space8),
          _buildHistToggleButton(active: true),
        ],
      ],
    );
  }

  Widget _buildAnselAdamsZoneScaleRow(int activeZoneIndex) {
    const zones = StringConstants.anselAdamsZoneScaleLabels;
    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceBetween,
      children: <Widget>[
        for (var i = 0; i < zones.length; i++)
          Text(
            zones[i],
            style: FilmicTheme.microEngravedStyle.copyWith(
              fontSize: LayoutConstants.rangefinderTopPlateZoneScaleFontSize,
              height: 1.0,
              color: i == activeZoneIndex
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.seleniumSecondary.withValues(
                      alpha: _inactiveZoneAlpha,
                    ),
              fontWeight:
                  i == activeZoneIndex ? FontWeight.w700 : FontWeight.w500,
            ),
          ),
      ],
    );
  }

  Widget _buildHistToggleButton({required bool active}) {
    return Semantics(
      container: true,
      button: true,
      toggled: active,
      label: StringConstants.rangefinderTopPlateHistToggleTooltip,
      child: Tooltip(
        message: StringConstants.rangefinderTopPlateHistToggleTooltip,
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(
            key: FilmicViewfinderKeys.viewfinderRangefinderTopPlateHistToggle,
            behavior: HitTestBehavior.opaque,
            onTap: _toggleMode,
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                minWidth: LayoutConstants.minTouchTargetSize,
                minHeight: LayoutConstants.minTouchTargetSize,
              ),
              child: Center(
                widthFactor: LayoutConstants.unscaledCropFactor,
                heightFactor: LayoutConstants.unscaledCropFactor,
                child: Container(
                  width: LayoutConstants.toolsButtonSize,
                  height: LayoutConstants.toolsButtonSize,
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: active
                        ? FilmicColors.brassDialAccent.withValues(
                            alpha: LayoutConstants
                                .borderlessChipSelectedAccentAlpha,
                          )
                        : Colors.transparent,
                  ),
                  child: HistogramVectorIcon(
                    size: LayoutConstants.rangefinderHistIconSize,
                    isActive: active,
                    color: active
                        ? FilmicColors.brassDialAccent
                        : FilmicColors.seleniumSecondary,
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
