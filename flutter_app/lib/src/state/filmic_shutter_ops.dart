import 'dart:typed_data';

import '../core/constants/app_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../core/models/recipe_extensions.dart';
import '../rust/api.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../services/cross_platform_camera_service.dart';
import '../services/filmic_bridge_service.dart';

/// Shutter release and RAW darkroom capture processing delegate.
abstract final class FilmicShutterOps {
  /// Releases the shutter, acquires sensor raw/still data, and develops it in Rust.
  static Future<void> executeShutterCapture({
    required FilmicBridgeService bridge,
    required CrossPlatformCameraService cameraService,
    required FilmicStudioState state,
    required void Function(FilmicStudioState Function(FilmicStudioState)) updateState,
    required void Function({
      required CaptureMode mode,
      required FilmStockPreset stockPreset,
      required FilmRecipe recipe,
      required DevelopedPhotoResult developed,
      RawMetadataInfo? rawMetadata,
      required String summary,
    }) recordCapture,
  }) async {
    final mode = state.captureMode;
    final recipe = state.activeRecipe;
    final stockId = state.activeStockId;
    final stockPreset = state.activeStockPreset;
    final scene = state.scenePreset;
    const width = AppConstants.darkroomRenderWidth;
    const height = AppConstants.darkroomRenderHeight;

    updateState((s) => s.copyWith(
          captureStatus: CaptureStatusInProgress(
            stageDescription: 'Exposing & developing ${mode.label}...',
          ),
        ));

    try {
      final isHardwareCamera =
          state.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
              state.webCameraActive;

      switch (mode) {
        case CaptureMode.singleRawDng:
          if (isHardwareCamera) {
            // Attempt full-resolution native hardware RAW DNG capture first.
            final stillCapture =
                await cameraService.captureStillPhoto(isRaw: true);
            if (stillCapture != null) {
              if (stillCapture.isRaw) {
                final metadata =
                    bridge.inspectDngMetadata(stillCapture.bytes);
                final developed = bridge.developDngFileBytes(
                  dngBytes: stillCapture.bytes,
                  recipe: recipe,
                  stockId: stockId,
                );
                recordCapture(
                  mode: mode,
                  stockPreset: stockPreset,
                  recipe: recipe,
                  developed: developed,
                  rawMetadata: metadata,
                  summary:
                      'Captured 16-bit Hardware RAW (${stillCapture.width}x${stillCapture.height}, ${metadata.cfaPattern}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
                );
                return;
              }

              // Fallback to high-resolution encoded photo if RAW isn't supported on sensor.
              final developed = bridge.developEncodedPhoto(
                encodedBytes: stillCapture.bytes,
                recipe: recipe,
                stockId: stockId,
              );
              recordCapture(
                mode: mode,
                stockPreset: stockPreset,
                recipe: recipe,
                developed: developed,
                summary:
                    'Captured Native Sensor Photo (${stillCapture.width}x${stillCapture.height}, ${(developed.jpegBytes.length / 1024).toStringAsFixed(1)} KB) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
              );
              return;
            }

            // Fallback to live video frame buffer if still capture is unavailable.
            final cameraFrame = cameraService.pollLiveCameraRgbFrame();
            if (cameraFrame != null) {
              final developed = bridge.developRgbFrame(
                rgbBytes: cameraFrame.rgbBytes,
                width: cameraFrame.width,
                height: cameraFrame.height,
                recipe: recipe,
                stockId: stockId,
              );
              recordCapture(
                mode: mode,
                stockPreset: stockPreset,
                recipe: recipe,
                developed: developed,
                summary:
                    'Captured Live Camera Frame (${cameraFrame.width}x${cameraFrame.height}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
              );
              return;
            }
          }

          // Synthetic sensor simulation fallback.
          final dngBytes = bridge.exportSyntheticDng(
            scene: scene,
            width: width,
            height: height,
            iso: recipe.iso,
            shutterSpeedS: state.shutterSpeedS,
            focusDistanceM: state.focusDistanceM,
          );
          final metadata = bridge.inspectDngMetadata(dngBytes);
          final developed = bridge.developDngFileBytes(
            dngBytes: dngBytes,
            recipe: recipe,
            stockId: stockId,
          );
          recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: recipe,
            developed: developed,
            rawMetadata: metadata,
            summary:
                'Developed 16-bit DNG (${width}x$height, ${metadata.cfaPattern}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
          );

        case CaptureMode.singleFilmJpeg:
          if (isHardwareCamera) {
            // Attempt full-resolution native still capture.
            final stillCapture =
                await cameraService.captureStillPhoto(isRaw: false);
            if (stillCapture != null) {
              final developed = bridge.developEncodedPhoto(
                encodedBytes: stillCapture.bytes,
                recipe: recipe,
                stockId: stockId,
              );
              recordCapture(
                mode: mode,
                stockPreset: stockPreset,
                recipe: recipe,
                developed: developed,
                summary:
                    'Captured Native Film JPEG (${stillCapture.width}x${stillCapture.height}, ${(developed.jpegBytes.length / 1024).toStringAsFixed(1)} KB) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
              );
              return;
            }

            final cameraFrame = cameraService.pollLiveCameraRgbFrame();
            if (cameraFrame != null) {
              final developed = bridge.developRgbFrame(
                rgbBytes: cameraFrame.rgbBytes,
                width: cameraFrame.width,
                height: cameraFrame.height,
                recipe: recipe,
                stockId: stockId,
              );
              recordCapture(
                mode: mode,
                stockPreset: stockPreset,
                recipe: recipe,
                developed: developed,
                summary:
                    'Captured Live Film JPEG (${cameraFrame.width}x${cameraFrame.height}, ${(developed.jpegBytes.length / 1024).toStringAsFixed(1)} KB) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
              );
              return;
            }
          }

          final simFrame = bridge.renderSimulatedViewfinderFrame(
            scene: scene,
            width: width,
            height: height,
            recipe: recipe,
            stockId: stockId,
            iso: recipe.iso,
            shutterSpeedS: state.shutterSpeedS,
            focusDistanceM: state.focusDistanceM,
            timeSec: state.simulationTimeSec,
            useBayerRawPipeline: false,
          );
          final developed = bridge.developEncodedPhoto(
            encodedBytes: simFrame.ungradedBmpBytes,
            recipe: recipe,
            stockId: stockId,
          );
          recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: recipe,
            developed: developed,
            summary:
                'Encoded ICC-profiled Film JPEG (${(developed.jpegBytes.length / 1024).toStringAsFixed(1)} KB) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
          );

        case CaptureMode.burstStack4x:
          final burstFrames = <Uint8List>[];
          for (var i = 0; i < AppConstants.burstFrameCount; i++) {
            final dng = bridge.exportSyntheticDng(
              scene: scene,
              width: AppConstants.viewfinderDefaultWidth,
              height: AppConstants.viewfinderDefaultHeight,
              iso: recipe.iso,
              shutterSpeedS: state.shutterSpeedS,
              focusDistanceM: state.focusDistanceM,
            );
            burstFrames.add(dng);
          }
          final mergedDeveloped = bridge.mergeAndDevelopBurst(
            frames: burstFrames,
            width: AppConstants.viewfinderDefaultWidth,
            height: AppConstants.viewfinderDefaultHeight,
            recipe: recipe,
            stockId: stockId,
          );
          final dngMeta = mergedDeveloped.dngBytes != null
              ? bridge.inspectDngMetadata(mergedDeveloped.dngBytes!)
              : state.inspectedDngMetadata;
          recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: recipe,
            developed: mergedDeveloped,
            rawMetadata: dngMeta,
            summary:
                'Stacked ${AppConstants.burstFrameCount}x RAW Frames via Multi-Scale Alignment in ${mergedDeveloped.processingTimeMs.toStringAsFixed(1)} ms',
          );

        case CaptureMode.bracketHdr3x:
          final hdrRecipe = recipe.copyWith(
            hdrIntensity:
                recipe.hdrIntensity > 0.05 ? recipe.hdrIntensity : 0.65,
            localTonemapStrength: recipe.localTonemapStrength > 0.05
                ? recipe.localTonemapStrength
                : 0.55,
            tonemapMode: TonemapCurveMode.agxDefault.id,
          );
          const bracketMultipliers = <double>[0.35355339, 1.0, 2.82842712];
          final bracketFrames = <Uint8List>[];
          for (final mult in bracketMultipliers) {
            final bracketShutter =
                (state.shutterSpeedS * mult).clamp(1.0 / 8000.0, 1.0);
            final dng = bridge.exportSyntheticDng(
              scene: scene,
              width: AppConstants.viewfinderDefaultWidth,
              height: AppConstants.viewfinderDefaultHeight,
              iso: hdrRecipe.iso,
              shutterSpeedS: bracketShutter,
              focusDistanceM: state.focusDistanceM,
            );
            bracketFrames.add(dng);
          }
          final mergedHdr = bridge.mergeAndDevelopBurst(
            frames: bracketFrames,
            width: AppConstants.viewfinderDefaultWidth,
            height: AppConstants.viewfinderDefaultHeight,
            recipe: hdrRecipe,
            stockId: stockId,
          );
          final metadata = mergedHdr.dngBytes != null
              ? bridge.inspectDngMetadata(mergedHdr.dngBytes!)
              : state.inspectedDngMetadata;
          recordCapture(
            mode: mode,
            stockPreset: stockPreset,
            recipe: hdrRecipe,
            developed: mergedHdr,
            rawMetadata: metadata,
            summary:
                'Merged 3× (±1.5 EV) AgX HDR RAW bracket (${mergedHdr.scopes.dynamicRangeStops.toStringAsFixed(1)} stops DR) in ${mergedHdr.processingTimeMs.toStringAsFixed(1)} ms',
          );
      }
    } on Object catch (err) {
      updateState((s) => s.copyWith(
            captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
          ));
    }
  }
}
