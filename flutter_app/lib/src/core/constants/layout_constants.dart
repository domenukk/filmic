/// Centralized layout, spacing, typography, and phone-first camera geometry constants.
library;

import 'package:flutter/material.dart';

abstract final class LayoutConstants {
  // Phone-first & tablet responsive viewport bounds.
  static const double phoneMaxViewportWidth = 480.0;
  static const double tabletViewportBreakpoint = 600.0;
  static const double tabletLandscapeBreakpoint = 840.0;
  static const double tabletMaxViewportWidth = 1080.0;
  static const double tabletControlDeckMaxWidth = 680.0;

  // Responsive flex ratios and panel heights.
  static const double filmLabSectionTabsHeight = 44.0;
  static const double darkroomExifBarHeight = 44.0;
  static const double darkroomInfoSheetMinHeight = 160.0;
  static const double darkroomInfoSheetMaxHeight = 320.0;
  static const double darkroomInfoSheetHeightFactor = 0.40;
  static const double darkroomInfoExpandedHeightFactor = 0.88;
  static const double sheetExpandedTopClearance = 24.0;
  static const double sheetExpandSnapFraction = 0.32;
  static const double sheetCollapseSnapFraction = 0.68;
  static const double sheetExpandFlingVelocity = 240.0;
  static const double darkroomSheetDragHandleWidth = 32.0;
  static const double darkroomSheetDragHandleHeight = 3.5;
  static const double darkroomSheetDragHandleAlpha = 0.28;
  static const double darkroomSheetDragCloseMinVelocity = 120.0;
  static const double darkroomSheetDragCloseMinDistance = 28.0;
  static const double scrollbarThumbAlpha = 0.38;
  static const double scrollbarThickness = 3.0;
  static const double darkroomFallbackViewportWidth = 360.0;
  static const double darkroomFallbackViewportHeight = 480.0;
  static const double darkroomLoupeDiameter = 136.0;
  static const double darkroomLoupeMagnificationScale = 4.0;
  static const double darkroomLoupeOffsetDy = 72.0;
  static const double darkroomLoupeFlipThresholdY = 0.22;
  static const double darkroomLoupeEdgeInset = 4.0;
  static const double darkroomLoupeRingBorderWidth = 1.2;
  static const double darkroomLoupeBadgeBorderWidth = 0.8;
  static const double darkroomLoupeRingAlpha = 0.85;
  static const double darkroomLoupeBadgeAlpha = 0.85;
  static const double topAssistRowHeight = 44.0;
  static const double shortcutsOverlayMaxHeight = 680.0;

  // Flat divider and border hairlines.
  static const double fineHairlineThickness = 0.75;
  static const double hairlineThickness = 1.0;

  // Spacing scale.
  static const double space2 = 2.0;
  static const double space4 = 4.0;
  static const double space6 = 6.0;
  static const double space8 = 8.0;
  static const double space10 = 10.0;
  static const double space12 = 12.0;
  static const double space14 = 14.0;
  static const double space16 = 16.0;
  static const double space20 = 20.0;
  static const double space24 = 24.0;
  static const double space28 = 28.0;
  static const double space44 = 44.0;
  static const double space48 = 48.0;

  // Corner radii.
  static const double radiusSharp = 2.0;
  static const double radiusSmall = 4.0;
  static const double radiusMedium = 8.0;
  static const double radiusPill = 20.0;
  static const double radiusViewfinder = 14.0;

  // Top bar and bottom shutter deck dimensions.
  static const double topTelemetryPlateHeight = 44.0;
  static const double minTouchTargetSize = 44.0;
  static const double bottomDeckHeight = 94.0;
  static const double shutterDeckBottomPadding = 16.0;
  static const double shutterButtonOuterDiameter = 72.0;
  static const double shutterButtonInnerDiameter = 58.0;
  static const double bottomBarActionSize = 46.0;
  static const double actionPillMinHeight = 28.0;

  // Rotary dial & scope canvas heights.
  static const double rotaryWheelHeight = 52.0;
  static const double rotaryVernierScaleHeight = 32.0;
  static const double vernierDialHorizontalInset = 5.0;
  static const double miniHistogramWidth = 88.0;
  static const double miniHistogramHeight = 38.0;
  static const double histogramCanvasHeight = 76.0;
  static const double histogramCanvasHeightCompact = 64.0;
  static const double waveformCanvasHeight = 76.0;
  static const double waveformCanvasHeightCompact = 64.0;
  static const double toneCurveCanvasSize = 104.0;
  static const double filmStockStripHeight = 36.0;
  static const double settingsLabelColumnWidth = 112.0;
  static const double summaryRowLabelWidth = 112.0;
  static const double radioIconSize = 14.0;

  // Typography scale.
  static const double fontMicro = 10.5;
  static const double fontCaptionSmall = 10.0;
  static const double fontCaption = 12.0;
  static const double fontBody = 13.0;
  static const double fontSubhead = 14.5;
  static const double fontReadoutLarge = 18.0;

  // Shutter capture ("snapped photo") animation constants.
  static const int shutterSnapDurationMs = 480;
  static const double shutterCurtainCloseEnd = 0.08;
  static const double shutterCurtainOpenEnd = 0.26;
  static const double shutterFlightLandT = 0.76;
  static const double shutterButtonPressPeakT = 0.14;
  static const double shutterButtonReboundEndT = 0.40;
  static const double shutterButtonMinScale = 0.92;
  static const int shutterRatchetDetentsCount = 3;
  static const double shutterLeverWindPeakT = 0.28;
  static const double shutterLeverReturnEndT = 0.62;
  static const double shutterLeverAutoWindFraction = 0.35;

  // Rangefinder brightline framelines, coincidence patch, and 35mm sprocket geometry.
  static const double rangefinderBrightlineInset = 16.0;
  static const double rangefinderCornerBracketLength = 22.0;
  static const double rangefinderParallaxTickLength = 5.0;
  static const double rangefinderPatchWidth = 56.0;
  static const double rangefinderPatchHeight = 34.0;
  static const double filmAdvanceLeverRestAngleRad = -0.22;
  static const double filmAdvanceLeverSwingAngleRad = 0.58;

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

  // Darkroom interactive photo viewer gestures & zoom.
  static const double minInteractiveZoomScale = 0.5;
  static const double zoomOutBoundaryMarginFactor = 0.5;
  static const double maxInteractiveZoomScale = 4.0;
  static const double doubleTapZoomFactor = 2.5;
  static const double swipeVelocityThreshold = 300.0;
  static const double swipeDistanceThreshold = 60.0;

  /// Drag past a zoomed photo's left or right edge that turns to the neighbouring frame.
  static const double zoomedEdgePageTurnDistance = 64.0;

  /// Shorter edge pull that still turns the page when released with a flick.
  static const double zoomedEdgePageTurnFlickDistance = 24.0;
  static const double photoZoomDeadband = 0.05;
  static const int originalCompareHoldDelayMs = 180;

  // Tactile dial finger-tracking & edit history constants.
  static const double tactileDialDragSpanMultiplier = 1.45;
  static const double tactileDialMinDragSpanPx = 260.0;
  static const double tactileDialMouseFinePrecisionScale = 0.15;
  static const double tactileDialMouseWheelFineStepScale = 0.20;
  static const double tactileDialMouseDragSlopPx = 1.0;
  static const double tactileDialHoverHighlightProgress = 0.38;
  static const double tactileDialReadoutUnderlineThickness = 1.5;
  static const double tactileDialReadoutHoverUnderlineAlpha = 0.38;
  static const int maxEditHistoryEntries = 64;
  static const double editHistoryPanelMaxHeight = 238.0;

  /// A/B split position at which the whole viewfinder shows the ungraded side.
  static const double splitCompareFullyUngraded = 1.0;
  static const double splitCompareHandleMinRatio = 0.03;
  static const double splitCompareHandleMaxRatio = 0.97;
  static const double splitCompareEdgeEpsilon = 0.001;
  static const double frameLinesOutsideMaskAlpha = 0.42;

  // Framing mask guide lines (the matte fill is burned in by Rust).
  static const double framingGuideBorderAlpha = 0.55;
  static const double framingGuideBorderWidth = 1.0;
  static const double framingGuideTickAlpha = 0.85;
  static const double framingGuideTickWidth = 1.5;
  static const double framingGuideTickLength = 8.0;
  static const double framingGuideLabelAlpha = 0.75;
  static const double framingGuideLabelFontSize = 8.0;
  static const double framingGuideLabelLetterSpacing = 0.5;
  static const Offset framingGuideLabelInset = Offset(6.0, 5.0);
  static const double defaultSensorAspectRatio = 0.75;

  /// Framing masks at or above this long:short ratio are scope formats that stay a
  /// horizontal band for the photographer (mirrors Rust `SCOPE_FORMAT_MIN_RATIO`).
  static const double scopeFormatMinAspect = 2.0;
  static const double defaultSensorLandscapeAspectRatio = 4.0 / 3.0;

  // S4 Orientation counter-rotation & electronic horizon level bounds.
  static const int counterRotationDurationMs = 220;
  static const int lensCropTransitionDurationMs = 220;
  static const int darkroomCollapsiblePanelDurationMs = 90;
  static const double counterRotationQuarterTurn = 0.25;
  static const double counterRotationHalfTurn = 0.5;
  static const double horizonRollClampDegrees = 45.0;
  static const double radiansToDegrees = 57.29577951308232;

  // Desktop keyboard & dial physics steps.
  static const int dialStepIncrement = 1;
  static const int dialStepDecrement = -1;

  // Viewfinder clamping and reticle dimensions.
  static const double minViewfinderHeight = 240.0;
  static const double miniHistogramBgAlpha = 0.68;
  static const double hudBottomSafeInset = 64.0;
  static const double zoneFocusDofBadgeBottom = 68.0;

  // Settings & diagnostics row widths and icons.
  static const double settingsPillRowLabelWidth = 104.0;

  // Deck, telemetry, and contact sheet responsive dimensions.
  static const double secondaryDeckActionSize = 36.0;
  static const double toolsButtonSize = 28.0;
  static const double toolsCloseButtonDiameter = 26.0;
  static const double toolsCloseIconSize = 12.0;
  static const double toolsCloseButtonFillAlpha = 0.10;
  static const double toolsCloseIconAlpha = 0.78;
  static const double contactSheetHeight = 66.0;
  static const double telemetryHeaderPillHeight = 26.0;
  static const double verticalCenterRatio = 0.5;
  static const double contactStripSprocketHeight = 3.6;
  static const double contactStripSprocketHoleWidth = 2.8;
  static const double contactStripSprocketHoleHeight = 1.6;
  static const double contactStripSprocketPitch = 6.2;
  static const double shutterLeverWindThreshold = 0.48;
  static const double shutterLeverReleaseThreshold = 0.25;
  static const double filmAdvanceLeverDragDivisor = 40.0;
  static const int filmAdvanceLeverDetentSteps = 4;
  static const double filmAdvanceGuideStartAngleRad = -0.52;
  static const double filmAdvanceGuideSweepAngleRad = 1.04;
  static const double cableReleaseRecessOuterDiameter = 14.0;
  static const double cableReleaseRecessInnerDiameter = 5.5;

  /// Record button morph (dot -> stop square, button growth) duration.
  static const int videoRecordIndicatorDurationMs = 200;

  /// Stop glyph while recording: a rounded square sized for a confident tap.
  static const double videoRecordActiveIndicatorSize = 18.0;
  static const double videoRecordIdleIndicatorSize = 12.0;
  static const double videoRecordActiveRadius = 4.0;

  /// Record button diameter while recording: grows in place from
  /// [secondaryDeckActionSize] around the same center (the layout slot never
  /// changes, so neighbours do not move) to the roll thumbnail's size, which
  /// balances the deck row and still clears the shutter chrome and the roll
  /// thumbnail in the phone deck and the tablet side dock.
  static const double videoRecordStopButtonSize = bottomBarActionSize;

  /// Solid safelight ring around the stop button while recording.
  static const double videoRecordStopRingWidth = 2.0;

  /// Soft safelight glow that marks the stop button as live.
  static const double videoRecordStopGlowBlur = 12.0;
  static const double videoRecordStopGlowAlpha = 0.35;
  static const double savedRecipeDividerWidth = 1.0;
  static const double savedRecipeDividerHeight = 18.0;

  /// Error SnackBar display duration in seconds (4s).
  static const int errorSnackBarDurationSeconds = 4;

  /// Focus peaking toggle sensitivity threshold.
  static const double peakingSensitivityThreshold = 0.01;

  /// Default focus peaking sensitivity when activated (0.75).
  static const double peakingDefaultSensitivity = 0.75;

  /// Disabled focus peaking sensitivity (0.0).
  static const double peakingDisabledSensitivity = 0.0;

  /// Maximum focus peaking sensitivity (1.0) on the Settings dial.
  static const double peakingMaxSensitivity = 1.0;

  /// Detent (0.05) of the Settings focus peaking sensitivity dial.
  static const double peakingSensitivityDialStep = 0.05;

  /// Multiplier (100) turning a unit fraction into a percentage readout.
  static const double percentScale = 100.0;

  // Unified SVG vector icon sizing & stroke hierarchy.
  static const double toolbarIconSize = 18.0;
  static const double settingsIconSize = 16.0;
  static const double menuIconSize = 16.0;
  static const double inlineIconSize = 14.0;
  static const double compactVectorIconSize = 14.0;
  static const double telemetryExposureModeAutoSlotWidth = 18.0;
  static const double telemetryExposureModeManualSlotWidth = 12.0;
  static const double telemetryExposureShutterSlotWidth = 54.0;
  static const double telemetryExposureApertureSlotWidth = 50.0;
  static const double telemetryExposureIsoSlotWidth = 66.0;
  static const double telemetryExposureEvSlotWidth = 58.0;
  static const double telemetryExposureReservedMinWidth =
      telemetryExposureModeAutoSlotWidth +
          telemetryExposureShutterSlotWidth +
          telemetryExposureApertureSlotWidth +
          telemetryExposureIsoSlotWidth;
  static const double telemetryExposureReservedMaxWidth = 224.0;
  static const double settingsInfoIconSize = 13.5;
  static const double settingsInfoSheetMaxWidth = 440.0;
  static const double scopesPercentMetricMinWidth = 34.0;
  static const double scopesWbMetricMinWidth = 52.0;
  static const double videoRenderPercentReservedWidth = 40.0;
  static const double vectorIconStrokeWidth = 1.5;
  static const double vectorIconDetailStrokeWidth = 1.2;

  // Emulsion chemistry indicators & chips
  static const double chemistryDotIndicatorSize = 6.0;
  static const double chemistryOptionChipFontSize = 10.5;
  static const double opticsSelectorLabelWidth = 96.0;
  static const double selectedChipBgAlpha = 0.22;
  static const double borderlessChipSelectedNeutralAlpha = 0.13;
  static const double borderlessChipSelectedAccentAlpha = 0.18;
  static const double borderlessActionChipRestingAlpha = 0.06;
  static const double activeChipBorderWidth = 1.2;
  static const double badgeBgAlpha = 0.18;
  static const double sectionHeaderLetterSpacing = 1.0;

  // Tone curve canvas graticule & curve strokes
  static const double toneCurveTonerGlowRadius = 1.2;
  static const double toneCurveTonerGlowAlpha = 0.12;
  static const double toneCurveIdentityDiagonalAlpha = 0.35;
  static const double toneCurvePivotAlpha = 0.30;
  static const double toneCurveGridStroke = 0.8;
  static const double toneCurveChannelStroke = 1.2;
  static const double toneCurveMasterStroke = 1.8;

  // Tactile dial dimensions
  static const double tactileDialLabelWidth = 132.0;
  static const double tactileDialReadoutWidth = 58.0;

  // Telemetry HUD pills
  static const double telemetryHeaderPillIconSize = 12.0;
  static const double telemetryHeaderPillIconSpacing = 3.5;
  static const double telemetryHeaderPillFontSize = 9.5;
  static const double telemetryReadoutFontSize = 10.5;
  static const double telemetryReadoutLetterSpacing = 0.25;

  static const List<double> filmRollModeEdgeFadeShaderStops = <double>[
    0.0,
    0.03,
    0.97,
    1.0,
  ];

  /// Canonical edge fade gradient stops for horizontally scrolling bars and strips (8% smooth fade).
  static const List<double> horizontalEdgeFadeShaderStops = <double>[
    0.0,
    0.08,
    0.92,
    1.0,
  ];

  /// Wider 22% analog drum-dial edge fade for `QuickFilmStockStrip` so adjacent stock labels roll off smoothly without harsh mid-glyph clipping.
  static const List<double> quickStockStripEdgeFadeStops = <double>[
    0.0,
    0.22,
    0.78,
    1.0,
  ];
  static const List<double> toneCurveQuarterGridStops = <double>[
    0.25,
    0.50,
    0.75
  ];

  // Shutter release assembly chassis geometry & knurling.
  static const double shutterDeckPhoneHorizontalPadding = 16.0;
  static const double shutterDeckWideHorizontalPadding = 24.0;

  /// Horizontal gap between the 44 dp record/snapshot slot and the shutter
  /// bezel. Leaves 15 dp between the expanded 46 dp red Stop ring and the
  /// metallic bezel on 411 dp portrait viewports (balanced against
  /// [shutterDeckShutterToFlipGap]).
  static const double shutterDeckRecordToShutterGap = 16.0;

  /// Minimum clearance reserved between the roll thumbnail/counter and the
  /// record slot before spending remaining slack on
  /// [shutterDeckRecordToShutterGap], so the expanded Stop ring clears the
  /// roll thumbnail even when a film roll is loaded.
  static const double shutterDeckMinRollToRecordGap = space4;
  static const double shutterDeckShutterToFlipGap = 18.0;
  static const double chassisSlotStrokeWidth = 4.5;
  static const double chassisActiveArcStrokeWidth = 2.2;
  static const double chassisDetentTickStrokeWidth = 1.1;
  static const double thumbPadWidth = 13.0;
  static const double thumbPadHeight = 8.2;
  static const double thumbPadCornerRadius = 3.6;
  static const int knurledGripRidgeCount = 4;
  static const double knurledGripRidgeSpacing = 2.4;

  // Mechanical exposure counter jewel dimensions.
  static const double mechanicalCounterJewelMinWidth = 22.0;
  static const double mechanicalCounterJewelMinHeight = 22.0;

  // Film gate sprocket & contact sheet dimensions.
  static const double filmGateSprocketStripHeight = 4.2;
  static const double filmGateSprocketHoleWidth = 3.2;
  static const double filmGateSprocketHoleHeight = 1.8;
  static const double filmGateSprocketPitch = 7.2;
  static const int contactSheetThumbCacheWidth = 216;
  static const int contactSheetPrefetchCardCount = 4;
  static const int ungradedPreviewLruCapacity = 6;
  static const int minCompositeFrames = 2;

  // Typography letter-spacing & chip border alphas.
  static const double titleLetterSpacing = 0.3;
  static const double headerLetterSpacing = 0.5;
  static const double badgeLetterSpacing = 0.2;
  static const double tightLetterSpacing = 0.15;
  static const double chipLetterSpacing = 0.25;
  static const double sprocketRebateAlpha = 0.76;
  static const double sprocketHoleAlpha = 0.48;
  static const double sprocketHoleCornerRadius = 0.4;
  static const double sprocketHoleStartMargin = 3.0;
  static const double sprocketHoleEndMargin = 2.0;
  static const double darkroomCompositeBarHeight = 48.0;
  static const double compositeBarShadowBlurRadius = 8.0;
  static const double compositeProgressSpinnerSize = 12.0;
  static const double contactDevelopingIndicatorSize = 14.0;
  static const double darkroomDevelopingDimAlpha = 0.27;
  static const double contactDevelopingDimAlpha = 0.33;
  static const double darkroomDevelopingSpinnerSize = 44.0;
  static const double darkroomDevelopingSpinnerPadding = 11.0;
  static const double darkroomDevelopingSpinnerStroke = 1.8;
  static const double noPeekingPlaceholderIconSize = 32.0;
  static const double videoHudTelemetryFontSize = 10.5;
  static const int dialAutoScrollDurationMs = 180;
  static const double shortcutsSectionLetterSpacing = 0.8;
  static const double fineProgressStroke = 1.5;
  static const double compositeBarShadowAlpha = 0.54;
  static const double activeChipBorderAlpha = 0.60;
  static const double splitToneShadowsHueDefault = 210.0;
  static const double splitToneHighlightsHueDefault = 42.0;
  static const double rollProgressIndicatorSize = 14.0;
  static const double rollProgressStrokeWidth = 1.5;
  static const double rollCanisterIconSize = 18.0;
  static const double telemetryHeaderButtonInactiveTextAlpha = 0.82;

  // Lab/Darkroom/Settings UI audit (F1, F6).
  static const double hslBandSwatchDiameter = 28.0;
  static const double hslBandSwatchRingWidth = 2.0;
  static const double hslBandSwatchRingGap = 3.0;
  static const double hslDialStep = 0.02;
  static const double hslHueDialStepDeg = 1.0;
  static const double hslNeutralMasterSaturation = 1.0;
  static const double hslNeutralOffset = 0.0;
  static const double hslNeutralHueDeg = 0.0;
  static const double hslHueActiveEpsilonDeg = 0.05;
  static const double hslBandModifiedDotSize = 4.0;
  static const double horizonRollDialStepDeg = 0.5;
  static const double keystoneTiltDialStep = 0.02;
  static const double hueCircleStartDegrees = 0.0;
  static const double hueFullCircleDegrees = 360.0;
  static const double hueDialStepDegrees = 5.0;
  static const double splitToneBalanceDialStep = 0.05;
  static const double opticsAberrationMax = 0.2;

  // Viewfinder UI audit (V1–V8).
  static const double viewfinderBelowFrameChromeMinHeight = 104.0;
  static const double viewfinderSquareBelowFrameChromeMinHeight = 52.0;
  static const double bottomDialsToggleIconSize = 18.0;
  static const double exposureCompVisibleThresholdEv = 0.01;
  static const double focusReticleEvBadgeRightInset = 96.0;
  static const double minUnconstrainedViewfinderWorkspaceHeight = 320.0;
  static const double constrainedViewfinderFallbackHeight = 200.0;
  static const int tooltipWaitDurationMs = 500;
  static const int defaultEquivFocalLengthMm = 35;
  static const List<double> verticalEdgeFadeShaderStops = <double>[
    0.0,
    0.02,
    0.94,
    1.0,
  ];
  static const double focalSelectorTrackHeight = 32.0;
  static const double focalSelectorPillHeight = 26.0;
  static const double focalSelectorDetailPillHeight = 34.0;
  static const double focalSelectorIrisSize = 9.0;
  static const double focalSelectorIrisGap = 3.5;
  static const double focalSelectorActiveOpticalBarWidth = 16.0;
  static const double focalSelectorOpticalBarHeight = 1.6;
  static const double focalSelectorOpticalDotSize = 3.0;
  static const double focalSelectorCropDotSize = 2.6;
  static const double focalSelectorCropDotGap = 2.4;
  static const int focalSelectorMinCropDotCount = 2;
  static const int focalSelectorMaxCropDotCount = 3;
  static const double focalSelectorDetailFontSize = 7.5;

  // Rangefinder top plate, Film Lab & Darkroom constants.
  static const double rangefinderTopPlateMinBandHeight = 52.0;
  static const double rangefinderTopPlateHorizontalInset = 12.0;
  static const double rangefinderTopPlateVerticalInset = 6.0;
  static const double rangefinderTopPlateWindowMaxHeight = 46.0;
  static const double rangefinderTopPlateVulcanitePitchPx = 7.0;
  static const double rangefinderTopPlateVulcaniteAlpha = 0.08;
  static const int rangefinderTopPlateHistogramBinCount = 64;
  static const double rangefinderTopPlateHistogramHeight = 20.0;
  static const double rangefinderTopPlateZoneScaleFontSize = 7.5;
  static const double tactileDialVernierTrackHeight = 26.0;
  static const double minOverlayDeckHeight = 80.0;
  static const double focusReticleBoxSize = 68.0;
  static const double focusLoupeWindowDiameter = 136.0;
  static const double focusReticleEvThirdStopStep = 12.0;

  /// Drag travel, in multiples of [focusReticleEvThirdStopStep], needed to leave `0 EV`
  /// so exposure compensation rests on neutral while swiping through it.
  static const double focusReticleEvZeroDetentStepMultiplier = 2.5;
  static const int focusReticleScaleDurationMs = 180;
  static const int afMinimumVisibleScanDurationMs = 220;
  static const int focusReticleHoldAndFadeDurationMs = 2500;
  static const double focusReticleFadeCurveStart = 0.80;

  /// Opacity the tap reticle brackets settle at once a focus-and-hold tap has confirmed its
  /// lock. The brackets leave the frame because the held focus distance no longer belongs to
  /// that screen position after reframing; the green distance pill stays as the held readout.
  static const double focusReticleRestingOpacity = 0.0;

  /// Delay before a converged tap hands over to continuous autofocus while subject tracking
  /// is on. With tracking off a tap holds its focus distance and never hands over.
  static const int afTapSingleShotHoldMs = 1800;
  static const int mfLoupeAutoHideDurationMs = 1200;
  static const int afPanReleaseGracePeriodMs = 300;
  static const int afSceneChangeReleaseGracePeriodMs = 600;
  static const double afFaceTapHitMarginNorm = 0.06;
  static const Size defaultViewfinderViewportSize = Size(360.0, 480.0);
  static const double afPanReleaseAngleDeg = 18.0;
  static const double afLockDefocusDistanceRelativeThreshold = 0.12;
  static const double afLockDefocusMinDeltaM = 0.08;
  static const double afSharpnessDefocusDropRatio = 0.62;
  static const double afSharpnessRelockRatio = 0.82;
  static const double afMinTrackableSharpness = 0.015;
  static const double tabletSideShutterDockWidth = 74.0;

  /// Extra right-side horizontal padding inside the vertical side shutter
  /// capsule so the compact film-advance thumb lever (protruding
  /// [compactThumbLeverMaxRightReach] dp right of the shutter center) stays
  /// unclipped inside the frosted pill with generous display-edge breathing room.
  static const double tabletSideShutterDockLeverClearance = space14;

  /// Maximum horizontal reach (dp) from the shutter release center to the
  /// rightmost arc tip of `ThumbLeverArmPainter(compact: true)` when wound.
  static const double compactThumbLeverMaxRightReach = 48.5;
  static const double stockBannerAlignmentY = -0.45;
  static const double tabletSideShutterDockVerticalPadding = 14.0;
  static const double floatingOverlayMidGradientAlpha = 0.72;
  static const double floatingOverlayBottomGradientAlpha = 0.92;
  static const double tabletFloatingPanelWidth = 380.0;
  static const double filmLabSideDockMinWidth = 280.0;
  static const double filmLabSideDockMaxWidth = 560.0;
  static const double filmLabSideDockMinPreviewFraction = 0.35;
  static const double filmLabSideDockDismissTriggerRatio = 0.65;
  static const double filmLabBookMinPaneFraction = 0.30;
  static const double filmLabBookMaxControlsFraction = 0.65;
  static const double filmLabBookCreaseSnapTolerance = 18.0;
  static const double filmLabSideDockResizePillActiveAlpha = 0.68;
  static const double tabletRestingControlsMaxWidth = 368.0;
  static const double tabletSideControlsMaxWidth = 404.0;
  static const double desktopSideControlsMaxWidth = 496.0;
  static const double sideGutterCompactControlsMinWidth = 280.0;
  static const double floatingHudDragGripWidth = 36.0;
  static const double floatingHudDragGripHeight = 3.5;
  static const double floatingHudDragBarHeight = 6.0;
  static const double floatingRestingTelemetryHeight = 36.0;
  static const double floatingRestingStockStripHeight = 34.0;
  static const double floatingHudDragGripAlpha = 0.0;
  static const double floatingHudDragGripActiveAlpha = 0.75;
  static const double viewfinderWheelZoomSensitivity = 0.0018;
  static const double stockWheelStepDeltaThreshold = 12.0;
  static const double viewfinderOverlayScopesHeight = 188.0;
  static const double viewfinderOverlayDialsHeight = 96.0;
  static const double viewfinderOverlayDialsCompactHeight = 96.0;
  static const double dialGuardrailRowHeight = 44.0;
  static const double dialGuardrailChipMinWidth = 44.0;
  static const double floatComparisonEpsilon = 1e-4;
  static const double fineFloatComparisonEpsilon = 1e-5;
  static const double microFloatComparisonEpsilon = 1e-6;
  static const double rangefinderPlatePrimaryAlpha = 0.65;
  static const double rangefinderPlateSecondaryAlpha = 0.42;
  static const double thumbLeverBaseDx = 18.0;
  static const double thumbLeverBaseHalfHeight = 6.5;
  static const double thumbLeverControlDx = 34.0;
  static const double thumbLeverTopControlDy = 7.5;
  static const double thumbLeverBottomControlDy = 6.2;
  static const double thumbLeverTipDx = 48.0;
  static const double thumbLeverTipTopDy = 4.2;
  static const double thumbLeverTipBottomDy = 5.8;
  static const double thumbLeverTipArcRadius = 5.4;
  static const double thumbLeverShaderOuterDx = 52.0;
  static const double thumbLeverShaderHalfHeight = 8.0;
  static const double filmLabDefaultFallbackBodyHeight = 640.0;
  static const double filmLabStandardSheetMinHeight = 188.0;
  static const double filmLabTallSheetMaxHeight = 236.0;
  static const double filmLabStandardSheetHeightFactor = 0.28;
  static const double filmLabPortraitExpandedMinPreviewHeight = 220.0;
  static const double filmLabPortraitExpandedMinPreviewFraction = 0.34;
  static const double filmLabScrubDimmedOpacity = 0.08;
  static const double filmLabScrubSurfaceAlpha = 0.04;
  static const double filmLabScrubChromeOpacity = 0.08;
  static const double filmLabScrubBlurSigma = 0.0;
  static const double filmLabActiveScrubRowScrimAlpha = 0.62;
  static const double filmLabCompactToneCurveHeight = 96.0;
  static const int filmLabStockBannerVisibleDurationMs = 1100;
  static const int filmLabScrubFadeDurationMs = 120;
  static const double historyPanelActiveRowFillAlpha = 0.11;
  static const double darkroomCrescentMaxSagittaWidth = 28.0;
  static const double darkroomCrescentGlowWidth = 32.0;
  static const double darkroomZoomMinimapWidth = 22.0;
  static const double darkroomZoomMinimapHeight = 16.0;
  static const double darkroomHorizontalSwipeDamping = 0.84;
  static const double darkroomVerticalSwipeDamping = 0.62;
  static const double darkroomTransitionSlideFraction = 0.24;
  static const double darkroomDragHorizontalScalePenalty = 0.025;
  static const double darkroomDragVerticalScalePenalty = 0.045;
  static const double darkroomDragMaxScalePenalty = 0.06;
  static const double darkroomTransitionMinScale = 0.975;
  static const double darkroomTransitionScaleRange = 0.025;
  static const double darkroomTransitionMinOpacity = 0.72;
  static const double darkroomTransitionOpacityRange = 0.28;
  static const double gestureDominanceRatio = 1.2;
  static const double stockSwipeStepDistancePx = 42.0;
  static const double stockSwipeFlingMinVelocityPxPerSec = 220.0;
  static const int stockBannerAnimationDurationMs = 180;
  static const double quickStockStripItemExtent = 104.0;
  static const int quickStockStripSnapDurationMs = 160;
  static const double zoomToShutterClearance = 8.0;
  static const double deckLensChromeTopPadding = 4.0;
  static const double deckLensChromeRestingTopPadding = 0.0;
  static const double deckLensChromeWithStripBottomPadding = 4.0;
  static const double deckLensChromeRestingRowHeight = 44.0;

  // Electronic horizon & 2D plumb spirit level constants (S4).
  static const int horizonSettleDurationMs = 900;
  static const int horizonDetentCooldownMs = 650;
  static const int accelSmoothMaxDtMs = 200;
  static const double accelMinMagnitudeG = 0.1;
  static const double centralHorizonClearanceMinNorm = 0.30;
  static const double centralHorizonClearanceMaxNorm = 0.70;
  static const double plumbCrosshairHalfArm = 8.0;
  static const double plumbMaxOffsetPx = 24.0;
  static const double horizonLevelOkAlpha = 0.82;
  static const double horizonLevelSettledAlpha = 0.24;
  static const double horizonLevelTiltedAlpha = 0.72;
  static const double horizonRefAlpha = 0.45;
  static const double horizonRefSettledAlpha = 0.20;
  static const double plumbOkAlpha = 0.85;
  static const double plumbSettledAlpha = 0.26;
  static const double plumbRefAlpha = 0.42;
  static const double fullCircleRadians = 6.283185307179586;

  // Active video shutter stop morph & format badge micro-affordance constants.
  static const double shutterVideoStopSquareSize = 26.0;
  static const double shutterVideoStopCornerRadius = 6.0;

  // Sideways portrait-locked gallery rotation & capture error banner sizing.
  static const int darkroomSidewaysRotateDurationMs = 220;
  static const int captureErrorBannerMaxLines = 3;

  // Non-destructive Film Lab crop / zoom framing constants (`S3`).
  static const double minEditCropFactor = 1.0;
  static const double maxEditCropFactor = 8.0;
  static const double editCropSliderStep = 0.05;

  // S42.2 Minimalist HUD, Rewind Banner & Geometric Icon constants.
  static const double rangefinderHistIconSize = 16.0;
  static const double rewindPromptBannerMaxWidth = 380.0;
  static const double rewindPromptIconSize = 14.0;
  static const double rewindPromptDismissIconSize = 12.0;

  // S51.1 & S59.3 Full-bleed centered studio stage, crisp translucent frosted glass overlays & hidable chrome.
  static const double frostedSheetBackgroundAlpha = 0.82;
  static const double frostedOverlaySurfaceAlpha = frostedSheetBackgroundAlpha;
  static const double frostedOverlayRailAlpha = 0.62;

  /// Borderless translucent matte darkroom fill for live Viewfinder HUD pills
  /// and rails over hardware camera `Texture` (zero `BackdropFilter` GPU blur).
  static const double viewfinderMatteOverlayAlpha = 0.80;
  static const double sleekHudFrameRadius = 14.0;
  static const double sleekHudFrameBlurSigma = 8.0;
  static const double frostedOverlayInnerRowTintAlpha = 0.18;
  static const double frostedOverlayTextFieldAlpha = 0.36;
  static const double frostedOverlayInputTintAlpha = 0.065;
  static const double frostedOverlayBlurSigma = 6.0;
  static const double frostedOverlayBorderAlpha = 0.22;
  static const double brassHomeDetentHalfWidth = 3.0;
  static const double brassHomeDetentHeight = 4.4;
  static const double frostedOverlayCardRadius = 16.0;
  static const double frostedOverlayCompactRadius = 14.0;
  static const double studioFloatingEdgeMargin = 10.0;
  static const int studioImmersiveChromeDurationMs = 180;
  static const double studioChromeSlideFraction = 0.16;
  static const double darkroomFloatingCardMaxWidth = 500.0;
  static const double darkroomFilmRollDrawerHeight = 104.0;
  static const double darkroomContactRailMinHeight = 70.0;
  static const int darkroomSingleTapMaxDownDurationMs = 180;
  static const int darkroomSingleTapConfirmDelayMs = 230;

  // S52.1b Interactive cartographic location map card & pin geometry.
  static const double locationMapCanvasHeight = 124.0;
  static const double locationMapCanvasHeightCompact = 100.0;
  static const double darkroomCompactMapMaxViewportHeight = 760.0;
  static const double locationMapHeaderIconSize = 14.0;
  static const double locationMapActionIconSize = 14.0;
  static const double locationMapBadgeBgAlpha = 0.28;
  static const double locationMapCoastlineStrokeAlpha = 0.22;
  static const double locationMapLandmassFillAlpha = 0.07;
  static const double locationMapGraticuleAlpha = 0.08;
  static const double locationMapPrimeAxisAlpha = 0.16;
  static const double locationMapPeerPinAlpha = 0.48;
  static const double locationMapPeerPinRadius = 2.5;
  static const double locationMapActivePinGlowAlpha = 0.18;
  static const double locationMapActivePinGlowRadius = 11.0;
  static const double locationMapActiveRingRadius = 7.0;
  static const double locationMapActiveTickLength = 3.0;
  static const double locationMapActiveDotRadius = 2.4;

  // S54.2 RGB Parade, Vectorscope & responsive Scopes HUD constants.
  static const double rgbParadeCanvasHeight = 84.0;
  static const double rgbParadeCanvasHeightCompact = 56.0;
  static const double vectorscopeCanvasHeight = 112.0;
  static const double vectorscopeCanvasHeightCompact = 84.0;
  static const double scopesHeaderMinInlineLabelWidth = 48.0;
  static const int vectorscopeDefaultGridDim = 64;
  static const double vectorscopeSkinToneAngleDeg = 123.0;
  static const double vectorscopeOuterMarginPx = 4.0;
  static const double vectorscopeTargetRadiusFraction = 0.75;
  static const double vectorscopeTargetBoxSizePx = 5.5;
  static const double vectorscopeDegreeTickLengthPx = 2.5;
  static const int vectorscopePerimeterTickCount = 12;
  static const double rgbParadeLaneGutterPx = 3.0;

  // S59.2 Shared StudioStageGeometry, optical crop mask & unclipped ProTools constants.
  static const double minStudioStageExtent = 120.0;
  static const double portraitStageDarkroomBottomClearance = 116.0;
  static const double portraitStageRestingDeckHeight = 178.0;
  static const double portraitStageCameraDeckReserve = 230.0;
  static const double portraitStageCompactTopMinInset = 8.0;
  static const double portraitStageMaxTopInset = 64.0;
  static const double portraitStageTallSpareMin = 32.0;

  /// Portrait frames at or above this aspect ratio shift below the top status
  /// bar / display cutout; taller full-screen frames (e.g. `9:16`) bleed to
  /// `y = 0` while padding their top HUD overlays below the cutout.
  static const double portraitCutoutShiftMinAspect = 0.65;
  static const double opticalCropMaskAlpha = 0.62;
  static const double opticalCropCornerMaxFraction = 0.22;
  static const double landscapeProToolsMaxWidth = 860.0;
  static const double landscapeProToolsCenteredMaxWidth = 680.0;
  static const double landscapeProToolsMinWidth = 420.0;

  // Single-slot viewfinder deck panels (dials / tools / scopes): grabber handle,
  // swipe-down dismissal, wrapped tools grid estimate and setting toasts.
  static const double deckPanelGrabberHeight = 16.0;
  static const double deckPanelCompactGrabberHitHeight = 4.0;
  static const double deckPanelGrabberWidth = 32.0;
  static const double deckPanelGrabberThickness = 3.5;
  static const double deckPanelGrabberAlpha = 0.34;
  static const double deckPanelDismissDistance = 28.0;
  static const double deckPanelDismissVelocity = 320.0;
  static const double deckPanelDragFadeDistance = 120.0;
  static const double deckPanelDragMinOpacity = 0.4;
  static const double filmLabSheetGrabberHeight = 18.0;
  static const double filmLabSheetDragPillWidth = 36.0;
  static const double filmLabSheetDragPillThickness = 3.5;
  static const double topEvResetButtonIconSize = 12.0;
  static const int viewfinderSettingToastDurationMs = 1100;
  static const double viewfinderSettingToastFontSize = 13.0;
  static const double viewfinderSettingToastLetterSpacing = 2.4;
  static const double viewfinderSettingToastShadowBlur = 6.0;
  static const double telemetryPillChevronSize = 9.0;
  static const double proToolsLabeledRowHeight = 52.0;
  static const double proToolsIconSlotHeight = 22.0;
  static const double proToolsIconSize = 18.0;
  static const double proToolsCaptionGap = 2.0;
  static const double proToolsCaptionHeight = 12.0;
  static const double proToolsTallyGap = 3.0;
  static const double deckOverImageAlpha = frostedSheetBackgroundAlpha;
  static const double proToolsTallyWidth = 14.0;
  static const double proToolsTallyThickness = 2.0;
  static const double proToolsCaptionReturnIconSize = 7.0;
  static const double proToolsCaptionFontSize = 9.5;
  static const double proToolsCaptionLetterSpacing = 0.3;
  static const double formatSheetFormatRowHeight = 44.0;

  // S61.3 Multi-render stack switcher, RAW-only CTA, developing status & contact badges.
  static const double stackSwitcherMaxWidth = 520.0;
  static const double stackSwitcherIconSize = 14.0;
  static const double stackSwitcherAddIconSize = 14.0;
  static const int stackSwitcherScrollChipThreshold = 3;
  static const double developingStatusSpinnerSize = 13.0;
  static const double contactSheetBadgeIconSize = 10.0;
  static const double contactSheetBadgeFontSize = 8.5;
  static const double contactSheetBadgeVerticalPadding = 1.5;

  // S71.6A Compact resting portrait deck & borderless video recording HUD constants.
  static const double compactTopTelemetryPlateHeight = minTouchTargetSize;
  static const double compactFilmStockStripHeight = 28.0;
  static const double compactLensChromeRowHeight = 28.0;
  static const double compactShutterDeckMinHeight = 64.0;
  static const double compactRestingDeckMinHeight =
      compactTopTelemetryPlateHeight +
          compactFilmStockStripHeight +
          compactLensChromeRowHeight +
          zoomToShutterClearance +
          compactShutterDeckMinHeight;
  static const double compactShutterButtonOuterDiameter = 58.0;
  static const double compactFilmStripThresholdHeight = 32.0;
  static const double deckStageOverlapEpsilon = 0.5;
  static const double videoHudRecDotDiameter = 7.5;
  static const double videoHudRecDotGlowBlur = 6.0;
  static const double videoHudRecDotGlowAlpha = 0.65;
  static const double videoHudMicIconSize = 14.0;
  static const double videoHudVuMeterWidth = 38.0;
  static const double videoHudVuMeterHeight = 8.0;

  /// Calm read-only opacity applied to Pro-AV HUD status indicators (FPS,
  /// stabilization, microphone input) while locked during active recording.
  static const double proAvHudLockedReadOnlyOpacity = 0.65;

  // S72.4 Viewfinder top-corner overlay clearance inside rangefinder brightlines (`⌜` / `⌝`).
  static const double viewfinderCornerOverlayBracketGap = space6;
  static const double viewfinderCornerOverlayTopInset =
      rangefinderBrightlineInset +
          rangefinderCornerBracketLength +
          viewfinderCornerOverlayBracketGap;
  static const double viewfinderFilterStripOverFrameBottomInset =
      viewfinderCornerOverlayTopInset + space8;
  static const double viewfinderCornerOverlayHorizontalInset =
      rangefinderBrightlineInset + space12;

  // Foldable & dual-screen posture geometry constants.
  static const double foldableMinTabletopPaneHeight = 200.0;
  static const double foldableMinBookPaneWidth = 240.0;
  static const double foldableOcclusionEdgeTolerance = 12.0;
  static const double foldableMaxOcclusionFraction = 0.25;
  static const double foldableMinCreaseSpanFraction = 0.50;
  static const double foldableHingeDividerMinThickness = 4.0;

  // S80.3 Hold-Key Speed Keys HUD & pointer-scrub physics constants.
  static const double speedKeyDragSlopDp = 2.0;
  static const double speedKeyFullRangeDragDp = tactileDialMinDragSpanPx;
  static const double speedKeyFineMultiplier = 0.1;
  static const double speedKeyBadgeSurfaceAlpha = 0.78;
  static const double speedKeyBadgeBlurSigma = 8.0;
  static const double speedKeyKeyCapSize = 24.0;
  static const double speedKeyKeyCapFillAlpha = 0.10;
  static const double speedKeyReadoutWidth = 78.0;
  static const double speedKeyProgressBarHeight = 2.0;
  static const double speedKeyProgressTrackAlpha = 0.14;
  static const double speedKeyProgressFillAlpha = 0.52;
  static const double speedKeyFineCueAlpha = 0.78;

  // Targeted color editor swatches & compact top telemetry plate guard.
  static const double targetedColorSwatchDiameter = 14.0;
  static const double targetedColorSwatchSelectedBorderWidth = 1.8;
  static const double topPlateMinExposureSlotWidth = 88.0;

  // Darkroom quick filter strip, zoom HUD readout lock, and dual-save dialog.
  static const double darkroomQuickFilterStripHeight = minTouchTargetSize;
  static const double darkroomQuickFilterIconSize = inlineIconSize;
  static const double darkroomZoomScaleReadoutWidth = 40.0;
  static const double dualSaveDialogMaxWidth = 340.0;
  static const double focusedUnderlineBorderWidth = 1.2;
}

/// 35mm film rebate typography constants.
abstract final class FilmRebateConstants {
  /// Bundled cross-platform monospace font family (`pubspec.yaml`).
  static const String imprintFontFamily = 'Roboto Mono';
}
