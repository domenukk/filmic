import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import 'filmic_colors.dart';

/// Builds the calm, understated phone camera ThemeData.
abstract final class FilmicTheme {
  static const double _subtleSplashAlpha = 0.08;
  static const double _subtleFocusAlpha = 0.12;
  static const String monospaceFontFamily = 'Roboto Mono';
  static const String proportionalFontFamily = 'Roboto';
  static const List<String> monospaceFallbacks = <String>[
    proportionalFontFamily,
    'JetBrains Mono',
    'ui-monospace',
    'SF Mono',
    'Cascadia Mono',
    'Liberation Mono',
    'DejaVu Sans Mono',
    'Noto Sans Mono',
    'Courier New',
    'monospace',
  ];

  static const List<FontFeature> tabularFigureFeatures = <FontFeature>[
    FontFeature.tabularFigures(),
  ];

  static const TextStyle microEngravedStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontMicro,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.2,
    color: FilmicColors.engravingMuted,
    fontFeatures: tabularFigureFeatures,
  );

  static const TextStyle captionMonoStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontCaption,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.1,
    color: FilmicColors.seleniumSecondary,
    fontFeatures: tabularFigureFeatures,
  );

  static const TextStyle bodyMonoStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontBody,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.0,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: tabularFigureFeatures,
  );

  static const TextStyle sectionHeaderStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontCaption,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.3,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: tabularFigureFeatures,
  );

  static const TextStyle dialValueReadoutStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontBody,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.1,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: tabularFigureFeatures,
  );

  static const TextStyle largeTelemetryReadoutStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontReadoutLarge,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.2,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: tabularFigureFeatures,
  );

  static ThemeData buildDarkTheme() {
    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.dark,
      fontFamily: monospaceFontFamily,
      fontFamilyFallback: monospaceFallbacks,
      scaffoldBackgroundColor: FilmicColors.obsidianChassis,
      canvasColor: FilmicColors.vulcaniteSurface,
      dividerColor: FilmicColors.hairlineDivider,
      focusColor: FilmicColors.silverHalidePrimary.withValues(
        alpha: _subtleFocusAlpha,
      ),
      highlightColor: Colors.transparent,
      hoverColor: Colors.transparent,
      splashFactory: InkRipple.splashFactory,
      splashColor: FilmicColors.silverHalidePrimary.withValues(
        alpha: _subtleSplashAlpha,
      ),
      colorScheme: const ColorScheme.dark(
        primary: FilmicColors.silverHalidePrimary,
        onPrimary: FilmicColors.obsidianChassis,
        secondary: FilmicColors.safelightRedAccent,
        onSecondary: FilmicColors.silverHalidePrimary,
        surface: FilmicColors.vulcaniteSurface,
        onSurface: FilmicColors.silverHalidePrimary,
        error: FilmicColors.safelightRedAccent,
      ),
      dividerTheme: const DividerThemeData(
        color: FilmicColors.hairlineDivider,
        thickness: LayoutConstants.hairlineThickness,
        space: LayoutConstants.hairlineThickness,
      ),
      sliderTheme: const SliderThemeData(
        trackHeight: 2.0,
        activeTrackColor: FilmicColors.silverHalidePrimary,
        inactiveTrackColor: FilmicColors.hairlineDivider,
        thumbColor: FilmicColors.silverHalidePrimary,
        overlayColor: FilmicColors.brassSliderOverlay,
        thumbShape: RoundSliderThumbShape(enabledThumbRadius: 5.0),
        overlayShape: RoundSliderOverlayShape(overlayRadius: 10.0),
      ),
      tooltipTheme: TooltipThemeData(
        waitDuration: const Duration(
          milliseconds: LayoutConstants.tooltipWaitDurationMs,
        ),
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space8,
          vertical: LayoutConstants.space4,
        ),
        decoration: BoxDecoration(
          color: FilmicColors.matteElevatedSurface,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
        ),
        textStyle: microEngravedStyle.copyWith(
          color: FilmicColors.silverHalidePrimary,
        ),
      ),
      textTheme: const TextTheme(
        displayLarge: largeTelemetryReadoutStyle,
        displayMedium: largeTelemetryReadoutStyle,
        displaySmall: largeTelemetryReadoutStyle,
        headlineLarge: largeTelemetryReadoutStyle,
        headlineMedium: largeTelemetryReadoutStyle,
        headlineSmall: largeTelemetryReadoutStyle,
        titleLarge: largeTelemetryReadoutStyle,
        titleMedium: dialValueReadoutStyle,
        titleSmall: sectionHeaderStyle,
        bodyLarge: bodyMonoStyle,
        bodyMedium: bodyMonoStyle,
        bodySmall: captionMonoStyle,
        labelLarge: dialValueReadoutStyle,
        labelMedium: captionMonoStyle,
        labelSmall: microEngravedStyle,
      ),
    );
  }
}
