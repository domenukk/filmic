/// Centralized layout, spacing, typography, and phone-first camera geometry constants.
library;

abstract final class LayoutConstants {
  // Phone-first responsive viewport bounds.
  static const double phoneMaxViewportWidth = 480.0;
  static const double desktopBreakpointWidth = 980.0;
  static const double wideStudioBreakpointWidth = 1280.0;

  // Flat divider and border hairlines.
  static const double hairlineThickness = 1.0;
  static const double activeIndicatorThickness = 2.0;

  // Spacing scale.
  static const double space2 = 2.0;
  static const double space4 = 4.0;
  static const double space6 = 6.0;
  static const double space8 = 8.0;
  static const double space10 = 10.0;
  static const double space12 = 12.0;
  static const double space16 = 16.0;
  static const double space20 = 20.0;
  static const double space24 = 24.0;
  static const double space32 = 32.0;

  // Corner radii.
  static const double radiusSharp = 2.0;
  static const double radiusSmall = 4.0;
  static const double radiusMedium = 8.0;
  static const double radiusPill = 20.0;
  static const double radiusViewfinder = 14.0;

  // Top bar and bottom shutter deck dimensions.
  static const double topTelemetryPlateHeight = 42.0;
  static const double bottomDeckHeight = 82.0;
  static const double shutterButtonOuterDiameter = 68.0;
  static const double shutterButtonInnerDiameter = 54.0;
  static const double bottomBarActionSize = 46.0;

  // Rotary dial & scope canvas heights.
  static const double rotaryWheelHeight = 52.0;
  static const double tactileDialRowHeight = 32.0;
  static const double tactileDialStepButtonSize = 22.0;
  static const double miniHistogramWidth = 88.0;
  static const double miniHistogramHeight = 38.0;
  static const double histogramCanvasHeight = 72.0;
  static const double histogramCanvasHeightCompact = 48.0;
  static const double waveformCanvasHeight = 76.0;
  static const double waveformCanvasHeightCompact = 48.0;
  static const double toneCurveCanvasSize = 148.0;
  static const double filmStockStripHeight = 40.0;

  // Typography scale.
  static const double fontMicro = 10.0;
  static const double fontCaption = 11.5;
  static const double fontBody = 13.0;
  static const double fontSubhead = 14.5;
  static const double fontTitle = 16.0;
  static const double fontReadoutLarge = 18.0;

  // Shutter capture ("snapped photo") animation constants.
  static const int shutterSnapDurationMs = 480;
  static const double shutterCurtainCloseEnd = 0.12;
  static const double shutterCurtainOpenEnd = 0.28;
  static const double shutterCurtainPeakCoverage = 0.92;
  static const double shutterFlashPeakT = 0.14;
  static const double shutterFlashEndT = 0.38;
  static const double shutterFlightStartT = 0.14;
  static const double shutterFlightLandT = 0.76;
  static const double shutterFlightFadeEndT = 0.84;
  static const double shutterFlightFooterFadeEndU = 0.34;
  static const double shutterBadgeStartT = 0.06;
  static const double shutterBadgeFadeInEndT = 0.16;
  static const double shutterBadgeHoldEndT = 0.62;
  static const double shutterBadgeEndT = 0.80;
  static const double shutterButtonPressPeakT = 0.15;
  static const double shutterButtonReboundEndT = 0.48;
  static const double shutterButtonMinScale = 0.80;
  static const double shutterButtonOvershootScale = 1.05;
  static const double shutterRippleMaxScale = 1.32;
  static const double shutterRollBouncePeakScale = 1.24;
  static const double shutterRollImpactRingMaxScale = 1.42;
  static const double shutterFlightStartScale = 0.76;
  static const double shutterFlightMaxTiltRad = -0.11;
  static const double shutterFlightArcLiftPx = 38.0;
  static const double shutterRatchetSlidePhaseEndU = 0.28;
  static const double shutterRatchetHorizontalShiftPx = 34.0;
  static const double shutterLeverWindPeakT = 0.34;
  static const double shutterLeverReturnEndT = 0.74;

  // Rangefinder brightline framelines, coincidence patch, and 35mm sprocket geometry.
  static const double rangefinderBrightlineInset = 16.0;
  static const double rangefinderCornerBracketLength = 22.0;
  static const double rangefinderParallaxTickLength = 5.0;
  static const double rangefinderPatchWidth = 56.0;
  static const double rangefinderPatchHeight = 34.0;
  static const double filmAdvanceLeverRestAngleRad = -0.22;
  static const double filmAdvanceLeverSwingAngleRad = 0.58;
  static const double sprocketStripHeight = 6.0;
  static const double sprocketHoleWidth = 4.2;
  static const double sprocketHoleHeight = 2.6;
  static const double sprocketHolePitch = 8.5;

  // Viewfinder plates ("No camera connected", "No photos yet") and disabled shutter.
  static const double plateIconSize = 34.0;
  static const double plateMaxTextWidth = 280.0;
  static const double plateProgressSize = 18.0;
  static const double plateProgressStroke = 1.6;
  static const double plateBracketStroke = 1.2;
  static const double plateBracketAlpha = 0.45;
  static const double shutterDisabledOpacity = 0.35;

  // S3 Default main physical camera optics (24mm equivalent, 48 MP) & framing.
  static const double defaultMainCameraFocalMm = 6.8;
  static const double defaultMainCameraSensorWidthMm = 9.8;
  static const double defaultMainCameraSensorHeightMm = 7.35;
  static const int defaultMainCameraPixelWidth = 8000;
  static const int defaultMainCameraPixelHeight = 6000;
  static const double unscaledCropFactor = 1.0;
  static const double maxViewfinderCropScale = 16.0;
  static const double disabledLensPillAlpha = 0.32;
  static const double frameLinesOutsideMaskAlpha = 0.42;

  // S4 Orientation counter-rotation & electronic horizon level bounds.
  static const int counterRotationDurationMs = 220;
  static const double counterRotationQuarterTurn = 0.25;
  static const double counterRotationHalfTurn = 0.5;
  static const double horizonRollClampDegrees = 45.0;
  static const double radiansToDegrees = 57.29577951308232;
}


