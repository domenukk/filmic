import 'package:flutter/material.dart';

import '../constants/layout_constants.dart';
import 'filmic_colors.dart';

/// Builds the calm, understated phone camera ThemeData.
abstract final class FilmicTheme {
  static const String monospaceFontFamily = 'monospace';
  static const List<String> monospaceFallbacks = <String>[
    'JetBrains Mono',
    'Roboto Mono',
    'SF Mono',
    'Menlo',
    'Consolas',
    'monospace',
  ];

  static const TextStyle microEngravedStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontMicro,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.2,
    color: FilmicColors.engravingMuted,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static const TextStyle captionMonoStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontCaption,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.1,
    color: FilmicColors.seleniumSecondary,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static const TextStyle bodyMonoStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontBody,
    fontWeight: FontWeight.w500,
    letterSpacing: 0.0,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static const TextStyle sectionHeaderStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontCaption,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.3,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static const TextStyle dialValueReadoutStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontBody,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.1,
    color: FilmicColors.brassDialAccent,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static const TextStyle largeTelemetryReadoutStyle = TextStyle(
    fontFamily: monospaceFontFamily,
    fontFamilyFallback: monospaceFallbacks,
    fontSize: LayoutConstants.fontReadoutLarge,
    fontWeight: FontWeight.w600,
    letterSpacing: 0.2,
    color: FilmicColors.silverHalidePrimary,
    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
  );

  static ThemeData buildDarkTheme() {
    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.dark,
      scaffoldBackgroundColor: FilmicColors.obsidianChassis,
      canvasColor: FilmicColors.vulcaniteSurface,
      dividerColor: FilmicColors.hairlineDivider,
      colorScheme: const ColorScheme.dark(
        primary: FilmicColors.brassDialAccent,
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
        activeTrackColor: FilmicColors.brassDialAccent,
        inactiveTrackColor: FilmicColors.hairlineDivider,
        thumbColor: FilmicColors.silverHalidePrimary,
        overlayColor: FilmicColors.brassSliderOverlay,
        thumbShape: RoundSliderThumbShape(enabledThumbRadius: 5.0),
        overlayShape: RoundSliderOverlayShape(overlayRadius: 10.0),
      ),
      textTheme: const TextTheme(
        bodySmall: captionMonoStyle,
        bodyMedium: bodyMonoStyle,
        titleSmall: sectionHeaderStyle,
        titleMedium: dialValueReadoutStyle,
        headlineSmall: largeTelemetryReadoutStyle,
      ),
    );
  }
}
