import 'dart:async';
import 'dart:js_interop';
import 'dart:ui_web' as ui_web;

import 'package:flutter/animation.dart';
import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../../core/constants/layout_constants.dart';
import '../filmic_capture_worker_web.dart'
    show syncWebMainThreadCustomLutIfDirty;
import '../hardware_camera_models.dart';

/// `wasm_bindgen.WebPreviewRenderer` from `filmic_engine::web_preview` (wasm-pack no-modules).
@JS('wasm_bindgen.WebPreviewRenderer')
extension type _JsWebPreviewRenderer._(JSObject _) implements JSObject {
  external static JSPromise<_JsWebPreviewRenderer> create(
    web.HTMLCanvasElement canvas,
  );

  external String get backendName;
  external double get lastSubmitMs;
  external bool get canAcceptFrame;
  external bool get usesOffscreen2d;
  external void setRecipe(String recipeJson, String stockName);
  external void setView(
    bool mirror,
    double? splitRatio,
    double cropScale,
    bool onScreen,
  );
  external void renderVideo(web.HTMLVideoElement video, double timeS);
  external void renderRgba(
    JSUint8Array rgba,
    int width,
    int height,
    double timeS,
  );
  external _JsWebPreviewReadback? takeReadback();
  external void free();
}

/// `wasm_bindgen.WebPreviewReadback`: downscaled frames from one `mapAsync`.
extension type _JsWebPreviewReadback._(JSObject _) implements JSObject {
  external int get width;
  external int get height;
  external JSUint8Array get gradedRgb;
  external JSUint8Array get ungradedRgb;
  external JSUint8Array get gradedBmp;
  external JSUint8Array get ungradedBmp;
  external void free();
}

/// `VideoFrameCallbackMetadata` (absent from `package:web`).
extension type _VideoFrameMetadata._(JSObject _) implements JSObject {
  external double get mediaTime;
}

/// Live viewfinder graded on the GPU straight into a `<canvas>` shown through
/// `HtmlElementView(viewType: filmicWebgpuPreviewCanvasElementId)`.
///
/// `requestVideoFrameCallback` paces the loop, so each camera frame is graded
/// at most once. The main thread uploads the live `HTMLVideoElement` directly
/// via `copyExternalImageToTexture` (`renderVideo`) and submits GPU work
/// without allocating a per-frame `ImageBitmap` or waiting on the GPU. While
/// the GPU is still busy with earlier frames, new frames are dropped before
/// upload so a slow GPU lowers the frame rate instead of adding lag. Scope
/// frames arrive later through `mapAsync` on [readbacks]. The WebGPU device
/// outlives camera switches and is only released on [dispose] or after a GPU
/// failure.
final class WebGpuViewfinder {
  static const String _logPrefix = '[WebGpuViewfinder]';

  /// `HTMLMediaElement.HAVE_CURRENT_DATA` — minimum readyState before a video
  /// element guarantees a decoded frame for `copyExternalImageToTexture`.
  static const int _videoHaveCurrentData = 2;

  /// GPU failures tolerated in a row before the camera is reported lost; a
  /// delivered scope readback proves the GPU works again and resets the count.
  static const int _maxFailuresSinceReadback = 2;
  static const int _firstReadbackPollIntervalMs = 4;
  static const int _firstReadbackMaxPollTicks = 75;
  static const double _cropScaleEpsilon = 1e-4;
  static const String _canvas2dContextId = '2d';
  static const String _canvasStyle =
      'width:100%;height:100%;object-fit:contain;display:block;'
      'pointer-events:none;';
  static final web.HTMLCanvasElement _canvas = _registerCanvas();

  final StreamController<GpuViewfinderReadback> _readbacks =
      StreamController<GpuViewfinderReadback>.broadcast();

  Future<void>? _rendererCreation;
  _JsWebPreviewRenderer? _renderer;
  web.HTMLVideoElement? _video;
  web.HTMLCanvasElement? _rgbaStagingCanvas;
  web.CanvasRenderingContext2D? _rgbaStagingCtx;
  int? _frameCallbackHandle;
  Timer? _firstReadbackPollTimer;
  bool _gradingFrame = false;
  bool _hasEmittedReadback = false;
  bool _preferRgbaUpload = false;
  int _failuresSinceReadback = 0;
  GpuViewfinderRecipe? _recipe;
  GpuViewfinderView? _view;
  double _cropTweenStartScale = LayoutConstants.unscaledCropFactor;
  double _cropTweenTargetScale = LayoutConstants.unscaledCropFactor;
  double _cropTweenStartTimeMs = 0.0;
  late final JSFunction _frameCallback = _onVideoFrame.toJS;

  WebGpuViewfinder() {
    // Force early canvas platformView registration
    _canvas.id;
  }

  /// Readbacks for scopes / AWB / rangefinder; a GPU failure arrives as an error event.
  Stream<GpuViewfinderReadback> get readbacks => _readbacks.stream;

  /// Captures a live graded `MediaStream` from the WebGPU preview canvas when active,
  /// enabling `MediaRecorder` to record the real-time film-graded output instead of raw webcam video.
  web.MediaStream? captureCanvasStream({int fps = 30}) {
    if (_renderer == null ||
        _video == null ||
        _canvas.width <= 0 ||
        _canvas.height <= 0) {
      return null;
    }
    try {
      return _canvas.captureStream(fps.clamp(1, 120));
    } on Object catch (err, stackTrace) {
      debugPrint('$_logPrefix captureCanvasStream failed: $err\n$stackTrace');
      return null;
    }
  }

  bool get _onScreen => _view?.onScreen ?? true;

  static web.HTMLCanvasElement _registerCanvas() {
    final canvas = web.HTMLCanvasElement()
      ..id = filmicWebgpuPreviewCanvasElementId
      ..style.cssText = _canvasStyle;
    ui_web.platformViewRegistry.registerViewFactory(
      filmicWebgpuPreviewCanvasElementId,
      (int viewId) => canvas,
    );
    return canvas;
  }

  /// Pre-initializes the WebGPU adapter, device, and WGSL pipelines in parallel
  /// with `getUserMedia` so the first frame can be graded immediately on [attach].
  void warmUp() {
    if (_rendererCreation != null || _readbacks.isClosed) {
      return;
    }
    final creation = _openRenderer();
    _rendererCreation = creation;
    unawaited(
      creation.catchError((Object err, StackTrace stackTrace) {
        debugPrint('$_logPrefix warmUp deferred to attach: $err\n$stackTrace');
        if (identical(_rendererCreation, creation)) {
          _rendererCreation = null;
        }
      }),
    );
  }

  /// Starts grading [video]'s frames, opening the WebGPU device on first use.
  ///
  /// Returns `false` when a newer [attach] or [detach] superseded this call while
  /// the device was opening. Throws when WebGPU is unavailable; there is no CPU
  /// fallback.
  Future<bool> attach(web.HTMLVideoElement video) async {
    detach();
    _video = video;
    _hasEmittedReadback = false;
    final creation = _rendererCreation ??= _openRenderer();
    try {
      await creation;
    } on Object catch (err, stackTrace) {
      debugPrint(
        '$_logPrefix attach failed to open WebGPU renderer: $err\n$stackTrace',
      );
      // Forget only this attempt so the next attach retries; a newer attempt
      // may already have replaced it.
      if (identical(_rendererCreation, creation)) {
        _rendererCreation = null;
      }
      rethrow;
    }
    if (!identical(_video, video)) {
      return false;
    }
    if (_onScreen) {
      final renderer = _renderer;
      if (renderer != null &&
          !_gradingFrame &&
          video.readyState >= _videoHaveCurrentData &&
          video.videoWidth > 0 &&
          video.videoHeight > 0) {
        _gradeFrame(renderer, video, video.currentTime);
      }
      _requestFrame();
    }
    return true;
  }

  /// Stops the frame loop; the WebGPU device stays open for the next [attach].
  void detach() {
    _cancelFirstReadbackPoll();
    _cancelFrame();
    _video = null;
  }

  /// Applies the grade inputs (no-op when unchanged).
  void applyRecipe(GpuViewfinderRecipe recipe) {
    if (recipe == _recipe) {
      return;
    }
    _recipe = recipe;
    syncWebMainThreadCustomLutIfDirty();
    final renderer = _renderer;
    if (renderer != null) {
      try {
        renderer.setRecipe(recipe.recipeJson, recipe.stockName);
      } on Object catch (err, stackTrace) {
        debugPrint('$_logPrefix applyRecipe failed: $err\n$stackTrace');
      }
    }
  }

  /// Applies the mirror / split / crop transform and pauses grading while the
  /// viewfinder is off screen (no-op when unchanged).
  void applyView(GpuViewfinderView view) {
    if (view == _view) {
      return;
    }
    final nowMs = web.window.performance.now();
    if (_view == null) {
      _cropTweenStartScale = view.cropScale;
      _cropTweenTargetScale = view.cropScale;
      _cropTweenStartTimeMs = 0.0;
    } else if ((view.cropScale - _cropTweenTargetScale).abs() >
        _cropScaleEpsilon) {
      _cropTweenStartScale = _currentAnimatedCropScale(nowMs);
      _cropTweenTargetScale = view.cropScale;
      _cropTweenStartTimeMs = nowMs;
    }
    _view = view;
    final renderer = _renderer;
    if (renderer != null) {
      _pushViewToRenderer(renderer, view, _currentAnimatedCropScale(nowMs));
    }
    if (!view.onScreen) {
      _cancelFrame();
    } else if (_frameCallbackHandle == null && _renderer != null) {
      _requestFrame();
    }
  }

  double _currentAnimatedCropScale(double nowMs) {
    if ((_cropTweenTargetScale - _cropTweenStartScale).abs() <=
        _cropScaleEpsilon) {
      return _cropTweenTargetScale;
    }
    final durationMs = LayoutConstants.lensCropTransitionDurationMs.toDouble();
    final elapsedMs = (nowMs - _cropTweenStartTimeMs).clamp(0.0, durationMs);
    if (elapsedMs >= durationMs) {
      _cropTweenStartScale = _cropTweenTargetScale;
      return _cropTweenTargetScale;
    }
    final eased = Curves.easeOutCubic.transform(elapsedMs / durationMs);
    return _cropTweenStartScale +
        (_cropTweenTargetScale - _cropTweenStartScale) * eased;
  }

  void _pushViewToRenderer(
    _JsWebPreviewRenderer renderer,
    GpuViewfinderView view,
    double cropScale,
  ) {
    try {
      renderer.setView(view.mirror, view.splitRatio, cropScale, view.onScreen);
    } on Object catch (err, stackTrace) {
      debugPrint('$_logPrefix applyView failed: $err\n$stackTrace');
    }
  }

  void _syncCurrentViewToRenderer(_JsWebPreviewRenderer renderer) {
    final view = _view;
    if (view != null) {
      final nowMs = web.window.performance.now();
      _pushViewToRenderer(renderer, view, _currentAnimatedCropScale(nowMs));
    }
  }

  Future<void> _openRenderer() async {
    final renderer = await _JsWebPreviewRenderer.create(_canvas).toDart;
    if (_readbacks.isClosed) {
      // Disposed while the device was opening.
      _freeRenderer(renderer);
      return;
    }
    final recipe = _recipe;
    if (recipe != null) {
      renderer.setRecipe(recipe.recipeJson, recipe.stockName);
    }
    _syncCurrentViewToRenderer(renderer);
    _renderer = renderer;
  }

  void _releaseRenderer() {
    detach();
    final renderer = _renderer;
    _renderer = null;
    _rendererCreation = null;
    if (renderer != null) {
      _freeRenderer(renderer);
    }
  }

  /// Frees [renderer]; one poisoned by a wasm panic throws again, which is logged.
  static void _freeRenderer(_JsWebPreviewRenderer renderer) {
    try {
      renderer.free();
    } on Object catch (err, stackTrace) {
      debugPrint(
        '$_logPrefix freeing the WebGPU renderer failed: $err\n$stackTrace',
      );
    }
  }

  void _requestFrame() {
    final video = _video;
    if (video == null) {
      return;
    }
    _frameCallbackHandle = video.requestVideoFrameCallback(_frameCallback);
  }

  void _cancelFrame() {
    final video = _video;
    final handle = _frameCallbackHandle;
    _frameCallbackHandle = null;
    if (video != null && handle != null) {
      video.cancelVideoFrameCallback(handle);
    }
  }

  void _onVideoFrame(double nowMs, _VideoFrameMetadata metadata) {
    _frameCallbackHandle = null;
    final renderer = _renderer;
    final video = _video;
    if (renderer == null || video == null || !_onScreen) {
      return;
    }
    _requestFrame();
    if (!_gradingFrame) {
      _gradeFrame(renderer, video, metadata.mediaTime);
    }
  }

  /// Passes on a finished scope readback, then grades [video]'s current frame
  /// directly via `renderVideo` (`copyExternalImageToTexture`) unless the GPU
  /// is still busy with earlier ones (the frame is then dropped undecoded
  /// rather than queued).
  void _gradeFrame(
    _JsWebPreviewRenderer renderer,
    web.HTMLVideoElement video,
    double mediaTimeS,
  ) {
    _gradingFrame = true;
    try {
      _emitReadback(renderer);
      if (!renderer.canAcceptFrame) {
        return;
      }
      if (video.readyState < _videoHaveCurrentData ||
          video.videoWidth <= 0 ||
          video.videoHeight <= 0) {
        return;
      }
      if (_isCurrent(renderer, video)) {
        _syncCurrentViewToRenderer(renderer);
        if (_preferRgbaUpload || renderer.usesOffscreen2d) {
          _renderVideoViaRgbaStaging(renderer, video, mediaTimeS);
        } else {
          renderer.renderVideo(video, mediaTimeS);
        }
        if (!_hasEmittedReadback) {
          _startFirstReadbackPoll(renderer);
        }
      }
    } on Object catch (err, stack) {
      if (!_preferRgbaUpload) {
        _preferRgbaUpload = true;
      }
      _failFrame(renderer, video, err, stack);
    } finally {
      _gradingFrame = false;
    }
  }

  void _renderVideoViaRgbaStaging(
    _JsWebPreviewRenderer renderer,
    web.HTMLVideoElement video,
    double mediaTimeS,
  ) {
    final width = video.videoWidth;
    final height = video.videoHeight;
    if (width <= 0 || height <= 0) {
      return;
    }
    final staging = _rgbaStagingCanvas ??= web.HTMLCanvasElement();
    if (staging.width != width || staging.height != height) {
      staging.width = width;
      staging.height = height;
    }
    final ctx = _rgbaStagingCtx ??=
        staging.getContext(
              _canvas2dContextId,
              <String, Object>{'willReadFrequently': true}.jsify(),
            )
            as web.CanvasRenderingContext2D?;
    if (ctx == null) {
      renderer.renderVideo(video, mediaTimeS);
      return;
    }
    ctx.drawImage(video, 0, 0, width, height);
    final imageData = ctx.getImageData(0, 0, width, height);
    final bytes = Uint8List.sublistView(imageData.data.toDart);
    renderer.renderRgba(bytes.toJS, width, height, mediaTimeS);
  }

  void _startFirstReadbackPoll(_JsWebPreviewRenderer renderer) {
    if (_firstReadbackPollTimer != null || _hasEmittedReadback) {
      return;
    }
    var ticks = 0;
    _firstReadbackPollTimer = Timer.periodic(
      const Duration(milliseconds: _firstReadbackPollIntervalMs),
      (timer) {
        ticks += 1;
        if (!identical(_renderer, renderer) ||
            _hasEmittedReadback ||
            ticks > _firstReadbackMaxPollTicks) {
          _cancelFirstReadbackPoll();
          return;
        }
        try {
          _emitReadback(renderer);
        } on Object catch (err, stack) {
          debugPrint('$_logPrefix first-readback poll error: $err\n$stack');
          _cancelFirstReadbackPoll();
        }
      },
    );
  }

  void _cancelFirstReadbackPoll() {
    _firstReadbackPollTimer?.cancel();
    _firstReadbackPollTimer = null;
  }

  bool _isCurrent(_JsWebPreviewRenderer renderer, web.HTMLVideoElement video) =>
      identical(_renderer, renderer) && identical(_video, video);

  void _failFrame(
    _JsWebPreviewRenderer renderer,
    web.HTMLVideoElement video,
    Object err,
    StackTrace stack,
  ) {
    if (!_isCurrent(renderer, video)) {
      debugPrint(
        '$_logPrefix ignored a failure of a superseded frame: $err\n$stack',
      );
      return;
    }
    debugPrint('$_logPrefix Frame render error: $err\n$stack');
    _releaseRenderer();
    if (_failuresSinceReadback < _maxFailuresSinceReadback &&
        !_readbacks.isClosed) {
      _failuresSinceReadback++;
      unawaited(_reopen(video));
      return;
    }
    _reportFailure(err, stack);
  }

  /// Opens a fresh device for [video] after the old one was lost (GPU process
  /// reset, driver crash, the browser reclaiming the context).
  Future<void> _reopen(web.HTMLVideoElement video) async {
    debugPrint(
      '$_logPrefix reopening the WebGPU renderer '
      '($_failuresSinceReadback/$_maxFailuresSinceReadback)',
    );
    try {
      await attach(video);
    } on Object catch (err, stack) {
      _reportFailure(err, stack);
    }
  }

  void _reportFailure(Object err, StackTrace stack) {
    if (!_readbacks.isClosed) {
      _readbacks.addError(
        PreviewFramePollException('WebGPU viewfinder failed: $err'),
        stack,
      );
    }
  }

  void _emitReadback(_JsWebPreviewRenderer renderer) {
    final readback = renderer.takeReadback();
    if (readback == null) {
      return;
    }
    _hasEmittedReadback = true;
    _cancelFirstReadbackPoll();
    _failuresSinceReadback = 0;
    if (_readbacks.isClosed) {
      readback.free();
      return;
    }
    try {
      _readbacks.add(
        GpuViewfinderReadback(
          width: readback.width,
          height: readback.height,
          gradedRgb: readback.gradedRgb.toDart,
          ungradedRgb: readback.ungradedRgb.toDart,
          gradedBmp: readback.gradedBmp.toDart,
          ungradedBmp: readback.ungradedBmp.toDart,
          backendName: renderer.backendName,
          submitMs: renderer.lastSubmitMs,
        ),
      );
    } finally {
      readback.free();
    }
  }

  /// Stops rendering, releases the WebGPU device and closes [readbacks].
  void dispose() {
    _releaseRenderer();
    unawaited(_readbacks.close());
  }
}
