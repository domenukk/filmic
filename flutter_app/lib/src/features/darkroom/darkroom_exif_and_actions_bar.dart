part of 'darkroom_action_pill.dart';

/// Action-pill builders and photo/video/empty-roll action row layouts for
/// [DarkroomExifAndActionsBar].
extension _DarkroomExifAndActionsBarRowsX on DarkroomExifAndActionsBar {
  static const double _cropVisibilityEpsilon = 1.01;

  static bool _photoHasActiveCrop(CapturedFrameRecord photo) {
    if (photo.showFullNegative) {
      return true;
    }
    if (photo.cropFactor > _cropVisibilityEpsilon) {
      return true;
    }
    return photo.recipeSnapshot.typedFramingMask != FramingAspectRatio.openGate;
  }

  Widget _buildQuickUndoPill(double minTouchWidth) {
    return DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.darkroomUndoActionButton,
      label: '',
      adaptiveLabel: FilmicDarkroomStrings.darkroomUndoActionLabel,
      tooltip: FilmicDarkroomStrings.darkroomUndoActionTooltip,
      minTouchWidth: minTouchWidth,
      isActive: false,
      iconWidget: const HistoryArrowVectorIcon(
        isUndo: true,
        size: LayoutConstants.toolbarIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: onQuickUndo,
    );
  }

  Widget _buildShareSelectedPill({
    required bool isVideo,
    required double minTouchWidth,
  }) {
    return DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.darkroomShareButton,
      label: '',
      adaptiveLabel: FilmicDarkroomStrings.darkroomShareAdaptiveLabel,
      tooltip: isVideo
          ? FilmicDarkroomStrings.darkroomExportShareVideoLabel
          : FilmicDarkroomStrings.darkroomExportShareLabel,
      minTouchWidth: minTouchWidth,
      isActive: false,
      iconWidget: const ShareVectorIcon(
        size: LayoutConstants.toolbarIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: onShareSelected,
    );
  }

  Widget? _buildSaveSelectedPillIfNeeded({
    required bool needsLibrarySave,
    required bool hasUnsavedEdits,
    required bool isVideo,
    required double minTouchWidth,
  }) {
    if (kIsWeb) {
      return DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.darkroomSaveToLibraryButton,
        label: '',
        adaptiveLabel: FilmicDarkroomStrings.darkroomWebDownloadLabel,
        tooltip: hasUnsavedEdits
            ? FilmicDarkroomStrings.darkroomWebDownloadChangesTooltip
            : (isVideo
                  ? FilmicDarkroomStrings.darkroomWebDownloadVideoTooltip
                  : FilmicDarkroomStrings.darkroomWebDownloadTooltip),
        minTouchWidth: minTouchWidth,
        isActive: false,
        iconWidget: const SaveToLibraryVectorIcon(
          size: LayoutConstants.toolbarIconSize,
          isActive: false,
          color: FilmicColors.seleniumSecondary,
        ),
        onTap: onSaveSelected,
      );
    }
    if (!needsLibrarySave && !hasUnsavedEdits) {
      return null;
    }
    return DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.darkroomSaveToLibraryButton,
      label: '',
      adaptiveLabel: FilmicDarkroomStrings.darkroomSaveAdaptiveLabel,
      tooltip: hasUnsavedEdits
          ? FilmicDarkroomStrings.darkroomSaveChangesTooltip
          : (isVideo
                ? FilmicDarkroomStrings.darkroomExportSaveVideoLabel
                : FilmicDarkroomStrings.darkroomExportSaveLabel),
      minTouchWidth: minTouchWidth,
      isActive: false,
      iconWidget: const SaveToLibraryVectorIcon(
        size: LayoutConstants.toolbarIconSize,
        isActive: false,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: onSaveSelected,
    );
  }

  Widget _buildTrashSelectedPill(double minTouchWidth) {
    return DarkroomActionPill(
      buttonKey: FilmicDarkroomKeys.darkroomTrashSelectedButton,
      label: '',
      adaptiveLabel: FilmicDarkroomStrings.darkroomTrashActionLabel,
      tooltip: FilmicDarkroomStrings.darkroomTrashActionTooltip,
      minTouchWidth: minTouchWidth,
      isActive: false,
      iconWidget: const TrashCanVectorIcon(
        size: LayoutConstants.toolbarIconSize,
        color: FilmicColors.seleniumSecondary,
      ),
      onTap: onTrashSelected,
    );
  }

  Widget _buildEmptyRollActionsRow({
    required double minTouchWidth,
    required double pillGap,
  }) {
    final activeToggles = <DarkroomMoreAction>{
      if (showTrashBin) DarkroomMoreAction.trashBin,
    };
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildTopActionsRow(
          null,
          minTouchWidth: minTouchWidth,
          pillGap: pillGap,
        ),
        if (_showBarQuickUndo) ...<Widget>[
          if (pillGap > 0.0) SizedBox(width: pillGap),
          _buildQuickUndoPill(minTouchWidth),
        ],
        if (pillGap > 0.0) SizedBox(width: pillGap),
        DarkroomMoreMenuButton(
          actions: const <DarkroomMoreAction>[
            DarkroomMoreAction.importPhoto,
            DarkroomMoreAction.trashBin,
          ],
          activeActions: activeToggles,
          showTrashBin: showTrashBin,
          trashedCount: studioState.trashedCount,
          minTouchWidth: minTouchWidth,
          onToggleTrashBin: onToggleTrashBin,
          onSelect: onSelectMoreAction,
          onMenuOpenChanged: onMenuOpenChanged,
        ),
      ],
    );
  }

  Widget _buildVideoActionRows(
    VideoRollItem clip, {
    required double minTouchWidth,
    required double pillGap,
  }) {
    final showDevelopLogButton = clip.isLogOnly;
    final canDuplicateVideo =
        !clip.isDeveloping &&
        (clip.fileStatus == VideoClipFileStatus.recorded || clip.hasLogMaster);
    final savePill = (clip.sharePaths.isNotEmpty && !clip.isLogOnly)
        ? _buildSaveSelectedPillIfNeeded(
            needsLibrarySave: clip.needsLibrarySave,
            hasUnsavedEdits: clip.hasUnsavedEdits,
            isVideo: true,
            minTouchWidth: minTouchWidth,
          )
        : null;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildTopActionsRow(
          clip,
          minTouchWidth: minTouchWidth,
          pillGap: pillGap,
        ),
        if (_showBarQuickUndo) ...<Widget>[
          if (pillGap > 0.0) SizedBox(width: pillGap),
          _buildQuickUndoPill(minTouchWidth),
        ],
        if (showDevelopLogButton) ...<Widget>[
          if (pillGap > 0.0) SizedBox(width: pillGap),
          DarkroomActionPill(
            buttonKey: FilmicDarkroomKeys.darkroomDevelopLogClipButton,
            label: '',
            tooltip: FilmicDarkroomStrings.developLogClipTooltip,
            minTouchWidth: minTouchWidth,
            isActive: false,
            iconWidget: const RedevelopSparkVectorIcon(
              size: LayoutConstants.toolbarIconSize,
              isActive: false,
              color: FilmicColors.seleniumSecondary,
            ),
            onTap: () => unawaited(
              controller.developSelectedLogVideoClip(clipId: clip.id),
            ),
          ),
        ],
        if (pillGap > 0.0) SizedBox(width: pillGap),
        DarkroomActionPill(
          buttonKey: FilmicDarkroomKeys.darkroomOpenInFilmLabButton,
          label: '',
          adaptiveLabel: FilmicDarkroomStrings.darkroomEditAdaptiveLabel,
          tooltip: FilmicDarkroomStrings.darkroomEditInFilmLabTooltip,
          minTouchWidth: minTouchWidth,
          isActive: false,
          iconWidget: const FilmLabVectorIcon(
            size: LayoutConstants.toolbarIconSize,
            color: FilmicColors.seleniumSecondary,
            accentColor: FilmicColors.silverHalidePrimary,
          ),
          onTap: controller.openSelectedPhotoInFilmLab,
        ),
        if (clip.sharePaths.isNotEmpty && !clip.isLogOnly) ...<Widget>[
          if (pillGap > 0.0) SizedBox(width: pillGap),
          _buildShareSelectedPill(isVideo: true, minTouchWidth: minTouchWidth),
          if (savePill != null) ...<Widget>[
            if (pillGap > 0.0) SizedBox(width: pillGap),
            savePill,
          ],
        ],
        if (pillGap > 0.0) SizedBox(width: pillGap),
        _buildTrashSelectedPill(minTouchWidth),
        if (pillGap > 0.0) SizedBox(width: pillGap),
        DarkroomMoreMenuButton(
          isVideo: true,
          actions: DarkroomMoreAction.videoActionsFor(
            canDuplicate: canDuplicateVideo,
            canSplitCompare: clip.is10BitLog && !clip.isDeveloping,
            canSaveAsRecipe: !clip.isDeveloping && !clip.isLogOnly,
            hasLogMaster: clip.hasLogMaster && !clip.isDeveloping,
          ),
          canDuplicate: canDuplicateVideo,
          canSplitCompare: clip.is10BitLog && !clip.isDeveloping,
          canSaveAsRecipe: !clip.isDeveloping && !clip.isLogOnly,
          canExportOriginal: clip.hasLogMaster && !clip.isDeveloping,
          hasCopiedLook: studioState.copiedDarkroomLook != null,
          copiedLookLabel: studioState.copiedDarkroomLook?.label,
          stackRenderCount: clip.renderCount,
          activeActions: <DarkroomMoreAction>{
            if (clip.is10BitLog && studioState.splitCompareEnabled)
              DarkroomMoreAction.splitCompare,
            if (showTrashBin) DarkroomMoreAction.trashBin,
          },
          showTrashBin: showTrashBin,
          trashedCount: studioState.trashedCount,
          minTouchWidth: minTouchWidth,
          onToggleTrashBin: onToggleTrashBin,
          onSelect: onSelectMoreAction,
          onMenuOpenChanged: onMenuOpenChanged,
        ),
      ],
    );
  }

  Widget _buildTopActionsRow(
    RollItem? activeSelection, {
    required double minTouchWidth,
    required double pillGap,
  }) {
    final rollLoaded = studioState.filmRollSession.isLoaded;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        if (rollLoaded) ...<Widget>[
          DarkroomActionPill(
            buttonKey: FilmicDarkroomKeys.darkroomToggleRollControlsButton,
            label: '',
            adaptiveLabel: FilmicDarkroomStrings.darkroomCanisterAdaptiveLabel,
            tooltip: FilmicDarkroomStrings.darkroomCanisterTooltip,
            minTouchWidth: minTouchWidth,
            isActive: showRollControls,
            iconWidget: FilmRollCanisterVectorIcon(
              size: LayoutConstants.toolbarIconSize,
              isActive: showRollControls,
              color: showRollControls
                  ? FilmicColors.silverHalidePrimary
                  : FilmicColors.seleniumSecondary,
            ),
            onTap: onToggleRollControls,
          ),
          if (pillGap > 0.0) SizedBox(width: pillGap),
        ],
        ...switch (activeSelection) {
          PhotoRollItem() ||
          VideoRollItem() => _buildSelectionInfoAction(minTouchWidth),
          null => const <Widget>[],
        },
      ],
    );
  }

  List<Widget> _buildSelectionInfoAction(double minTouchWidth) {
    return <Widget>[
      DarkroomActionPill(
        buttonKey: FilmicDarkroomKeys.darkroomToggleInfoButton,
        label: '',
        adaptiveLabel: FilmicDarkroomStrings.darkroomInfoAdaptiveLabel,
        tooltip: FilmicDarkroomStrings.darkroomInfoTooltip,
        minTouchWidth: minTouchWidth,
        isActive: showInfoSheet,
        iconWidget: ExifInfoVectorIcon(
          size: LayoutConstants.toolbarIconSize,
          isActive: showInfoSheet,
          color: showInfoSheet
              ? FilmicColors.silverHalidePrimary
              : FilmicColors.seleniumSecondary,
        ),
        onTap: onToggleInfoSheet,
      ),
    ];
  }

  Widget _buildPhotoActionRows(
    PhotoRollItem photoItem, {
    required double minTouchWidth,
    required double pillGap,
  }) {
    final targetPhoto = photoItem.photo;
    final hasRawNegative = photoItem.hasSharedNegative;
    final isReady = !targetPhoto.isDeveloping && !targetPhoto.isRawOnly;
    final savePill = isReady
        ? _buildSaveSelectedPillIfNeeded(
            needsLibrarySave: targetPhoto.needsLibrarySave,
            hasUnsavedEdits: targetPhoto.hasUnsavedEdits,
            isVideo: false,
            minTouchWidth: minTouchWidth,
          )
        : null;
    final canShowOutsideCrop =
        hasRawNegative &&
        !targetPhoto.isDeveloping &&
        _photoHasActiveCrop(targetPhoto);
    final activeToggles = <DarkroomMoreAction>{
      if (showFrameBar || studioState.photoFrameConfig.isEnabled)
        DarkroomMoreAction.photoBorder,
      if (isReady && studioState.splitCompareEnabled)
        DarkroomMoreAction.splitCompare,
      if (canShowOutsideCrop && targetPhoto.showFullNegative)
        DarkroomMoreAction.fullNegative,
      if (compositeModeActive) DarkroomMoreAction.composite,
      if (showTrashBin) DarkroomMoreAction.trashBin,
    };
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _buildTopActionsRow(
          photoItem,
          minTouchWidth: minTouchWidth,
          pillGap: pillGap,
        ),
        if (_showBarQuickUndo) ...<Widget>[
          if (pillGap > 0.0) SizedBox(width: pillGap),
          _buildQuickUndoPill(minTouchWidth),
        ],
        if (!targetPhoto.isDeveloping) ...<Widget>[
          if (pillGap > 0.0) SizedBox(width: pillGap),
          DarkroomActionPill(
            buttonKey: FilmicDarkroomKeys.darkroomOpenInFilmLabButton,
            label: '',
            adaptiveLabel: FilmicDarkroomStrings.darkroomEditAdaptiveLabel,
            tooltip: FilmicDarkroomStrings.darkroomEditInFilmLabTooltip,
            minTouchWidth: minTouchWidth,
            isActive: false,
            iconWidget: const FilmLabVectorIcon(
              size: LayoutConstants.toolbarIconSize,
              color: FilmicColors.seleniumSecondary,
              accentColor: FilmicColors.silverHalidePrimary,
            ),
            onTap: controller.openSelectedPhotoInFilmLab,
          ),
          if (!targetPhoto.isRawOnly) ...<Widget>[
            if (pillGap > 0.0) SizedBox(width: pillGap),
            _buildShareSelectedPill(
              isVideo: false,
              minTouchWidth: minTouchWidth,
            ),
            if (savePill != null) ...<Widget>[
              if (pillGap > 0.0) SizedBox(width: pillGap),
              savePill,
            ],
          ],
        ],
        if (pillGap > 0.0) SizedBox(width: pillGap),
        _buildTrashSelectedPill(minTouchWidth),
        if (pillGap > 0.0) SizedBox(width: pillGap),
        DarkroomMoreMenuButton(
          activeActions: activeToggles,
          canDuplicate: isReady,
          canShowPhotoBorder: isReady,
          canSplitCompare: isReady,
          canComposite:
              isReady &&
              (compositeModeActive ||
                  studioState.capturedRoll.length >=
                      LayoutConstants.minCompositeFrames),
          canShowFullNegative: canShowOutsideCrop,
          canExportOriginal: hasRawNegative && !targetPhoto.isDeveloping,
          canSaveAsRecipe: isReady,
          hasCopiedLook: studioState.copiedDarkroomLook != null,
          copiedLookLabel: studioState.copiedDarkroomLook?.label,
          stackRenderCount: photoItem.renderCount,
          showTrashBin: showTrashBin,
          trashedCount: studioState.trashedCount,
          minTouchWidth: minTouchWidth,
          onToggleTrashBin: onToggleTrashBin,
          onSelect: onSelectMoreAction,
          onMenuOpenChanged: onMenuOpenChanged,
        ),
      ],
    );
  }
}
