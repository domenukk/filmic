/// Centralized layout, spacing, typography, and phone-first camera geometry constants.
library;

import 'package:flutter/material.dart';

import 'filmic_colors.dart';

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
  static const double topTelemetryPlateHeight = 44.0;
  static const double minTouchTargetSize = 44.0;
  static const double bottomDeckHeight = 82.0;
  static const double shutterButtonOuterDiameter = 72.0;
  static const double shutterButtonInnerDiameter = 58.0;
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

/// S13.2 35mm film rebate border rasterization geometry, proportions, and latent edge markings.
abstract final class FilmRebateConstants {
  /// Proportional border width on left and right (5% of total width each).
  static const double horizontalRebateFraction = 0.05;

  /// Proportional border height on top and bottom (10% of total height each).
  static const double verticalRebateFraction = 0.10;

  /// Sprocket hole height relative to the rebate strip height (42%).
  static const double sprocketHeightFactor = 0.42;

  /// Sprocket hole width relative to sprocket hole height (68%).
  static const double sprocketWidthFactor = 0.68;

  /// Corner radius of the rounded rectangular perforation notch.
  static const double sprocketCornerRadiusFactor = 0.22;

  /// Pitch between successive sprocket holes relative to sprocket hole width.
  static const double sprocketPitchFactor = 2.4;

  /// Horizontal margin factor for the first/last sprocket holes.
  static const double sprocketMarginXFactor = 0.8;

  /// Top margin offset for the top row of sprocket holes (18% of top rebate height).
  static const double topSprocketYFactor = 0.18;

  /// Top margin offset for the bottom row of sprocket holes (58% into bottom rebate).
  static const double bottomSprocketYFactor = 0.58;

  /// Monospace typography font size proportional to vertical rebate height.
  static const double imprintFontSizeFactor = 0.22;

  /// Minimum clamped font size in pixels for tiny previews.
  static const double minImprintFontSize = 10.0;

  /// Maximum clamped font size in pixels for high-res exports.
  static const double maxImprintFontSize = 48.0;

  /// Horizontal inset for edge imprint text from the inner image boundary.
  static const double imprintHorizontalPadding = 6.0;

  /// Top rebate imprint text Y-offset factor (64% into top rebate).
  static const double topImprintYFactor = 0.64;

  /// Bottom rebate imprint text Y-offset factor (22% into bottom rebate).
  static const double bottomImprintYFactor = 0.22;

  /// Monospace letter spacing for edge markings.
  static const double imprintLetterSpacing = 1.2;

  /// Inner gate frame hairline thickness.
  static const double gateHairlineThickness = 1.0;

  /// Subtle silver-halide gate hairline color.
  static const Color gateHairlineColor = Color(0x33E8E6DF);

  /// Perforation notch color on solid black rebate.
  static const Color perforationHoleColor = Color(0x52E8E6DF);

  /// Solid black border color for 35mm film rebate.
  static const Color rebateBlack = Color(0xFF000000);

  /// Amber / golden lathe-engraved monospace latent image edge markings.
  static const Color amberEdgeImprintColor = FilmicColors.brassDialAccent;

  /// Safety film label appended to stock name.
  static const String safetyFilmSuffix = ' · SAFETY FILM';

  /// Gauge label appended to roll identifier.
  static const String gauge35mmSuffix = ' · 35mm';

  /// Monospace font family.
  static const String imprintFontFamily = 'monospace';

  /// Prefix for JPEG comment marker metadata.
  static const String borderCommentPrefix = 'FILMIC-BORDER:';

  /// Number of channels in an RGB pixel buffer.
  static const int rgbChannelCount = 3;

  /// Number of channels in an RGBA pixel buffer.
  static const int rgbaChannelCount = 4;

  /// JPEG SOI marker prefix (`0xFF`).
  static const int jpegMarkerPrefix = 0xFF;

  /// JPEG Start of Image (SOI) code (`0xD8`).
  static const int jpegSoiCode = 0xD8;

  /// JPEG Comment (COM) marker code (`0xFE`).
  static const int jpegComCode = 0xFE;

  /// Header length of SOI marker (2 bytes).
  static const int jpegSoiLength = 2;

  /// Header length of COM marker prefix (2 bytes).
  static const int jpegComHeaderLength = 2;

  /// Segment length field size in COM marker (2 bytes).
  static const int jpegSegmentLengthFieldSize = 2;

  /// Start offset of the comment payload in the constructed COM segment (6 bytes).
  static const int jpegComPayloadOffset = 6;

  /// Bit shift for upper byte in a 16-bit integer.
  static const int byteShift8 = 8;

  /// Bit mask for 8-bit unsigned values.
  static const int byteMask8 = 0xFF;

  /// JPEG Start of Scan (SOS) marker code (`0xDA`).
  static const int jpegSosCode = 0xDA;

  /// JPEG End of Image (EOI) marker code (`0xD9`).
  static const int jpegEoiCode = 0xD9;

  /// JPEG Application 1 (APP1) marker code (`0xE1`, EXIF/XMP).
  static const int jpegApp1Code = 0xE1;

  /// JPEG Application 15 (APP15) marker code (`0xEF`).
  static const int jpegApp15Code = 0xEF;

  /// Minimum length of a JPEG header with SOI and next marker (4 bytes).
  static const int jpegHeaderMinLength = 4;

  /// Length of a JPEG marker header with length field (4 bytes).
  static const int jpegMarkerHeaderLength = 4;

  /// Length of marker prefix bytes `0xFF, <code>` (2 bytes).
  static const int jpegMarkerPrefixLength = 2;

  /// Minimum size of a marker with a length field (4 bytes).
  static const int jpegMarkerWithLengthMinSize = 4;
}
