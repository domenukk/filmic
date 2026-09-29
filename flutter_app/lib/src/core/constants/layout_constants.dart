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
}
