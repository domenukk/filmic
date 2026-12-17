import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/hardware_camera_models.dart';
import '../../services/system_settings_launcher.dart';

/// Full-bleed plate shown in place of an image when there is nothing honest to
/// show: the camera is starting, missing, or silent, or the roll is empty.
///
/// Drawn like a dark rangefinder window with brightline corner brackets so it
/// reads as "the camera is here, but blind" rather than an error dialog.
class ViewfinderPlate extends StatelessWidget {
  const ViewfinderPlate({
    super.key,
    required this.kind,
    this.detail,
    this.isRollRestoring = false,
    this.onRetry,
    this.onOpenSettings,
    this.onImportPhoto,
    this.onOpenDarkroom,
    this.cameraAccessDenied = false,
    this.onOpenSystemSettings,
    this.safeInsets = EdgeInsets.zero,
  });

  /// Builds the plate a live surface shows while `state.liveFrame` is `null`.
  ///
  /// When camera access was denied, [onOpenSystemSettings] defaults to opening
  /// the OS camera-permission page where the platform offers one.
  factory ViewfinderPlate.forLiveState(
    FilmicStudioState state, {
    required VoidCallback onRetry,
    VoidCallback? onOpenSettings,
    VoidCallback? onImportPhoto,
    VoidCallback? onOpenDarkroom,
    VoidCallback? onOpenSystemSettings,
    EdgeInsets safeInsets = EdgeInsets.zero,
  }) {
    final kind = state.missingFramePlate;
    final status = state.liveCameraStatus;
    final accessDenied =
        status is LiveCameraUnavailable && status.permissionDenied;
    final rawDetail = switch (status) {
      LiveCameraUnavailable(:final reason) => reason,
      LiveCameraIdle() ||
      LiveCameraConnecting() ||
      LiveCameraStreaming() =>
        null,
    };
    final sanitizedRawDetail = _sanitizePlateDetail(rawDetail);
    final caps = state.hardwareCapabilities;
    final sanitizedFallback = _sanitizePlateDetail(caps.fallbackReason);
    final suppressCapabilityFallback = kind == ViewfinderPlateKind.noCamera &&
        !accessDenied &&
        sanitizedRawDetail != null &&
        sanitizedRawDetail !=
            StringConstants.webGpuViewfinderUnavailableReason &&
        sanitizedRawDetail == sanitizedFallback &&
        (caps.hasCameraHardware ||
            !_isInformativeDetail(
              sanitizedRawDetail,
              StringConstants.plateNoCameraTitle,
              kind: kind,
            ));
    final detail = suppressCapabilityFallback ? null : sanitizedRawDetail;
    return ViewfinderPlate(
      key: FilmicViewfinderKeys.viewfinderPlate(kind.name),
      kind: kind,
      detail: detail,
      onRetry: onRetry,
      onOpenSettings: kDebugMode ? onOpenSettings : null,
      onImportPhoto: onImportPhoto,
      onOpenDarkroom: onOpenDarkroom,
      cameraAccessDenied: accessDenied,
      onOpenSystemSettings: accessDenied
          ? onOpenSystemSettings ??
              (SystemSettingsLauncher.canOpenCameraPermissionSettings
                  ? SystemSettingsLauncher.openCameraPermissionSettings
                  : null)
          : null,
      safeInsets: safeInsets,
    );
  }

  final ViewfinderPlateKind kind;
  final String? detail;

  /// When `true` on [ViewfinderPlateKind.emptyRoll], renders `Restoring roll…`
  /// with a calm progress indicator instead of `No photos yet`.
  final bool isRollRestoring;

  /// Retry action; only shown on the [ViewfinderPlateKind.noCamera] plate.
  final VoidCallback? onRetry;

  /// Optional shortcut to open Camera Settings when tapping the Calibration Bench hint.
  final VoidCallback? onOpenSettings;

  /// Optional shortcut to import an external photo/RAW when shown on [ViewfinderPlateKind.emptyRoll] or [ViewfinderPlateKind.noCamera].
  final VoidCallback? onImportPhoto;

  /// Optional shortcut to switch straight to the Darkroom workspace when no camera is connected.
  final VoidCallback? onOpenDarkroom;

  /// The camera exists but the user has not granted access to it.
  final bool cameraAccessDenied;

  /// Opens the OS camera-permission page; shown on the access-denied plate.
  final VoidCallback? onOpenSystemSettings;

  /// Safe-area insets kept clear by the corner brightline brackets on full-bleed
  /// edge-to-edge layouts (such as iPadOS and cutout phones).
  final EdgeInsets safeInsets;

  static const String webGpuUnavailablePlateTitle = 'WebGPU unavailable';

  /// Default reason recorded when no camera hardware is found; it only restates
  /// the "No camera connected" title, so the plate does not repeat it.
  static final String? _noHardwareDefaultReason =
      const HardwareCameraCapabilities.noHardware().fallbackReason;

  static const List<String> _redundantNoCameraDetails = <String>[
    'no camera detected',
    'no camera hardware detected',
    'no camera hardware detected on this device',
    'no physical camera hardware detected',
    'no physical camera hardware connected',
    'no physical camera hardware connected to device',
    'no camera attached to this mac',
    'no suitable camera found',
    'web browser camera not started yet',
  ];

  static const List<String> _rawTierFallbackMarkers = <String>[
    'no bayer',
    'has no raw',
    'hardware jpeg tier',
    'hardware jpeg fallback',
    'no imagecapture api',
    'as jpeg',
  ];

  static const String _platformExceptionMarker = 'PlatformException(';
  static const String _cameraStartFailedPrefix = 'Camera start failed:';

  /// Normalizes verbose WebGPU / `wgpu` adapter probe dumps and raw
  /// `PlatformException(...)` strings into crisp photographer copy while
  /// preserving explicit clean error messages.
  static String? _sanitizePlateDetail(String? detail) {
    if (detail == null) {
      return null;
    }
    if (FilmicErrorSanitizer.isWebGpuAdapterUnavailable(detail)) {
      return StringConstants.webGpuViewfinderUnavailableReason;
    }
    if (detail.contains(_platformExceptionMarker) ||
        detail.trimLeft().startsWith(_cameraStartFailedPrefix)) {
      return FilmicErrorSanitizer.sanitize(detail);
    }
    return detail;
  }

  /// Whether [detail] adds information beyond the plate [title].
  static bool _isInformativeDetail(
    String? detail,
    String title, {
    required ViewfinderPlateKind kind,
  }) {
    if (detail == null) {
      return false;
    }
    final normalized = detail.trim().toLowerCase();
    if (normalized.isEmpty ||
        normalized == title.toLowerCase() ||
        normalized == _noHardwareDefaultReason?.toLowerCase()) {
      return false;
    }
    if (kind == ViewfinderPlateKind.noCamera) {
      final clean = normalized.endsWith('.')
          ? normalized.substring(0, normalized.length - 1).trimRight()
          : normalized;
      if (_redundantNoCameraDetails.contains(clean) ||
          _rawTierFallbackMarkers.any(clean.contains)) {
        return false;
      }
    }
    return true;
  }

  @override
  Widget build(BuildContext context) {
    const tint = FilmicColors.seleniumSecondary;
    final sanitizedDetail = _sanitizePlateDetail(detail);
    final isWebGpuUnavailable = kind == ViewfinderPlateKind.noCamera &&
        !cameraAccessDenied &&
        sanitizedDetail != null &&
        (sanitizedDetail == StringConstants.webGpuViewfinderUnavailableReason ||
            FilmicErrorSanitizer.isWebGpuAdapterUnavailable(sanitizedDetail));
    final isRestoringEmptyRoll =
        kind == ViewfinderPlateKind.emptyRoll && isRollRestoring;
    final title = switch (kind) {
      ViewfinderPlateKind.connecting => StringConstants.plateConnectingTitle,
      ViewfinderPlateKind.noCamera => cameraAccessDenied
          ? StringConstants.plateCameraAccessOffTitle
          : (isWebGpuUnavailable
              ? webGpuUnavailablePlateTitle
              : StringConstants.plateNoCameraTitle),
      ViewfinderPlateKind.waitingForFrame =>
        StringConstants.plateWaitingForFrameTitle,
      ViewfinderPlateKind.emptyRoll => isRestoringEmptyRoll
          ? StringConstants.plateRestoringRollTitle
          : StringConstants.plateEmptyRollTitle,
    };
    final shownDetail = (isRestoringEmptyRoll || isWebGpuUnavailable)
        ? null
        : (_isInformativeDetail(sanitizedDetail, title, kind: kind)
            ? sanitizedDetail
            : (kind == ViewfinderPlateKind.emptyRoll
                ? StringConstants.plateEmptyRollDetail
                : null));

    final retry = onRetry;
    final importPhoto = isRestoringEmptyRoll ? null : onImportPhoto;
    final openDarkroom = isRestoringEmptyRoll ? null : onOpenDarkroom;
    final openSystemSettings = cameraAccessDenied ? onOpenSystemSettings : null;
    final showBenchHint = kDebugMode && onOpenSettings != null;
    final showNoCameraActions = kind == ViewfinderPlateKind.noCamera &&
        (retry != null ||
            importPhoto != null ||
            openDarkroom != null ||
            openSystemSettings != null ||
            showBenchHint);
    final showActions = showNoCameraActions ||
        (kind == ViewfinderPlateKind.emptyRoll && importPhoto != null);

    return ColoredBox(
      color: FilmicColors.obsidianChassis,
      child: RepaintBoundary(
        child: CustomPaint(
          painter: _PlateBracketPainter(
            color: tint,
            safeInsets: safeInsets,
          ),
          // Actions sit right under the message (not pinned to the bottom
          // edge), so overlays docked at the bottom of wide/landscape layouts
          // can never cover them.
          child: Padding(
            padding: safeInsets,
            child: Center(
              child: SingleChildScrollView(
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space16,
                  vertical: LayoutConstants.space12,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    ConstrainedBox(
                      constraints: const BoxConstraints(
                        maxWidth: LayoutConstants.plateMaxTextWidth,
                      ),
                      child: _buildPlateContent(tint, title, shownDetail),
                    ),
                    if (showActions)
                      Padding(
                        padding: const EdgeInsets.only(
                          top: LayoutConstants.space16,
                        ),
                        child: Wrap(
                          alignment: WrapAlignment.center,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          spacing: LayoutConstants.space8,
                          runSpacing: LayoutConstants.space8,
                          children: <Widget>[
                            if (showNoCameraActions) ...<Widget>[
                              if (openSystemSettings != null)
                                _buildOpenSystemSettingsButton(
                                  openSystemSettings,
                                ),
                              if (importPhoto != null)
                                _buildImportPhotoButton(
                                  importPhoto,
                                  buttonKey: FilmicSettingsKeys
                                      .noCameraImportPhotoButton,
                                ),
                              if (openDarkroom != null)
                                _buildOpenDarkroomButton(openDarkroom),
                              if (retry != null) _buildRetryButton(retry),
                              if (showBenchHint) _buildCalibrationBenchHint(),
                            ],
                            if (kind == ViewfinderPlateKind.emptyRoll &&
                                importPhoto != null)
                              _buildImportPhotoButton(
                                importPhoto,
                                buttonKey: FilmicViewfinderKeys
                                    .emptyRollImportPhotoButton,
                              ),
                          ],
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildPlateContent(
    Color tint,
    String title,
    String? shownDetail,
  ) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        ViewfinderPlateVectorIcon(
          kind: kind,
          size: LayoutConstants.plateIconSize,
          color: tint,
        ),
        const SizedBox(height: LayoutConstants.space12),
        Text(
          title,
          textAlign: TextAlign.center,
          style: FilmicTheme.bodyMonoStyle.copyWith(
            color: FilmicColors.silverHalidePrimary,
            fontWeight: FontWeight.w600,
          ),
        ),
        if (shownDetail != null) ...<Widget>[
          const SizedBox(height: LayoutConstants.space6),
          Text(
            shownDetail,
            textAlign: TextAlign.center,
            style: FilmicTheme.microEngravedStyle,
          ),
        ],
        if (kind == ViewfinderPlateKind.connecting ||
            (kind == ViewfinderPlateKind.emptyRoll && isRollRestoring))
          _buildProgressIndicator(),
      ],
    );
  }

  Widget _buildProgressIndicator() {
    return const Padding(
      padding: EdgeInsets.only(top: LayoutConstants.space12),
      child: SizedBox.square(
        dimension: LayoutConstants.plateProgressSize,
        child: CircularProgressIndicator(
          strokeWidth: LayoutConstants.plateProgressStroke,
          color: FilmicColors.silverHalidePrimary,
        ),
      ),
    );
  }

  Widget _buildPrimaryActionPill({
    required Key buttonKey,
    required VoidCallback onPressed,
    required Widget icon,
    required String label,
  }) {
    return TextButton.icon(
      key: buttonKey,
      onPressed: onPressed,
      icon: icon,
      label: Text(label),
      style: TextButton.styleFrom(
        foregroundColor: FilmicColors.silverHalidePrimary,
        backgroundColor: FilmicColors.vulcaniteSurface,
        padding: const EdgeInsets.symmetric(
          horizontal: LayoutConstants.space14,
        ),
        minimumSize: const Size(
          LayoutConstants.minTouchTargetSize,
          LayoutConstants.secondaryDeckActionSize,
        ),
        fixedSize: const Size.fromHeight(
          LayoutConstants.secondaryDeckActionSize,
        ),
        tapTargetSize: MaterialTapTargetSize.padded,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(
            LayoutConstants.sleekHudFrameRadius,
          ),
        ),
        textStyle: FilmicTheme.microEngravedStyle.copyWith(
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }

  Widget _buildOpenSystemSettingsButton(VoidCallback openSystemSettings) {
    return _buildPrimaryActionPill(
      buttonKey: FilmicViewfinderKeys.liveCameraOpenSystemSettingsButton,
      onPressed: openSystemSettings,
      icon: const SettingsGearVectorIcon(
        size: LayoutConstants.fontBody,
        color: FilmicColors.silverHalidePrimary,
      ),
      label: StringConstants.plateOpenSettingsLabel,
    );
  }

  Widget _buildRetryButton(VoidCallback retry) {
    return _buildPrimaryActionPill(
      buttonKey: FilmicViewfinderKeys.liveCameraRetryButton,
      onPressed: retry,
      icon: const ResetRecipeVectorIcon(
        size: LayoutConstants.fontBody,
        color: FilmicColors.silverHalidePrimary,
      ),
      label: StringConstants.plateRetryLabel,
    );
  }

  Widget _buildCalibrationBenchHint() {
    return Semantics(
      button: true,
      label: StringConstants.plateBenchHint,
      child: Tooltip(
        message: StringConstants.plateBenchHint,
        excludeFromSemantics: true,
        preferBelow: true,
        child: InkWell(
          key: FilmicViewfinderKeys.liveCameraOpenSettingsHint,
          borderRadius: BorderRadius.circular(LayoutConstants.radiusPill),
          onTap: onOpenSettings,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              minHeight: LayoutConstants.minTouchTargetSize,
              minWidth: LayoutConstants.minTouchTargetSize,
            ),
            child: Center(
              widthFactor: 1.0,
              heightFactor: 1.0,
              child: Container(
                height: LayoutConstants.secondaryDeckActionSize,
                padding: const EdgeInsets.symmetric(
                  horizontal: LayoutConstants.space14,
                ),
                decoration: BoxDecoration(
                  color: FilmicColors.matteElevatedSurface,
                  borderRadius:
                      BorderRadius.circular(LayoutConstants.radiusPill),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    const ProToolChipVectorIcon(
                      kind: ProToolVectorKind.cameraSource,
                      size: LayoutConstants.fontBody,
                      color: FilmicColors.seleniumSecondary,
                    ),
                    const SizedBox(width: LayoutConstants.space6),
                    Flexible(
                      child: Text(
                        StringConstants.plateBenchShortLabel,
                        textAlign: TextAlign.center,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildOpenDarkroomButton(VoidCallback openDarkroom) {
    return _buildPrimaryActionPill(
      buttonKey: FilmicSettingsKeys.noCameraOpenDarkroomButton,
      onPressed: openDarkroom,
      icon: const FilmicHairlineSvgGlyph(
        svgPathData: FilmicSpectralAndLutSvgPaths.darkroomFramesPath,
        size: LayoutConstants.fontBody,
        color: FilmicColors.silverHalidePrimary,
      ),
      label: StringConstants.plateOpenDarkroomLabel,
    );
  }

  Widget _buildImportPhotoButton(
    VoidCallback importPhoto, {
    required Key buttonKey,
  }) {
    return _buildPrimaryActionPill(
      buttonKey: buttonKey,
      onPressed: importPhoto,
      icon: const ImportPhotoVectorIcon(
        size: LayoutConstants.fontBody,
        color: FilmicColors.silverHalidePrimary,
      ),
      label: StringConstants.darkroomImportPhotoLabel,
    );
  }
}

/// Paints four brightline corner brackets inset from the plate edge.
class _PlateBracketPainter extends CustomPainter {
  const _PlateBracketPainter({
    required this.color,
    this.safeInsets = EdgeInsets.zero,
  });

  final Color color;
  final EdgeInsets safeInsets;

  @override
  void paint(Canvas canvas, Size size) {
    final innerWidth = math.max(0.0, size.width - safeInsets.horizontal);
    final innerHeight = math.max(0.0, size.height - safeInsets.vertical);
    if (innerWidth <= 0.0 || innerHeight <= 0.0) {
      return;
    }
    const inset = LayoutConstants.rangefinderBrightlineInset;
    const requestedArm = LayoutConstants.rangefinderCornerBracketLength;
    final maxHalfDim = math.min(innerWidth, innerHeight) / 2.0;
    final availableArm = (maxHalfDim - inset).clamp(0.0, requestedArm);
    final arm = math.min(requestedArm, availableArm);

    final painter = RangefinderFramelinesPainter(
      color: color.withValues(alpha: LayoutConstants.plateBracketAlpha),
      inset: inset,
      bracketLength: arm,
      parallaxTick: 0.0,
      strokeWidth: LayoutConstants.plateBracketStroke,
      showCenterIndexTicks: false,
    );
    canvas.save();
    canvas.translate(safeInsets.left, safeInsets.top);
    painter.paint(canvas, Size(innerWidth, innerHeight));
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _PlateBracketPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.safeInsets != safeInsets;
}
