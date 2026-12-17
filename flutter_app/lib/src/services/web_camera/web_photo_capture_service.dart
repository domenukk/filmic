import 'dart:async';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../camera_feed_web_interop.dart';
import '../hardware_camera_models.dart';
import 'web_camera_constraints_service.dart';
import 'web_stream_constraints.dart';

@JS('wasm_bindgen.computeScaledDimensions')
external JSUint32Array _wasmComputeScaledDimensions(
  int sourceWidth,
  int sourceHeight,
  int maxDimension,
);

@JS('wasm_bindgen.packRgba8ToRgb8')
external JSUint8Array _wasmPackRgba8ToRgb8(
  JSUint8Array rgba,
  int width,
  int height,
);

/// Service managing Web photo capture, canvas scaling, and RGB frame extraction.
class WebPhotoCaptureService {
  const WebPhotoCaptureService({
    WebCameraConstraintsService? constraintsService,
  }) : _constraintsService =
            constraintsService ?? const WebCameraConstraintsService();

  static const String _imageCaptureGlobal = 'ImageCapture';
  static const String _jpegMimeType = 'image/jpeg';
  static const String _pngMimeType = 'image/png';
  static const String _webpMimeType = 'image/webp';
  static const String _canvasContext2d = '2d';
  static const String _willReadFrequentlyKey = 'willReadFrequently';
  static const String _deviceMake = 'WebRTC';
  static const String _deviceModel = 'Browser Camera';
  static const int maxPreviewDimension =
      WebStreamConstraints.maxPreviewDimension;
  static const int maxStillCaptureDimension =
      WebStreamConstraints.maxStillCaptureDimension;
  static const double stillJpegQuality = 0.92;

  final WebCameraConstraintsService _constraintsService;

  static bool get hasImageCapture => globalContext.has(_imageCaptureGlobal);

  static bool _hasReadyVideoDimensions(web.HTMLVideoElement? video) =>
      video != null && video.videoWidth > 0 && video.videoHeight > 0;

  static String _deviceModelForTrack(web.MediaStreamTrack track) =>
      track.label.isEmpty ? _deviceModel : track.label;

  /// Scales [sourceWidth] and [sourceHeight] keeping aspect ratio within [maxDimension] in Rust.
  static (int, int) computeScaledDimensions(
    int sourceWidth,
    int sourceHeight,
    int maxDimension,
  ) {
    final dims = _wasmComputeScaledDimensions(
      sourceWidth < 0 ? 0 : sourceWidth,
      sourceHeight < 0 ? 0 : sourceHeight,
      maxDimension < 1 ? 1 : maxDimension,
    ).toDart;
    return (dims[0], dims[1]);
  }

  /// Queries maximum photo resolution supported by the browser `ImageCapture` track.
  Future<WebPhotoSize?> queryMaxPhotoSize(web.MediaStreamTrack? track) async {
    if (!hasImageCapture || track == null) {
      return null;
    }
    try {
      final caps = await JsImageCapture(track).getPhotoCapabilities().toDart;
      final widthRange = caps.imageWidth;
      final heightRange = caps.imageHeight;
      if (widthRange == null || heightRange == null) {
        return null;
      }
      final fillModes = <String>{
        if (caps.fillLightMode case final JSArray<JSString> modes)
          for (final item in modes.toDart) item.toDart,
      };
      return WebPhotoSize(
        widthRange.max.round(),
        heightRange.max.round(),
        supportedFillLightModes: Set<String>.unmodifiable(fillModes),
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebPhotoCaptureService] queryMaxPhotoSize error: $err\n$stackTrace',
      );
      return null;
    }
  }

  /// Grabs the current preview RGB frame from [video] via [canvas] and [ctx],
  /// stripping alpha in Rust (`wasm_bindgen.packRgba8ToRgb8`).
  CapturedRgbCameraFrame? grabCurrentRgbFrame({
    required web.HTMLVideoElement? video,
    required web.HTMLCanvasElement? canvas,
    required web.CanvasRenderingContext2D? ctx,
    required int currentWidth,
    required int currentHeight,
    double cropFactor = 1.0,
    double? sensorFocusDistanceDiopters,
  }) {
    if (video == null || ctx == null) {
      return null;
    }
    var w = currentWidth;
    var h = currentHeight;
    final vw = video.videoWidth;
    final vh = video.videoHeight;
    if (vw > 0 && vh > 0) {
      final (scaledW, scaledH) =
          computeScaledDimensions(vw, vh, maxPreviewDimension);
      if (w != scaledW || h != scaledH) {
        w = scaledW;
        h = scaledH;
        if (canvas != null) {
          canvas
            ..width = scaledW
            ..height = scaledH;
        }
      }
    }
    if (w <= 0 || h <= 0) {
      return null;
    }

    try {
      final effectiveCrop =
          cropFactor.isFinite && cropFactor > 1.0 ? cropFactor : 1.0;
      _renderVideoToCanvas(
        video: video,
        ctx: ctx,
        videoWidth: vw > 0 ? vw : w,
        videoHeight: vh > 0 ? vh : h,
        captureWidth: w,
        captureHeight: h,
        cropFactor: effectiveCrop,
      );
      final imageData = ctx.getImageData(0, 0, w, h);
      final rgbaBytes = Uint8List.sublistView(imageData.data.toDart);
      final rgb = _wasmPackRgba8ToRgb8(rgbaBytes.toJS, w, h).toDart;
      return CapturedRgbCameraFrame(
        width: w,
        height: h,
        rgbBytes: rgb,
        cropFactor: effectiveCrop,
        sensorFocusDistanceDiopters: sensorFocusDistanceDiopters,
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebPhotoCaptureService] grabCurrentRgbFrame draw error: $err\n$stackTrace',
      );
      return null;
    }
  }

  static void _renderVideoToCanvas({
    required web.HTMLVideoElement video,
    required web.CanvasRenderingContext2D ctx,
    required int videoWidth,
    required int videoHeight,
    required int captureWidth,
    required int captureHeight,
    required double cropFactor,
  }) {
    if (cropFactor > 1.0001) {
      final srcW = videoWidth / cropFactor;
      final srcH = videoHeight / cropFactor;
      final srcX = (videoWidth - srcW) * 0.5;
      final srcY = (videoHeight - srcH) * 0.5;
      JsCanvasContext2D(ctx as JSObject).drawImageCropped(
        video,
        srcX,
        srcY,
        srcW,
        srcH,
        0,
        0,
        captureWidth,
        captureHeight,
      );
    } else {
      JsCanvasContext2D(ctx as JSObject).drawImageScaled(
        video,
        0,
        0,
        captureWidth,
        captureHeight,
      );
    }
  }

  Future<Uint8List> _encodeCanvasToJpegBytes(
    web.HTMLCanvasElement stillCanvas,
  ) async {
    final blobCompleter = Completer<web.Blob?>();
    stillCanvas.toBlob(
      ((web.Blob? blob) {
        if (!blobCompleter.isCompleted) {
          blobCompleter.complete(blob);
        }
      }).toJS,
      _jpegMimeType,
      stillJpegQuality.toJS,
    );
    final blob = await blobCompleter.future;
    if (blob != null && blob.size > 0) {
      return _readBlobBytes(blob);
    }
    throw const HardwareCaptureFailedException(
      code: 'canvas_to_blob_failed',
      message: 'Canvas toBlob returned empty JPEG buffer',
    );
  }

  Future<HardwareCameraPhotoPayload> _createJpegPhotoPayload({
    required web.HTMLCanvasElement stillCanvas,
    required web.MediaStreamTrack track,
    required int captureWidth,
    required int captureHeight,
    required CameraLensFacing resolvedFacing,
  }) async {
    final negativeBytes = await _encodeCanvasToJpegBytes(stillCanvas);
    return _buildJpegFallbackPayload(
      negativeBytes: negativeBytes,
      track: track,
      width: captureWidth,
      height: captureHeight,
      lensFacing: resolvedFacing,
      sourceKind: 'video-stream',
    );
  }

  HardwareCameraPhotoPayload _buildJpegFallbackPayload({
    required Uint8List negativeBytes,
    required web.MediaStreamTrack track,
    required int width,
    required int height,
    required CameraLensFacing lensFacing,
    required String sourceKind,
  }) =>
      HardwareCameraPhotoPayload(
        tier: HardwareCameraCaptureTier.hardwareJpegFallback,
        width: width,
        height: height,
        deviceMake: _deviceMake,
        deviceModel: _deviceModelForTrack(track),
        negatives: <CapturedNegative>[
          InMemoryNegative(
            bytes: negativeBytes,
            kind: NegativeKind.jpeg,
          ),
        ],
        sensorOrientation: SensorMountOrientation.deg0,
        lensFacing: lensFacing,
        fallbackReason:
            'Browsers expose no Bayer RAW; captured $sourceKind JPEG at ${width}x$height',
      );

  /// Captures a full-frame uncropped 8-bit sRGB JPEG from [video] (`A1`).
  ///
  /// Digital zoom (`cropFactor`) and aspect framing are applied strictly once
  /// in Rust (`developEncodedPhotoCropped`) so Web captures never suffer
  /// `cropFactor²` double-crop or fake 8-bit -> Bayer demosaicing.
  Future<HardwareCameraPhotoPayload> captureStillFromVideoElement({
    required web.HTMLVideoElement video,
    required web.MediaStreamTrack track,
    required int fallbackWidth,
    required int fallbackHeight,
    HardwareCaptureRequest? request,
    CameraLensFacing? lensFacingOverride,
  }) async {
    final vw = video.videoWidth > 0 ? video.videoWidth : fallbackWidth;
    final vh = video.videoHeight > 0 ? video.videoHeight : fallbackHeight;
    final (scaledW, scaledH) =
        computeScaledDimensions(vw, vh, maxStillCaptureDimension);
    final captureWidth = scaledW >= 2 ? (scaledW & ~1) : scaledW;
    final captureHeight = scaledH >= 2 ? (scaledH & ~1) : scaledH;
    final stillCanvas = web.HTMLCanvasElement()
      ..width = captureWidth
      ..height = captureHeight;
    final stillCtx = stillCanvas.getContext(
      _canvasContext2d,
      <String, Object?>{_willReadFrequentlyKey: true}.jsify(),
    ) as web.CanvasRenderingContext2D?;
    if (stillCtx == null) {
      throw const HardwareCaptureUnavailableException(
        'Canvas 2D context unavailable for still capture',
      );
    }
    _renderVideoToCanvas(
      video: video,
      ctx: stillCtx,
      videoWidth: vw,
      videoHeight: vh,
      captureWidth: captureWidth,
      captureHeight: captureHeight,
      cropFactor: 1.0,
    );
    final resolvedFacing =
        lensFacingOverride ?? _constraintsService.lensFacingOf(track);
    return _createJpegPhotoPayload(
      stillCanvas: stillCanvas,
      track: track,
      captureWidth: captureWidth,
      captureHeight: captureHeight,
      resolvedFacing: resolvedFacing,
    );
  }

  Future<HardwareCameraPhotoPayload?> _tryVideoFallback({
    required web.HTMLVideoElement? video,
    required web.MediaStreamTrack track,
    required int fallbackWidth,
    required int fallbackHeight,
    HardwareCaptureRequest? request,
    CameraLensFacing? lensFacingOverride,
  }) async {
    if (_hasReadyVideoDimensions(video)) {
      try {
        return await captureStillFromVideoElement(
          video: video!,
          track: track,
          fallbackWidth: fallbackWidth,
          fallbackHeight: fallbackHeight,
          request: request,
          lensFacingOverride: lensFacingOverride,
        );
      } on Object catch (err, stackTrace) {
        debugPrint(
          '[WebPhotoCaptureService] Video fallback capture error: $err\n$stackTrace',
        );
      }
    }
    return null;
  }

  void _validateBlobMimeType(web.Blob blob) {
    if (blob.type.isNotEmpty &&
        blob.type != _jpegMimeType &&
        blob.type != _pngMimeType &&
        blob.type != _webpMimeType) {
      throw HardwareCameraProtocolException(
        'ImageCapture returned ${blob.type}, expected $_jpegMimeType, $_pngMimeType, or $_webpMimeType',
      );
    }
  }

  Future<Uint8List> _readBlobBytes(web.Blob blob) async {
    final buffer = await blob.arrayBuffer().toDart;
    return buffer.toDart.asUint8List();
  }

  static HardwareCameraException _asImageCaptureException(Object err) =>
      err is HardwareCameraException
          ? err
          : HardwareCaptureFailedException(
              code: _imageCaptureGlobal,
              message: 'ImageCapture failed: $err',
            );

  static String? _resolveFillLightMode(
    FlashMode flashMode,
    Set<String> supportedModes,
  ) {
    final desired = switch (flashMode) {
      FlashMode.off => 'off',
      FlashMode.auto => 'auto',
      FlashMode.on => 'flash',
      FlashMode.torch => null,
    };
    if (desired == null || !supportedModes.contains(desired)) {
      return null;
    }
    return desired;
  }

  /// Captures a high-resolution still photo using the W3C `ImageCapture` API.
  Future<HardwareCameraPhotoPayload> captureStillFromImageCapture({
    required web.MediaStreamTrack track,
    required WebPhotoSize photoSize,
    required web.HTMLVideoElement? video,
    required int fallbackWidth,
    required int fallbackHeight,
    FlashMode flashMode = FlashMode.off,
  }) async {
    final (targetPhotoW, targetPhotoH) = computeScaledDimensions(
      photoSize.width,
      photoSize.height,
      maxStillCaptureDimension,
    );
    final fillLightMode = _resolveFillLightMode(
      flashMode,
      photoSize.supportedFillLightModes,
    );
    try {
      // Omit `fillLightMode` entirely when null: browsers reject explicit
      // `{ fillLightMode: null }` as an invalid `FillLightMode` WebIDL enum.
      final photoSettings = fillLightMode != null
          ? JsPhotoSettings(
              imageWidth: targetPhotoW,
              imageHeight: targetPhotoH,
              fillLightMode: fillLightMode,
            )
          : JsPhotoSettings(
              imageWidth: targetPhotoW,
              imageHeight: targetPhotoH,
            );
      final blob = await JsImageCapture(track).takePhoto(photoSettings).toDart;
      _validateBlobMimeType(blob);
      final negativeBytes = await _readBlobBytes(blob);

      return _buildJpegFallbackPayload(
        negativeBytes: negativeBytes,
        track: track,
        width: targetPhotoW,
        height: targetPhotoH,
        lensFacing: _constraintsService.lensFacingOf(track),
        sourceKind: 'ImageCapture',
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebPhotoCaptureService] captureStillFromImageCapture error ($err); attempting video fallback\n$stackTrace',
      );
      final fallback = await _tryVideoFallback(
        video: video,
        track: track,
        fallbackWidth: fallbackWidth,
        fallbackHeight: fallbackHeight,
      );
      if (fallback != null) {
        return fallback;
      }
      throw _asImageCaptureException(err);
    }
  }

  /// Dispatches still capture across ImageCapture API (high-resolution) with fallback to video frame capture.
  Future<HardwareCameraPhotoPayload?> captureStill({
    required web.MediaStreamTrack? track,
    required WebPhotoSize? maxPhotoSize,
    required web.HTMLVideoElement? video,
    required bool isStreaming,
    required int fallbackWidth,
    required int fallbackHeight,
    HardwareCaptureRequest? request,
    CameraLensFacing? lensFacingOverride,
  }) async {
    if (!isStreaming || track == null) {
      throw const HardwareCaptureUnavailableException(
        WebCameraConstraintConstants.cameraNotRunningReason,
      );
    }

    HardwareCameraException? imageCaptureError;
    if (maxPhotoSize != null && hasImageCapture) {
      try {
        return await captureStillFromImageCapture(
          track: track,
          photoSize: maxPhotoSize,
          video: video,
          fallbackWidth: fallbackWidth,
          fallbackHeight: fallbackHeight,
          flashMode: request?.flashMode ?? FlashMode.off,
        );
      } on Object catch (err, stackTrace) {
        debugPrint(
          '[WebPhotoCaptureService] captureStillFromImageCapture failed ($err); falling back to video element\n$stackTrace',
        );
        imageCaptureError = _asImageCaptureException(err);
      }
    }

    if (_hasReadyVideoDimensions(video)) {
      return captureStillFromVideoElement(
        video: video!,
        track: track,
        fallbackWidth: fallbackWidth,
        fallbackHeight: fallbackHeight,
        request: request,
        lensFacingOverride: lensFacingOverride,
      );
    }

    if (imageCaptureError != null) {
      throw imageCaptureError;
    }

    throw const HardwareCaptureUnavailableException(
      WebCameraConstraintConstants.noImageCaptureOrVideoFrame,
    );
  }
}
