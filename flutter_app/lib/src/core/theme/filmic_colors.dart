import 'package:flutter/material.dart';

/// Calm, understated rangefinder & darkroom color palette inspired by machined anodized
/// camera bodies, engraved brass dials, and silver-halide darkroom illumination.
abstract final class FilmicColors {
  // Chassis & surface layers.
  static const Color obsidianChassis = Color(0xFF0E0E10);
  static const Color vulcaniteSurface = Color(0xFF141418);
  static const Color matteCapsuleSurface = Color(0xFF14161A);
  static const Color dialDeckSurface = Color(0xFF1A1A20);
  static const Color matteElevatedSurface = Color(0xFF1E2128);

  // Flat 1px / 0.75px divider hairlines.
  static const Color hairlineDivider = Color(0xFF26262E);
  static const Color matteHairlineBorder = Color(0xFF262A32);
  static const Color subtleRule = Color(0xFF1D1D24);

  // Engraved typography hierarchy.
  static const Color silverHalidePrimary = Color(0xFFE8E6DF);
  static const Color seleniumSecondary = Color(0xFF9E9C94);
  static const Color engravingMuted = Color(0xFF68665F);

  // Tactile mechanical accents.
  static const Color brassDialAccent = Color(0xFFD49B35);
  static const Color safelightRedAccent = Color(0xFFC83E32);
  static const Color rangefinderGreenOk = Color(0xFF4CA96B);
  static const Color tungstenBlueInfo = Color(0xFF4A8FD9);

  // Scope & tone curve channel strokes.
  static const Color scopeLumaSilver = Color(0xFFDAD8D0);
  static const Color scopePhosphorTrace = Color(0xFFE4E2DA);
  static const Color scopeSkinToneLine = Color(0xFFDBA448);
  static const Color scopeRedChannel = Color(0xFFE05A52);
  static const Color scopeGreenChannel = Color(0xFF56B870);
  static const Color scopeBlueChannel = Color(0xFF5294E2);
  static const Color scopeGraticuleLine = Color(0x14E8E6DF);

  // False color IRE zone legend swatches (matching scopes.rs FALSE_COLOR_*).
  static const Color ireZoneClippedBlack = Color(0xFF8B3ECA);
  static const Color ireZoneUnderexposed = Color(0xFF3A7BD5);
  static const Color ireZoneMiddleGrey = Color(0xFF4CA96B);
  static const Color ireZoneSkinHighlight = Color(0xFFE5A93B);
  static const Color ireZoneShoulderHighlight = Color(0xFFE6D440);
  static const Color ireZoneClippedWhite = Color(0xFFD94338);

  // 8-band selective HSL mixer swatches.
  static const Color hslRedSwatch = Color(0xFFD94E47);
  static const Color hslOrangeSwatch = Color(0xFFE0823D);
  static const Color hslYellowSwatch = Color(0xFFD9B83B);
  static const Color hslGreenSwatch = Color(0xFF4FA866);
  static const Color hslCyanSwatch = Color(0xFF3FA6B8);
  static const Color hslBlueSwatch = Color(0xFF4778D9);
  static const Color hslPurpleSwatch = Color(0xFF885CE0);
  static const Color hslMagentaSwatch = Color(0xFFC94FA3);

  // Slider overlay and RGB24-to-ARGB32 bitmask.
  static const Color brassSliderOverlay = Color(0x22D49B35);
  static const int opaqueAlphaMask = 0xFF000000;

  // Machined aluminium & shutter release bezel hierarchy.
  static const Color satinAluminiumHighlight = Color(0xFFE8EAEF);
  static const Color satinAluminiumMid = Color(0xFFD6DAE2);
  static const Color satinAluminiumShadow = Color(0xFFB4B9C2);
  static const Color satinAluminiumBase = Color(0xFF888E98);
  static const Color bezelInnerGrooveBorder = Color(0xFF6F747D);
  static const Color releaseDiscTopWhite = Color(0xFFFAFBFD);
  static const Color releaseDiscBottomWhite = Color(0xFFDEE1E6);
  static const Color releaseDiscPressedTop = Color(0xFFD4D7DC);
  static const Color releaseDiscPressedBottom = Color(0xFFB8BCC4);
  static const Color cableReleaseInnerSurface = Color(0xFF141517);
  static const Color cableReleaseInnerBorder = Color(0xFF888B92);
  static const Color videoShutterRedTop = Color(0xFFFF4848);

  // Film advance lever and chassis groove hierarchy.
  static const Color chassisRatchetGroove = Color(0xFF0A0B0D);
  static const Color leverSatinTop = Color(0xFFE5E7EC);
  static const Color leverSatinMid = Color(0xFFB8BDC7);
  static const Color leverSatinShadow = Color(0xFF7D838E);
  static const Color leverVulcanitePad = Color(0xFF1A1C20);

  // Modal dialog barrier and text shadow overlays.
  static const Color modalBarrierColor = Color(0xDD000000);
  static const Color textShadowOverlay = Color(0xD9000000);
}
