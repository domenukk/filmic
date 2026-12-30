part of 'diagnostics_workspace.dart';

/// Borderless settings row, storage, and monitoring builders for
/// [_DiagnosticsWorkspaceState].
extension _DiagnosticsWorkspaceSectionsX on _DiagnosticsWorkspaceState {
  Widget _buildStorageSection(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final breakdown = studioState.storageBreakdown;
    final prunableCount = studioState.prunableRawCount;
    final prunableBytes = studioState.prunableRawBytes;
    final hasTempCache = breakdown.tempAndCacheBytes > 0;
    final rawByteSuffix = prunableBytes > 0
        ? '${StringConstants.readoutSeparator}${FmcByteFormat.formatBytes(prunableBytes)}'
        : '';

    return Column(
      key: FilmicSettingsKeys.settingsStorageSection,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const DiagnosticsSectionLabel(
          title: StringConstants.settingsStorageSection,
        ),
        DiagnosticsSummaryRow(
          key: FilmicSettingsKeys.settingsStorageTotalRow,
          label: StringConstants.settingsStorageTotalLabel,
          value: FmcByteFormat.formatBytes(breakdown.totalBytes),
          valueColor: FilmicColors.silverHalidePrimary,
        ),
        if (studioState.canUseRawCaptureModes ||
            breakdown.rawNegativesBytes > 0 ||
            prunableCount > 0)
          DiagnosticsSummaryRow(
            key: FilmicSettingsKeys.settingsStorageRawNegativesRow,
            label: StringConstants.settingsStorageRawNegativesLabel,
            value: FmcByteFormat.formatBytes(breakdown.rawNegativesBytes),
          ),
        DiagnosticsSummaryRow(
          key: FilmicSettingsKeys.settingsStorageDevelopedRollRow,
          label: StringConstants.settingsStorageDevelopedRollLabel,
          value: FmcByteFormat.formatBytes(breakdown.developedPhotosBytes),
        ),
        DiagnosticsSummaryRow(
          key: FilmicSettingsKeys.settingsStorageVideoClipsRow,
          label: StringConstants.settingsStorageVideoClipsLabel,
          value: FmcByteFormat.formatBytes(breakdown.videoClipsBytes),
        ),
        if (hasTempCache)
          DiagnosticsSummaryRow(
            key: FilmicSettingsKeys.settingsStorageTempCacheRow,
            label: StringConstants.settingsStorageTempCacheLabel,
            value: FmcByteFormat.formatBytes(breakdown.tempAndCacheBytes),
          ),
        if (prunableCount > 0 || hasTempCache)
          DiagnosticsSettingsPillRow(
            key: FilmicSettingsKeys.settingsRawStorageRow,
            label: StringConstants.settingsStorageActionsLabel,
            children: <Widget>[
              if (prunableCount > 0)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.settingsPruneAllRawsButton,
                  label:
                      '${StringConstants.settingsPruneRawsShortLabel} ($prunableCount$rawByteSuffix)',
                  isSelected: false,
                  leadingIcon: const RawNegativePruneVectorIcon(
                    size: LayoutConstants.space12,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  onTap: () => unawaited(controller.pruneAllRollRawNegatives()),
                ),
              if (hasTempCache)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.settingsClearTempCacheButton,
                  label:
                      '${StringConstants.settingsClearTempCacheLabel} (${FmcByteFormat.formatBytes(breakdown.tempAndCacheBytes)})',
                  isSelected: false,
                  leadingIcon: const ReclaimStorageSparkVectorIcon(
                    size: LayoutConstants.space12,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  onTap: () =>
                      unawaited(controller.clearTemporaryAndExportCaches()),
                ),
            ],
          ),
      ],
    );
  }

  Widget _buildShareMetadataPolicyRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final activePolicy = studioState.proStudioPrefs.shareMetadataPolicy;
    return DiagnosticsSettingsPillRow(
      key: FilmicSettingsKeys.settingsShareMetadataPolicyRow,
      label: StringConstants.settingsShareMetadataPolicyLabel,
      children: <Widget>[
        for (final policy in ShareMetadataPolicy.values)
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.settingsShareMetadataPolicy(
              policy.name,
            ),
            label: policy.label,
            isSelected: activePolicy == policy,
            isOffOption: policy == ShareMetadataPolicy.keepAll,
            onTap: () => controller.setShareMetadataPolicy(policy),
          ),
      ],
    );
  }

  Widget _buildHapticsRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final enabled = studioState.proStudioPrefs.hapticsEnabled;
    return DiagnosticsSettingsPillRow(
      key: FilmicSettingsKeys.settingsHapticsRow,
      label: StringConstants.settingsHapticsLabel,
      children: <Widget>[
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsHapticsOff,
          label: StringConstants.settingToastOff,
          isSelected: !enabled,
          isOffOption: true,
          onTap: () => controller.setHapticsEnabled(false),
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsHapticsOn,
          label: StringConstants.settingToastOn,
          isSelected: enabled,
          onTap: () => controller.setHapticsEnabled(true),
        ),
      ],
    );
  }

  Widget _buildWebAutoDownloadRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return DiagnosticsSettingsPillRow(
      key: FilmicSettingsKeys.settingsWebAutoDownloadToggle,
      label: StringConstants.settingsWebAutoDownloadLabel,
      children: <Widget>[
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsWebAutoDownloadOff,
          label: StringConstants.settingsGpsOffLabel,
          isSelected: !studioState.webAutoDownloadCaptures,
          isOffOption: true,
          onTap: () => controller.setWebAutoDownloadCaptures(false),
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsWebAutoDownloadOn,
          label: StringConstants.settingsGpsOnLabel,
          isSelected: studioState.webAutoDownloadCaptures,
          onTap: () => controller.setWebAutoDownloadCaptures(true),
        ),
      ],
    );
  }

  Widget _buildPhotoDeliveryFormatRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return DiagnosticsSettingsPillRow(
      key: FilmicSettingsKeys.settingsPhotoDeliveryFormatRow,
      label: StringConstants.settingsPhotoDeliveryFormatLabel,
      infoSpec: DiagnosticsSettingsInfoSpecs.photoFormat,
      infoButtonKey: FilmicSettingsKeys.settingsInfoPhotoFormat,
      children: <Widget>[
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.photoDeliveryFormatJpeg,
          label: StringConstants.photoFormatJpegLabel,
          isSelected: studioState.photoFileFormat == PhotoFileFormat.jpeg,
          onTap: () => controller.setPhotoFileFormat(PhotoFileFormat.jpeg),
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.photoDeliveryFormatWebp,
          label: StringConstants.photoFormatWebpLabel,
          isSelected: studioState.photoFileFormat == PhotoFileFormat.webp,
          onTap: () => controller.setPhotoFileFormat(PhotoFileFormat.webp),
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.photoDeliveryFormatJxl,
          label: StringConstants.photoFormatJxlLabel,
          isSelected: studioState.photoFileFormat == PhotoFileFormat.jxl,
          onTap: () => controller.setPhotoFileFormat(PhotoFileFormat.jxl),
        ),
      ],
    );
  }

  Widget _buildPhotoQualityRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final activeTier = PhotoQualityTier.fromQuality(
      studioState.photoCompressionQuality,
    );
    return DiagnosticsSettingsPillRow(
      key: FilmicSettingsKeys.settingsPhotoQualityRow,
      label: StringConstants.settingsPhotoQualityLabel,
      infoSpec: DiagnosticsSettingsInfoSpecs.photoQuality,
      infoButtonKey: FilmicSettingsKeys.settingsInfoPhotoQuality,
      children: <Widget>[
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.photoQualityBalanced88,
          label: PhotoQualityTier.balanced88.label,
          isSelected: activeTier == PhotoQualityTier.balanced88,
          onTap: () => controller.setPhotoCompressionQuality(
            PhotoQualityTier.balanced88.quality,
          ),
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.photoQualityArchival95,
          label: PhotoQualityTier.archival95.label,
          isSelected: activeTier == PhotoQualityTier.archival95,
          onTap: () => controller.setPhotoCompressionQuality(
            PhotoQualityTier.archival95.quality,
          ),
        ),
        if (activeTier == PhotoQualityTier.compact80)
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.photoQualityCompact80,
            label: PhotoQualityTier.compact80.label,
            isSelected: true,
            onTap: () => controller.setPhotoCompressionQuality(
              PhotoQualityTier.compact80.quality,
            ),
          ),
      ],
    );
  }

  List<Widget> _buildSaveRawDngRows(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return <Widget>[
      DiagnosticsSettingsPillRow(
        key: FilmicSettingsKeys.settingsSaveRawDngToLibraryToggle,
        label: StringConstants.settingsSaveRawDngLabel,
        infoSpec: DiagnosticsSettingsInfoSpecs.saveRawToPhotos,
        infoButtonKey: FilmicSettingsKeys.settingsInfoSaveRaw,
        children: <Widget>[
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.settingsSaveRawDngToLibraryOff,
            label: StringConstants.settingsGpsOffLabel,
            isSelected: !studioState.saveRawDngToLibrary,
            isOffOption: true,
            onTap: () => controller.setSaveRawDngToLibrary(false),
          ),
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.settingsSaveRawDngToLibraryOn,
            label: StringConstants.settingsGpsOnLabel,
            isSelected: studioState.saveRawDngToLibrary,
            onTap: () => controller.setSaveRawDngToLibrary(true),
          ),
        ],
      ),
    ];
  }

  Widget _buildOutputResolutionRow(
    List<OutputResolution> resolutions,
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final maxSensorMp = _liveMaxSensorMegapixels(studioState);
    final supportsMaxSensor =
        maxSensorMp != null &&
        maxSensorMp >= DiagnosticsWorkspace._minDisplayableSensorMp;
    final maxSelected =
        supportsMaxSensor && studioState.maxResolutionCaptureEnabled;
    return DiagnosticsSettingsPillRow(
      label: StringConstants.settingsOutputResolutionLabel,
      children: <Widget>[
        if (supportsMaxSensor)
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.outputResolutionMaxSensor,
            label: 'Max (${_formatMegapixels(maxSensorMp)})',
            isSelected: maxSelected,
            onTap: () => controller.setMaxResolutionCaptureEnabled(true),
          ),
        for (final res in resolutions)
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.outputResolution(res.name),
            label: _resolutionPillLabel(res, studioState),
            isSelected: !maxSelected && studioState.outputResolution == res,
            onTap: () => controller.setOutputResolution(res),
          ),
      ],
    );
  }

  Widget _buildGridLeadingIcon({
    required ViewfinderGridMode grid,
    required bool isSelected,
  }) {
    final color = isSelected
        ? FilmicColors.silverHalidePrimary
        : FilmicColors.seleniumSecondary;
    if (grid == ViewfinderGridMode.none) {
      return PhotoFramePresetVectorIcon(
        preset: PhotoFramePreset.off,
        size: LayoutConstants.space12,
        isActive: isSelected,
        color: color,
      );
    }
    return ViewfinderGridModeVectorIcon(
      mode: grid,
      size: LayoutConstants.space12,
      color: color,
    );
  }

  Widget _buildFramingGridRow(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required bool showTabletShutter,
  }) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        DiagnosticsSettingsPillRow(
          label: StringConstants.settingsFramingGridLabel,
          children: <Widget>[
            for (final grid in DiagnosticsWorkspace._orderedGridModes)
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.settingsGridMode(grid.name),
                label: grid == ViewfinderGridMode.none
                    ? StringConstants.settingToastOff
                    : grid.label,
                isSelected: studioState.gridMode == grid,
                isOffOption: grid == ViewfinderGridMode.none,
                leadingIcon: _buildGridLeadingIcon(
                  grid: grid,
                  isSelected: studioState.gridMode == grid,
                ),
                onTap: () => controller.selectGridMode(grid),
              ),
          ],
        ),
        DiagnosticsViewfinderAssistRows(
          studioState: studioState,
          controller: controller,
        ),
        if (showTabletShutter)
          DiagnosticsSettingsPillRow(
            label: StringConstants.settingsTabletShutterLabel,
            children: <Widget>[
              for (final placement in TabletShutterPlacement.values)
                SettingsChoiceButton(
                  pillKey: FilmicSettingsKeys.tabletShutterPlacement(
                    placement.name,
                  ),
                  label: placement.code,
                  isSelected: studioState.tabletShutterPlacement == placement,
                  onTap: () => controller.setTabletShutterPlacement(placement),
                ),
            ],
          ),
      ],
    );
  }

  static bool _canShowGpsTagging(FilmicStudioState studioState) {
    if (!studioState.isLiveCapabilityGatedCamera) {
      return true;
    }
    if (!kIsWeb &&
        (defaultTargetPlatform == TargetPlatform.android ||
            defaultTargetPlatform == TargetPlatform.iOS ||
            defaultTargetPlatform == TargetPlatform.macOS)) {
      return true;
    }
    return kIsWeb && studioState.gpsFixStatus != GpsFixStatus.unavailable;
  }

  List<Widget> _buildTrackingAndGpsRows(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final showAfTracking = studioState.canTapToFocus;
    final showAutoMacro = studioState.canUseAutoMacroHandoff;
    final caps = studioState.hardwareCapabilities;
    final hasAfAssist =
        !studioState.isLiveCapabilityGatedCamera || caps.supportsTorch;
    final showGps = _canShowGpsTagging(studioState);
    final showLog = studioState.canEnableLogRecording;
    return <Widget>[
      if (showAfTracking) _buildAfTrackingRow(studioState, controller),
      if (showAutoMacro) _buildAutoMacroRow(studioState, controller),
      if (hasAfAssist)
        DiagnosticsFlashAndAfAssistRows(
          studioState: studioState,
          controller: controller,
        ),
      if (showGps) ..._buildGpsRows(studioState, controller),
      if (showLog) _buildLogRecordingRow(studioState, controller),
    ];
  }

  Widget _buildAfTrackingRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final caps = studioState.hardwareCapabilities;
    final isLive =
        studioState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        caps.hasCameraHardware;
    final availableTrackingModes = <AfTrackingMode>[
      for (final mode in AfTrackingMode.values)
        if (!isLive ||
            !mode.includesFaces ||
            caps.supportsFaceDetection ||
            studioState.focusExposureHud.afTrackingMode == mode)
          mode,
    ];
    return DiagnosticsSettingsPillRow(
      label: StringConstants.settingsAfTrackingLabel,
      children: <Widget>[
        for (final mode in availableTrackingModes)
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.afTrackingMode(mode.name),
            label: mode.settingsPillLabel,
            isSelected: studioState.focusExposureHud.afTrackingMode == mode,
            isOffOption: mode == AfTrackingMode.off,
            leadingIcon: AfTrackingModeVectorIcon(
              mode: mode,
              size: LayoutConstants.space12,
              color: studioState.focusExposureHud.afTrackingMode == mode
                  ? FilmicColors.silverHalidePrimary
                  : FilmicColors.seleniumSecondary,
            ),
            onTap: () => controller.setAfTrackingMode(mode),
          ),
      ],
    );
  }

  Widget _buildAutoMacroRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return DiagnosticsSettingsPillRow(
      key: FilmicSettingsKeys.settingsAutoMacroToggle,
      label: StringConstants.settingsAutoMacroLabel,
      children: <Widget>[
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsAutoMacroOff,
          label: StringConstants.settingsGpsOffLabel,
          isSelected: !studioState.autoMacroEnabled,
          isOffOption: true,
          onTap: () => controller.setAutoMacroEnabled(false),
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsAutoMacroOn,
          label: StringConstants.settingsGpsOnLabel,
          isSelected: studioState.autoMacroEnabled,
          onTap: () => controller.setAutoMacroEnabled(true),
        ),
      ],
    );
  }

  List<Widget> _buildGpsRows(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return <Widget>[
      DiagnosticsSettingsPillRow(
        label: StringConstants.settingsGpsTaggingLabel,
        children: <Widget>[
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.gpsTaggingOff,
            label: StringConstants.settingsGpsOffLabel,
            isSelected: studioState.gpsTaggingMode == GpsTaggingMode.off,
            isOffOption: true,
            onTap: () => controller.setGpsTaggingMode(GpsTaggingMode.off),
          ),
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.gpsTaggingOn,
            label: StringConstants.settingsGpsOnLabel,
            isSelected: studioState.gpsTaggingMode == GpsTaggingMode.on,
            onTap: () => controller.setGpsTaggingMode(GpsTaggingMode.on),
          ),
        ],
      ),
      if (studioState.gpsTaggingMode == GpsTaggingMode.on) ...<Widget>[
        DiagnosticsSummaryRow(
          label: StringConstants.settingsGpsStatusLabel,
          value: studioState.lastGpsCoordinates != null
              ? formatGpsDms(studioState.lastGpsCoordinates!)
              : studioState.gpsFixStatus.label,
          valueColor: studioState.gpsFixStatus == GpsFixStatus.locked
              ? FilmicColors.rangefinderGreenOk
              : (studioState.gpsFixStatus == GpsFixStatus.denied
                    ? FilmicColors.safelightRedAccent
                    : FilmicColors.seleniumSecondary),
        ),
        if (studioState.gpsFixStatus == GpsFixStatus.denied &&
            SystemSettingsLauncher.canOpenLocationPermissionSettings)
          Padding(
            padding: const EdgeInsets.fromLTRB(
              LayoutConstants.space12,
              0.0,
              LayoutConstants.space12,
              LayoutConstants.space8,
            ),
            child: Align(
              alignment: Alignment.centerRight,
              child: SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.gpsOpenSystemSettingsButton,
                label: StringConstants.plateOpenSettingsLabel,
                isSelected: true,
                onTap: () => unawaited(
                  SystemSettingsLauncher.openLocationPermissionSettings(),
                ),
              ),
            ),
          ),
      ],
    ];
  }

  String _formatLogVideoChoiceLabel(String sourceLabel) {
    if (sourceLabel == StringConstants.hlg10SourceCode) {
      return StringConstants.settingsHlgLogLabel;
    }
    final trimmed = sourceLabel.trim();
    if (trimmed.isEmpty) {
      return StringConstants.formatTileLogCaption;
    }
    return '${StringConstants.settingsTenBitPrefix}$trimmed';
  }

  Widget _buildLogRecordingRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return DiagnosticsSettingsPillRow(
      label: StringConstants.settingsLogVideoLabel,
      children: <Widget>[
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.settingsLogVideoOff,
          label: StringConstants.settingsLogVideoOffLabel,
          isSelected: !studioState.logRecordingEnabled,
          onTap: () {
            if (studioState.logRecordingEnabled) {
              controller.toggleLogRecording();
            }
          },
        ),
        SettingsChoiceButton(
          pillKey: FilmicSettingsKeys.toggleLogRecordingButton,
          label: _formatLogVideoChoiceLabel(studioState.logSourceLabel),
          isSelected: studioState.logRecordingEnabled,
          onTap: () {
            if (!studioState.logRecordingEnabled) {
              controller.toggleLogRecording();
            }
          },
        ),
      ],
    );
  }

  Widget _buildMonitoringSection(
    FilmicStudioState studioState,
    FilmicStudioController controller,
    FilmRecipe recipe,
  ) {
    final activePeakingColor = recipe.typedPeakingColor;
    final isPeakingEnabled =
        recipe.peakingSensitivity > LayoutConstants.peakingSensitivityThreshold;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const DiagnosticsSectionLabel(
          title: StringConstants.settingsMonitoringSection,
        ),
        DiagnosticsSettingsPillRow(
          key: FilmicSettingsKeys.settingsCornerHistogramRow,
          label: StringConstants.settingsCornerHistogramLabel,
          children: <Widget>[
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsCornerHistogramOff,
              label: StringConstants.settingToastOff,
              isSelected: !studioState.showMiniHistogram,
              isOffOption: true,
              onTap: () {
                if (studioState.showMiniHistogram) {
                  controller.toggleMiniHistogram();
                }
              },
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.settingsCornerHistogramOn,
              label: StringConstants.settingToastOn,
              isSelected: studioState.showMiniHistogram,
              leadingIcon: HistogramVectorIcon(
                size: LayoutConstants.space12,
                isActive: studioState.showMiniHistogram,
                color: studioState.showMiniHistogram
                    ? FilmicColors.silverHalidePrimary
                    : FilmicColors.seleniumSecondary,
              ),
              onTap: () {
                if (!studioState.showMiniHistogram) {
                  controller.toggleMiniHistogram();
                }
              },
            ),
          ],
        ),
        DiagnosticsSettingsPillRow(
          label: StringConstants.settingsPeakingColorLabel,
          children: <Widget>[
            PeakingColorSwatchButton(
              buttonKey: FilmicSettingsKeys.settingsPeakingColorOff,
              peakingColor: null,
              isSelected: !isPeakingEnabled,
              onTap: () => controller.setFocusPeakingSensitivity(
                LayoutConstants.peakingDisabledSensitivity,
              ),
            ),
            for (final color in FocusPeakingColor.values)
              PeakingColorSwatchButton(
                buttonKey: FilmicSettingsKeys.settingsPeakingColor(color.name),
                peakingColor: color,
                isSelected: isPeakingEnabled && color == activePeakingColor,
                onTap: () {
                  controller.setFocusPeakingColor(color);
                  if (!isPeakingEnabled) {
                    controller.setFocusPeakingSensitivity(
                      LayoutConstants.peakingDefaultSensitivity,
                    );
                  }
                },
              ),
          ],
        ),
        if (isPeakingEnabled)
          DiagnosticsDialRow(
            label: StringConstants.settingsPeakingSensitivityLabel,
            value: recipe.peakingSensitivity,
            min: LayoutConstants.peakingDisabledSensitivity,
            max: LayoutConstants.peakingMaxSensitivity,
            step: LayoutConstants.peakingSensitivityDialStep,
            defaultValue: LayoutConstants.peakingDisabledSensitivity,
            accentColor: activePeakingColor.color,
            formatted: DialReadoutFormat.percent(recipe.peakingSensitivity),
            onChanged: controller.setFocusPeakingSensitivity,
          ),
      ],
    );
  }
}
