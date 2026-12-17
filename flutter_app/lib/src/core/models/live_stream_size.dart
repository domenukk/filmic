import '../constants/app_constants.dart';

/// Pixel size of the live viewfinder stream requested from the camera (`S1`).
typedef LiveStreamSize = ({int width, int height});

/// Live viewfinder stream size for a display orientation (`S1`).
///
/// [highRes] hosts resample camera buffers on the GPU before the Rust grade.
/// Zero-copy GPU texture hosts ([zeroCopyTexture] = `true`, Android Vulkan AHB)
/// stream `1080×1440`; bitmap-stream GPU hosts ([zeroCopyTexture] = `false`,
/// iOS/macOS Core Image Lanczos over `engineFrameStream`) stream `720×960` so
/// live preview stays locked at 30 FPS with low memory/thermal load.
LiveStreamSize liveViewfinderStreamSize({
  required bool highRes,
  required bool isLandscape,
  bool zeroCopyTexture = true,
}) =>
    switch ((highRes, zeroCopyTexture, isLandscape)) {
      (true, true, false) => (
          width: AppConstants.viewfinderHighResWidth,
          height: AppConstants.viewfinderHighResHeight,
        ),
      (true, true, true) => (
          width: AppConstants.viewfinderHighResLandscapeWidth,
          height: AppConstants.viewfinderHighResLandscapeHeight,
        ),
      (true, false, false) => (
          width: AppConstants.viewfinderBitmapHighResWidth,
          height: AppConstants.viewfinderBitmapHighResHeight,
        ),
      (true, false, true) => (
          width: AppConstants.viewfinderBitmapHighResLandscapeWidth,
          height: AppConstants.viewfinderBitmapHighResLandscapeHeight,
        ),
      (false, _, false) => (
          width: AppConstants.viewfinderDefaultWidth,
          height: AppConstants.viewfinderDefaultHeight,
        ),
      (false, _, true) => (
          width: AppConstants.viewfinderDefaultLandscapeWidth,
          height: AppConstants.viewfinderDefaultLandscapeHeight,
        ),
    };
