import 'dart:async';

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, kIsWeb, listEquals;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/constants/string_constants.dart';
import '../../core/theme/filmic_colors.dart';
import '../../core/theme/filmic_theme.dart';
import '../../core/widgets/filmic_vector_icons.dart';
import '../../services/gps_location_service.dart';
import '../../services/haptic_service.dart';
import 'darkroom_action_pill.dart';

typedef _LC = LayoutConstants;
typedef _SC = StringConstants;
typedef _FC = FilmicColors;
typedef _FT = FilmicTheme;
typedef _Card = DarkroomLocationMapCard;

/// Translucent cartographic location map & coordinate editor (`S52.1b`).
class DarkroomLocationMapCard extends StatefulWidget {
  const DarkroomLocationMapCard({
    super.key,
    this.coordinates,
    this.rollPeerCoordinates = const <GpsCoordinates>[],
    this.parseCoordinateInput,
    required this.onSaveCoordinates,
    this.onRequestCurrentGps,
    required this.onClearCoordinates,
    this.onOpenExternalMaps,
    this.isCompact = false,
  });

  static const openInMapsButtonKey =
      FilmicDarkroomKeys.darkroomInfoOpenMapsButton;
  static const copyLocationButtonKey =
      FilmicDarkroomKeys.darkroomInfoCopyLocationButton;
  static const editLocationButtonKey =
      FilmicDarkroomKeys.darkroomInfoEditLocationButton;
  static const clearLocationButtonKey =
      FilmicDarkroomKeys.darkroomInfoClearLocationButton;
  static const mapCanvasKey = FilmicDarkroomKeys.darkroomLocationMapCanvas;
  static const locationFieldKey = FilmicDarkroomKeys.darkroomInfoLocationField;
  static const useCurrentGpsButtonKey =
      FilmicDarkroomKeys.darkroomInfoUseCurrentGpsButton;
  static const applyLocationButtonKey =
      FilmicDarkroomKeys.darkroomInfoApplyLocationButton;
  static const validationErrorKey =
      FilmicDarkroomKeys.darkroomInfoLocationErrorText;

  static const int _digits = 4;
  static const double _avoidLeft = 0.45, _avoidBottom = 0.62;
  static const String _sep = ', ';

  final GpsCoordinates? coordinates;
  final List<GpsCoordinates> rollPeerCoordinates;
  final GpsCoordinates? Function(String rawInput)? parseCoordinateInput;
  final ValueChanged<GpsCoordinates> onSaveCoordinates;
  final Future<GpsCoordinates?> Function()? onRequestCurrentGps;
  final VoidCallback onClearCoordinates;
  final ValueChanged<GpsCoordinates>? onOpenExternalMaps;
  final bool isCompact;

  static String formatDecimalPair(GpsCoordinates c) =>
      '${c.latitudeDeg.toStringAsFixed(_digits)}$_sep${c.longitudeDeg.toStringAsFixed(_digits)}';
  static String formatDecimalBadge(GpsCoordinates c) =>
      '${c.latitudeDeg.toStringAsFixed(_digits)}${_SC.degreesSuffix}$_sep${c.longitudeDeg.toStringAsFixed(_digits)}${_SC.degreesSuffix}';

  @override
  State<DarkroomLocationMapCard> createState() =>
      _DarkroomLocationMapCardState();
}

class _DarkroomLocationMapCardState extends State<DarkroomLocationMapCard> {
  late final TextEditingController _ctrl;
  bool _isEditing = false, _isRequestingGps = false;
  GpsCoordinates? _draft;
  String? _error;

  static String _fmt(GpsCoordinates? c) =>
      c != null ? _Card.formatDecimalPair(c) : '';
  static void _haptic() =>
      unawaited(FilmicHapticService.instance.triggerDetent());

  @override
  void initState() {
    super.initState();
    _ctrl = TextEditingController(text: _fmt(widget.coordinates));
  }

  @override
  void didUpdateWidget(covariant DarkroomLocationMapCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.coordinates != oldWidget.coordinates) {
      if (_isEditing) {
        _setEdit(on: false);
      }
      _ctrl.text = _fmt(widget.coordinates);
    }
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  GpsCoordinates? get _pin =>
      _isEditing ? (_draft ?? widget.coordinates) : widget.coordinates;

  void _setEdit({required bool on, GpsCoordinates? draft, bool clr = false}) {
    _isEditing = on;
    _draft = on ? draft : null;
    _error = null;
    if (on) _ctrl.text = _fmt(draft);
    if (clr) _ctrl.clear();
  }

  void _setErr(String msg) => setState(() => _error = msg);

  void _commitAndClose(GpsCoordinates resolved) {
    _haptic();
    setState(() => _setEdit(on: false));
    _ctrl.text = _fmt(resolved);
    widget.onSaveCoordinates(resolved);
  }

  void _handleApplyInput() {
    final raw = _ctrl.text.trim(), draft = _draft;
    final resolved = raw.isEmpty
        ? null
        : (draft != null && raw == _fmt(draft))
        ? draft
        : widget.parseCoordinateInput?.call(raw);
    resolved == null
        ? _setErr(_SC.darkroomLocationInvalidInputHint)
        : _commitAndClose(resolved);
  }

  Future<void> _handleRequestCurrentGps() async {
    final cb = widget.onRequestCurrentGps;
    if (cb == null || _isRequestingGps) return;
    setState(() {
      _isRequestingGps = true;
      _error = null;
    });
    try {
      final gps = await cb();
      if (!mounted) return;
      gps == null
          ? _setErr(_SC.darkroomLocationGpsUnavailableHint)
          : _commitAndClose(gps);
    } finally {
      if (mounted) setState(() => _isRequestingGps = false);
    }
  }

  Future<void> _openInMaps(GpsCoordinates c) async {
    _haptic();
    if (widget.onOpenExternalMaps != null) {
      widget.onOpenExternalMaps!(c);
      return;
    }
    final lat = c.latitudeDeg.toStringAsFixed(6);
    final lon = c.longitudeDeg.toStringAsFixed(6);
    final candidates = <Uri>[
      if (!kIsWeb && defaultTargetPlatform == TargetPlatform.android)
        Uri.parse('geo:$lat,$lon?q=$lat,$lon'),
      if (!kIsWeb &&
          (defaultTargetPlatform == TargetPlatform.iOS ||
              defaultTargetPlatform == TargetPlatform.macOS))
        Uri.parse('https://maps.apple.com/?ll=$lat,$lon&q=$lat,$lon'),
      Uri.parse('https://www.google.com/maps/search/?api=1&query=$lat,$lon'),
      Uri.parse(
        'https://www.openstreetmap.org/?mlat=$lat&mlon=$lon#map=15/$lat/$lon',
      ),
    ];
    for (final uri in candidates) {
      try {
        if (await launchUrl(uri, mode: LaunchMode.externalApplication)) {
          return;
        }
      } on Object catch (err) {
        debugPrint(
          'DarkroomLocationMapCard: launchUrl(${uri.scheme}://${uri.host}) failed: $err',
        );
      }
    }
    if (mounted) {
      ScaffoldMessenger.maybeOf(context)?.showSnackBar(
        SnackBar(
          backgroundColor: _FC.safelightRedAccent,
          behavior: SnackBarBehavior.floating,
          duration: const Duration(seconds: _LC.errorSnackBarDurationSeconds),
          content: Text(
            _SC.couldNotOpenLinkMessage,
            style: _FT.captionMonoStyle.copyWith(
              color: _FC.silverHalidePrimary,
              fontWeight: FontWeight.w600,
            ),
          ),
        ),
      );
    }
  }

  void _onTapCanvas(Offset pos, Size s) {
    final existing = widget.coordinates;
    if (!_isEditing && existing != null) {
      unawaited(_openInMaps(existing));
      return;
    }
    _haptic();
    setState(
      () => _setEdit(
        on: true,
        draft: FilmicCartographicMapPainter.offsetToCoordinates(
          pos,
          s,
          altitudeM: widget.coordinates?.altitudeM,
        ),
      ),
    );
  }

  void _onTextChanged(String raw) {
    final parsed = widget.parseCoordinateInput?.call(raw.trim());
    setState(() {
      _error = null;
      if (parsed != null) _draft = parsed;
    });
  }

  Widget _pill(
    Key k,
    String tip,
    VoidCallback fn, {
    String lbl = '',
    Widget? ic,
    bool on = false,
    Color? col,
  }) => DarkroomActionPill(
    buttonKey: k,
    label: lbl,
    tooltip: tip,
    isActive: on,
    accentColor: col,
    iconWidget: ic,
    onTap: fn,
  );

  @override
  Widget build(BuildContext context) {
    final mapH = widget.isCompact
        ? _LC.locationMapCanvasHeightCompact
        : _LC.locationMapCanvasHeight;
    final vTop = widget.isCompact ? _LC.space2 : _LC.space4;
    final vBottom = widget.isCompact ? _LC.space4 : _LC.space6;
    return Padding(
      padding: EdgeInsets.fromLTRB(_LC.space12, vTop, _LC.space12, vBottom),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _buildHeaderRow(widget.coordinates),
          const SizedBox(height: _LC.space4),
          _buildMapCanvas(_pin, mapH),
          if (_isEditing) ...<Widget>[
            const SizedBox(height: _LC.space6),
            _buildEditorSection(),
          ],
        ],
      ),
    );
  }

  void _onCopy(GpsCoordinates c) {
    _haptic();
    unawaited(Clipboard.setData(ClipboardData(text: _fmt(c))));
  }

  void _onClear() {
    _haptic();
    setState(() => _setEdit(on: false, clr: true));
    widget.onClearCoordinates();
  }

  Widget _buildHeaderRow(GpsCoordinates? coords) {
    final has = coords != null;
    const sz = _LC.locationMapActionIconSize;
    const muted = _FC.seleniumSecondary, accent = _FC.brassDialAccent;
    final editTip = has
        ? _SC.darkroomEditLocationTooltip
        : _SC.darkroomSetLocationTooltip;
    final label = has ? formatGpsDms(coords) : _SC.darkroomNoLocationLabel;
    final labelStyle = _FT.captionMonoStyle.copyWith(
      color: has ? _FC.silverHalidePrimary : _FC.engravingMuted,
      fontWeight: has ? FontWeight.w600 : FontWeight.w500,
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Row(
          children: <Widget>[
            const DarkroomMetadataVectorIcon(
              kind: DarkroomMetadataIconKind.compass,
              size: _LC.locationMapHeaderIconSize,
              color: muted,
            ),
            const SizedBox(width: _LC.space6),
            Text(
              _SC.darkroomLocationSectionHeader,
              style: _FT.microEngravedStyle.copyWith(
                color: muted,
                fontWeight: FontWeight.w700,
                letterSpacing: _LC.headerLetterSpacing,
              ),
            ),
            const Spacer(),
            if (has)
              _pill(
                _Card.openInMapsButtonKey,
                _SC.darkroomOpenInMapsTooltip,
                () => unawaited(_openInMaps(coords)),
                ic: const DarkroomMetadataVectorIcon(
                  kind: DarkroomMetadataIconKind.externalMaps,
                  size: sz,
                  color: muted,
                ),
              ),
            if (has)
              _pill(
                _Card.copyLocationButtonKey,
                _SC.darkroomCopyLocationTooltip,
                () => _onCopy(coords),
                ic: const DarkroomMetadataVectorIcon(
                  kind: DarkroomMetadataIconKind.copyCoordinates,
                  size: sz,
                  color: muted,
                ),
              ),
            _pill(
              _Card.editLocationButtonKey,
              editTip,
              () {
                _haptic();
                setState(
                  () => _setEdit(on: !_isEditing, draft: widget.coordinates),
                );
              },
              on: _isEditing,
              ic: DarkroomMetadataVectorIcon(
                kind: DarkroomMetadataIconKind.targetReticle,
                size: sz,
                color: _isEditing ? accent : muted,
              ),
            ),
            if (has)
              _pill(
                _Card.clearLocationButtonKey,
                _SC.darkroomClearLocationTooltip,
                _onClear,
                ic: const ClosePanelVectorIcon(
                  size: _LC.rewindPromptDismissIconSize,
                  color: muted,
                ),
              ),
          ],
        ),
        Text(
          label,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: labelStyle,
        ),
      ],
    );
  }

  Widget _buildMapOverlay(GpsCoordinates? pin, BorderRadius radius, bool top) {
    final badgeBox = BoxDecoration(
      color: _FC.obsidianChassis.withValues(alpha: _LC.locationMapBadgeBgAlpha),
      borderRadius: BorderRadius.circular(_LC.radiusPill),
    );
    final badgeStyle = _FT.microEngravedStyle.copyWith(
      color: _FC.silverHalidePrimary,
      fontWeight: FontWeight.w600,
    );
    return DecoratedBox(
      decoration: BoxDecoration(
        color: _FC.obsidianChassis.withValues(
          alpha: _LC.frostedOverlayInnerRowTintAlpha,
        ),
        borderRadius: radius,
      ),
      child: ClipRRect(
        borderRadius: radius,
        child: Stack(
          fit: StackFit.expand,
          children: <Widget>[
            CustomPaint(
              painter: FilmicCartographicMapPainter(
                activeCoordinates: pin,
                peerCoordinates: widget.rollPeerCoordinates,
              ),
            ),
            if (pin != null)
              Align(
                alignment: top ? Alignment.topLeft : Alignment.bottomLeft,
                child: Container(
                  margin: const EdgeInsets.all(_LC.space6),
                  padding: const EdgeInsets.symmetric(
                    horizontal: _LC.space8,
                    vertical: _LC.space2,
                  ),
                  decoration: badgeBox,
                  child: Text(_Card.formatDecimalBadge(pin), style: badgeStyle),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildMapCanvas(GpsCoordinates? activePin, double mapHeight) {
    final radius = BorderRadius.circular(_LC.radiusMedium);
    return SizedBox(
      height: mapHeight,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final s = Size(constraints.maxWidth, mapHeight);
          final p = activePin != null
              ? FilmicCartographicMapPainter.coordinatesToOffset(activePin, s)
              : null;
          final top =
              p != null &&
              p.dx < s.width * _Card._avoidLeft &&
              p.dy > s.height * _Card._avoidBottom;
          return GestureDetector(
            key: _Card.mapCanvasKey,
            behavior: HitTestBehavior.opaque,
            onTapUp: (d) => _onTapCanvas(d.localPosition, s),
            child: _buildMapOverlay(activePin, radius, top),
          );
        },
      ),
    );
  }

  InputDecoration get _fieldDeco {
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
      hintText: _SC.darkroomLocationInputHint,
      hintStyle: _FT.microEngravedStyle,
      contentPadding: const EdgeInsets.all(_LC.space8),
      border: border,
      enabledBorder: border,
      focusedBorder: border,
    );
  }

  Widget _buildEditorSection() {
    final gpsBtn = widget.onRequestCurrentGps == null
        ? null
        : _pill(
            _Card.useCurrentGpsButtonKey,
            _SC.darkroomUseCurrentGpsTooltip,
            () => unawaited(_handleRequestCurrentGps()),
            lbl: _SC.darkroomUseCurrentGpsLabel,
            on: true,
            col: _FC.silverHalidePrimary,
          );
    final field = TextField(
      key: _Card.locationFieldKey,
      controller: _ctrl,
      onChanged: _onTextChanged,
      onSubmitted: (_) => _handleApplyInput(),
      style: _FT.captionMonoStyle.copyWith(color: _FC.silverHalidePrimary),
      decoration: _fieldDeco,
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Row(
          children: <Widget>[
            Expanded(child: field),
            if (gpsBtn != null) ...<Widget>[
              const SizedBox(width: _LC.space4),
              gpsBtn,
            ],
            const SizedBox(width: _LC.space4),
            _pill(
              _Card.applyLocationButtonKey,
              _SC.darkroomApplyLocationTooltip,
              _handleApplyInput,
              lbl: _SC.darkroomApplyLocationLabel,
              on: true,
            ),
          ],
        ),
        if (_error case final String err)
          Padding(
            padding: const EdgeInsets.only(top: _LC.space4),
            child: Text(
              err,
              key: _Card.validationErrorKey,
              style: _FT.microEngravedStyle.copyWith(
                color: _FC.safelightRedAccent,
              ),
            ),
          ),
      ],
    );
  }
}

/// Pure vector Equirectangular world continental coastline, graticule, roll
/// peer dot, and brass rangefinder pin `CustomPainter` with zero network I/O.
class FilmicCartographicMapPainter extends CustomPainter {
  const FilmicCartographicMapPainter({
    this.activeCoordinates,
    this.peerCoordinates = const <GpsCoordinates>[],
  });

  final GpsCoordinates? activeCoordinates;
  final List<GpsCoordinates> peerCoordinates;

  static const double _minLat = -90.0, _maxLat = 90.0, _latSpan = 180.0;
  static const double _minLon = -180.0, _maxLon = 180.0, _lonSpan = 360.0;
  static const double _round4Dp = 10000.0, _samePinEps = 1e-4, _pinW = 1.15;
  static const double _gridW = 0.6, _primeW = 0.75, _coastW = 0.85;
  static const String _graticuleSvgPath =
      'M 0 30 H 360 M 0 60 H 360 M 0 120 H 360 M 0 150 H 360 M 60 0 V 180 M 120 0 V 180 M 240 0 V 180 M 300 0 V 180';
  static const String _primeAxesSvgPath =
      'M 0 90 H 8 M 16 90 H 24 M 32 90 H 40 M 48 90 H 56 M 64 90 H 72 M 80 90 H 88 M 96 90 H 104 M 112 90 H 120 M 128 90 H 136 M 144 90 H 152 M 160 90 H 168 M 176 90 H 184 M 192 90 H 200 M 208 90 H 216 M 224 90 H 232 M 240 90 H 248 M 256 90 H 264 M 272 90 H 280 M 288 90 H 296 M 304 90 H 312 M 320 90 H 328 M 336 90 H 344 M 352 90 H 360 M 180 0 V 8 M 180 16 V 24 M 180 32 V 40 M 180 48 V 56 M 180 64 V 72 M 180 80 V 88 M 180 96 V 104 M 180 112 V 120 M 180 128 V 136 M 180 144 V 152 M 180 160 V 168 M 180 176 V 180';
  static const String _worldCoastSvgPath =
      'M 12 24 L 22 19 L 36 19 L 52 21 L 70 18 L 88 22 L 96 26 L 95 35 L 86 38 L 84 31 L 76 31 L 78 39 L 94 42 L 106 31 L 116 34 L 125 41 L 117 45 L 109 48 L 105 53 L 100 58 L 99 65 L 97 61 L 91 60 L 84 61 L 82 67 L 89 69 L 92 67 L 94 71 L 97 76 L 102 81 L 98 82 L 91 77 L 83 73 L 75 68 L 69 59 L 71 67 L 66 60 L 62 52 L 56 41 L 52 33 L 38 30 L 28 32 L 18 35 L 14 29 Z '
      'M 72 15 L 88 13 L 102 16 L 98 22 L 82 20 Z '
      'M 96 67 L 104 68 L 106 70 L 98 69 Z M 108 70 L 114 70 L 113 72 L 108 71 Z '
      'M 108 11 L 132 8 L 156 11 L 162 17 L 154 24 L 138 30 L 132 28 L 125 20 L 114 16 Z '
      'M 156 25 L 165 24 L 166 27 L 157 27 Z '
      'M 102 81 L 110 78 L 120 81 L 129 88 L 140 93 L 145 98 L 143 106 L 136 114 L 128 122 L 121 129 L 115 137 L 112 145 L 108 143 L 107 134 L 109 118 L 109 107 L 102 98 L 99 88 Z '
      'M 174 39 L 175 31 L 179 31 L 181 37 L 180 40 Z M 169 38 L 170 35 L 173 35 L 172 38 Z '
      'M 171 53 L 171 47 L 176 46 L 175 42 L 181 40 L 186 37 L 189 34 L 185 29 L 186 22 L 196 18 L 208 19 L 211 25 L 204 31 L 201 26 L 196 31 L 195 36 L 202 36 L 208 32 L 222 20 L 246 17 L 274 14 L 306 16 L 336 19 L 358 23 L 348 29 L 340 33 L 338 40 L 334 38 L 334 31 L 324 34 L 316 42 L 312 49 L 309 55 L 306 55 L 305 50 L 300 49 L 297 53 L 302 58 L 301 64 L 295 69 L 288 71 L 289 77 L 285 82 L 281 78 L 281 86 L 284 89 L 281 90 L 278 83 L 276 74 L 270 68 L 264 71 L 259 79 L 257 83 L 253 77 L 250 69 L 246 65 L 238 64 L 231 61 L 229 64 L 235 67 L 239 71 L 232 76 L 224 78 L 220 71 L 215 62 L 214 56 L 220 53 L 216 48 L 209 49 L 206 53 L 203 55 L 200 50 L 196 45 L 193 46 L 197 51 L 195 54 L 191 49 L 188 45 L 183 46 L 181 51 L 176 53 Z '
      'M 173 55 L 183 54 L 190 54 L 192 58 L 202 59 L 212 60 L 219 72 L 224 79 L 231 79 L 227 86 L 220 95 L 219 104 L 213 114 L 206 124 L 198 124 L 194 114 L 192 103 L 192 94 L 189 86 L 181 85 L 172 85 L 165 80 L 163 72 L 165 64 L 170 58 Z '
      'M 224 115 L 225 104 L 229 102 L 228 114 Z M 260 82 L 262 82 L 262 85 L 260 85 Z '
      'M 318 44 L 323 45 L 322 48 L 317 47 Z M 310 58 L 315 54 L 319 49 L 321 51 L 317 56 L 311 60 Z '
      'M 300 65 L 302 65 L 302 68 L 300 68 Z M 301 72 L 304 73 L 306 82 L 302 83 L 300 77 Z '
      'M 275 85 L 284 94 L 282 96 L 274 88 Z M 285 96 L 296 98 L 296 99 L 285 98 Z '
      'M 290 86 L 297 84 L 298 91 L 291 92 Z M 300 89 L 305 89 L 304 94 L 300 94 Z '
      'M 312 91 L 324 94 L 332 99 L 326 100 L 315 96 Z '
      'M 294 113 L 301 106 L 310 102 L 315 105 L 321 101 L 326 107 L 333 116 L 332 124 L 326 128 L 319 127 L 313 123 L 304 123 L 295 124 L 293 118 Z '
      'M 325 131 L 328 131 L 327 134 L 325 133 Z '
      'M 353 124 L 357 128 L 355 131 L 352 128 Z M 346 136 L 351 131 L 353 133 L 348 138 Z';

  static Paint _fill(Color c, double a) =>
      Paint()..color = c.withValues(alpha: a);
  static Paint _stroke(Color c, double a, double w) => Paint()
    ..color = c.withValues(alpha: a)
    ..style = PaintingStyle.stroke
    ..strokeWidth = w
    ..strokeJoin = StrokeJoin.round
    ..strokeCap = StrokeCap.round;

  static Offset coordinatesToOffset(GpsCoordinates c, Size s) => Offset(
    ((c.longitudeDeg.clamp(_minLon, _maxLon) + _maxLon) / _lonSpan) * s.width,
    ((_maxLat - c.latitudeDeg.clamp(_minLat, _maxLat)) / _latSpan) * s.height,
  );

  static GpsCoordinates offsetToCoordinates(
    Offset pos,
    Size s, {
    double? altitudeM,
  }) {
    final nx = s.width > 0.0 ? (pos.dx / s.width).clamp(0.0, 1.0) : 0.5;
    final ny = s.height > 0.0 ? (pos.dy / s.height).clamp(0.0, 1.0) : 0.5;
    final lon =
        (((nx * _lonSpan + _minLon) * _round4Dp).roundToDouble() / _round4Dp)
            .clamp(_minLon, _maxLon);
    final lat =
        (((_maxLat - ny * _latSpan) * _round4Dp).roundToDouble() / _round4Dp)
            .clamp(_minLat, _maxLat);
    return GpsCoordinates(
      latitudeDeg: lat,
      longitudeDeg: lon,
      altitudeM: altitudeM,
    );
  }

  @override
  void paint(Canvas canvas, Size s) {
    if (s.width <= 0.0 || s.height <= 0.0) return;
    const silver = _FC.silverHalidePrimary, brass = _FC.brassDialAccent;
    final eq = Size(s.width, s.height * 2.0);
    Path sc(String d) =>
        FilmicSvgPathSpecs.parseToScaledPath(d, eq, viewBox: _lonSpan);
    canvas.drawPath(
      sc(_graticuleSvgPath),
      _stroke(silver, _LC.locationMapGraticuleAlpha, _gridW),
    );
    canvas.drawPath(
      sc(_primeAxesSvgPath),
      _stroke(silver, _LC.locationMapPrimeAxisAlpha, _primeW),
    );
    final coast = sc(_worldCoastSvgPath);
    canvas.drawPath(coast, _fill(silver, _LC.locationMapLandmassFillAlpha));
    canvas.drawPath(
      coast,
      _stroke(silver, _LC.locationMapCoastlineStrokeAlpha, _coastW),
    );
    final active = activeCoordinates;
    final peerPaint = _fill(silver, _LC.locationMapPeerPinAlpha);
    for (final p in peerCoordinates) {
      if (active == null ||
          (p.latitudeDeg - active.latitudeDeg).abs() > _samePinEps ||
          (p.longitudeDeg - active.longitudeDeg).abs() > _samePinEps) {
        canvas.drawCircle(
          coordinatesToOffset(p, s),
          _LC.locationMapPeerPinRadius,
          peerPaint,
        );
      }
    }
    if (active != null) {
      final c = coordinatesToOffset(active, s);
      const r = _LC.locationMapActiveRingRadius;
      const rt = r + _LC.locationMapActiveTickLength;
      canvas.drawCircle(
        c,
        _LC.locationMapActivePinGlowRadius,
        _fill(brass, _LC.locationMapActivePinGlowAlpha),
      );
      final ring = _stroke(brass, 1.0, _pinW);
      canvas.drawCircle(c, r, ring);
      canvas.drawLine(Offset(c.dx, c.dy - rt), Offset(c.dx, c.dy - r), ring);
      canvas.drawLine(Offset(c.dx, c.dy + r), Offset(c.dx, c.dy + rt), ring);
      canvas.drawLine(Offset(c.dx - rt, c.dy), Offset(c.dx - r, c.dy), ring);
      canvas.drawLine(Offset(c.dx + r, c.dy), Offset(c.dx + rt, c.dy), ring);
      canvas.drawCircle(
        c,
        _LC.locationMapActiveDotRadius,
        Paint()..color = brass,
      );
    }
  }

  @override
  bool shouldRepaint(covariant FilmicCartographicMapPainter oldDelegate) =>
      oldDelegate.activeCoordinates != activeCoordinates ||
      !listEquals(oldDelegate.peerCoordinates, peerCoordinates);
}
