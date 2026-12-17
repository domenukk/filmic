/// User-facing copy dedicated to the Darkroom workspace.
library;

abstract final class FilmicDarkroomStrings {
  static const String rollDamagedTitle = 'Damaged';
  static const String darkroomWorkspaceTitle = 'Darkroom';
  static const String darkroomSelectPhotoPrompt =
      'Select a photo to grade or export';
  static const String darkroomRecipeInputHint = 'Paste preset link or code…';
  static const String darkroomApplyRecipeLabel = 'Apply';
  static const String darkroomSaveRecipeLabel = 'Save Preset';
  static const String darkroomShareRecipeLinkLabel = 'Share Link';
  static const String darkroomCopyRecipeJsonLabel = 'Copy Preset';
  static const String darkroomExportSaveLabel = 'Save to Photos';
  static const String darkroomExportShareLabel = 'Share';
  static const String darkroomExportSaveVideoLabel = 'Save Video';
  static const String darkroomExportShareVideoLabel = 'Share Video';
  static const String darkroomShareRawFailed = 'Could not share this RAW file.';
  static const String darkroomExportedRawPrefix = 'Exported RAW ';
  static const String darkroomExportedCameraRollPrefix = ' & Camera Roll (';
  static const String darkroomExportedCameraRollSuffix = ')';
  static const String darkroomSavedVideoPrefix = 'Saved video ';
  static const String darkroomSavedVideoToInfix = ' to ';
  static const String darkroomMoreShowFullNegativeLabel = 'Show Outside Crop';
  static const String darkroomMoreSaveAsRecipeLabel = 'Save as Preset';
  static const String darkroomMoreCompositeLabel = 'Double Exposure';
  static const String darkroomMorePhotoBorderLabel = 'Frame';
  static const String darkroomMoreSplitCompareLabel = 'Split Compare';
  static const String darkroomExitSplitCompareLabel = 'Exit Split Compare';
  static const String darkroomExitSplitCompareTooltip =
      'Exit A/B Split Compare';
  static const String darkroomDevelopingCancelLabel = 'Cancel';
  static const String darkroomDevelopingCancelTooltip =
      'Cancel developing capture';
  static const String darkroomMoreDuplicateLabel = 'Duplicate';
  static const String darkroomMoreExportRawDngLabel = 'Save RAW File (.dng)';
  static const String darkroomMoreExportLogVideoLabel = 'Save Log Video';
  static const String darkroomMoreTooltip = 'More options';
  static const String darkroomMoreVideoTooltip = 'More options';
  static const String darkroomEditAdaptiveLabel = 'Edit';
  static const String darkroomEditInFilmLabTooltip = 'Edit';
  static const String darkroomBackToCameraTooltip = 'Back to Camera';
  static const String darkroomCanisterAdaptiveLabel = 'Film Roll';
  static const String darkroomCanisterTooltip = 'Film Roll';
  static const String darkroomImportPhotoTooltip = 'Import Photo';
  static const String darkroomInfoAdaptiveLabel = 'Details';
  static const String darkroomInfoTooltip = 'Details';
  static const String darkroomPasteRecipeLabel = 'Paste';
  static const String darkroomCompositeSelectBlendTooltip = 'Select Blend Mode';
  static const String darkroomCompositeClearSelectionTooltip =
      'Clear Selection';
  static const String filmRollDevelopLabel = 'Develop';
  static const String filmRollDevelopFreshLabel = 'Develop Fresh';
  static const String filmRollNoPeekingCardTitle =
      'Rewind and develop roll to view photos';
  static const String darkroomTrashActionLabel = 'Delete';
  static const String darkroomTrashActionTooltip = 'Delete';
  static const String darkroomUndoActionLabel = 'Undo';
  static const String darkroomUndoActionTooltip = 'Undo';
  static const String darkroomTrashBinLabel = 'Recently Deleted';
  static const String darkroomTrashBinCountPrefix = 'Recently Deleted (';
  static const String darkroomTrashBinCountSuffix = ')';
  static const String darkroomTrashDrawerTitle = 'Recently Deleted';
  static const String darkroomTrashDrawerCountOpen = ' (';
  static const String darkroomTrashDrawerCountClose = ')';
  static const String darkroomTrashRestoreLabel = 'Restore';
  static const String darkroomTrashRestoreTooltip = 'Restore item to roll';
  static const String darkroomTrashRestoreAllLabel = 'Restore All';
  static const String darkroomTrashDeleteForeverLabel = 'Delete Forever';
  static const String darkroomTrashDeleteForeverTooltip =
      'Delete permanently from disk';
  static const String darkroomTrashEmptyLabel = 'Empty Trash';
  static const String darkroomTrashEmptyConfirmTitle = 'Empty Trash?';
  static const String darkroomTrashEmptyConfirmBody =
      'Permanently delete all items in Recently Deleted.';
  static const String darkroomTrashCancelLabel = 'Cancel';
  static const String darkroomTrashCloseLabel = 'Close';
  static const String darkroomQuickUndoDismissTooltip = 'Dismiss undo banner';
  static const String darkroomOpenTrashPrefix = 'Recently Deleted (';
  static const String darkroomOpenTrashSuffix = ')';
  static const String darkroomRemoveBundleLabel = 'Remove from Photos';
  static const String darkroomLastExportedPrefix = 'Saved · ';
  static const String darkroomQuickFilterNoGrainSpec = 'grain:strip';
  static const String darkroomQuickFilterNoGrainLabel = 'No Grain';
  static const String darkroomQuickFilterMistSpec = 'mist:0.25';
  static const String darkroomQuickFilterMistLabel = 'Mist';
  static const String darkroomQuickFilterPushSpec = 'push:+1.0';
  static const String darkroomQuickFilterPushLabel = 'Push +1';
  static const String darkroomQuickFilterFrameSpec = 'border:35mm';
  static const String darkroomQuickFilterFrameLabel = 'Frame';
  static const String darkroomFirstFrameBoundaryLabel = 'FIRST FRAME';
  static const String darkroomEndOfRollBoundaryLabel = 'END OF ROLL';
  static const String videoTransportPauseTooltip = 'Pause';
  static const String videoTransportReplayTooltip = 'Replay';
  static const String videoTransportPlayTooltip = 'Play';
  static const String videoTransportMuteTooltip = 'Mute';
  static const String videoTransportUnmuteTooltip = 'Unmute';
  static const String videoRenderingProgressLabel = 'Rendering video';
  static const String darkroomCompositeDevelopFailedPrefix =
      'Composite development failed: ';
  static const String darkroomShareRecipeErrorPrefix =
      'Failed to share preset: ';
  static const String darkroomCopyRecipeJsonErrorPrefix =
      'Failed to copy preset: ';
  static const String darkroomShareAdaptiveLabel = 'Share';
  static const String darkroomSaveAdaptiveLabel = 'Save';
  static const String darkroomSaveChangesTooltip = 'Save Edits to Photos';
  static const String darkroomExportSaveCopyLabel = 'Save Copy';
  static const String darkroomSecondaryExportMenuTooltip =
      'RAW & Export Options';
  static const String frameFieldFilmSimTooltip = 'Imprint Film Simulation';
  static const String frameFieldExifTooltip = 'Imprint Exposure EXIF';
  static const String frameFieldCaptionTooltip = 'Imprint Roll & Date';
  static const String compositeFramesSelectedSuffix = ' frames selected';
  static const String compositeZeroHintLabel = '0 · Pick 2+';
  static const String compositePickMoreHintLabel = 'Pick 1+';
  static const String compositeFramesShortSuffix = 'frames';
  static const String compositeAutoEvShortLabel = 'Auto EV';
  static const String compositeClearShortLabel = 'Clear';
  static const String compositeMergeShortLabel = 'Merge';
  static const String compositeAutoEvSemantics = 'Auto-EV Compensation';
  static const String compositeDevelopSemantics = 'Develop Composite';
  static const String developLogClipTooltip = 'Develop Log Clip';
  static const String filmRollUnloadTooltip = 'Unload Film Roll';
  static const String filmRollUnloadShortLabel = 'Unload';
  static const String filmRollBlindShortLabel = 'Blind';
  static const String filmRollRewindShortLabel = 'Rewind';
  static const String filmRollFreshShortLabel = 'Fresh';
  static const String filmRoll24ShortLabel = '24';
  static const String filmRoll36ShortLabel = '36';
  static const String rawInspectorCameraLabel = 'Camera';
  static const String darkroomCloseDrawerLabel = 'Close';
  static const String darkroomInfoDrawerHeaderTitle = 'Details';
  static const String rawInspectorResolutionLabel = 'Resolution';
  static const String rawInspectorTimingLabel = 'Timing';
  static const String rawInspectorPipelineLabel = 'Pipeline';
  static const String rawInspectorDroppedLabel = 'Dropped';
  static const String videoPipeline10BitLogPrefix = '10-bit Log';
  static const String videoPipeline8BitSdrLabel = '8-bit SDR';
  static const String videoFpsUnitSuffix = ' fps';
  static const String megapixelUnitSuffix = 'MP';
  static const String undoLabelPrunedRawPrefix = 'Deleted RAW · ';
  static const String filmRollNumberPrefix = 'ROLL #';
  static const String filmRollRemainingPrefix = 'REM ';
  static const String darkroomMoreExtractVideoStillLabel =
      'Save Frame as Photo';
  static const String darkroomStackVersionsLabel = 'Versions';
  static const String darkroomStackCountSeparator = '/';
  static const String darkroomStackAddRenderTooltip = 'New Version';
  static const String darkroomStackRawVariantLabel = 'RAW';
  static const String darkroomStackLogVariantLabel = 'Log';
  static const String darkroomStackCopySuffix = 'Copy';
  static const String darkroomStackTrimCue = 'Trim';
  static const String darkroomStackPanCue = 'Pan';
  static const String darkroomStackKeyframesCue = 'Keyframes';
  static const String darkroomStackLutCue = 'LUT';
  static const String darkroomStackFramedCue = 'Framed';
  static const String darkroomStackFullFrameCue = 'Full Frame';
  static const String darkroomStackEditedCue = 'Edited';
  static const String darkroomRawOnlyDevelopTooltip = 'Develop RAW Photo';
  static const String darkroomDevelopingStatusLabel = 'Developing…';
  static const String darkroomExportDuplicateRenderLabel = 'Duplicate';
  static const String darkroomExportDeleteThisRenderLabel =
      'Delete This Version';
  static const String darkroomWebDownloadLabel = 'Download';
  static const String darkroomWebDownloadTooltip = 'Download Photo';
  static const String darkroomWebDownloadChangesTooltip =
      'Download Edited Photo';
  static const String darkroomWebDownloadVideoTooltip = 'Download Video';
  static const String darkroomMoreDownloadAllLabel = 'Download All';
  static const String darkroomMoreCopyLookLabel = 'Copy Edits';
  static const String darkroomMorePasteLookLabel = 'Paste Edits';
  static const String darkroomBatchPasteLookLabel = 'Paste Edits';
  static const String darkroomExportSaveRawDngLabel = 'Save RAW File (.dng)';
  static const String darkroomExportShareRawDngLabel = 'Share RAW File (.dng)';
  static const String darkroomExportSaveLogVideoLabel = 'Save Log Video (.mp4)';
  static const String darkroomExportShareLogVideoLabel =
      'Share Log Video (.mp4)';
  static const String darkroomExportSaveVideoCopyLabel = 'Save Video Copy';
  static const String darkroomExportNewVideoVersionLabel = 'Duplicate Video';
  static const String darkroomLogOnlyDevelopTooltip = 'Grade Log Video';
  static const String darkroomShareLogFailed =
      'Original 10-bit Log file is unavailable';
  static const String darkroomSavedLogVideoPrefix = 'Saved original Log ';
  static const String darkroomSourceMasterHeader = 'Original File';
  static const String darkroomRawMasterPreservedLabel = '16-Bit RAW (.dng)';
  static const String darkroomLogMasterSuffix = ' Log (.mp4)';
  static const String darkroomSaveOriginalShortLabel = 'Save DNG';
  static const String darkroomSaveOriginalVideoShortLabel = 'Save Log';
  static const String darkroomShareOriginalShortLabel = 'Share';
  static const String darkroomDeleteRawShortLabel = 'Delete DNG';
  static const String darkroomRemoveLibraryCopyShortLabel =
      'Remove from Photos';
  static const String darkroomNewCopyShortLabel = 'Duplicate';
  static const String darkroomStackChipDeleteLabel = 'Delete Version';
  static const String darkroomStackChipActionsHint = 'Hold for options';
  static const List<String> shortMonthNames = <String>[
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'May',
    'Jun',
    'Jul',
    'Aug',
    'Sep',
    'Oct',
    'Nov',
    'Dec',
  ];
}
