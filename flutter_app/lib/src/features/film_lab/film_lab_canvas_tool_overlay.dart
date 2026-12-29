import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../core/constants/app_constants.dart';
import '../../core/constants/grading_tools_constants.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/recipe_extensions.dart';
import '../../core/utils/error_sanitizer.dart';
import '../../rust/recipe.dart';
import '../../services/filmic_bridge_grading_tools.dart';
import '../../services/filmic_bridge_service.dart';
import '../../services/native_rust_offload.dart';
import 'film_lab_canvas_mask_painters.dart';
import 'film_lab_canvas_tool_bar.dart';
import 'film_lab_canvas_tool_state.dart';
import 'film_lab_interactive_edit_scope.dart';
import 'optics_perspective_and_format_widgets.dart';

export 'film_lab_canvas_tool_state.dart';

SampledPhotoColor Function() _buildSampleColorTask(
  Uint8List b,
  double x,
  double y,
) =>
    () {
      FilmicBridgeService.noteDecodedPhotoCacheWrite();
      return const FilmicBridgeService()
          .samplePhotoColorAndWb(photoBytes: b, normX: x, normY: y);
    };

SpotHealOffsetSuggestion Function() _buildSpotSourceTask(
  Uint8List b,
  double sx,
  double sy,
  double ex,
  double ey,
  double r,
) =>
    () {
      FilmicBridgeService.noteDecodedPhotoCacheWrite();
      return const FilmicBridgeService().suggestSpotHealSource(
        photoBytes: b,
        startX: sx,
        startY: sy,
        endX: ex,
        endY: ey,
        radius: r,
      );
    };

enum _SpotDragKind { none, newStroke, moveSource }

enum _LinearDragTarget { none, start, end, fresh }

enum _RadialDragTarget { none, center, rim, fresh }

/// Interactive normalized `[0..1]` overlay fitted directly over the graded photo
/// rect inside `FilmLabWorkspacePreviewStack`.
class FilmLabCanvasToolOverlay extends StatefulWidget {
  const FilmLabCanvasToolOverlay({
    super.key,
    required this.recipe,
    required this.gradedBytes,
    required this.ungradedBytes,
    required this.onUpdateRecipe,
    this.toolNotifier,
    this.colorSampler,
    this.spotSourceSuggester,
    this.showFloatingBar = true,
    this.labelCounterQuarterTurns = 0,
  });

  final FilmRecipe recipe;
  final Uint8List gradedBytes;
  final Uint8List ungradedBytes;
  final ValueChanged<FilmRecipe> onUpdateRecipe;
  final ValueNotifier<FilmLabCanvasToolState>? toolNotifier;
  final CanvasColorSampler? colorSampler;
  final CanvasSpotSourceSuggester? spotSourceSuggester;
  final bool showFloatingBar;

  /// Counter-rotation applied to text/loupe labels when this overlay is rotated
  /// with a world-locked live camera image inside a sideways-rotated stage.
  final int labelCounterQuarterTurns;

  @override
  State<FilmLabCanvasToolOverlay> createState() =>
      _FilmLabCanvasToolOverlayState();
}

class _FilmLabCanvasToolOverlayState extends State<FilmLabCanvasToolOverlay> {
  static const double _sourceHitSlopDp = 24.0;
  static const double _handleHitSlopDp = 28.0;
  static const double _seedPinHitSlopDp = 20.0;
  static const double _minHorizonLinePx = 8.0;
  static const double _fallbackOffsetDx = 0.08;

  Offset? _loupeNormalized;
  SampledPhotoColor? _sampledPreview;
  bool _sampleInFlight = false;
  (FilmLabCanvasToolMode, Offset)? _pendingSampleRequest;
  int _sampleGeneration = 0;
  _SpotDragKind _spotDragKind = _SpotDragKind.none;
  int? _draggingSourceIndex;
  Offset? _draftStartNorm;
  Offset? _draftEndNorm;
  _LinearDragTarget _linearDrag = _LinearDragTarget.none;
  _RadialDragTarget _radialDrag = _RadialDragTarget.none;
  Offset? _horizonStartNorm;
  Offset? _horizonEndNorm;
  bool _canvasScrubActive = false;

  void _beginCanvasScrub() {
    if (_canvasScrubActive) {
      return;
    }
    _canvasScrubActive = true;
    FilmLabInteractiveEditTracker.begin(FilmLabInteractiveEditKind.hueRangeBar);
  }

  void _endCanvasScrub() {
    if (!_canvasScrubActive) {
      return;
    }
    _canvasScrubActive = false;
    FilmLabInteractiveEditTracker.end(FilmLabInteractiveEditKind.hueRangeBar);
  }

  @override
  void dispose() {
    _endCanvasScrub();
    super.dispose();
  }

  ValueNotifier<FilmLabCanvasToolState> get _notifier =>
      widget.toolNotifier ?? filmLabCanvasToolNotifier;

  void _setBannerError(Object error) {
    final message = FilmicErrorSanitizer.sanitize(error);
    if (_notifier.value.errorMessage != message) {
      _notifier.value = _notifier.value.copyWith(errorMessage: message);
    }
  }

  void _setHorizonPreviewDelta(double? deltaDeg) {
    if (_notifier.value.horizonPreviewDeltaDeg != deltaDeg) {
      _notifier.value = deltaDeg == null
          ? _notifier.value.copyWith(clearHorizonPreview: true)
          : _notifier.value.copyWith(horizonPreviewDeltaDeg: deltaDeg);
    }
  }

  Uint8List _bytesForMode(FilmLabCanvasToolMode mode) {
    if (mode == FilmLabCanvasToolMode.wbEyedropper &&
        widget.ungradedBytes.isNotEmpty) {
      return widget.ungradedBytes;
    }
    if (widget.gradedBytes.isNotEmpty) {
      return widget.gradedBytes;
    }
    return widget.ungradedBytes;
  }

  Offset _toNormalized(Offset local, Size size) {
    final w = size.width <= 0.0 ? 1.0 : size.width;
    final h = size.height <= 0.0 ? 1.0 : size.height;
    return Offset(
      (local.dx / w).clamp(0.0, 1.0),
      (local.dy / h).clamp(0.0, 1.0),
    );
  }

  int? _activeLayerIndex(FilmLabCanvasToolState toolState) {
    final layers = widget.recipe.localLayers;
    if (layers.isEmpty) {
      return null;
    }
    return toolState.selectedMaskIndex.clamp(0, layers.length - 1);
  }

  void _updateLayerAt(int idx, LocalAdjustmentLayer updatedLayer) {
    final layers = List<LocalAdjustmentLayer>.of(widget.recipe.localLayers);
    if (idx < 0 || idx >= layers.length) {
      return;
    }
    layers[idx] = updatedLayer;
    widget.onUpdateRecipe(widget.recipe.copyWith(localLayers: layers));
  }

  SampledPhotoColor? _sampleColor(
    FilmLabCanvasToolMode mode,
    Offset norm,
  ) {
    final bytes = _bytesForMode(mode);
    if (bytes.isEmpty) {
      return null;
    }
    if (widget.colorSampler != null) {
      return widget.colorSampler!(bytes, norm.dx, norm.dy);
    }
    if (!FilmicBridgeService.isInitialized) {
      return null;
    }
    try {
      FilmicBridgeService.noteDecodedPhotoCacheWrite();
      return const FilmicBridgeService().samplePhotoColorAndWb(
        photoBytes: bytes,
        normX: norm.dx,
        normY: norm.dy,
      );
    } on Object catch (err) {
      debugPrint('FilmLabCanvasToolOverlay: color sample failed: $err');
      _setBannerError(err);
      return null;
    }
  }

  void _updateSamplerLoupe(
    FilmLabCanvasToolMode mode,
    Offset local,
    Size size,
  ) {
    final norm = _toNormalized(local, size);
    if (widget.colorSampler != null || isNativeRustOffloadSynchronous) {
      final sampled = _sampleColor(mode, norm);
      setState(() {
        _loupeNormalized = norm;
        _sampledPreview = sampled;
      });
      return;
    }
    setState(() => _loupeNormalized = norm);
    _pendingSampleRequest = (mode, norm);
    if (!_sampleInFlight) {
      unawaited(_drainAsyncColorSamples(_sampleGeneration));
    }
  }

  Future<void> _drainAsyncColorSamples(int generation) async {
    _sampleInFlight = true;
    try {
      while (mounted &&
          generation == _sampleGeneration &&
          _pendingSampleRequest != null) {
        final (mode, norm) = _pendingSampleRequest!;
        _pendingSampleRequest = null;
        final bytes = _bytesForMode(mode);
        if (bytes.isEmpty || !FilmicBridgeService.isInitialized) {
          continue;
        }
        try {
          final sampled = await runNativeRustOffload(
            _buildSampleColorTask(bytes, norm.dx, norm.dy),
          );
          if (mounted &&
              generation == _sampleGeneration &&
              _loupeNormalized != null) {
            setState(() => _sampledPreview = sampled);
          }
        } on Object catch (err) {
          debugPrint(
            'FilmLabCanvasToolOverlay: async color sample failed: $err',
          );
          if (mounted) {
            _setBannerError(err);
          }
        }
      }
    } finally {
      _sampleInFlight = false;
    }
  }

  void _commitSamplerLoupe(FilmLabCanvasToolMode mode) {
    _sampleGeneration += 1;
    _pendingSampleRequest = null;
    final sampled = _sampledPreview;
    setState(() {
      _loupeNormalized = null;
      _sampledPreview = null;
    });
    if (sampled == null) {
      return;
    }
    if (mode == FilmLabCanvasToolMode.wbEyedropper) {
      widget.onUpdateRecipe(
        widget.recipe.copyWith(
          smartAwb: false,
          temperature: sampled.suggestedTemperatureK,
          tint: sampled.suggestedTint,
        ),
      );
      _notifier.value = _notifier.value.copyWith(
        mode: FilmLabCanvasToolMode.none,
        clearErrorMessage: true,
      );
      return;
    }
    if (mode == FilmLabCanvasToolMode.colorSlicePicker) {
      final existing = List<TargetedColorSlice>.of(widget.recipe.colorSlices);
      final newSlice = TargetedColorSlice(
        targetHueDeg: sampled.oklchHDeg,
        targetChroma: sampled.oklchC,
        targetLightness: sampled.oklchL,
        smoothnessDeg: GradingToolsBounds.defaultSliceSmoothnessDeg,
        hueShiftDeg: 0.0,
        saturationDelta: 0.0,
        lightnessDelta: 0.0,
        uniformity: 0.0,
        isolateRangePreview: false,
      );
      final int targetIndex;
      if (existing.length < GradingToolsBounds.maxTargetedColorSlices) {
        existing.add(newSlice);
        targetIndex = existing.length - 1;
      } else {
        targetIndex =
            _notifier.value.selectedSliceIndex.clamp(0, existing.length - 1);
        existing[targetIndex] = newSlice;
      }
      widget.onUpdateRecipe(widget.recipe.copyWith(colorSlices: existing));
      _notifier.value = _notifier.value.copyWith(
        mode: FilmLabCanvasToolMode.none,
        selectedSliceIndex: targetIndex,
        clearErrorMessage: true,
      );
    }
  }

  void _onMagicMaskTap(Offset local, Size size, FilmLabCanvasToolState state) {
    final idx = _activeLayerIndex(state);
    if (idx == null) {
      return;
    }
    final layer = widget.recipe.localLayers[idx];
    final seeds = List<MagicMaskSeed>.of(layer.seeds);
    for (var i = seeds.length - 1; i >= 0; i--) {
      final px = Offset(seeds[i].x * size.width, seeds[i].y * size.height);
      if ((local - px).distance <= _seedPinHitSlopDp) {
        seeds.removeAt(i);
        _updateLayerAt(idx, layer.copyWith(seeds: seeds));
        return;
      }
    }
    final norm = _toNormalized(local, size);
    final seed = MagicMaskSeed(
      x: norm.dx,
      y: norm.dy,
      isPositive: state.magicSeedPositive,
    );
    if (seeds.length >= GradingToolsBounds.maxMagicMaskSeeds) {
      seeds[seeds.length - 1] = seed;
    } else {
      seeds.add(seed);
    }
    _updateLayerAt(idx, layer.copyWith(seeds: seeds));
  }

  void _onLinearDown(Offset local, Size size, FilmLabCanvasToolState state) {
    final idx = _activeLayerIndex(state);
    if (idx == null) {
      return;
    }
    final layer = widget.recipe.localLayers[idx];
    _beginCanvasScrub();
    final startPx =
        Offset(layer.startX * size.width, layer.startY * size.height);
    final endPx = Offset(layer.endX * size.width, layer.endY * size.height);
    if ((local - startPx).distance <= _handleHitSlopDp) {
      _linearDrag = _LinearDragTarget.start;
      return;
    }
    if ((local - endPx).distance <= _handleHitSlopDp) {
      _linearDrag = _LinearDragTarget.end;
      return;
    }
    _linearDrag = _LinearDragTarget.fresh;
    final norm = _toNormalized(local, size);
    _updateLayerAt(
      idx,
      layer.copyWith(
        startX: norm.dx,
        startY: norm.dy,
        endX: norm.dx,
        endY: (norm.dy + 0.15).clamp(0.0, 1.0),
      ),
    );
  }

  void _endLinearDrag() {
    _linearDrag = _LinearDragTarget.none;
    _endCanvasScrub();
  }

  void _onLinearMove(Offset local, Size size, FilmLabCanvasToolState state) {
    final idx = _activeLayerIndex(state);
    if (idx == null || _linearDrag == _LinearDragTarget.none) {
      return;
    }
    final layer = widget.recipe.localLayers[idx];
    final norm = _toNormalized(local, size);
    if (_linearDrag == _LinearDragTarget.start) {
      _updateLayerAt(idx, layer.copyWith(startX: norm.dx, startY: norm.dy));
    } else {
      _updateLayerAt(idx, layer.copyWith(endX: norm.dx, endY: norm.dy));
    }
  }

  void _onRadialDown(Offset local, Size size, FilmLabCanvasToolState state) {
    final idx = _activeLayerIndex(state);
    if (idx == null) {
      return;
    }
    final layer = widget.recipe.localLayers[idx];
    _beginCanvasScrub();
    final centerPx = Offset(
      layer.centerX * size.width,
      layer.centerY * size.height,
    );
    final rimPx = RadialGradientMaskPainter.rimHandlePixel(layer, size);
    if ((local - rimPx).distance <= _handleHitSlopDp) {
      _radialDrag = _RadialDragTarget.rim;
      return;
    }
    if ((local - centerPx).distance <= _handleHitSlopDp) {
      _radialDrag = _RadialDragTarget.center;
      return;
    }
    _radialDrag = _RadialDragTarget.fresh;
    final norm = _toNormalized(local, size);
    _updateLayerAt(idx, layer.copyWith(centerX: norm.dx, centerY: norm.dy));
  }

  void _endRadialDrag() {
    _radialDrag = _RadialDragTarget.none;
    _endCanvasScrub();
  }

  void _onRadialMove(Offset local, Size size, FilmLabCanvasToolState state) {
    final idx = _activeLayerIndex(state);
    if (idx == null || _radialDrag == _RadialDragTarget.none) {
      return;
    }
    final layer = widget.recipe.localLayers[idx];
    final norm = _toNormalized(local, size);
    if (_radialDrag == _RadialDragTarget.center) {
      _updateLayerAt(idx, layer.copyWith(centerX: norm.dx, centerY: norm.dy));
      return;
    }
    final dx = (norm.dx - layer.centerX).abs();
    final dy = (norm.dy - layer.centerY).abs();
    final rx = math.max(dx, 0.03).clamp(0.03, 1.40);
    final ry = (dy > 0.04 ? dy : rx).clamp(0.03, 1.40);
    _updateLayerAt(idx, layer.copyWith(radiusX: rx, radiusY: ry));
  }

  void _onHorizonDown(Offset local, Size size) {
    final norm = _toNormalized(local, size);
    _beginCanvasScrub();
    _setHorizonPreviewDelta(null);
    setState(() {
      _horizonStartNorm = norm;
      _horizonEndNorm = norm;
    });
  }

  void _onHorizonMove(Offset local, Size size) {
    final start = _horizonStartNorm;
    if (start == null) {
      return;
    }
    final norm = _toNormalized(local, size);
    final aPx = Offset(start.dx * size.width, start.dy * size.height);
    final bPx = Offset(norm.dx * size.width, norm.dy * size.height);
    double? preview;
    if ((bPx - aPx).distance >= _minHorizonLinePx) {
      final aspect = size.height > 0.0 ? size.width / size.height : 1.0;
      preview = const FilmicBridgeService().solveTwoPointHorizonRoll(
        startX: start.dx,
        startY: start.dy,
        endX: norm.dx,
        endY: norm.dy,
        aspectRatio: aspect,
      );
    }
    _setHorizonPreviewDelta(preview);
    setState(() {
      _horizonEndNorm = norm;
    });
  }

  void _onHorizonUp(Size size) {
    final start = _horizonStartNorm;
    final end = _horizonEndNorm;
    if (start != null && end != null) {
      final aPx = Offset(start.dx * size.width, start.dy * size.height);
      final bPx = Offset(end.dx * size.width, end.dy * size.height);
      if ((bPx - aPx).distance >= _minHorizonLinePx) {
        final aspect = size.height > 0.0 ? size.width / size.height : 1.0;
        final delta = const FilmicBridgeService().solveTwoPointHorizonRoll(
          startX: start.dx,
          startY: start.dy,
          endX: end.dx,
          endY: end.dy,
          aspectRatio: aspect,
        );
        final nextRoll = (widget.recipe.horizonRollDeg + delta).clamp(
          AppConstants.minHorizonRollDeg,
          AppConstants.maxHorizonRollDeg,
        );
        widget.onUpdateRecipe(widget.recipe.withHorizonRollDeg(nextRoll));
        _notifier.value = _notifier.value.copyWith(
          mode: FilmLabCanvasToolMode.none,
          clearHorizonPreview: true,
        );
      } else {
        _setHorizonPreviewDelta(null);
      }
    } else {
      _setHorizonPreviewDelta(null);
    }
    setState(() {
      _horizonStartNorm = null;
      _horizonEndNorm = null;
    });
    _endCanvasScrub();
  }

  void _onHorizonCancel() {
    _setHorizonPreviewDelta(null);
    setState(() {
      _horizonStartNorm = null;
      _horizonEndNorm = null;
    });
    _endCanvasScrub();
  }

  int? _hitTestSourceRing(Offset local, Size size) {
    final strokes = widget.recipe.spotHeals;
    for (var i = strokes.length - 1; i >= 0; i--) {
      final s = strokes[i];
      final midX = (s.startX + s.endX) * 0.5 + s.sourceDx;
      final midY = (s.startY + s.endY) * 0.5 + s.sourceDy;
      final center = Offset(midX * size.width, midY * size.height);
      final hitRadius =
          math.max(s.radius * size.shortestSide, _sourceHitSlopDp);
      if ((local - center).distance <= hitRadius) {
        return i;
      }
    }
    return null;
  }

  int? _hitTestTargetRing(Offset local, Size size) {
    final strokes = widget.recipe.spotHeals;
    for (var i = strokes.length - 1; i >= 0; i--) {
      final s = strokes[i];
      final midX = (s.startX + s.endX) * 0.5;
      final midY = (s.startY + s.endY) * 0.5;
      final center = Offset(midX * size.width, midY * size.height);
      final hitRadius =
          math.max(s.radius * size.shortestSide, _sourceHitSlopDp);
      if ((local - center).distance <= hitRadius) {
        return i;
      }
    }
    return null;
  }

  void _onSpotPanStart(Offset local, Size size) {
    _beginCanvasScrub();
    final sourceIdx = _hitTestSourceRing(local, size);
    if (sourceIdx != null) {
      _notifier.value = _notifier.value.copyWith(selectedSpotIndex: sourceIdx);
      setState(() {
        _spotDragKind = _SpotDragKind.moveSource;
        _draggingSourceIndex = sourceIdx;
      });
      return;
    }
    final norm = _toNormalized(local, size);
    setState(() {
      _spotDragKind = _SpotDragKind.newStroke;
      _draftStartNorm = norm;
      _draftEndNorm = norm;
    });
  }

  void _onSpotPanUpdate(Offset local, Size size) {
    final norm = _toNormalized(local, size);
    if (_spotDragKind == _SpotDragKind.moveSource &&
        _draggingSourceIndex != null) {
      final idx = _draggingSourceIndex!;
      final strokes = List<SpotHealStroke>.of(widget.recipe.spotHeals);
      if (idx >= 0 && idx < strokes.length) {
        final s = strokes[idx];
        final midX = (s.startX + s.endX) * 0.5;
        final midY = (s.startY + s.endY) * 0.5;
        strokes[idx] = s.copyWith(
          sourceDx: (norm.dx - midX).clamp(-1.0, 1.0),
          sourceDy: (norm.dy - midY).clamp(-1.0, 1.0),
        );
        widget.onUpdateRecipe(widget.recipe.copyWith(spotHeals: strokes));
      }
      return;
    }
    if (_spotDragKind == _SpotDragKind.newStroke) {
      setState(() => _draftEndNorm = norm);
    }
  }

  void _commitSpotStroke(Offset start, Offset end) {
    final strokes = List<SpotHealStroke>.of(widget.recipe.spotHeals);
    if (strokes.length >= GradingToolsBounds.maxSpotHealStrokes) {
      return;
    }
    final toolState = _notifier.value;
    final bytes = widget.ungradedBytes.isNotEmpty
        ? widget.ungradedBytes
        : widget.gradedBytes;
    var dx = start.dx + _fallbackOffsetDx < 0.96
        ? _fallbackOffsetDx
        : -_fallbackOffsetDx;
    var dy = 0.0;
    SpotHealOffsetSuggestion? suggestion;
    var suggestAsync = false;
    if (bytes.isNotEmpty) {
      if (widget.spotSourceSuggester != null) {
        suggestion = widget.spotSourceSuggester!(
          bytes,
          start.dx,
          start.dy,
          end.dx,
          end.dy,
          toolState.spotRadius,
        );
      } else if (FilmicBridgeService.isInitialized) {
        if (isNativeRustOffloadSynchronous) {
          try {
            FilmicBridgeService.noteDecodedPhotoCacheWrite();
            suggestion = const FilmicBridgeService().suggestSpotHealSource(
              photoBytes: bytes,
              startX: start.dx,
              startY: start.dy,
              endX: end.dx,
              endY: end.dy,
              radius: toolState.spotRadius,
            );
          } on Object catch (err) {
            debugPrint(
              'FilmLabCanvasToolOverlay: spot source suggestion failed: $err',
            );
            _setBannerError(err);
          }
        } else {
          suggestAsync = true;
        }
      }
    }
    if (suggestion != null) {
      dx = suggestion.sourceDx;
      dy = suggestion.sourceDy;
    }
    final inserted = SpotHealStroke(
      startX: start.dx,
      startY: start.dy,
      endX: end.dx,
      endY: end.dy,
      radius: toolState.spotRadius,
      feather: toolState.spotFeather,
      sourceDx: dx,
      sourceDy: dy,
      opacity: 1.0,
      mode: toolState.spotMode,
    );
    strokes.add(inserted);
    final strokeIdx = strokes.length - 1;
    widget.onUpdateRecipe(widget.recipe.copyWith(spotHeals: strokes));
    _notifier.value = toolState.copyWith(selectedSpotIndex: strokeIdx);
    if (suggestAsync) {
      unawaited(
        runNativeRustOffload(
          _buildSpotSourceTask(
            bytes,
            start.dx,
            start.dy,
            end.dx,
            end.dy,
            toolState.spotRadius,
          ),
        ).then<void>((s) {
          if (!mounted || strokeIdx >= widget.recipe.spotHeals.length) {
            return;
          }
          final cur = widget.recipe.spotHeals[strokeIdx];
          if (cur.sourceDx != inserted.sourceDx ||
              cur.sourceDy != inserted.sourceDy) {
            return;
          }
          final next = List<SpotHealStroke>.of(widget.recipe.spotHeals);
          next[strokeIdx] =
              cur.copyWith(sourceDx: s.sourceDx, sourceDy: s.sourceDy);
          widget.onUpdateRecipe(widget.recipe.copyWith(spotHeals: next));
        }).catchError((Object err) {
          debugPrint(
            'FilmLabCanvasToolOverlay: async spot source suggestion failed: $err',
          );
          if (mounted) {
            _setBannerError(err);
          }
        }),
      );
    }
  }

  void _onSpotPanEnd() {
    if (_spotDragKind == _SpotDragKind.newStroke &&
        _draftStartNorm != null &&
        _draftEndNorm != null) {
      _commitSpotStroke(_draftStartNorm!, _draftEndNorm!);
    }
    setState(() {
      _spotDragKind = _SpotDragKind.none;
      _draggingSourceIndex = null;
      _draftStartNorm = null;
      _draftEndNorm = null;
    });
    _endCanvasScrub();
  }

  void _onSpotTap(Offset local, Size size) {
    final targetIdx = _hitTestTargetRing(local, size);
    if (targetIdx != null) {
      _notifier.value = _notifier.value.copyWith(selectedSpotIndex: targetIdx);
      return;
    }
    final norm = _toNormalized(local, size);
    _commitSpotStroke(norm, norm);
  }

  Widget _buildInteractiveStage(Size size, FilmLabCanvasToolState toolState) {
    final layerIdx = _activeLayerIndex(toolState);
    final activeLayer =
        layerIdx != null ? widget.recipe.localLayers[layerIdx] : null;

    return switch (toolState.mode) {
      FilmLabCanvasToolMode.none => const SizedBox.shrink(),
      FilmLabCanvasToolMode.wbEyedropper ||
      FilmLabCanvasToolMode.colorSlicePicker =>
        Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (e) =>
              _updateSamplerLoupe(toolState.mode, e.localPosition, size),
          onPointerMove: (e) =>
              _updateSamplerLoupe(toolState.mode, e.localPosition, size),
          onPointerUp: (_) => _commitSamplerLoupe(toolState.mode),
          onPointerCancel: (_) => setState(() {
            _loupeNormalized = null;
            _sampledPreview = null;
          }),
          child: const SizedBox.expand(),
        ),
      FilmLabCanvasToolMode.spotHeal => GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTapUp: (d) => _onSpotTap(d.localPosition, size),
          onPanStart: (d) => _onSpotPanStart(d.localPosition, size),
          onPanUpdate: (d) => _onSpotPanUpdate(d.localPosition, size),
          onPanEnd: (_) => _onSpotPanEnd(),
          onPanCancel: _onSpotPanEnd,
          child: CustomPaint(
            painter: SpotHealRingsPainter(
              strokes: widget.recipe.spotHeals,
              selectedIndex: toolState.selectedSpotIndex,
              draftStart: _draftStartNorm,
              draftEnd: _draftEndNorm,
              draftRadius: toolState.spotRadius,
            ),
            child: const SizedBox.expand(),
          ),
        ),
      FilmLabCanvasToolMode.magicMaskSeed => GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTapUp: (d) => _onMagicMaskTap(d.localPosition, size, toolState),
          child: CustomPaint(
            painter: MagicMaskSeedsPainter(
              seeds: activeLayer?.seeds ?? const <MagicMaskSeed>[],
            ),
            child: const SizedBox.expand(),
          ),
        ),
      FilmLabCanvasToolMode.linearGradient => Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (e) => _onLinearDown(e.localPosition, size, toolState),
          onPointerMove: (e) => _onLinearMove(e.localPosition, size, toolState),
          onPointerUp: (_) => _endLinearDrag(),
          onPointerCancel: (_) => _endLinearDrag(),
          child: activeLayer == null
              ? const SizedBox.expand()
              : CustomPaint(
                  painter: LinearGradientMaskPainter(layer: activeLayer),
                  child: const SizedBox.expand(),
                ),
        ),
      FilmLabCanvasToolMode.radialGradient => Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (e) => _onRadialDown(e.localPosition, size, toolState),
          onPointerMove: (e) => _onRadialMove(e.localPosition, size, toolState),
          onPointerUp: (_) => _endRadialDrag(),
          onPointerCancel: (_) => _endRadialDrag(),
          child: activeLayer == null
              ? const SizedBox.expand()
              : CustomPaint(
                  painter: RadialGradientMaskPainter(layer: activeLayer),
                  child: const SizedBox.expand(),
                ),
        ),
      FilmLabCanvasToolMode.horizonLine => Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (e) => _onHorizonDown(e.localPosition, size),
          onPointerMove: (e) => _onHorizonMove(e.localPosition, size),
          onPointerUp: (_) => _onHorizonUp(size),
          onPointerCancel: (_) => _onHorizonCancel(),
          child: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              const IgnorePointer(child: PerspectiveAlignmentGridOverlay()),
              CustomPaint(
                painter: HorizonReferenceLinePainter(
                  startNorm: _horizonStartNorm,
                  endNorm: _horizonEndNorm,
                ),
                child: const SizedBox.expand(),
              ),
            ],
          ),
        ),
    };
  }

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<FilmLabCanvasToolState>(
      valueListenable: _notifier,
      builder: (context, toolState, _) {
        if (!toolState.isActive) {
          return const SizedBox.shrink();
        }
        return LayoutBuilder(
          key: GradingToolsKeys.canvasToolOverlay,
          builder: (context, constraints) {
            final size = constraints.biggest;
            final isSampler =
                toolState.mode == FilmLabCanvasToolMode.wbEyedropper ||
                    toolState.mode == FilmLabCanvasToolMode.colorSlicePicker;
            final safeInsets = MediaQuery.paddingOf(context);
            return Stack(
              fit: StackFit.expand,
              children: <Widget>[
                MouseRegion(
                  cursor: SystemMouseCursors.precise,
                  child: _buildInteractiveStage(size, toolState),
                ),
                if (isSampler && _loupeNormalized != null)
                  _buildSamplerLoupe(size, toolState.mode),
                if (widget.showFloatingBar)
                  Positioned(
                    left: safeInsets.left + LayoutConstants.space10,
                    right: safeInsets.right + LayoutConstants.space10,
                    bottom: safeInsets.bottom + LayoutConstants.space12,
                    child: Center(
                      child: FilmLabCanvasToolBar(
                        toolState: toolState,
                        recipe: widget.recipe,
                        toolNotifier: _notifier,
                        onUpdateRecipe: widget.onUpdateRecipe,
                      ),
                    ),
                  ),
              ],
            );
          },
        );
      },
    );
  }

  Widget _buildSamplerLoupe(Size size, FilmLabCanvasToolMode mode) {
    final norm = _loupeNormalized!;
    final px = norm.dx * size.width;
    final py = norm.dy * size.height;
    const diameter = FilmLabCanvasSamplerLoupe.diameterDp;
    const edgeMargin = FilmLabCanvasSamplerLoupe.horizontalEdgeMarginDp;
    final topY = (py - FilmLabCanvasSamplerLoupe.offsetYDp - diameter * 0.5)
        .clamp(
          LayoutConstants.space48,
          math.max(LayoutConstants.space48, size.height - diameter),
        )
        .toDouble();
    final leftX = (px - diameter * 0.5)
        .clamp(
          edgeMargin,
          math.max(edgeMargin, size.width - diameter - edgeMargin),
        )
        .toDouble();
    final loupe = FilmLabCanvasSamplerLoupe(
      mode: mode,
      sampledPreview: _sampledPreview,
    );
    return Positioned(
      key: GradingToolsKeys.canvasToolLoupe,
      left: leftX,
      top: topY,
      child: widget.labelCounterQuarterTurns == 0
          ? loupe
          : RotatedBox(
              quarterTurns: widget.labelCounterQuarterTurns,
              child: loupe,
            ),
    );
  }
}
