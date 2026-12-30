import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../services/haptic_service.dart';
import 'shutter_release_painters.dart';

export 'shutter_release_painters.dart';

/// Minimalist rangefinder style tactile shutter release assembly.
///
/// Features:
/// - Coaxial rangefinder Film-Advance Ratchet Thumb Lever mounted underneath the outer bezel
/// - 72 pt diameter precision-machined satin aluminium outer bezel
/// - 58 pt diameter tactile matte center release disc with smooth spring micro-compression
/// - Concentric threaded cable-release recess detail in the center
/// - Responsive haptic feedback (HapticPattern.shutterThump) and clear visual pressed states
class ShutterReleaseAssembly extends StatefulWidget {
  const ShutterReleaseAssembly({
    super.key,
    required this.onPressed,
    this.onBlockedTap,
    this.onHalfPress,
    this.onHalfPressCancel,
    this.isVideoMode = false,
    this.isRecordingVideo = false,
    this.inSideDock = false,
    this.outerDiameter = LayoutConstants.shutterButtonOuterDiameter,
    this.shutterAnimation,
  });

  final VoidCallback? onPressed;
  final VoidCallback? onBlockedTap;
  final VoidCallback? onHalfPress;
  final VoidCallback? onHalfPressCancel;
  final bool isVideoMode;
  final bool isRecordingVideo;
  final bool inSideDock;
  final double outerDiameter;
  final Animation<double>? shutterAnimation;

  @override
  State<ShutterReleaseAssembly> createState() => _ShutterReleaseAssemblyState();
}

class _ShutterReleaseAssemblyState extends State<ShutterReleaseAssembly> {
  static const List<double> _bezelGradientStops = <double>[
    0.0,
    0.35,
    0.65,
    1.0,
  ];
  static const double _bezelShadowAlpha = 0.55;
  static const double _bezelShadowBlurRadius = 6.0;
  static const Offset _bezelShadowOffset = Offset(0.0, 2.5);
  static const double _bezelOuterBorderAlpha = 0.35;
  static const double _bezelGrooveDiameterInset = 6.0;
  static const double _bezelGrooveBorderAlpha = 0.45;
  static const List<double> _releaseDiscGradientStops = <double>[0.65, 1.0];
  static const double _releaseDiscPressedShadowAlpha = 0.45;
  static const double _releaseDiscRestShadowAlpha = 0.22;
  static const double _releaseDiscPressedBlurRadius = 2.0;
  static const double _releaseDiscRestBlurRadius = 4.0;
  static const double _releaseDiscPressedShadowDy = 0.5;
  static const double _releaseDiscRestShadowDy = 1.5;
  static const double _cableRecessOuterBorderAlpha = 0.78;
  static const double _cableRecessOuterBorderWidth = 1.2;
  static const double _cableRecessShadowAlpha = 0.65;
  static const double _cableRecessShadowBlurRadius = 1.5;
  static const Offset _cableRecessShadowOffset = Offset(0.0, 1.0);
  static const double _cableRecessInnerBorderAlpha = 0.7;
  static const double _compactPhoneWidthThreshold = 380.0;
  static const double _leverRasterBleed = 40.0;
  static const double _minShutterDiameterScale = 0.5;

  bool _isPressed = false;
  bool _halfPressArmed = false;
  bool _isLeverDragging = false;
  double _manualLeverPull = 0.0;
  bool _firedDuringDrag = false;
  int _lastLeverDetentStep = 0;

  @override
  void didUpdateWidget(covariant ShutterReleaseAssembly oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.onPressed == null && oldWidget.onPressed != null) {
      _isPressed = false;
      _isLeverDragging = false;
      _manualLeverPull = 0.0;
      _firedDuringDrag = false;
      _cancelArmedHalfPress();
    }
  }

  void _armHalfPress() {
    if (_halfPressArmed) {
      return;
    }
    _halfPressArmed = true;
    widget.onHalfPress?.call();
  }

  void _consumeHalfPressForCapture() {
    _halfPressArmed = false;
  }

  void _cancelArmedHalfPress() {
    if (!_halfPressArmed) {
      return;
    }
    _halfPressArmed = false;
    widget.onHalfPressCancel?.call();
  }

  void _handleLeverDragStart(DragStartDetails details) {
    _isLeverDragging = true;
    _lastLeverDetentStep = -1;
    _armHalfPress();
    unawaited(
      FilmicHapticService.instance.trigger(HapticPattern.filmLeverTensionRamp),
    );
  }

  void _handleLeverDragUpdate(DragUpdateDetails details) {
    final nextPull =
        (_manualLeverPull +
                (details.delta.dx /
                    LayoutConstants.filmAdvanceLeverDragDivisor))
            .clamp(0.0, 1.0);
    final currentStep = (nextPull * LayoutConstants.filmAdvanceLeverDetentSteps)
        .floor();
    if (currentStep != _lastLeverDetentStep && details.delta.dx.abs() > 0.0) {
      _lastLeverDetentStep = currentStep;
      unawaited(
        FilmicHapticService.instance.trigger(
          HapticPattern.filmLeverTensionRamp,
        ),
      );
    }
    final onPressed = widget.onPressed;
    if (onPressed == null) {
      return;
    }
    setState(() {
      _manualLeverPull = nextPull;
    });
    if (_manualLeverPull >= LayoutConstants.shutterLeverWindThreshold &&
        !_firedDuringDrag) {
      _firedDuringDrag = true;
      _consumeHalfPressForCapture();
      onPressed();
    }
  }

  void _handleLeverDragEnd(DragEndDetails details) {
    _isLeverDragging = false;
    final onPressed = widget.onPressed;
    final firedOnRelease =
        onPressed != null &&
        !_firedDuringDrag &&
        _manualLeverPull >= LayoutConstants.shutterLeverReleaseThreshold;
    final shouldCancelHalfPress = !_firedDuringDrag && !firedOnRelease;
    if (firedOnRelease) {
      _consumeHalfPressForCapture();
      unawaited(
        FilmicHapticService.instance.trigger(HapticPattern.shutterThump),
      );
      onPressed();
    }
    setState(() {
      _manualLeverPull = 0.0;
      _firedDuringDrag = false;
    });
    if (shouldCancelHalfPress) {
      _cancelArmedHalfPress();
    }
  }

  void _handleLeverDragCancel() {
    if (!_isLeverDragging) {
      return;
    }
    final shouldCancelHalfPress = !_firedDuringDrag;
    _isLeverDragging = false;
    setState(() {
      _manualLeverPull = 0.0;
      _firedDuringDrag = false;
    });
    if (shouldCancelHalfPress) {
      _cancelArmedHalfPress();
    }
  }

  double _computeLeverProgress(double t) {
    if (t <= 0.0 || t >= LayoutConstants.shutterLeverReturnEndT) {
      return _manualLeverPull;
    }
    if (t <= LayoutConstants.shutterLeverWindPeakT) {
      final p = (t / LayoutConstants.shutterLeverWindPeakT).clamp(0.0, 1.0);
      final smoothWind =
          Curves.easeOutCubic.transform(p) *
          LayoutConstants.shutterLeverAutoWindFraction;
      return math.max(_manualLeverPull, smoothWind.clamp(0.0, 1.0));
    }
    final returnP =
        ((t - LayoutConstants.shutterLeverWindPeakT) /
                (LayoutConstants.shutterLeverReturnEndT -
                    LayoutConstants.shutterLeverWindPeakT))
            .clamp(0.0, 1.0);
    final smoothReturn =
        (1.0 - Curves.easeInOutCubic.transform(returnP)) *
        LayoutConstants.shutterLeverAutoWindFraction;
    return math.max(_manualLeverPull, smoothReturn.clamp(0.0, 1.0));
  }

  _ShutterFrameParams _computeFrameParams(double t) {
    final leverProgress = _computeLeverProgress(t);
    if (t <= 0.0 || t >= LayoutConstants.shutterButtonReboundEndT) {
      return _ShutterFrameParams(
        innerScale: _isPressed ? LayoutConstants.shutterButtonMinScale : 1.0,
        leverProgress: _isPressed
            ? math.max(
                leverProgress,
                LayoutConstants.shutterLeverAutoWindFraction,
              )
            : leverProgress,
      );
    }

    final double innerScale;
    if (t <= LayoutConstants.shutterButtonPressPeakT) {
      final p = (t / LayoutConstants.shutterButtonPressPeakT).clamp(0.0, 1.0);
      final curved = Curves.easeOutCubic.transform(p);
      innerScale = ui.lerpDouble(
        1.0,
        LayoutConstants.shutterButtonMinScale,
        curved,
      )!;
    } else {
      final p =
          ((t - LayoutConstants.shutterButtonPressPeakT) /
                  (LayoutConstants.shutterButtonReboundEndT -
                      LayoutConstants.shutterButtonPressPeakT))
              .clamp(0.0, 1.0);
      final reboundCurve = Curves.easeOutCubic.transform(p);
      innerScale = ui.lerpDouble(
        LayoutConstants.shutterButtonMinScale,
        1.0,
        reboundCurve,
      )!;
    }

    return _ShutterFrameParams(
      innerScale: innerScale,
      leverProgress: leverProgress,
    );
  }

  @override
  Widget build(BuildContext context) {
    final anim = widget.shutterAnimation;
    final isEnabled = widget.onPressed != null;
    final viewportWidth = MediaQuery.sizeOf(context).width;
    final isCompactPhone = viewportWidth < _compactPhoneWidthThreshold;
    final compactLever = widget.inSideDock || isCompactPhone;
    final buttonDiameter = widget.outerDiameter;
    const baseDiameter = LayoutConstants.shutterButtonOuterDiameter;
    final assemblyWidth = buttonDiameter;
    final canDragLever = isEnabled && !widget.isVideoMode;

    return Opacity(
      opacity: isEnabled ? 1.0 : LayoutConstants.shutterDisabledOpacity,
      child: SizedBox(
        width: assemblyWidth,
        height: buttonDiameter,
        child: Semantics(
          button: true,
          enabled: isEnabled,
          label: StringConstants.shutterReleaseSemanticsLabel,
          child: MouseRegion(
            cursor: canDragLever
                ? (_isLeverDragging
                      ? SystemMouseCursors.grabbing
                      : SystemMouseCursors.grab)
                : ((!isEnabled && widget.onBlockedTap != null)
                      ? SystemMouseCursors.click
                      : SystemMouseCursors.basic),
            child: GestureDetector(
              key: FilmicViewfinderKeys.filmAdvanceLever,
              behavior: HitTestBehavior.opaque,
              onHorizontalDragStart: canDragLever
                  ? _handleLeverDragStart
                  : (!isEnabled && widget.onBlockedTap != null
                        ? (_) => widget.onBlockedTap!()
                        : null),
              onHorizontalDragUpdate: canDragLever
                  ? _handleLeverDragUpdate
                  : null,
              onHorizontalDragEnd: canDragLever ? _handleLeverDragEnd : null,
              onHorizontalDragCancel: canDragLever
                  ? _handleLeverDragCancel
                  : null,
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerDown: isEnabled
                    ? (_) {
                        if (!_isPressed) {
                          setState(() => _isPressed = true);
                        }
                        _armHalfPress();
                      }
                    : null,
                onPointerUp: isEnabled
                    ? (_) {
                        if (_isPressed) {
                          setState(() => _isPressed = false);
                        }
                        if (_halfPressArmed && !_isLeverDragging) {
                          scheduleMicrotask(() {
                            if (mounted &&
                                _halfPressArmed &&
                                !_isPressed &&
                                !_isLeverDragging) {
                              _cancelArmedHalfPress();
                            }
                          });
                        }
                      }
                    : null,
                onPointerCancel: isEnabled
                    ? (_) {
                        _isLeverDragging = false;
                        if (_isPressed) {
                          setState(() => _isPressed = false);
                        }
                        _cancelArmedHalfPress();
                      }
                    : null,
                child: MouseRegion(
                  cursor: (isEnabled || widget.onBlockedTap != null)
                      ? SystemMouseCursors.click
                      : SystemMouseCursors.basic,
                  child: GestureDetector(
                    key: FilmicViewfinderKeys.shutterReleaseButton,
                    behavior: HitTestBehavior.opaque,
                    onTap: isEnabled
                        ? () {
                            _consumeHalfPressForCapture();
                            widget.onPressed?.call();
                          }
                        : widget.onBlockedTap,
                    onTapCancel: isEnabled
                        ? () {
                            if (!_isLeverDragging) {
                              _cancelArmedHalfPress();
                            }
                          }
                        : null,
                    child: OverflowBox(
                      minWidth: baseDiameter + _leverRasterBleed,
                      maxWidth: baseDiameter + _leverRasterBleed,
                      minHeight: baseDiameter + _leverRasterBleed,
                      maxHeight: baseDiameter + _leverRasterBleed,
                      child: RepaintBoundary(
                        child: anim == null
                            ? _buildShutterForParams(
                                _computeFrameParams(0.0),
                                compactLever: compactLever,
                              )
                            : AnimatedBuilder(
                                animation: anim,
                                builder: (context, _) => _buildShutterForParams(
                                  _computeFrameParams(anim.value),
                                  compactLever: compactLever,
                                ),
                              ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildShutterForParams(
    _ShutterFrameParams params, {
    required bool compactLever,
  }) => _buildShutter(
    innerScale: params.innerScale,
    leverProgress: params.leverProgress,
    isPressed: _isPressed,
    compactLever: compactLever,
  );

  Widget _buildShutter({
    required double innerScale,
    required double leverProgress,
    required bool isPressed,
    required bool compactLever,
  }) {
    final leverAngleRad =
        LayoutConstants.filmAdvanceLeverRestAngleRad +
        (leverProgress * LayoutConstants.filmAdvanceLeverSwingAngleRad);
    final diameterScale =
        (widget.outerDiameter / LayoutConstants.shutterButtonOuterDiameter)
            .clamp(_minShutterDiameterScale, 1.0);

    final Widget stack = Stack(
      alignment: Alignment.center,
      clipBehavior: Clip.none,
      children: <Widget>[
        if (!widget.isVideoMode) ...<Widget>[
          _buildRatchetGuide(leverProgress, compactLever: compactLever),
          _buildThumbLever(
            leverAngleRad,
            leverProgress,
            compactLever: compactLever,
          ),
        ],
        _buildOuterBezel(innerScale, isPressed),
      ],
    );
    if ((diameterScale - 1.0).abs() <= LayoutConstants.floatComparisonEpsilon) {
      return stack;
    }
    return Transform.scale(scale: diameterScale, child: stack);
  }

  Widget _buildRatchetGuide(
    double leverProgress, {
    required bool compactLever,
  }) {
    const paintDimension =
        LayoutConstants.shutterButtonOuterDiameter + _leverRasterBleed;
    return IgnorePointer(
      child: RepaintBoundary(
        child: CustomPaint(
          size: const Size.square(paintDimension),
          painter: ChassisRatchetGuidePainter(
            windProgress: leverProgress,
            compact: compactLever,
          ),
        ),
      ),
    );
  }

  Widget _buildThumbLever(
    double leverAngleRad,
    double leverProgress, {
    required bool compactLever,
  }) {
    const paintDimension =
        LayoutConstants.shutterButtonOuterDiameter + _leverRasterBleed;
    return IgnorePointer(
      child: RepaintBoundary(
        child: Transform.rotate(
          angle: leverAngleRad,
          child: CustomPaint(
            size: const Size.square(paintDimension),
            painter: ThumbLeverArmPainter(
              windProgress: leverProgress,
              compact: compactLever,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildOuterBezel(double innerScale, bool isPressed) {
    return Container(
      width: LayoutConstants.shutterButtonOuterDiameter,
      height: LayoutConstants.shutterButtonOuterDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        gradient: const LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: <Color>[
            FilmicColors.satinAluminiumHighlight,
            FilmicColors.satinAluminiumShadow,
            FilmicColors.satinAluminiumMid,
            FilmicColors.satinAluminiumBase,
          ],
          stops: _bezelGradientStops,
        ),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: Colors.black.withValues(alpha: _bezelShadowAlpha),
            blurRadius: _bezelShadowBlurRadius,
            offset: _bezelShadowOffset,
          ),
        ],
        border: Border.all(
          color: FilmicColors.obsidianChassis.withValues(
            alpha: _bezelOuterBorderAlpha,
          ),
          width: LayoutConstants.fineHairlineThickness,
        ),
      ),
      alignment: Alignment.center,
      child: Container(
        width:
            LayoutConstants.shutterButtonOuterDiameter -
            _bezelGrooveDiameterInset,
        height:
            LayoutConstants.shutterButtonOuterDiameter -
            _bezelGrooveDiameterInset,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          border: Border.all(
            color: FilmicColors.bezelInnerGrooveBorder.withValues(
              alpha: _bezelGrooveBorderAlpha,
            ),
            width: LayoutConstants.fineHairlineThickness,
          ),
        ),
        alignment: Alignment.center,
        child: _buildReleaseDisc(innerScale, isPressed),
      ),
    );
  }

  Widget _buildReleaseDisc(double innerScale, bool isPressed) {
    const morphDuration = Duration(
      milliseconds: LayoutConstants.videoRecordIndicatorDurationMs,
    );
    final isRecStop = widget.isRecordingVideo;
    final isRedDisc = widget.isVideoMode || isRecStop;
    final targetSize = isRecStop
        ? LayoutConstants.shutterVideoStopSquareSize
        : LayoutConstants.shutterButtonInnerDiameter;
    final targetRadius = isRecStop
        ? LayoutConstants.shutterVideoStopCornerRadius
        : LayoutConstants.shutterButtonInnerDiameter / 2.0;

    return Transform.scale(
      scale: innerScale,
      child: AnimatedContainer(
        duration: morphDuration,
        curve: Curves.easeOutCubic,
        width: LayoutConstants.shutterButtonInnerDiameter,
        height: LayoutConstants.shutterButtonInnerDiameter,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: isRecStop
              ? FilmicColors.matteCapsuleSurface
              : Colors.transparent,
          border: isRecStop
              ? Border.all(
                  color: FilmicColors.safelightRedAccent,
                  width: LayoutConstants.videoRecordStopRingWidth,
                )
              : null,
          boxShadow: isRecStop
              ? <BoxShadow>[
                  BoxShadow(
                    color: FilmicColors.safelightRedAccent.withValues(
                      alpha: LayoutConstants.videoRecordStopGlowAlpha,
                    ),
                    blurRadius: LayoutConstants.videoRecordStopGlowBlur,
                  ),
                ]
              : const <BoxShadow>[],
        ),
        alignment: Alignment.center,
        child: AnimatedContainer(
          key: widget.isVideoMode
              ? FilmicViewfinderKeys.videoRedShutterIndicator
              : (isRecStop
                    ? FilmicViewfinderKeys.shutterVideoStopSquare
                    : null),
          duration: morphDuration,
          curve: Curves.easeOutCubic,
          width: targetSize,
          height: targetSize,
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(targetRadius),
            gradient: isRedDisc
                ? const RadialGradient(
                    colors: <Color>[
                      FilmicColors.videoShutterRedTop,
                      FilmicColors.safelightRedAccent,
                    ],
                  )
                : RadialGradient(
                    colors: <Color>[
                      isPressed
                          ? FilmicColors.releaseDiscPressedTop
                          : FilmicColors.releaseDiscTopWhite,
                      isPressed
                          ? FilmicColors.releaseDiscPressedBottom
                          : FilmicColors.releaseDiscBottomWhite,
                    ],
                    stops: _releaseDiscGradientStops,
                  ),
            boxShadow: <BoxShadow>[
              BoxShadow(
                color: Colors.black.withValues(
                  alpha: isPressed
                      ? _releaseDiscPressedShadowAlpha
                      : _releaseDiscRestShadowAlpha,
                ),
                blurRadius: isPressed
                    ? _releaseDiscPressedBlurRadius
                    : _releaseDiscRestBlurRadius,
                offset: Offset(
                  0.0,
                  isPressed
                      ? _releaseDiscPressedShadowDy
                      : _releaseDiscRestShadowDy,
                ),
              ),
            ],
          ),
          alignment: Alignment.center,
          child: IgnorePointer(
            child: AnimatedOpacity(
              duration: morphDuration,
              curve: Curves.easeOutCubic,
              opacity: isRecStop ? 0.0 : 1.0,
              child: _buildCableReleaseRecess(),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildCableReleaseRecess() {
    return Container(
      width: LayoutConstants.cableReleaseRecessOuterDiameter,
      height: LayoutConstants.cableReleaseRecessOuterDiameter,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: FilmicColors.obsidianChassis,
        border: Border.all(
          color: FilmicColors.brassDialAccent.withValues(
            alpha: _cableRecessOuterBorderAlpha,
          ),
          width: _cableRecessOuterBorderWidth,
        ),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: Colors.black.withValues(alpha: _cableRecessShadowAlpha),
            blurRadius: _cableRecessShadowBlurRadius,
            offset: _cableRecessShadowOffset,
          ),
        ],
      ),
      alignment: Alignment.center,
      child: Container(
        width: LayoutConstants.cableReleaseRecessInnerDiameter,
        height: LayoutConstants.cableReleaseRecessInnerDiameter,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: FilmicColors.cableReleaseInnerSurface,
          border: Border.all(
            color: FilmicColors.cableReleaseInnerBorder.withValues(
              alpha: _cableRecessInnerBorderAlpha,
            ),
            width: LayoutConstants.fineHairlineThickness,
          ),
        ),
      ),
    );
  }
}

class _ShutterFrameParams {
  const _ShutterFrameParams({
    required this.innerScale,
    required this.leverProgress,
  });

  final double innerScale;
  final double leverProgress;
}
