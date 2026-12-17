import 'package:flutter/foundation.dart' show Key, kIsWeb;

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/string_constants.dart';

/// Output and secondary maintenance actions for Darkroom photo & video items.
enum DarkroomExportAction {
  saveToLibrary(
    label: FilmicDarkroomStrings.darkroomExportSaveLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportSaveItem,
  ),
  saveCopy(
    label: FilmicDarkroomStrings.darkroomExportSaveCopyLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportSaveCopyItem,
  ),
  duplicateNewRender(
    label: FilmicDarkroomStrings.darkroomExportDuplicateRenderLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportDuplicateRenderItem,
  ),
  exportRawDng(
    label: FilmicDarkroomStrings.darkroomExportSaveRawDngLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportRawDngItem,
  ),
  sharePhoto(
    label: FilmicDarkroomStrings.darkroomExportShareLabel,
    itemKey: FilmicDarkroomKeys.darkroomSharePhotoButton,
  ),
  shareRawDng(
    label: FilmicDarkroomStrings.darkroomExportShareRawDngLabel,
    itemKey: FilmicDarkroomKeys.darkroomShareRawDngButton,
  ),
  exportLogVideo(
    label: FilmicDarkroomStrings.darkroomExportSaveLogVideoLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportSaveLogItem,
  ),
  shareLogVideo(
    label: FilmicDarkroomStrings.darkroomExportShareLogVideoLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportShareLogItem,
  ),
  removeRender(
    label: StringConstants.darkroomExportRemoveRenderKeepRawLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportRemoveRenderItem,
  ),
  pruneRawNegative(
    itemKey: FilmicDarkroomKeys.darkroomExportPruneRawItem,
    label: StringConstants.darkroomExportPruneRawLabel,
  ),
  removeExport(
    itemKey: FilmicDarkroomKeys.darkroomExportRemoveExportItem,
    label: StringConstants.darkroomExportRemoveExportLabel,
  ),
  saveVideoToLibrary(
    label: FilmicDarkroomStrings.darkroomExportSaveVideoLabel,
    itemKey: FilmicDarkroomKeys.darkroomExportSaveVideoItem,
  ),
  shareVideo(
    label: FilmicDarkroomStrings.darkroomExportShareVideoLabel,
    itemKey: FilmicDarkroomKeys.darkroomShareVideoButton,
  );

  const DarkroomExportAction({required this.label, required this.itemKey});

  /// Output paths for a selected photo without a RAW negative.
  static const List<DarkroomExportAction> photoActions = <DarkroomExportAction>[
    saveToLibrary,
    saveCopy,
    duplicateNewRender,
    sharePhoto,
  ];

  /// Output paths for a selected photo with an archived 16-bit RAW `.dng` negative.
  static const List<DarkroomExportAction> rawPhotoActions =
      <DarkroomExportAction>[
    saveToLibrary,
    saveCopy,
    duplicateNewRender,
    exportRawDng,
    sharePhoto,
    shareRawDng,
    removeRender,
    pruneRawNegative,
  ];

  /// Resolves full output paths for a selected photo.
  static List<DarkroomExportAction> photoActionsFor({
    required bool hasRawNegative,
    bool hasSavedExport = false,
  }) =>
      <DarkroomExportAction>[
        ...(hasRawNegative ? rawPhotoActions : photoActions),
        if (hasSavedExport) removeExport,
      ];

  /// Secondary menu actions when 1-tap Share and 1-tap Save sit on the Darkroom bar.
  static List<DarkroomExportAction> secondaryPhotoActionsFor({
    required bool hasRawNegative,
    bool hasSavedExport = false,
    bool isDeveloping = false,
    bool isRawOnly = false,
    bool isStacked = false,
    bool? hasRenderedOutput,
    bool? canPruneRawNegative,
  }) {
    if (isDeveloping) {
      return const <DarkroomExportAction>[];
    }
    final effectiveHasRendered =
        hasRenderedOutput ?? (!isRawOnly && !isDeveloping);
    final effectiveCanPruneRaw = canPruneRawNegative ??
        (hasRawNegative && effectiveHasRendered && !isRawOnly);
    final canRemoveRender =
        effectiveHasRendered && (isStacked || hasRawNegative);
    return <DarkroomExportAction>[
      if (effectiveHasRendered && !kIsWeb) saveCopy,
      if (!isRawOnly) duplicateNewRender,
      if (hasRawNegative && !kIsWeb) exportRawDng,
      if (hasRawNegative) shareRawDng,
      if (canRemoveRender) removeRender,
      if (effectiveCanPruneRaw) pruneRawNegative,
      if (hasSavedExport && !kIsWeb) removeExport,
    ];
  }

  /// Output paths for a selected video clip that has a file to save or share.
  static const List<DarkroomExportAction> videoActions = <DarkroomExportAction>[
    saveVideoToLibrary,
    shareVideo,
  ];

  /// Resolves output paths for a selected video clip.
  static List<DarkroomExportAction> videoActionsFor({
    required bool hasSavedExport,
    bool hasLogMaster = false,
  }) =>
      <DarkroomExportAction>[
        ...videoActions,
        if (hasLogMaster && !kIsWeb) exportLogVideo,
        if (hasLogMaster) shareLogVideo,
        if (hasSavedExport && !kIsWeb) removeExport,
      ];

  /// Secondary video menu actions (new version, save copy, original Log master
  /// save/share, remove grade keeping Log, and remove library copy).
  static List<DarkroomExportAction> secondaryVideoActionsFor({
    required bool hasSavedExport,
    bool isDeveloping = false,
    bool isRecorded = false,
    bool hasLogMaster = false,
    bool hasDevelopedPositive = false,
    bool isLogOnly = false,
    bool isStacked = false,
  }) {
    if (isDeveloping) {
      return const <DarkroomExportAction>[];
    }
    final canSaveCopy = isRecorded && !isLogOnly && !kIsWeb;
    final canRemoveRender = isStacked || (hasLogMaster && hasDevelopedPositive);
    return <DarkroomExportAction>[
      if (canSaveCopy) saveCopy,
      if (isRecorded || hasLogMaster) duplicateNewRender,
      if (hasLogMaster && !kIsWeb) exportLogVideo,
      if (hasLogMaster) shareLogVideo,
      if (canRemoveRender) removeRender,
      if (hasSavedExport && !kIsWeb) removeExport,
    ];
  }

  final String label;
  final Key itemKey;
}
