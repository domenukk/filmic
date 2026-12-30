import 'dart:async';

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/models/camera_state.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_edge_fade_mask.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../rust/presets.dart';
import '../../services/gps_location_service.dart';
import '../../state/filmic_controller.dart';
import '../scopes/scopes_hud_panel.dart';
import 'darkroom_action_pill.dart';
import 'darkroom_film_sim_quick_editor.dart';
import 'darkroom_location_map_card.dart';
import 'raw_metadata_inspector.dart';

typedef _LC = LayoutConstants;
typedef _SC = StringConstants;
typedef _FC = FilmicColors;
typedef _FT = FilmicTheme;

/// High-Signal, Scopes-First Swipe-Up Overview Inspector (`S59.3`):
/// 1. Very Top (Zero Scroll): [ScopesHudPanel] + 1-line engraved technical summary
/// 2. Compact 2-column [RawMetadataInspector] grid
/// 3. Compact 1-row editable [DarkroomFilmSimQuickEditor]
/// 4. Collapsible Caption / Civil Date-Time / [DarkroomLocationMapCard]
class DarkroomOverviewInfoSheet extends ConsumerStatefulWidget {
  const DarkroomOverviewInfoSheet({
    super.key,
    required this.scrollController,
    required this.studioState,
    required this.controller,
    this.selectedCapture,
    this.deepLinkController,
    this.onShareOrReportFailure,
    this.onShowError,
  });

  static const expandCaptionButtonKey =
      FilmicDarkroomKeys.darkroomInfoExpandCaptionButton;
  static const expandLocationButtonKey =
      FilmicDarkroomKeys.darkroomInfoExpandLocationButton;
  static const captionFieldKey = FilmicDarkroomKeys.darkroomInfoCaptionField;
  static const saveCaptionButtonKey =
      FilmicDarkroomKeys.darkroomInfoSaveCaptionButton;
  static const civilDateTimeTextKey =
      FilmicDarkroomKeys.darkroomInfoCivilDatetimeText;
  static const fileStemTextKey = FilmicDarkroomKeys.darkroomInfoFileStemText;
  static const editDateTimeButtonKey =
      FilmicDarkroomKeys.darkroomInfoEditDatetimeButton;
  static const dateTimeFieldKey = FilmicDarkroomKeys.darkroomInfoDatetimeField;
  static const applyDateTimeButtonKey =
      FilmicDarkroomKeys.darkroomInfoApplyDatetimeButton;
  static const dateTimeErrorTextKey =
      FilmicDarkroomKeys.darkroomInfoDatetimeErrorText;

  static const int _minsPerHour = 60, _maxOffsetMins = 840;
  static const int _yearWidth = 4, _twoWidth = 2;
  static const String _pad0 = '0';

  final ScrollController scrollController;
  final FilmicStudioState studioState;
  final FilmicStudioController controller;
  final CapturedFrameRecord? selectedCapture;
  final TextEditingController? deepLinkController;
  final Future<void> Function(Future<bool> share, String failureMessage)?
  onShareOrReportFailure;
  final ValueChanged<String>? onShowError;

  static String _p(int v, [int w = _twoWidth]) =>
      v.toString().padLeft(w, _pad0);

  static ({DateTime civil, String date, String time, String offset})?
  _civilParts(
    DateTime? capturedAt, {
    int? utcOffsetMinutes,
    String? fallbackTimestampIso,
  }) {
    final utc =
        capturedAt?.toUtc() ??
        (fallbackTimestampIso != null
            ? DateTime.tryParse(fallbackTimestampIso)?.toUtc()
            : null);
    if (utc == null) return null;
    final off = (utcOffsetMinutes ?? 0).clamp(-_maxOffsetMins, _maxOffsetMins);
    final c = utc.add(Duration(minutes: off));
    final sgn = off < 0 ? '-' : '+';
    final absM = off.abs();
    return (
      civil: c,
      date: '${_p(c.year, _yearWidth)}-${_p(c.month)}-${_p(c.day)}',
      time: '${_p(c.hour)}:${_p(c.minute)}:${_p(c.second)}',
      offset: '$sgn${_p(absM ~/ _minsPerHour)}:${_p(absM % _minsPerHour)}',
    );
  }

  /// Formats [capturedAt] in calm human-friendly local civil form
  /// (`D Mon YYYY · HH:MM`, e.g. `1 Dec 2026 · 13:29`).
  static String formatCivilCaptureDateTime(
    DateTime? capturedAt, {
    int? utcOffsetMinutes,
    String? fallbackTimestampIso,
  }) {
    final p = _civilParts(
      capturedAt,
      utcOffsetMinutes: utcOffsetMinutes,
      fallbackTimestampIso: fallbackTimestampIso,
    );
    if (p == null) {
      return _SC.darkroomUnknownDateLabel;
    }
    final c = p.civil;
    final month = FilmicDarkroomStrings.shortMonthNames[c.month - 1];
    return '${c.day} $month ${_p(c.year, _yearWidth)}'
        '${_SC.readoutSeparator}${_p(c.hour)}:${_p(c.minute)}';
  }

  /// Formats [capturedAt] for editing (`YYYY-MM-DD HH:MM:SS ±HH:MM`).
  static String formatEditableCaptureDateTime(
    DateTime? capturedAt, {
    int? utcOffsetMinutes,
    String? fallbackTimestampIso,
  }) {
    final p = _civilParts(
      capturedAt,
      utcOffsetMinutes: utcOffsetMinutes,
      fallbackTimestampIso: fallbackTimestampIso,
    );
    return p == null ? '' : '${p.date} ${p.time} ${p.offset}';
  }

  @override
  ConsumerState<DarkroomOverviewInfoSheet> createState() =>
      _DarkroomOverviewInfoSheetState();
}

class _DarkroomOverviewInfoSheetState
    extends ConsumerState<DarkroomOverviewInfoSheet> {
  static const double _metaIconSize = _LC.inlineIconSize;
  static const List<double> _scrollBodyBottomFadeStops = <double>[
    0.0,
    0.0,
    0.94,
    1.0,
  ];

  late final TextEditingController _captionCtrl;
  late final FocusNode _captionFocus;
  late final TextEditingController _dtCtrl;

  String? _boundId, _lastSyncedCaption, _dtError;
  bool _editingDt = false;
  bool _metadataExpanded = false;

  RollItem? get _selection {
    final cur = widget.studioState.selectedRollItem;
    if (cur != null) return cur;
    final p = widget.selectedCapture;
    return p == null
        ? null
        : PhotoRollItem(
            photo: p,
            capturedAt:
                p.capturedAt ??
                DateTime.fromMillisecondsSinceEpoch(0, isUtc: true),
          );
  }

  static String? _capOf(RollItem? s) => switch (s) {
    PhotoRollItem(:final photo) => photo.userCaption,
    final VideoRollItem c => c.userCaption,
    null => null,
  };

  @override
  void initState() {
    super.initState();
    final s = _selection;
    _boundId = s?.id;
    _lastSyncedCaption = _capOf(s);
    _captionCtrl = TextEditingController(text: _lastSyncedCaption ?? '');
    _captionFocus = FocusNode()..addListener(_onCaptionFocus);
    _dtCtrl = TextEditingController();
    _ensureSelectedItemScopesHydrated(s);
  }

  void _ensureSelectedItemScopesHydrated(RollItem? selection) {
    if (selection case PhotoRollItem(:final photo)
        when !photo.isDeveloping &&
            !FilmicStudioController.hasHydratedScopes(photo.summary.scopes)) {
      unawaited(widget.controller.ensureCaptureScopesHydrated(photo.id));
    } else if (selection case final VideoRollItem video
        when video.scopes == null ||
            !FilmicStudioController.hasHydratedScopes(video.scopes!)) {
      unawaited(widget.controller.ensureVideoClipScopesHydrated(video.id));
    }
  }

  @override
  void didUpdateWidget(covariant DarkroomOverviewInfoSheet oldWidget) {
    super.didUpdateWidget(oldWidget);
    final s = _selection;
    _ensureSelectedItemScopesHydrated(s);
    final nextId = s?.id, nextCap = _capOf(s);
    if (nextId != _boundId) {
      _boundId = nextId;
      _lastSyncedCaption = nextCap;
      _captionCtrl.text = nextCap ?? '';
      _editingDt = false;
      _metadataExpanded = false;
      _dtError = null;
    } else if (!_captionFocus.hasFocus && nextCap != _lastSyncedCaption) {
      _lastSyncedCaption = nextCap;
      _captionCtrl.text = nextCap ?? '';
    } else {
      _lastSyncedCaption = nextCap;
    }
  }

  @override
  void dispose() {
    _captionFocus
      ..removeListener(_onCaptionFocus)
      ..dispose();
    _captionCtrl.dispose();
    _dtCtrl.dispose();
    super.dispose();
  }

  bool get _isCaptionDirty =>
      CapturedFrameRecord.normalizeUserCaption(_captionCtrl.text) !=
      _capOf(_selection);

  void _onCaptionFocus() {
    if (!mounted || _captionFocus.hasFocus) return;
    final s = _selection;
    if (s != null && s.id == _boundId && _isCaptionDirty) {
      unawaited(
        widget.controller.updateSelectedRollItemCaption(_captionCtrl.text),
      );
    }
  }

  void _commitCaption() {
    final raw = _captionCtrl.text;
    _captionFocus.unfocus();
    unawaited(widget.controller.updateSelectedRollItemCaption(raw));
  }

  void _toggleDtEditor(DateTime? dt, int? offMins, String? iso) => setState(() {
    _editingDt = !_editingDt;
    _dtError = null;
    if (_editingDt) {
      _dtCtrl.text = DarkroomOverviewInfoSheet.formatEditableCaptureDateTime(
        dt,
        utcOffsetMinutes: offMins,
        fallbackTimestampIso: iso,
      );
    }
  });

  Future<void> _applyDtInput() async {
    final raw = _dtCtrl.text.trim();
    if (raw.isEmpty) {
      setState(() => _dtError = _SC.darkroomDateTimeInvalidInputHint);
      return;
    }
    final ok = await widget.controller
        .updateSelectedRollItemCaptureTimestampInput(raw);
    if (!mounted) return;
    setState(() {
      _editingDt = !ok;
      _dtError = ok ? null : _SC.darkroomDateTimeInvalidInputHint;
    });
  }

  Future<GpsCoordinates?> _requestGps() async {
    final ok = await widget.controller.applyCurrentDeviceGpsToSelectedItem();
    if (!ok || !mounted) return null;
    return switch (ref.read(filmicStudioControllerProvider).selectedRollItem) {
      PhotoRollItem(:final photo) => photo.gps,
      final VideoRollItem c => c.gps,
      null => null,
    };
  }

  InputDecoration _inputDeco(String hint) {
    final border = OutlineInputBorder(
      borderRadius: BorderRadius.circular(_LC.radiusSmall),
      borderSide: BorderSide.none,
    );
    return InputDecoration(
      isDense: true,
      filled: true,
      fillColor: _FC.silverHalidePrimary.withValues(
        alpha: _LC.frostedOverlayInputTintAlpha,
      ),
      hintText: hint,
      hintStyle: _FT.microEngravedStyle.copyWith(color: _FC.seleniumSecondary),
      contentPadding: const EdgeInsets.symmetric(
        horizontal: _LC.space10,
        vertical: _LC.space6,
      ),
      border: border,
      enabledBorder: border,
      focusedBorder: border,
    );
  }

  String? _videoStockName(VideoRollItem? clip) {
    if (clip == null) return null;
    for (final FilmStockPreset p in widget.studioState.filmStockCatalog) {
      if (p.id == clip.stockId) return p.name;
    }
    return clip.stockId.name;
  }

  @override
  Widget build(BuildContext context) {
    final sel = _selection;
    final photo = switch (sel) {
      PhotoRollItem(:final photo) => photo,
      VideoRollItem() || null => null,
    };
    final video = sel is VideoRollItem ? sel : null;
    final dt = photo?.capturedAt ?? video?.capturedAt;
    final offMins = photo?.utcOffsetMinutes ?? video?.utcOffsetMinutes;
    final gps = photo?.gps ?? video?.gps;
    final hasExistingCaption =
        CapturedFrameRecord.normalizeUserCaption(_capOf(sel) ?? '') != null ||
        _captionFocus.hasFocus ||
        _isCaptionDirty;
    final showExpandedMeta =
        _metadataExpanded || _editingDt || hasExistingCaption || gps != null;
    final peers = <GpsCoordinates>[
      for (final f in widget.studioState.capturedRoll)
        if (f.gps != null) f.gps!,
      for (final c in widget.studioState.capturedVideoClips)
        if (c.gps != null) c.gps!,
    ];
    final compactMap =
        MediaQuery.sizeOf(context).height <
        _LC.darkroomCompactMapMaxViewportHeight;
    final activeScopes = photo?.summary.scopes ?? video?.scopes;
    final canRemoveLibraryCopy =
        !kIsWeb &&
        (video != null
            ? widget.studioState.canRemoveSelectedVideoExport
            : widget.studioState.canRemoveSelectedCaptureExport);

    return RawScrollbar(
      controller: widget.scrollController,
      interactive: false,
      thumbColor: _FC.silverHalidePrimary.withValues(
        alpha: _LC.scrollbarThumbAlpha,
      ),
      radius: const Radius.circular(_LC.radiusSharp),
      thickness: _LC.scrollbarThickness,
      thumbVisibility: true,
      child: VerticalEdgeFadeMask(
        stops: _scrollBodyBottomFadeStops,
        child: SingleChildScrollView(
          controller: widget.scrollController,
          primary: false,
          physics: const ClampingScrollPhysics(),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              if (activeScopes != null) ...<Widget>[
                ScopesHudPanel(
                  scopes: activeScopes,
                  activeRecipe: photo?.recipeSnapshot ?? video!.recipeSnapshot,
                  displayMode: widget.studioState.scopeDisplayMode,
                  onSelectDisplayMode: widget.controller.selectScopeDisplayMode,
                  onCalibrateOneShotAwb: null,
                  compact: true,
                ),
                const SizedBox(height: _LC.space2),
              ],
              RawMetadataInspector(
                capture: photo,
                fallbackDngMetadata: widget.studioState.inspectedDngMetadata,
                videoClip: video,
                videoStockLabel: _videoStockName(video),
                showLocationRow: sel == null,
                showExposureSummary: false,
                showDynamicRangeInFocus: activeScopes == null,
              ),
              if (sel != null) ...<Widget>[
                const SizedBox(height: _LC.space2),
                if (showExpandedMeta) ...<Widget>[
                  _buildCaptionAndDateSection(dt, offMins, photo?.timestampIso),
                  const SizedBox(height: _LC.space2),
                  DarkroomLocationMapCard(
                    key: FilmicDarkroomKeys.locationMapCardFor(sel.id),
                    coordinates: gps,
                    rollPeerCoordinates: peers,
                    parseCoordinateInput:
                        widget.controller.parseUserGpsCoordinatesInput,
                    onSaveCoordinates: (c) => unawaited(
                      widget.controller.updateSelectedRollItemLocation(c),
                    ),
                    onRequestCurrentGps: _requestGps,
                    onClearCoordinates: () => unawaited(
                      widget.controller.clearSelectedRollItemLocation(),
                    ),
                    isCompact: compactMap,
                  ),
                ] else
                  _buildCollapsedMetadataSummaryRow(
                    dt,
                    offMins,
                    photo?.timestampIso,
                  ),
                const SizedBox(height: _LC.space6),
                DarkroomFilmSimQuickEditor(
                  studioState: widget.studioState,
                  controller: widget.controller,
                  selection: sel,
                  deepLinkController: widget.deepLinkController,
                  onShareOrReportFailure: widget.onShareOrReportFailure,
                  onShowError: widget.onShowError,
                ),
                if (_shouldShowSourceMasterStrip(
                  photo,
                  video,
                  canRemoveLibraryCopy: canRemoveLibraryCopy,
                )) ...<Widget>[
                  const SizedBox(height: _LC.space6),
                  _buildSourceMasterStrip(
                    photo,
                    video,
                    canRemoveLibraryCopy: canRemoveLibraryCopy,
                  ),
                ],
              ],
              const SizedBox(height: _LC.space16),
            ],
          ),
        ),
      ),
    );
  }

  static bool _shouldShowSourceMasterStrip(
    CapturedFrameRecord? photo,
    VideoRollItem? video, {
    bool canRemoveLibraryCopy = false,
  }) =>
      (photo != null && !photo.isDeveloping && photo.summary.hasNegative) ||
      (video != null && !video.isDeveloping && video.hasLogMaster) ||
      canRemoveLibraryCopy;

  Widget _buildSourceMasterStrip(
    CapturedFrameRecord? photo,
    VideoRollItem? video, {
    required bool canRemoveLibraryCopy,
  }) {
    final isVideo = video != null;
    final hasOriginal = isVideo
        ? (!video.isDeveloping && video.hasLogMaster)
        : (photo != null && !photo.isDeveloping && photo.summary.hasNegative);
    final sourceLabel = isVideo
        ? '${_SC.videoTenBitPrefix}${video.logSourceLabel}${FilmicDarkroomStrings.darkroomLogMasterSuffix}'
        : FilmicDarkroomStrings.darkroomRawMasterPreservedLabel;
    final canNewCopy =
        hasOriginal &&
        (isVideo ? !video.isLogOnly : (photo != null && !photo.isRawOnly));
    final canKeepOnlyOriginal =
        hasOriginal &&
        (isVideo
            ? video.developedVideoPath != null
            : (photo != null && photo.hasRenderedOutput));
    final canPruneRaw =
        !isVideo &&
        photo != null &&
        widget.studioState.canPruneSelectedCaptureRaw;
    final prunableBytes = widget.studioState.selectedCapturePrunableRawBytes;
    final deleteRawLabel = prunableBytes > 0
        ? '${FilmicDarkroomStrings.darkroomDeleteRawShortLabel}'
              '${_SC.readoutSeparator}${FmcByteFormat.formatBytes(prunableBytes)}'
        : FilmicDarkroomStrings.darkroomDeleteRawShortLabel;
    return Padding(
      key: FilmicDarkroomKeys.darkroomInfoSourceMasterSection,
      padding: const EdgeInsets.symmetric(
        horizontal: _LC.space12,
        vertical: _LC.space4,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          if (hasOriginal) ...<Widget>[
            Row(
              children: <Widget>[
                const RawNegativeVectorIcon(
                  size: _LC.menuIconSize,
                  color: _FC.seleniumSecondary,
                ),
                const SizedBox(width: _LC.space6),
                Expanded(
                  child: Text(
                    '${FilmicDarkroomStrings.darkroomSourceMasterHeader}'
                    '${_SC.readoutSeparator}$sourceLabel',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: _FT.captionMonoStyle.copyWith(
                      color: _FC.silverHalidePrimary,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: _LC.space4),
          ],
          Wrap(
            spacing: _LC.space6,
            runSpacing: _LC.space2,
            children: <Widget>[
              if (hasOriginal && !kIsWeb)
                DarkroomActionPill(
                  buttonKey: FilmicDarkroomKeys.darkroomInfoSaveOriginalButton,
                  label: isVideo
                      ? FilmicDarkroomStrings
                            .darkroomSaveOriginalVideoShortLabel
                      : FilmicDarkroomStrings.darkroomSaveOriginalShortLabel,
                  isActive: false,
                  iconWidget: const SaveToLibraryVectorIcon(
                    size: _LC.menuIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () => unawaited(
                    isVideo
                        ? widget.controller.exportSelectedVideoLogMaster(
                            clipId: video.id,
                          )
                        : widget.controller.exportSelectedRawNegative(),
                  ),
                ),
              if (hasOriginal)
                DarkroomActionPill(
                  buttonKey: FilmicDarkroomKeys.darkroomInfoShareOriginalButton,
                  label: FilmicDarkroomStrings.darkroomShareOriginalShortLabel,
                  isActive: false,
                  iconWidget: const ShareVectorIcon(
                    size: _LC.menuIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () {
                    final shareFuture = isVideo
                        ? widget.controller.shareSelectedVideoLogMaster(
                            clipId: video.id,
                          )
                        : widget.controller.shareSelectedRawNegative();
                    final failMsg = isVideo
                        ? FilmicDarkroomStrings.darkroomShareLogFailed
                        : FilmicDarkroomStrings.darkroomShareRawFailed;
                    final reporter = widget.onShareOrReportFailure;
                    unawaited(
                      reporter != null
                          ? reporter(shareFuture, failMsg)
                          : shareFuture,
                    );
                  },
                ),
              if (canNewCopy)
                DarkroomActionPill(
                  buttonKey: FilmicDarkroomKeys.darkroomInfoNewCopyButton,
                  label: FilmicDarkroomStrings.darkroomNewCopyShortLabel,
                  isActive: false,
                  iconWidget: const StackAddRenderVectorIcon(
                    size: _LC.menuIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () => unawaited(
                    isVideo
                        ? widget.controller.duplicateVideoClipAsNewRender(
                            sourceClipId: video.id,
                          )
                        : widget.controller.duplicateCaptureAsNewRender(
                            sourceRenderId: photo!.id,
                          ),
                  ),
                ),
              if (canKeepOnlyOriginal)
                DarkroomActionPill(
                  buttonKey: FilmicDarkroomKeys.darkroomExportRemoveRenderItem,
                  label: isVideo
                      ? StringConstants.darkroomExportRemoveGradeKeepLogLabel
                      : StringConstants.darkroomExportRemoveRenderKeepRawLabel,
                  isActive: false,
                  iconWidget: const RemoveRenderKeepRawVectorIcon(
                    size: _LC.menuIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () => unawaited(
                    isVideo
                        ? widget.controller.removeVideoClipRenderById(video.id)
                        : widget.controller.removeCaptureRenderById(photo!.id),
                  ),
                ),
              if (canPruneRaw)
                DarkroomActionPill(
                  buttonKey: FilmicDarkroomKeys.darkroomExportPruneRawItem,
                  label: deleteRawLabel,
                  isActive: false,
                  iconWidget: const RawNegativePruneVectorIcon(
                    size: _LC.menuIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () => unawaited(
                    widget.controller.pruneCaptureRawNegativeById(photo.id),
                  ),
                ),
              if (canRemoveLibraryCopy)
                DarkroomActionPill(
                  buttonKey: FilmicDarkroomKeys.darkroomExportRemoveExportItem,
                  label:
                      FilmicDarkroomStrings.darkroomRemoveLibraryCopyShortLabel,
                  isActive: false,
                  iconWidget: const UnsaveExportVectorIcon(
                    size: _LC.menuIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () => unawaited(
                    isVideo
                        ? widget.controller.removeVideoClipExportById(video.id)
                        : (photo != null
                              ? widget.controller.removeCaptureExportById(
                                  photo.id,
                                )
                              : Future<void>.value()),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildCollapsedMetadataSummaryRow(
    DateTime? dt,
    int? offMins,
    String? iso,
  ) {
    final civil = DarkroomOverviewInfoSheet.formatCivilCaptureDateTime(
      dt,
      utcOffsetMinutes: offMins,
      fallbackTimestampIso: iso,
    );
    const tabular = <FontFeature>[FontFeature.tabularFigures()];

    return Padding(
      key: FilmicDarkroomKeys.darkroomInfoCollapsedMetadataRow,
      padding: const EdgeInsets.symmetric(
        horizontal: _LC.space4,
        vertical: _LC.space2,
      ),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final isCompactRow =
              constraints.maxWidth <
              AppConstants.regularDarkroomBarWidthThreshold;
          final compactTouchW = isCompactRow
              ? AppConstants.compactDarkroomActionWidth
              : _LC.minTouchTargetSize;
          return Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Align(
                alignment: Alignment.centerLeft,
                child: DarkroomActionPill(
                  buttonKey: DarkroomOverviewInfoSheet.expandCaptionButtonKey,
                  label: _SC.darkroomCaptionInputHint,
                  tooltip: _SC.darkroomCaptionInputHint,
                  isActive: false,
                  iconWidget: const PlusHairlineVectorIcon(
                    size: _metaIconSize,
                    color: _FC.seleniumSecondary,
                  ),
                  onTap: () {
                    setState(() => _metadataExpanded = true);
                    WidgetsBinding.instance.addPostFrameCallback((_) {
                      if (mounted) _captionFocus.requestFocus();
                    });
                  },
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(
                  left: _LC.space8,
                  right: _LC.space4,
                ),
                child: Row(
                  children: <Widget>[
                    Expanded(
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        alignment: Alignment.centerLeft,
                        child: Text(
                          civil,
                          key: DarkroomOverviewInfoSheet.civilDateTimeTextKey,
                          maxLines: 1,
                          style: _FT.captionMonoStyle.copyWith(
                            color: _FC.silverHalidePrimary,
                            fontWeight: FontWeight.w600,
                            fontFeatures: tabular,
                          ),
                        ),
                      ),
                    ),
                    DarkroomActionPill(
                      buttonKey:
                          DarkroomOverviewInfoSheet.editDateTimeButtonKey,
                      label: '',
                      tooltip: _SC.darkroomEditDateTimeTooltip,
                      minTouchWidth: compactTouchW,
                      isActive: _editingDt,
                      iconWidget: DarkroomMetadataVectorIcon(
                        kind: DarkroomMetadataIconKind.clock,
                        size: _metaIconSize,
                        color: _editingDt
                            ? _FC.brassDialAccent
                            : _FC.seleniumSecondary,
                      ),
                      onTap: () => _toggleDtEditor(dt, offMins, iso),
                    ),
                    DarkroomActionPill(
                      buttonKey:
                          DarkroomOverviewInfoSheet.expandLocationButtonKey,
                      label: isCompactRow ? '' : _SC.darkroomLocationShortLabel,
                      tooltip: _SC.darkroomSetLocationTooltip,
                      minTouchWidth: compactTouchW,
                      isActive: false,
                      iconWidget: const DarkroomMetadataVectorIcon(
                        kind: DarkroomMetadataIconKind.locationPin,
                        size: _metaIconSize,
                        color: _FC.seleniumSecondary,
                      ),
                      onTap: () => setState(() => _metadataExpanded = true),
                    ),
                  ],
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _field(
    Key k,
    TextEditingController c,
    String hint,
    ValueChanged<String> onChanged,
    VoidCallback onSub, {
    FocusNode? focus,
  }) => TextField(
    key: k,
    controller: c,
    focusNode: focus,
    maxLines: 1,
    textInputAction: TextInputAction.done,
    onChanged: onChanged,
    onSubmitted: (_) => onSub(),
    style: _FT.captionMonoStyle.copyWith(
      color: _FC.silverHalidePrimary,
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
    ),
    decoration: _inputDeco(hint),
  );

  Widget _buildCaptionAndDateSection(DateTime? dt, int? offMins, String? iso) {
    final clearing =
        CapturedFrameRecord.normalizeUserCaption(_captionCtrl.text) == null;
    final civil = DarkroomOverviewInfoSheet.formatCivilCaptureDateTime(
      dt,
      utcOffsetMinutes: offMins,
      fallbackTimestampIso: iso,
    );
    const tabular = <FontFeature>[FontFeature.tabularFigures()];
    final saveIc = clearing
        ? const ClosePanelVectorIcon(
            size: _LC.rewindPromptDismissIconSize,
            color: _FC.seleniumSecondary,
          )
        : const HudAuxiliaryVectorIcon(
            kind: HudAuxiliaryVectorKind.check,
            size: _LC.space14,
            color: _FC.brassDialAccent,
          );
    final clockIc = DarkroomMetadataVectorIcon(
      kind: DarkroomMetadataIconKind.clock,
      size: _metaIconSize,
      color: _editingDt ? _FC.brassDialAccent : _FC.seleniumSecondary,
    );

    return Padding(
      padding: const EdgeInsets.fromLTRB(
        _LC.space12,
        _LC.space4,
        _LC.space8,
        _LC.space2,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: _field(
                  DarkroomOverviewInfoSheet.captionFieldKey,
                  _captionCtrl,
                  _SC.darkroomCaptionInputHint,
                  (_) => setState(() {}),
                  _commitCaption,
                  focus: _captionFocus,
                ),
              ),
              if (_isCaptionDirty) ...<Widget>[
                const SizedBox(width: _LC.space4),
                DarkroomActionPill(
                  buttonKey: DarkroomOverviewInfoSheet.saveCaptionButtonKey,
                  label: '',
                  tooltip: clearing
                      ? _SC.darkroomClearCaptionTooltip
                      : _SC.darkroomSaveCaptionTooltip,
                  isActive: !clearing,
                  iconWidget: saveIc,
                  onTap: _commitCaption,
                ),
              ],
            ],
          ),
          const SizedBox(height: _LC.space2),
          Row(
            children: <Widget>[
              Expanded(
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  alignment: Alignment.centerLeft,
                  child: Text(
                    civil,
                    key: DarkroomOverviewInfoSheet.civilDateTimeTextKey,
                    maxLines: 1,
                    style: _FT.captionMonoStyle.copyWith(
                      color: _FC.silverHalidePrimary,
                      fontWeight: FontWeight.w600,
                      fontFeatures: tabular,
                    ),
                  ),
                ),
              ),
              DarkroomActionPill(
                buttonKey: DarkroomOverviewInfoSheet.editDateTimeButtonKey,
                label: '',
                tooltip: _SC.darkroomEditDateTimeTooltip,
                isActive: _editingDt,
                iconWidget: clockIc,
                onTap: () => _toggleDtEditor(dt, offMins, iso),
              ),
            ],
          ),
          if (_editingDt) ...<Widget>[
            const SizedBox(height: _LC.space4),
            Row(
              children: <Widget>[
                Expanded(
                  child: _field(
                    DarkroomOverviewInfoSheet.dateTimeFieldKey,
                    _dtCtrl,
                    _SC.darkroomDateTimeInputHint,
                    (_) {
                      if (_dtError != null) setState(() => _dtError = null);
                    },
                    () => unawaited(_applyDtInput()),
                  ),
                ),
                const SizedBox(width: _LC.space4),
                DarkroomActionPill(
                  buttonKey: DarkroomOverviewInfoSheet.applyDateTimeButtonKey,
                  label: _SC.darkroomApplyDateTimeLabel,
                  tooltip: _SC.darkroomApplyDateTimeTooltip,
                  isActive: true,
                  onTap: () => unawaited(_applyDtInput()),
                ),
              ],
            ),
            if (_dtError case final String err)
              Padding(
                padding: const EdgeInsets.only(top: _LC.space4),
                child: Text(
                  err,
                  key: DarkroomOverviewInfoSheet.dateTimeErrorTextKey,
                  style: _FT.microEngravedStyle.copyWith(
                    color: _FC.safelightRedAccent,
                  ),
                ),
              ),
          ],
        ],
      ),
    );
  }
}
