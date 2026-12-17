import 'package:flutter/widgets.dart';

import '../../core/constants/filmic_widget_keys.dart';
import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../services/hardware_camera_models.dart';
import 'smooth_lens_crop_transform.dart';

/// Returns `true` when the zero-copy native `FlutterTexture` surface can paint
/// the live viewfinder directly instead of falling back to CPU/bitmap split or
/// ungraded comparison composition.
bool canRenderFlutterTextureLivePreview({
  required bool splitCompareEnabled,
  required bool holdingOriginalCompare,
  required bool logFlatViewEnabled,
}) =>
    !splitCompareEnabled && !holdingOriginalCompare && !logFlatViewEnabled;

Widget _buildFlutterTextureSurface({
  required int previewTextureId,
  required CameraLensFacing lensFacing,
  required double cropScale,
  required double frameCropFactor,
  required FramingViewMode framingViewMode,
  required double? targetFocalMm,
  required double? streamingSensorEquivalentFocalMm,
  required bool instantCropTransition,
}) {
  Widget texture = Texture(
    key: FilmicViewfinderKeys.viewfinderFlutterTexture,
    textureId: previewTextureId,
  );
  if (lensFacing == CameraLensFacing.front) {
    texture = Transform.flip(
      key: FilmicViewfinderKeys.viewfinderTextureSelfieMirrorFlip,
      flipX: true,
      child: texture,
    );
  }
  final clampedScale = framingViewMode == FramingViewMode.cropView
      ? cropScale.clamp(
          LayoutConstants.unscaledCropFactor,
          LayoutConstants.maxViewfinderCropScale,
        )
      : LayoutConstants.unscaledCropFactor;
  return SmoothLensCropTransform(
    key: FilmicViewfinderKeys.viewfinderTextureCropTween,
    targetFocalMm:
        targetFocalMm ?? LayoutConstants.defaultEquivFocalLengthMm.toDouble(),
    targetCropFactor: clampedScale,
    frameCropFactor: frameCropFactor,
    streamingSensorEquivalentFocalMm: streamingSensorEquivalentFocalMm,
    framingViewMode: framingViewMode,
    duration: instantCropTransition
        ? Duration.zero
        : const Duration(
            milliseconds: LayoutConstants.lensCropTransitionDurationMs,
          ),
    child: texture,
  );
}

/// The live WebGPU viewfinder canvas for [LivePreviewSurface.gpuCanvas]
/// (web only) or zero-copy platform [Texture] for
/// [LivePreviewSurface.flutterTexture]; `null` when frames are shown as images.
Widget? livePreviewSurfaceWidget(
  LivePreviewSurface surface, {
  int? previewTextureId,
  PreviewRenderMode? renderMode,
  CameraLensFacing lensFacing = CameraLensFacing.back,
  double cropScale = LayoutConstants.unscaledCropFactor,
  double frameCropFactor = LayoutConstants.unscaledCropFactor,
  FramingViewMode framingViewMode = FramingViewMode.cropView,
  double? targetFocalMm,
  double? streamingSensorEquivalentFocalMm,
  bool instantCropTransition = false,
  bool allowFlutterTexture = true,
}) =>
    switch (surface) {
      LivePreviewSurface.gpuCanvas => const HtmlElementView(
          key: FilmicViewfinderKeys.viewfinderGpuCanvas,
          viewType: filmicWebgpuPreviewCanvasElementId,
        ),
      LivePreviewSurface.flutterTexture =>
        (allowFlutterTexture && previewTextureId != null)
            ? _buildFlutterTextureSurface(
                previewTextureId: previewTextureId,
                lensFacing: lensFacing,
                cropScale: cropScale,
                frameCropFactor: frameCropFactor,
                framingViewMode: framingViewMode,
                targetFocalMm: targetFocalMm,
                streamingSensorEquivalentFocalMm:
                    streamingSensorEquivalentFocalMm,
                instantCropTransition: instantCropTransition,
              )
            : null,
      LivePreviewSurface.bitmapFrames => (allowFlutterTexture &&
              renderMode == PreviewRenderMode.flutterTexture &&
              previewTextureId != null)
          ? _buildFlutterTextureSurface(
              previewTextureId: previewTextureId,
              lensFacing: lensFacing,
              cropScale: cropScale,
              frameCropFactor: frameCropFactor,
              framingViewMode: framingViewMode,
              targetFocalMm: targetFocalMm,
              streamingSensorEquivalentFocalMm:
                  streamingSensorEquivalentFocalMm,
              instantCropTransition: instantCropTransition,
            )
          : null,
    };
