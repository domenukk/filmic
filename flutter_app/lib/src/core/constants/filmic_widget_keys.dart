/// Single Source of Truth for all Flutter widget [Key] constants and builders.
///
/// Re-exports modular `< 600`-line domain key catalogs:
/// - [FilmicViewfinderKeys] (`filmic_widget_keys_viewfinder.dart`)
/// - [FilmicDarkroomKeys] (`filmic_widget_keys_darkroom.dart`)
/// - [FilmicFilmLabKeys] (`filmic_widget_keys_film_lab.dart`)
/// - [FilmicSettingsKeys] (`filmic_widget_keys_settings.dart`)
library;

import 'package:flutter/foundation.dart';

import 'filmic_widget_keys_darkroom.dart';
import 'filmic_widget_keys_film_lab.dart';
import 'filmic_widget_keys_settings.dart';
import 'filmic_widget_keys_viewfinder.dart';

export 'filmic_widget_keys_darkroom.dart';
export 'filmic_widget_keys_film_lab.dart';
export 'filmic_widget_keys_settings.dart';
export 'filmic_widget_keys_viewfinder.dart';

/// Top-level cross-workspace widget key facade and parameterized key helpers.
abstract final class FilmicWidgetKeys {
  // Cross-workspace navigation & shared plates.
  static const Key workspaceNavViewfinder =
      FilmicViewfinderKeys.workspaceNavViewfinder;
  static const Key workspaceNavFilmLab =
      FilmicViewfinderKeys.workspaceNavFilmLab;
  static const Key workspaceNavDarkroom =
      FilmicViewfinderKeys.workspaceNavDarkroom;
  static const Key assistOpenSettingsButton =
      FilmicViewfinderKeys.assistOpenSettingsButton;
  static const Key viewfinderPlateEmptyRoll =
      FilmicViewfinderKeys.viewfinderPlateEmptyRoll;
  static const Key shutterReleaseButton =
      FilmicViewfinderKeys.shutterReleaseButton;
  static const Key proHudFrameBadge = FilmicViewfinderKeys.proHudFrameBadge;
  static const Key filmLabActiveFrameBadge =
      FilmicFilmLabKeys.filmLabActiveFrameBadge;
  static const Key filmLabLoupeGestureDetector =
      FilmicFilmLabKeys.filmLabLoupeGestureDetector;
  static const Key filmLabInteractiveViewer =
      FilmicFilmLabKeys.filmLabInteractiveViewer;
  static const Key darkroomMoreButton = FilmicDarkroomKeys.darkroomMoreButton;
  static const Key darkroomExportBundleButton =
      FilmicDarkroomKeys.darkroomExportBundleButton;
  static const Key darkroomExtractVideoStillButton =
      FilmicDarkroomKeys.darkroomExtractVideoStillButton;
  static const Key videoFrameScrubber = FilmicFilmLabKeys.videoFrameScrubber;
  static const Key videoStepMotionGrainButton =
      FilmicFilmLabKeys.videoStepMotionGrainButton;

  // Common parameterized widget key builders.
  static Key lensPill(String focalLabel) =>
      FilmicViewfinderKeys.lensPill(focalLabel);
  static Key lensPillRotation(String focalLabel) =>
      FilmicViewfinderKeys.lensPillRotation(focalLabel);
  static Key lensPillOpticalCropDetail(String focalLabel) =>
      FilmicViewfinderKeys.lensPillOpticalCropDetail(focalLabel);
  static Key viewfinderPlate(String kindName) =>
      FilmicViewfinderKeys.viewfinderPlate(kindName);
  static Key quickStock(String slug) => FilmicViewfinderKeys.quickStock(slug);
  static Key rawTonemap(String code) => FilmicFilmLabKeys.rawTonemap(code);
  static Key rawProfile(String code) => FilmicFilmLabKeys.rawProfile(code);
  static Key rawGamut(String code) => FilmicFilmLabKeys.rawGamut(code);
  static Key hslBandSwatch(String bandName) =>
      FilmicFilmLabKeys.hslBandSwatch(bandName);
  static Key filmLabSection(String sectionCode) =>
      FilmicFilmLabKeys.filmLabSection(sectionCode);
  static Key filmStockCard(String slug) =>
      FilmicFilmLabKeys.filmStockCard(slug);
  static Key stockPill(String name) => FilmicDarkroomKeys.stockPill(name);
  static Key contactSheetItem(String itemId) =>
      FilmicDarkroomKeys.contactSheetItem(itemId);
  static Key contactSheetVideo(String clipId) =>
      FilmicDarkroomKeys.contactSheetVideo(clipId);
  static Key benchScene(String sceneName) =>
      FilmicSettingsKeys.benchScene(sceneName);
  static Key captureFormat(String modeName) =>
      FilmicSettingsKeys.captureFormat(modeName);
}
