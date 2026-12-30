import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_brass_tally.dart';
import '../../services/haptic_service.dart';
import 'film_lab_interactive_edit_scope.dart';

part 'color_balance_wheels_controls.dart';
part 'color_balance_wheels_painters.dart';

/// Perceptual radial curve exponent for Color Balance Wheels so subtle
/// `0–25%` film tints occupy a generous physical radius (`~4x` finer control
/// on the enlarged precision wheel) while preserving the full `0–100%` range.
const double colorWheelSaturationDisplayGamma = 1.45;
const double _wheelFullCircleDeg = 360.0;
const double _wheelHalfCircleDeg = 180.0;
const double _wheelPercentScale = 100.0;
const int _wheelFullCircleInt = 360;
const double _sharedExpandedPuckRadiusDp = 6.5;
const double _sharedExpandedRimStrokeWidthDp = 3.0;
const double _sharedExpandedLumaStripWidthDp = 30.0;
const double _sharedExpandedLumaStripPadYDp = 8.0;
const double _sharedExpandedLumaVerticalInsetDp = 5.0;

/// Maps normalized linear saturation `[0..1]` to perceptual radial fraction `[0..1]`.
double colorWheelDisplayRadiusFromSaturation(double saturation) {
  final clamped = saturation.clamp(0.0, 1.0);
  if (clamped <= 0.0) {
    return 0.0;
  }
  return math.pow(clamped, 1.0 / colorWheelSaturationDisplayGamma).toDouble();
}

/// Maps perceptual radial fraction `[0..1]` back to linear saturation `[0..1]`.
double colorWheelSaturationFromDisplayRadius(double displayRadius) {
  final clamped = displayRadius.clamp(0.0, 1.0);
  if (clamped <= 0.0) {
    return 0.0;
  }
  return math.pow(clamped, colorWheelSaturationDisplayGamma).toDouble();
}

/// Tone zone controlled by one of the three polar `OKab` Color Balance Wheels.
enum ColorBalanceZone {
  shadows(
    label: GradingToolsStrings.wheelShadowsLabel,
    wheelKey: GradingToolsKeys.colorWheelShadows,
    tabKey: GradingToolsKeys.colorWheelShadowsTab,
    lumaKey: GradingToolsKeys.colorWheelShadowsLuma,
  ),
  midtones(
    label: GradingToolsStrings.wheelMidtonesLabel,
    wheelKey: GradingToolsKeys.colorWheelMidtones,
    tabKey: GradingToolsKeys.colorWheelMidtonesTab,
    lumaKey: GradingToolsKeys.colorWheelMidtonesLuma,
  ),
  highlights(
    label: GradingToolsStrings.wheelHighlightsLabel,
    wheelKey: GradingToolsKeys.colorWheelHighlights,
    tabKey: GradingToolsKeys.colorWheelHighlightsTab,
    lumaKey: GradingToolsKeys.colorWheelHighlightsLuma,
  );

  const ColorBalanceZone({
    required this.label,
    required this.wheelKey,
    required this.tabKey,
    required this.lumaKey,
  });

  final String label;
  final Key wheelKey;
  final Key tabKey;
  final Key lumaKey;
}

/// Which control surface is expanded in the floating precision overlay.
enum _WheelPrecisionControl { disc, luma }

/// Edge-triggered magnetic detent state so haptics fire once per crossing.
enum _WheelDetentKind { none, neutral, baseline }

/// Immutable state snapshot for a single polar color wheel + vertical luma bar.
@immutable
class ColorBalanceWheelValue {
  const ColorBalanceWheelValue({
    required this.hueDeg,
    required this.saturation,
    required this.luma,
  });

  static const ColorBalanceWheelValue neutral = ColorBalanceWheelValue(
    hueDeg: 0.0,
    saturation: 0.0,
    luma: 0.0,
  );

  static const double _paramEpsilon = 0.001;
  static const double _hueEpsilonDeg = 0.5;

  final double hueDeg;
  final double saturation;
  final double luma;

  bool get isModified =>
      saturation > _paramEpsilon || luma.abs() > _paramEpsilon;

  /// Returns `true` when this vector differs visibly from [baseline].
  bool differsFrom(ColorBalanceWheelValue baseline) {
    if ((saturation - baseline.saturation).abs() > _paramEpsilon ||
        (luma - baseline.luma).abs() > _paramEpsilon) {
      return true;
    }
    if (saturation <= _paramEpsilon && baseline.saturation <= _paramEpsilon) {
      return false;
    }
    final rawDelta = (hueDeg - baseline.hueDeg).abs() % _wheelFullCircleDeg;
    final angularDelta = rawDelta > _wheelHalfCircleDeg
        ? _wheelFullCircleDeg - rawDelta
        : rawDelta;
    return angularDelta > _hueEpsilonDeg;
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is ColorBalanceWheelValue &&
          other.hueDeg == hueDeg &&
          other.saturation == saturation &&
          other.luma == luma;

  @override
  int get hashCode => Object.hash(hueDeg, saturation, luma);
}

@immutable
class _ExpandedWheelSnapshot {
  const _ExpandedWheelSnapshot({
    required this.zone,
    required this.control,
    required this.value,
    required this.baseline,
    required this.instrumentRect,
    required this.instrumentExtent,
    required this.scaleAlignment,
  });

  final ColorBalanceZone zone;
  final _WheelPrecisionControl control;
  final ColorBalanceWheelValue value;
  final ColorBalanceWheelValue baseline;
  final Rect instrumentRect;
  final double instrumentExtent;
  final Alignment scaleAlignment;

  _ExpandedWheelSnapshot withValues(
    ColorBalanceWheelValue nextValue,
    ColorBalanceWheelValue nextBaseline,
  ) => _ExpandedWheelSnapshot(
    zone: zone,
    control: control,
    value: nextValue,
    baseline: nextBaseline,
    instrumentRect: instrumentRect,
    instrumentExtent: instrumentExtent,
    scaleAlignment: scaleAlignment,
  );
}

/// Callback updating `(hueDeg, saturation)` for a polar color wheel.
typedef ColorWheelVectorCallback =
    void Function(double hueDeg, double saturation);

/// Responsive precision 3-Way Color Balance Wheels (`Shadows`, `Midtones`,
/// `Highlights`) with paired recessed vertical luminance sliders, baseline
/// home-detent markers, double-tap reset, and automatic floating precision
/// enlargement with zero-jump relative fine-grained drag.
class ColorBalanceWheelsWidget extends StatefulWidget {
  const ColorBalanceWheelsWidget({
    super.key,
    required this.shadows,
    required this.midtones,
    required this.highlights,
    required this.onShadowsWheelChanged,
    required this.onShadowsLumaChanged,
    required this.onMidtonesWheelChanged,
    required this.onMidtonesLumaChanged,
    required this.onHighlightsWheelChanged,
    required this.onHighlightsLumaChanged,
    this.baselineShadows = ColorBalanceWheelValue.neutral,
    this.baselineMidtones = ColorBalanceWheelValue.neutral,
    this.baselineHighlights = ColorBalanceWheelValue.neutral,
    this.onResetAll,
  });

  final ColorBalanceWheelValue shadows;
  final ColorBalanceWheelValue midtones;
  final ColorBalanceWheelValue highlights;
  final ColorBalanceWheelValue baselineShadows;
  final ColorBalanceWheelValue baselineMidtones;
  final ColorBalanceWheelValue baselineHighlights;
  final ColorWheelVectorCallback onShadowsWheelChanged;
  final ValueChanged<double> onShadowsLumaChanged;
  final ColorWheelVectorCallback onMidtonesWheelChanged;
  final ValueChanged<double> onMidtonesLumaChanged;
  final ColorWheelVectorCallback onHighlightsWheelChanged;
  final ValueChanged<double> onHighlightsLumaChanged;
  final VoidCallback? onResetAll;

  @override
  State<ColorBalanceWheelsWidget> createState() =>
      _ColorBalanceWheelsWidgetState();
}

class _ColorBalanceWheelsWidgetState extends State<ColorBalanceWheelsWidget> {
  static const double _threeUpBreakpointDp = 340.0;
  static const double _compactWheelDiameterDp = 132.0;
  static const double _wideWheelMaxDiameterDp = 112.0;
  static const double _wideWheelMinDiameterDp = 74.0;
  static const double _lumaBarWidthDp = 12.0;
  static const double _lumaBarGapDp = 1.5;
  static const double _compactLumaWidthBoostDp = 2.0;
  static const double _compactLumaGapBoostDp = 4.0;
  static const double _compactReadoutBoostDp = 16.0;
  static const double _readoutWidthDp = 86.0;
  static const double _miniDotDiameterDp = 9.0;
  static const double _threeUpSlotDivisor = 3.0;
  static const double _miniDotMinSat = 0.005;
  static const double _miniDotSatGain = 1.15;
  static const double _miniDotSatMin = 0.22;
  static const double _miniDotSatMax = 0.85;
  static const double _miniDotValue = 0.88;
  static const double _miniDotNeutralAlpha = 0.40;
  static const double _inactiveWheelDimOpacity = 0.34;
  static const double _expandedDiscMinDp = 156.0;
  static const double _expandedDiscMaxDp = 208.0;
  static const double _expandedLumaHeightDp = 184.0;
  static const double _overlayEdgeMarginDp = 8.0;
  static const Duration _overlayDismissDuration = Duration(milliseconds: 140);
  static const Duration _dimFadeDuration = Duration(milliseconds: 130);

  final ValueNotifier<_ExpandedWheelSnapshot?> _overlaySnapshotNotifier =
      ValueNotifier<_ExpandedWheelSnapshot?>(null);
  final ValueNotifier<bool> _overlayVisibleNotifier = ValueNotifier<bool>(
    false,
  );

  ColorBalanceZone _selectedZone = ColorBalanceZone.midtones;
  ColorBalanceZone? _activeOverlayZone;
  _WheelPrecisionControl? _activeOverlayControl;
  OverlayEntry? _overlayEntry;
  Timer? _dismissTimer;

  ColorBalanceWheelValue _valueFor(ColorBalanceZone zone) => switch (zone) {
    ColorBalanceZone.shadows => widget.shadows,
    ColorBalanceZone.midtones => widget.midtones,
    ColorBalanceZone.highlights => widget.highlights,
  };

  ColorBalanceWheelValue _baselineFor(ColorBalanceZone zone) => switch (zone) {
    ColorBalanceZone.shadows => widget.baselineShadows,
    ColorBalanceZone.midtones => widget.baselineMidtones,
    ColorBalanceZone.highlights => widget.baselineHighlights,
  };

  ColorWheelVectorCallback _wheelCallbackFor(ColorBalanceZone zone) =>
      switch (zone) {
        ColorBalanceZone.shadows => widget.onShadowsWheelChanged,
        ColorBalanceZone.midtones => widget.onMidtonesWheelChanged,
        ColorBalanceZone.highlights => widget.onHighlightsWheelChanged,
      };

  ValueChanged<double> _lumaCallbackFor(ColorBalanceZone zone) =>
      switch (zone) {
        ColorBalanceZone.shadows => widget.onShadowsLumaChanged,
        ColorBalanceZone.midtones => widget.onMidtonesLumaChanged,
        ColorBalanceZone.highlights => widget.onHighlightsLumaChanged,
      };

  bool get _anyModifiedFromBaseline =>
      widget.shadows.differsFrom(widget.baselineShadows) ||
      widget.midtones.differsFrom(widget.baselineMidtones) ||
      widget.highlights.differsFrom(widget.baselineHighlights);

  @override
  void didUpdateWidget(covariant ColorBalanceWheelsWidget oldWidget) {
    super.didUpdateWidget(oldWidget);
    final zone = _activeOverlayZone;
    final current = _overlaySnapshotNotifier.value;
    if (zone != null && current != null) {
      final latestVal = _valueFor(zone);
      final latestBase = _baselineFor(zone);
      if (latestVal != current.value || latestBase != current.baseline) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (!mounted || _activeOverlayZone != zone) {
            return;
          }
          final live = _overlaySnapshotNotifier.value;
          if (live == null || live.zone != zone) {
            return;
          }
          final refreshedVal = _valueFor(zone);
          final refreshedBase = _baselineFor(zone);
          if (refreshedVal != live.value || refreshedBase != live.baseline) {
            _overlaySnapshotNotifier.value = live.withValues(
              refreshedVal,
              refreshedBase,
            );
          }
        });
      }
    }
  }

  @override
  void deactivate() {
    _removeOverlayImmediately();
    super.deactivate();
  }

  @override
  void dispose() {
    _removeOverlayImmediately();
    _overlaySnapshotNotifier.dispose();
    _overlayVisibleNotifier.dispose();
    super.dispose();
  }

  void _removeOverlayImmediately() {
    _dismissTimer?.cancel();
    _dismissTimer = null;
    _overlayEntry?.remove();
    _overlayEntry = null;
    _activeOverlayZone = null;
    _activeOverlayControl = null;
  }

  double _openPrecisionOverlay(
    ColorBalanceZone zone,
    _WheelPrecisionControl control,
    Offset touchGlobal,
  ) {
    _dismissTimer?.cancel();
    _dismissTimer = null;
    final overlay = Overlay.maybeOf(context, rootOverlay: true);
    final overlayObj = overlay?.context.findRenderObject();
    if (overlay == null || overlayObj is! RenderBox || !overlayObj.hasSize) {
      return control == _WheelPrecisionControl.disc
          ? _expandedDiscMaxDp
          : _expandedLumaHeightDp;
    }
    final safeInsets = MediaQuery.paddingOf(context);
    final overlaySize = overlayObj.size;
    final touchLocal = overlayObj.globalToLocal(touchGlobal);
    final safeLeft = safeInsets.left + _overlayEdgeMarginDp;
    final safeRight = math.max(
      safeLeft,
      overlaySize.width - safeInsets.right - _overlayEdgeMarginDp,
    );
    final safeTop = safeInsets.top + _overlayEdgeMarginDp;
    final safeBottom = math.max(
      safeTop,
      overlaySize.height - safeInsets.bottom - _overlayEdgeMarginDp,
    );
    final availW = math.max(_expandedDiscMinDp, safeRight - safeLeft);
    final availH = math.max(_wideWheelMaxDiameterDp, safeBottom - safeTop);
    final val = _valueFor(zone);
    final double extent;
    final double instW;
    final double instH;
    final Offset anchorInInst;
    switch (control) {
      case _WheelPrecisionControl.disc:
        extent = math.min(
          availW.clamp(_expandedDiscMinDp, _expandedDiscMaxDp),
          math.max(_expandedDiscMinDp, availH),
        );
        instW = extent;
        instH = extent;
        final travel =
            (extent * 0.5 -
                    _sharedExpandedPuckRadiusDp -
                    _sharedExpandedRimStrokeWidthDp * 0.5)
                .clamp(1.0, extent * 0.5);
        final displayR = colorWheelDisplayRadiusFromSaturation(val.saturation);
        final rad = val.hueDeg * math.pi / _wheelHalfCircleDeg;
        anchorInInst = Offset(
          extent * 0.5 + math.cos(rad) * displayR * travel,
          extent * 0.5 + math.sin(rad) * displayR * travel,
        );
      case _WheelPrecisionControl.luma:
        extent = math.min(
          _expandedLumaHeightDp,
          math.max(
            _wideWheelMaxDiameterDp,
            availH - _sharedExpandedLumaStripPadYDp * 2.0,
          ),
        );
        instW = _sharedExpandedLumaStripWidthDp;
        instH = extent + _sharedExpandedLumaStripPadYDp * 2.0;
        final maxLuma = GradingToolsBounds.maxThreeWayLuma;
        final norm = ((val.luma / maxLuma) * 0.5 + 0.5).clamp(0.0, 1.0);
        final usableH = math.max(
          1.0,
          extent - _sharedExpandedLumaVerticalInsetDp * 2.0,
        );
        anchorInInst = Offset(
          instW * 0.5,
          _sharedExpandedLumaStripPadYDp +
              _sharedExpandedLumaVerticalInsetDp +
              (1.0 - norm) * usableH,
        );
    }
    final maxInstLeft = math.max(safeLeft, safeRight - instW);
    final maxInstTop = math.max(safeTop, safeBottom - instH);
    final instLeft = (touchLocal.dx - anchorInInst.dx).clamp(
      safeLeft,
      maxInstLeft,
    );
    final instTop = (touchLocal.dy - anchorInInst.dy).clamp(
      safeTop,
      maxInstTop,
    );
    final instrumentRect = Rect.fromLTWH(instLeft, instTop, instW, instH);
    final alignX = ((anchorInInst.dx / instW) * 2.0 - 1.0).clamp(-1.0, 1.0);
    final alignY = ((anchorInInst.dy / instH) * 2.0 - 1.0).clamp(-1.0, 1.0);
    _overlaySnapshotNotifier.value = _ExpandedWheelSnapshot(
      zone: zone,
      control: control,
      value: val,
      baseline: _baselineFor(zone),
      instrumentRect: instrumentRect,
      instrumentExtent: extent,
      scaleAlignment: Alignment(alignX, alignY),
    );
    if (_overlayEntry == null) {
      _overlayEntry = OverlayEntry(
        builder: (_) => _ExpandedColorWheelOverlay(
          snapshotNotifier: _overlaySnapshotNotifier,
          visibleNotifier: _overlayVisibleNotifier,
        ),
      );
      overlay.insert(_overlayEntry!);
    }
    if (_activeOverlayZone != zone || _activeOverlayControl != control) {
      setState(() {
        _activeOverlayZone = zone;
        _activeOverlayControl = control;
      });
    }
    _overlayVisibleNotifier.value = true;
    return extent;
  }

  void _syncLiveOverlayValue(
    ColorBalanceZone zone,
    ColorBalanceWheelValue nextValue,
  ) {
    final current = _overlaySnapshotNotifier.value;
    if (current == null || current.zone != zone) {
      return;
    }
    _overlaySnapshotNotifier.value = current.withValues(
      nextValue,
      current.baseline,
    );
  }

  void _closePrecisionOverlay(
    ColorBalanceZone zone,
    _WheelPrecisionControl control,
  ) {
    if (_activeOverlayZone != zone || _activeOverlayControl != control) {
      return;
    }
    _overlayVisibleNotifier.value = false;
    if (mounted) {
      setState(() {
        _activeOverlayZone = null;
        _activeOverlayControl = null;
      });
    }
    _dismissTimer?.cancel();
    _dismissTimer = Timer(_overlayDismissDuration, () {
      if (_activeOverlayZone == null) {
        _overlayEntry?.remove();
        _overlayEntry = null;
        _overlaySnapshotNotifier.value = null;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      key: GradingToolsKeys.colorWheelsRoot,
      padding: const EdgeInsets.fromLTRB(
        LayoutConstants.space12,
        LayoutConstants.space4,
        LayoutConstants.space12,
        LayoutConstants.space8,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _buildSectionHeaderRow(),
          const SizedBox(height: LayoutConstants.space8),
          LayoutBuilder(
            builder: (context, constraints) {
              if (constraints.maxWidth >= _threeUpBreakpointDp) {
                return _buildThreeUpRow(constraints.maxWidth);
              }
              return _buildCompactSingleWheel();
            },
          ),
        ],
      ),
    );
  }

  Widget _buildSectionHeaderRow() {
    final activeZone = _activeOverlayZone;
    final activeCtrl = _activeOverlayControl;
    final Widget? liveHeaderReadout;
    if (activeZone != null && activeCtrl != null) {
      final activeVal = _valueFor(activeZone);
      final activeBase = _baselineFor(activeZone);
      final isLuma = activeCtrl == _WheelPrecisionControl.luma;
      final isDeviated = isLuma
          ? (activeVal.luma - activeBase.luma).abs() >
                LayoutConstants.floatComparisonEpsilon
          : activeVal.differsFrom(activeBase);
      final readout = isLuma
          ? _formatLumaReadout(activeVal.luma)
          : _formatWheelReadout(activeVal);
      liveHeaderReadout = Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Text(
            activeZone.label.toUpperCase(),
            maxLines: 1,
            softWrap: false,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(width: LayoutConstants.space6),
          Text(
            readout,
            maxLines: 1,
            softWrap: false,
            style: FilmicTheme.microEngravedStyle.copyWith(
              color: isDeviated
                  ? FilmicColors.brassDialAccent
                  : FilmicColors.seleniumSecondary,
              fontWeight: FontWeight.w600,
              fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
            ),
          ),
        ],
      );
    } else {
      liveHeaderReadout = null;
    }
    final alignRight = activeZone == ColorBalanceZone.shadows;
    final hideResetForRightStrip =
        activeZone == ColorBalanceZone.highlights &&
        activeCtrl == _WheelPrecisionControl.luma;
    return Row(
      children: <Widget>[
        Expanded(
          child: Align(
            alignment: alignRight
                ? Alignment.centerRight
                : Alignment.centerLeft,
            child:
                liveHeaderReadout ??
                Text(
                  GradingToolsStrings.colorBalanceWheelsHeader,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                    letterSpacing: LayoutConstants.sectionHeaderLetterSpacing,
                  ),
                ),
          ),
        ),
        if (alignRight && _anyModifiedFromBaseline && widget.onResetAll != null)
          const SizedBox(width: LayoutConstants.space8),
        if (_anyModifiedFromBaseline && widget.onResetAll != null)
          AnimatedOpacity(
            duration: _dimFadeDuration,
            opacity: hideResetForRightStrip ? 0.0 : 1.0,
            child: IgnorePointer(
              ignoring: hideResetForRightStrip,
              child: InkWell(
                key: GradingToolsKeys.colorWheelsResetButton,
                canRequestFocus: false,
                borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
                onTap: widget.onResetAll,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    minWidth: LayoutConstants.minTouchTargetSize,
                    minHeight: LayoutConstants.minTouchTargetSize,
                  ),
                  child: Center(
                    widthFactor: LayoutConstants.unscaledCropFactor,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: LayoutConstants.space6,
                      ),
                      child: Text(
                        GradingToolsStrings.wheelResetLabel,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.brassDialAccent,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
      ],
    );
  }

  void _emitZoneWheel(ColorBalanceZone zone, double hue, double sat) {
    final cur = _valueFor(zone);
    _syncLiveOverlayValue(
      zone,
      ColorBalanceWheelValue(hueDeg: hue, saturation: sat, luma: cur.luma),
    );
    _wheelCallbackFor(zone)(hue, sat);
  }

  void _emitZoneLuma(ColorBalanceZone zone, double luma) {
    final cur = _valueFor(zone);
    _syncLiveOverlayValue(
      zone,
      ColorBalanceWheelValue(
        hueDeg: cur.hueDeg,
        saturation: cur.saturation,
        luma: luma,
      ),
    );
    _lumaCallbackFor(zone)(luma);
  }

  Widget _buildThreeUpRow(double maxWidth) {
    const trailingEdgeClearance = LayoutConstants.space6;
    final usableWidth = maxWidth - trailingEdgeClearance;
    final slotWidth =
        (usableWidth - LayoutConstants.space24) / _threeUpSlotDivisor;
    final diameter = (slotWidth - _lumaBarWidthDp - _lumaBarGapDp).clamp(
      _wideWheelMinDiameterDp,
      _wideWheelMaxDiameterDp,
    );
    return Padding(
      padding: const EdgeInsets.only(right: trailingEdgeClearance),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          for (final (i, zone) in ColorBalanceZone.values.indexed) ...<Widget>[
            if (i > 0) const SizedBox(width: LayoutConstants.space8),
            Expanded(
              child: AnimatedOpacity(
                duration: _dimFadeDuration,
                opacity:
                    _activeOverlayZone == null || _activeOverlayZone == zone
                    ? 1.0
                    : _inactiveWheelDimOpacity,
                child: _WheelAndLumaColumn(
                  zone: zone,
                  value: _valueFor(zone),
                  baseline: _baselineFor(zone),
                  wheelDiameter: diameter,
                  lumaBarWidth: _lumaBarWidthDp,
                  lumaBarGap: _lumaBarGapDp,
                  readoutWidth: _readoutWidthDp,
                  onWheelChanged: (h, s) => _emitZoneWheel(zone, h, s),
                  onLumaChanged: (l) => _emitZoneLuma(zone, l),
                  onStartDiscExpand: (t) => _openPrecisionOverlay(
                    zone,
                    _WheelPrecisionControl.disc,
                    t,
                  ),
                  onEndDiscExpand: () =>
                      _closePrecisionOverlay(zone, _WheelPrecisionControl.disc),
                  onStartLumaExpand: (t) => _openPrecisionOverlay(
                    zone,
                    _WheelPrecisionControl.luma,
                    t,
                  ),
                  onEndLumaExpand: () =>
                      _closePrecisionOverlay(zone, _WheelPrecisionControl.luma),
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildCompactSingleWheel() {
    final active = _selectedZone;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        FittedBox(
          fit: BoxFit.scaleDown,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
            children: <Widget>[
              for (final zone in ColorBalanceZone.values)
                _buildCompactZoneTab(zone),
            ],
          ),
        ),
        const SizedBox(height: LayoutConstants.space8),
        _WheelAndLumaColumn(
          zone: active,
          value: _valueFor(active),
          baseline: _baselineFor(active),
          wheelDiameter: _compactWheelDiameterDp,
          lumaBarWidth: _lumaBarWidthDp + _compactLumaWidthBoostDp,
          lumaBarGap: _lumaBarGapDp + _compactLumaGapBoostDp,
          readoutWidth: _readoutWidthDp + _compactReadoutBoostDp,
          showTitle: false,
          onWheelChanged: (h, s) => _emitZoneWheel(active, h, s),
          onLumaChanged: (l) => _emitZoneLuma(active, l),
          onStartDiscExpand: (t) =>
              _openPrecisionOverlay(active, _WheelPrecisionControl.disc, t),
          onEndDiscExpand: () =>
              _closePrecisionOverlay(active, _WheelPrecisionControl.disc),
          onStartLumaExpand: (t) =>
              _openPrecisionOverlay(active, _WheelPrecisionControl.luma, t),
          onEndLumaExpand: () =>
              _closePrecisionOverlay(active, _WheelPrecisionControl.luma),
        ),
      ],
    );
  }

  Widget _buildCompactZoneTab(ColorBalanceZone zone) {
    final isSelected = _selectedZone == zone;
    final v = _valueFor(zone);
    final dotColor = v.saturation > _miniDotMinSat
        ? HSVColor.fromAHSV(
            1.0,
            v.hueDeg % _wheelFullCircleDeg,
            (v.saturation * _miniDotSatGain).clamp(
              _miniDotSatMin,
              _miniDotSatMax,
            ),
            _miniDotValue,
          ).toColor()
        : FilmicColors.seleniumSecondary.withValues(
            alpha: _miniDotNeutralAlpha,
          );
    return InkWell(
      key: zone.tabKey,
      canRequestFocus: false,
      borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
      onTap: () => setState(() => _selectedZone = zone),
      child: ConstrainedBox(
        constraints: const BoxConstraints(
          minWidth: LayoutConstants.minTouchTargetSize,
          minHeight: LayoutConstants.minTouchTargetSize,
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(
            horizontal: LayoutConstants.space8,
          ),
          child: Center(
            widthFactor: LayoutConstants.unscaledCropFactor,
            child: FilmicTallyChoice(
              isSelected: isSelected,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Container(
                    width: _miniDotDiameterDp,
                    height: _miniDotDiameterDp,
                    decoration: BoxDecoration(
                      color: dotColor,
                      shape: BoxShape.circle,
                    ),
                  ),
                  const SizedBox(width: LayoutConstants.space4),
                  FilmicTallyChoice.text(zone.label, isSelected: isSelected),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _WheelAndLumaColumn extends StatelessWidget {
  const _WheelAndLumaColumn({
    required this.zone,
    required this.value,
    required this.baseline,
    required this.wheelDiameter,
    required this.lumaBarWidth,
    required this.lumaBarGap,
    required this.readoutWidth,
    required this.onWheelChanged,
    required this.onLumaChanged,
    required this.onStartDiscExpand,
    required this.onEndDiscExpand,
    required this.onStartLumaExpand,
    required this.onEndLumaExpand,
    this.showTitle = true,
  });

  static const double _readoutFontSize = 10.0;

  final ColorBalanceZone zone;
  final ColorBalanceWheelValue value;
  final ColorBalanceWheelValue baseline;
  final double wheelDiameter;
  final double lumaBarWidth;
  final double lumaBarGap;
  final double readoutWidth;
  final ColorWheelVectorCallback onWheelChanged;
  final ValueChanged<double> onLumaChanged;
  final double Function(Offset touchGlobal) onStartDiscExpand;
  final VoidCallback onEndDiscExpand;
  final double Function(Offset touchGlobal) onStartLumaExpand;
  final VoidCallback onEndLumaExpand;
  final bool showTitle;

  @override
  Widget build(BuildContext context) {
    final isDeviated = value.differsFrom(baseline);
    final readout = _formatWheelReadout(value);
    final lumaDeviated =
        (value.luma - baseline.luma).abs() >
        LayoutConstants.floatComparisonEpsilon;
    final lumaTrailInset = lumaBarGap + lumaBarWidth;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (showTitle) ...<Widget>[
          Padding(
            padding: EdgeInsets.only(right: lumaTrailInset),
            child: Text(
              zone.label,
              maxLines: 1,
              softWrap: false,
              style: FilmicTheme.microEngravedStyle.copyWith(
                color: isDeviated
                    ? FilmicColors.silverHalidePrimary
                    : FilmicColors.seleniumSecondary,
                fontWeight: isDeviated ? FontWeight.w600 : FontWeight.w500,
              ),
            ),
          ),
          const SizedBox(height: LayoutConstants.space6),
        ],
        Row(
          mainAxisSize: MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.center,
          children: <Widget>[
            _PolarColorDisc(
              wheelKey: zone.wheelKey,
              semanticsLabel: '${zone.label} color wheel',
              diameter: wheelDiameter,
              hueDeg: value.hueDeg,
              saturation: value.saturation,
              baselineHueDeg: baseline.hueDeg,
              baselineSaturation: baseline.saturation,
              isDeviatedFromBaseline: isDeviated,
              onChanged: onWheelChanged,
              onStartExpand: onStartDiscExpand,
              onEndExpand: onEndDiscExpand,
            ),
            SizedBox(width: lumaBarGap),
            _VerticalLumaBar(
              barKey: zone.lumaKey,
              semanticsLabel: '${zone.label} lightness',
              height: wheelDiameter,
              width: lumaBarWidth,
              luma: value.luma,
              baselineLuma: baseline.luma,
              isDeviatedFromBaseline: lumaDeviated,
              onChanged: onLumaChanged,
              onStartExpand: onStartLumaExpand,
              onEndExpand: onEndLumaExpand,
            ),
          ],
        ),
        const SizedBox(height: LayoutConstants.space6),
        Padding(
          padding: EdgeInsets.only(right: lumaTrailInset),
          child: SizedBox(
            width: readoutWidth,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Text(
                readout,
                textAlign: TextAlign.center,
                maxLines: 1,
                softWrap: false,
                style: FilmicTheme.microEngravedStyle.copyWith(
                  fontSize: _readoutFontSize,
                  color: isDeviated
                      ? FilmicColors.brassDialAccent
                      : FilmicColors.seleniumSecondary,
                  fontFeatures: const <FontFeature>[
                    FontFeature.tabularFigures(),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}
