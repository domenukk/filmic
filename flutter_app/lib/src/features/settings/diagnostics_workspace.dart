import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/dial_readout_format.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/api.dart';
import '../../rust/recipe.dart';
import '../../rust/scopes.dart';
import '../../services/display_posture_service.dart';
import '../../services/gps_location_service.dart';
import '../../services/system_settings_launcher.dart';
import '../../state/filmic_controller.dart';
import '../shortcuts/filmic_shortcuts_overlay.dart';
import 'diagnostics_exposure_and_frame_rows.dart';
import 'diagnostics_workspace_widgets.dart';

export 'diagnostics_exposure_and_frame_rows.dart';
export 'diagnostics_workspace_widgets.dart';
part 'diagnostics_workspace_sections.dart';

/// Borderless Settings workspace with pinned top header, delivery/quality
/// preferences, storage breakdown, auto-exposure limits, framing grid, film
/// roll mode, and focus-peaking monitoring.
class DiagnosticsWorkspace extends ConsumerStatefulWidget {
  const DiagnosticsWorkspace({super.key});

  static const double _pixelsPerMegapixel = 1000000.0;
  static const double _minSensorMpFor24Mp = 28.0;
  static const double _minSensorMpFor16Mp = 19.0;
  static const double _minSensorMpFor12Mp = 14.5;
  static const double _minDisplayableSensorMp = 0.5;
  static const double _integerMpFormatThreshold = 10.0;

  /// Canonical framing-grid choice order with `Off` first (matching `Frame`).
  static const List<ViewfinderGridMode> _orderedGridModes =
      <ViewfinderGridMode>[
        ViewfinderGridMode.none,
        ViewfinderGridMode.ruleOfThirds,
        ViewfinderGridMode.goldenRatio,
        ViewfinderGridMode.crosshairLevel,
      ];

  @override
  ConsumerState<DiagnosticsWorkspace> createState() =>
      _DiagnosticsWorkspaceState();
}

class _DiagnosticsWorkspaceState extends ConsumerState<DiagnosticsWorkspace> {
  static const double _settingsReadingMaxWidth = 680.0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        unawaited(
          ref
              .read(filmicStudioControllerProvider.notifier)
              .refreshStorageBreakdown(),
        );
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final studioState = ref
        .watch(
          filmicStudioControllerProvider.select(
            FilmicStudioWorkspaceSelectorsX.selectDiagnosticsSlice,
          ),
        )
        .state;
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final recipe = studioState.activeRecipe;
    final displayPosture = watchEffectiveDisplayPosture(context, ref);
    final viewportSize = MediaQuery.sizeOf(context);
    final mediaPadding = MediaQuery.paddingOf(context);
    final effectiveInsets = displayPosture.mergeOcclusionInsets(
      mediaPadding,
      viewportSize,
    );
    final extraOcclusionPadding = EdgeInsets.fromLTRB(
      math.max(0.0, effectiveInsets.left - mediaPadding.left),
      math.max(0.0, effectiveInsets.top - mediaPadding.top),
      math.max(0.0, effectiveInsets.right - mediaPadding.right),
      math.max(0.0, effectiveInsets.bottom - mediaPadding.bottom),
    );
    final showTabletShutter =
        viewportSize.shortestSide >= LayoutConstants.tabletViewportBreakpoint ||
        displayPosture.isFoldableDevice;
    final showCameraSourceSection =
        kDebugMode || studioState.lastCaptureFailureMessage != null;

    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) {
          controller.selectWorkspace(WorkspaceTab.viewfinder);
        }
      },
      child: Padding(
        padding: extraOcclusionPadding,
        child: LayoutBuilder(
          builder: (context, hostConstraints) {
            final sidewaysQuarterTurns =
                StudioSidewaysRotationStage.resolveSidewaysQuarterTurns(
                  hostConstraints: hostConstraints,
                  captureOrientation: studioState.captureOrientation,
                );
            return StudioSidewaysRotationStage(
              quarterTurns: sidewaysQuarterTurns,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  DiagnosticsHeaderBar(
                    onNavigateBack: () =>
                        controller.selectWorkspace(WorkspaceTab.viewfinder),
                  ),
                  Expanded(
                    child: VerticalEdgeFadeMask(
                      child: SingleChildScrollView(
                        padding: const EdgeInsets.only(
                          top: LayoutConstants.space4,
                          bottom: LayoutConstants.space28,
                        ),
                        child: Center(
                          child: ConstrainedBox(
                            constraints: const BoxConstraints(
                              maxWidth: _settingsReadingMaxWidth,
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: <Widget>[
                                _buildCaptureFramingSection(
                                  studioState,
                                  controller,
                                  showTabletShutter: showTabletShutter,
                                ),
                                const Padding(
                                  padding: EdgeInsets.symmetric(
                                    vertical: LayoutConstants.space12,
                                  ),
                                  child: Divider(
                                    height:
                                        LayoutConstants.fineHairlineThickness,
                                    thickness:
                                        LayoutConstants.fineHairlineThickness,
                                    color: FilmicColors.subtleRule,
                                  ),
                                ),
                                _buildStorageSection(studioState, controller),
                                const Padding(
                                  padding: EdgeInsets.symmetric(
                                    vertical: LayoutConstants.space12,
                                  ),
                                  child: Divider(
                                    height:
                                        LayoutConstants.fineHairlineThickness,
                                    thickness:
                                        LayoutConstants.fineHairlineThickness,
                                    color: FilmicColors.subtleRule,
                                  ),
                                ),
                                DiagnosticsAutoExposureSection(
                                  studioState: studioState,
                                  controller: controller,
                                ),
                                const Padding(
                                  padding: EdgeInsets.symmetric(
                                    vertical: LayoutConstants.space12,
                                  ),
                                  child: Divider(
                                    height:
                                        LayoutConstants.fineHairlineThickness,
                                    thickness:
                                        LayoutConstants.fineHairlineThickness,
                                    color: FilmicColors.subtleRule,
                                  ),
                                ),
                                DiagnosticsFilmRollSection(
                                  studioState: studioState,
                                  controller: controller,
                                ),
                                const Padding(
                                  padding: EdgeInsets.symmetric(
                                    vertical: LayoutConstants.space12,
                                  ),
                                  child: Divider(
                                    height:
                                        LayoutConstants.fineHairlineThickness,
                                    thickness:
                                        LayoutConstants.fineHairlineThickness,
                                    color: FilmicColors.subtleRule,
                                  ),
                                ),
                                _buildMonitoringSection(
                                  studioState,
                                  controller,
                                  recipe,
                                ),
                                if (showCameraSourceSection) ...<Widget>[
                                  const SizedBox(
                                    height: LayoutConstants.space16,
                                  ),
                                  _buildCameraSourceSection(
                                    studioState,
                                    controller,
                                  ),
                                ],
                                const Padding(
                                  padding: EdgeInsets.symmetric(
                                    vertical: LayoutConstants.space12,
                                  ),
                                  child: Divider(
                                    height:
                                        LayoutConstants.fineHairlineThickness,
                                    thickness:
                                        LayoutConstants.fineHairlineThickness,
                                    color: FilmicColors.subtleRule,
                                  ),
                                ),
                                _buildLicensesFooterRow(context),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }

  Future<void> _openExternalLink(BuildContext context, String rawUrl) async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    var launched = false;
    try {
      launched = await launchUrl(
        Uri.parse(rawUrl),
        mode: LaunchMode.externalApplication,
      );
    } on Object catch (err) {
      debugPrint('DiagnosticsWorkspace: failed to launch $rawUrl: $err');
    }
    if (!launched && mounted) {
      messenger?.showSnackBar(
        SnackBar(
          backgroundColor: FilmicColors.safelightRedAccent,
          behavior: SnackBarBehavior.floating,
          duration: const Duration(
            seconds: LayoutConstants.errorSnackBarDurationSeconds,
          ),
          content: Text(
            StringConstants.couldNotOpenLinkMessage,
            style: FilmicTheme.captionMonoStyle.copyWith(
              color: FilmicColors.silverHalidePrimary,
              fontWeight: FontWeight.w600,
            ),
          ),
        ),
      );
    }
  }

  Widget _buildLicensesFooterRow(BuildContext context) {
    Widget buildFooterAction({
      required Key buttonKey,
      required String label,
      required VoidCallback onTap,
      HudAuxiliaryVectorKind? iconKind,
    }) {
      return InkWell(
        key: buttonKey,
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minHeight: LayoutConstants.minTouchTargetSize,
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space8,
              vertical: LayoutConstants.space6,
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                if (iconKind != null) ...<Widget>[
                  HudAuxiliaryVectorIcon(
                    kind: iconKind,
                    size: LayoutConstants.inlineIconSize,
                    color: FilmicColors.seleniumSecondary,
                  ),
                  const SizedBox(width: LayoutConstants.space6),
                ],
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: FilmicTheme.microEngravedStyle.copyWith(
                    color: FilmicColors.seleniumSecondary,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }

    return Align(
      alignment: Alignment.centerLeft,
      child: Wrap(
        spacing: LayoutConstants.space12,
        runSpacing: LayoutConstants.space4,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: <Widget>[
          buildFooterAction(
            buttonKey: FilmicSettingsKeys.settingsKeyboardShortcutsButton,
            label: StringConstants.settingsKeyboardShortcutsLabel,
            iconKind: HudAuxiliaryVectorKind.keyboard,
            onTap: () => unawaited(showFilmicShortcutsOverlay(context)),
          ),
          buildFooterAction(
            buttonKey: FilmicSettingsKeys.settingsOpenSourceLicensesButton,
            label: StringConstants.settingsOpenSourceLicensesLabel,
            onTap: () => showLicensePage(
              context: context,
              applicationName: StringConstants.appDisplayName,
              applicationVersion: StringConstants.appReleaseVersionLabel,
            ),
          ),
          buildFooterAction(
            buttonKey: FilmicSettingsKeys.settingsPrivacyPolicyButton,
            label: StringConstants.privacyPolicyLabel,
            onTap: () => unawaited(
              _openExternalLink(context, StringConstants.privacyPolicyUrl),
            ),
          ),
          buildFooterAction(
            buttonKey: FilmicSettingsKeys.settingsSupportButton,
            label: StringConstants.supportLabel,
            onTap: () => unawaited(
              _openExternalLink(context, StringConstants.sourceAndSupportUrl),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildCameraSourceSection(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    const modes = CameraFeedSourceMode.values;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (kDebugMode) ...<Widget>[
          const DiagnosticsSectionLabel(
            title: StringConstants.settingsCameraSourceSection,
          ),
          for (final mode in modes)
            DiagnosticsFeedSourceRow(
              mode: mode,
              isSelected: studioState.feedSourceMode == mode,
              onSelect: () => controller.selectFeedSourceMode(mode),
            ),
          if (studioState.feedSourceMode ==
              CameraFeedSourceMode.calibrationBench)
            _buildBenchScenePillRow(studioState, controller),
          if (studioState.liveCameraStatus case LiveCameraUnavailable(
            :final reason,
          ))
            DiagnosticsSummaryRow(
              label: StringConstants.settingsLiveStatusLabel,
              value: formatDiagnosticsUnavailableReason(reason),
              valueColor: FilmicColors.safelightRedAccent,
            ),
        ],
        if (studioState.lastCaptureFailureMessage case final String failure)
          DiagnosticsSummaryRow(
            key: FilmicSettingsKeys.diagnosticsLastCaptureErrorRow,
            label: StringConstants.settingsLastCaptureErrorLabel,
            value: FilmicErrorSanitizer.sanitize(failure),
            valueColor: FilmicColors.safelightRedAccent,
            onDismiss: controller.clearLastCaptureFailure,
            dismissKey: FilmicSettingsKeys.diagnosticsDismissLastCaptureError,
            dismissTooltip:
                StringConstants.settingsClearLastCaptureErrorTooltip,
          ),
      ],
    );
  }

  Widget _buildBenchScenePillRow(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        DiagnosticsSettingsPillRow(
          label: StringConstants.settingsBenchSceneLabel,
          children: <Widget>[
            for (final scene in SyntheticScenePreset.values)
              SettingsChoiceButton(
                pillKey: FilmicSettingsKeys.benchScene(scene.name),
                label: scene.title,
                isSelected: studioState.scenePreset == scene,
                onTap: () => controller.selectScenePreset(scene),
              ),
          ],
        ),
        DiagnosticsSettingsPillRow(
          label: StringConstants.settingToastRawPipeline,
          children: <Widget>[
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.benchPipelineRaw,
              label: StringConstants.proToolRawLabel,
              isSelected: studioState.useBayerRawPipeline,
              onTap: () {
                if (!studioState.useBayerRawPipeline) {
                  controller.toggleBayerRawPipeline();
                }
              },
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.benchPipelineSrgb,
              label: StringConstants.proToolSrgbLabel,
              isSelected: !studioState.useBayerRawPipeline,
              onTap: () {
                if (studioState.useBayerRawPipeline) {
                  controller.toggleBayerRawPipeline();
                }
              },
            ),
          ],
        ),
      ],
    );
  }

  Widget _buildCaptureFramingSection(
    FilmicStudioState studioState,
    FilmicStudioController controller, {
    required bool showTabletShutter,
  }) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        const DiagnosticsSectionLabel(
          title: StringConstants.settingsOutputArchiveSection,
        ),
        ..._buildFormatAndCaptureModeRows(studioState, controller),
        const Padding(
          padding: EdgeInsets.symmetric(vertical: LayoutConstants.space12),
          child: Divider(
            height: LayoutConstants.fineHairlineThickness,
            thickness: LayoutConstants.fineHairlineThickness,
            color: FilmicColors.subtleRule,
          ),
        ),
        const DiagnosticsSectionLabel(
          title: StringConstants.settingsCaptureFramingSection,
        ),
        DiagnosticsPhotoFrameRows(
          studioState: studioState,
          controller: controller,
        ),
        _buildFramingGridRow(
          studioState,
          controller,
          showTabletShutter: showTabletShutter,
        ),
        ..._buildTrackingAndGpsRows(studioState, controller),
        _buildHapticsRow(studioState, controller),
      ],
    );
  }

  double? _liveSensorMegapixels(FilmicStudioState studioState) {
    final caps = studioState.hardwareCapabilities;
    final isLive =
        studioState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        caps.hasCameraHardware &&
        caps.sensorWidth > 0 &&
        caps.sensorHeight > 0;
    if (!isLive) {
      return null;
    }
    return (caps.sensorWidth * caps.sensorHeight) /
        DiagnosticsWorkspace._pixelsPerMegapixel;
  }

  double? _liveMaxSensorMegapixels(FilmicStudioState studioState) {
    final caps = studioState.hardwareCapabilities;
    final isLive =
        studioState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        caps.hasCameraHardware &&
        caps.supportsMaxResolutionCapture;
    if (!isLive) {
      return null;
    }
    return (caps.maxSensorWidth * caps.maxSensorHeight) /
        DiagnosticsWorkspace._pixelsPerMegapixel;
  }

  String _formatMegapixels(double mp) {
    return mp >= DiagnosticsWorkspace._integerMpFormatThreshold
        ? '${mp.round()} MP'
        : '${mp.toStringAsFixed(1)} MP';
  }

  List<OutputResolution> _supportedResolutions(FilmicStudioState studioState) {
    final sensorMp = _liveSensorMegapixels(studioState);
    if (sensorMp == null) {
      return OutputResolution.values;
    }
    return <OutputResolution>[
      OutputResolution.native,
      if (sensorMp >= DiagnosticsWorkspace._minSensorMpFor24Mp ||
          studioState.outputResolution == OutputResolution.mp24)
        OutputResolution.mp24,
      if (sensorMp >= DiagnosticsWorkspace._minSensorMpFor16Mp ||
          studioState.outputResolution == OutputResolution.mp16)
        OutputResolution.mp16,
      if (sensorMp >= DiagnosticsWorkspace._minSensorMpFor12Mp ||
          studioState.outputResolution == OutputResolution.mp12)
        OutputResolution.mp12,
    ];
  }

  String _resolutionPillLabel(
    OutputResolution res,
    FilmicStudioState studioState,
  ) {
    if (res != OutputResolution.native) {
      return res.code;
    }
    final sensorMp = _liveSensorMegapixels(studioState);
    if (sensorMp == null ||
        sensorMp < DiagnosticsWorkspace._minDisplayableSensorMp) {
      return res.code;
    }
    return 'Native (${_formatMegapixels(sensorMp)})';
  }

  String _captureModeChoiceLabel(CaptureMode mode) {
    return mode == CaptureMode.multiExposure2x
        ? StringConstants.formatMenuDoubleExposureLabel
        : mode.code;
  }

  List<Widget> _buildFormatAndCaptureModeRows(
    FilmicStudioState studioState,
    FilmicStudioController controller,
  ) {
    final caps = studioState.hardwareCapabilities;
    final supportsRaw =
        studioState.feedSourceMode == CameraFeedSourceMode.calibrationBench ||
        !caps.hasCameraHardware ||
        caps.supportsRawSensor;
    final isSingleShot = studioState.captureMode.isSingleShotPhoto;
    final isJpgOnly =
        !supportsRaw ||
        (isSingleShot
            ? studioState.captureMode == CaptureMode.singleFilmJpeg
            : studioState.preferredSinglePhotoMode ==
                  CaptureMode.singleFilmJpeg);
    final resolutions = _supportedResolutions(studioState);

    final photoFormatLabel = studioState.photoFileFormat.label;
    final dngPlusPhotoLabel =
        '${StringConstants.formatDngPlusPrefix}$photoFormatLabel';
    final photoOnlyLabel =
        '$photoFormatLabel${StringConstants.formatPhotoOnlySuffix}';

    final maxSensorMp = _liveMaxSensorMegapixels(studioState);
    final supportsMaxSensor =
        maxSensorMp != null &&
        maxSensorMp >= DiagnosticsWorkspace._minDisplayableSensorMp;
    final totalResolutionOptions =
        resolutions.length + (supportsMaxSensor ? 1 : 0);
    final showResolutionRow =
        !studioState.isLiveCapabilityGatedCamera || totalResolutionOptions > 1;
    final showSaveRawRow = !kIsWeb && supportsRaw;

    return <Widget>[
      if (supportsRaw)
        DiagnosticsSettingsPillRow(
          label: StringConstants.settingsFormatLabel,
          children: <Widget>[
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.captureFormat(
                CaptureMode.singleRawDng.name,
              ),
              label: dngPlusPhotoLabel,
              isSelected: !isJpgOnly,
              onTap: () => controller.setPreferredSinglePhotoFormat(
                CaptureMode.singleRawDng,
              ),
            ),
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.captureFormat(
                CaptureMode.singleFilmJpeg.name,
              ),
              label: photoOnlyLabel,
              isSelected: isJpgOnly,
              onTap: () => controller.setPreferredSinglePhotoFormat(
                CaptureMode.singleFilmJpeg,
              ),
            ),
          ],
        ),
      _buildPhotoDeliveryFormatRow(studioState, controller),
      _buildPhotoQualityRow(studioState, controller),
      DiagnosticsSettingsPillRow(
        label: StringConstants.settingsCaptureModeLabel,
        infoSpec: DiagnosticsSettingsInfoSpecs.captureMode,
        infoButtonKey: FilmicSettingsKeys.settingsInfoCaptureMode,
        children: <Widget>[
          SettingsChoiceButton(
            pillKey: FilmicSettingsKeys.captureModeSingle,
            label: StringConstants.settingsCaptureModeSingleLabel,
            isSelected: isSingleShot,
            onTap: controller.returnToSinglePhotoMode,
          ),
          for (final mode in <CaptureMode>[
            if (supportsRaw) CaptureMode.burstStack4x,
            if (supportsRaw) CaptureMode.bracketHdr3x,
            CaptureMode.multiExposure2x,
          ])
            SettingsChoiceButton(
              pillKey: FilmicSettingsKeys.captureFormat(mode.name),
              label: _captureModeChoiceLabel(mode),
              isSelected: studioState.captureMode == mode,
              onTap: () => controller.selectCaptureMode(mode),
            ),
        ],
      ),
      if (showResolutionRow)
        _buildOutputResolutionRow(resolutions, studioState, controller),
      if (showSaveRawRow) ..._buildSaveRawDngRows(studioState, controller),
      if (kIsWeb) _buildWebAutoDownloadRow(studioState, controller),
      _buildShareMetadataPolicyRow(studioState, controller),
    ];
  }
}
