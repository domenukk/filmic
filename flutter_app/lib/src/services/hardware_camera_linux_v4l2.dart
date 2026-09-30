import 'dart:io';

import 'package:path_provider/path_provider.dart';

import 'hardware_camera_models.dart';

/// One pixel format listed by `v4l2-ctl --list-formats-ext` with its largest frame size.
final class V4l2FormatSize {
  const V4l2FormatSize({
    required this.fourcc,
    required this.width,
    required this.height,
  });

  final String fourcc;
  final int width;
  final int height;

  int get pixelCount => width * height;
}

/// Largest Bayer and JPEG-capable sizes of a V4L2 device.
final class V4l2CaptureSizes {
  const V4l2CaptureSizes(
      {required this.largestBayer, required this.largestJpeg});

  /// Largest Bayer (`RGGB`, `BA81`, `RG10`, ...) frame, if the device lists one.
  final V4l2FormatSize? largestBayer;

  /// Largest frame that can become a JPEG negative (`MJPG` preferred, else `YUYV`).
  final V4l2FormatSize? largestJpeg;
}

/// Parses `v4l2-ctl --list-formats-ext` output into the largest size per role.
///
/// Discrete sizes (`Size: Discrete 1920x1080`) and stepwise ranges
/// (`Size: Stepwise 16x16 - 4208x3120 with step 8/8`) are both handled; for a
/// range the upper bound is used.
V4l2CaptureSizes parseV4l2FormatList(String listFormatsExtOutput) {
  final largestPerFormat = <String, V4l2FormatSize>{};
  String? currentFourcc;
  for (final line in listFormatsExtOutput.split('\n')) {
    final formatMatch = _formatLine.firstMatch(line);
    if (formatMatch != null) {
      currentFourcc = formatMatch.group(1);
      continue;
    }
    final sizeMatch =
        _discreteSize.firstMatch(line) ?? _stepwiseMax.firstMatch(line);
    final fourcc = currentFourcc;
    if (sizeMatch == null || fourcc == null) {
      continue;
    }
    final candidate = V4l2FormatSize(
      fourcc: fourcc,
      width: int.parse(sizeMatch.group(1)!),
      height: int.parse(sizeMatch.group(2)!),
    );
    final previous = largestPerFormat[fourcc];
    if (previous == null || candidate.pixelCount > previous.pixelCount) {
      largestPerFormat[fourcc] = candidate;
    }
  }
  return V4l2CaptureSizes(
    largestBayer: _largestOf(
      largestPerFormat.values.where((f) => _bayerFourccs.contains(f.fourcc)),
    ),
    largestJpeg:
        largestPerFormat[_mjpegFourcc] ?? largestPerFormat[_yuyvFourcc],
  );
}

V4l2FormatSize? _largestOf(Iterable<V4l2FormatSize> formats) {
  V4l2FormatSize? best;
  for (final format in formats) {
    if (best == null || format.pixelCount > best.pixelCount) {
      best = format;
    }
  }
  return best;
}

final RegExp _formatLine = RegExp(r"^\s*\[\d+\]:\s*'(\w{4})'");
final RegExp _discreteSize = RegExp(r'Size:\s*Discrete\s+(\d+)x(\d+)');
final RegExp _stepwiseMax =
    RegExp(r'Size:\s*(?:Stepwise|Continuous)\s+\d+x\d+\s*-\s*(\d+)x(\d+)');

const String _mjpegFourcc = 'MJPG';
const String _yuyvFourcc = 'YUYV';
const Set<String> _bayerFourccs = <String>{
  'RGGB', 'GRBG', 'GBRG', 'BA81', 'GB12', 'BA12', 'RG10', 'RG12', 'RG16', //
  'BG10', 'BG12', 'BG16', 'GB10', 'GB16', 'GR10', 'GR12', 'GR16', 'BYR2',
};

/// Linux V4L2 camera access through `v4l2-ctl` (sizes/controls) and `ffmpeg` (capture).
final class LinuxV4l2Camera {
  const LinuxV4l2Camera(this.devicePath);

  final String devicePath;

  static const String _devicePrefix = '/dev/video';
  static const int _probedDeviceCount = 4;
  static const String _v4l2Ctl = 'v4l2-ctl';
  static const String _ffmpeg = 'ffmpeg';
  static const String _captureSubdir = 'captures';
  static const String _captureFilePrefix = 'filmic_v4l2_';
  static const String _deviceMake = 'Linux V4L2';

  /// `ffmpeg -q:v` for YUYV-only cameras (2 = highest practical JPEG quality).
  static const String _ffmpegJpegQuality = '2';
  static const String _ffmpegOverwrite = '-y';
  static const String _ffmpegFormatFlag = '-f';
  static const String _ffmpegV4l2Demuxer = 'video4linux2';
  static const String _ffmpegInputFormatFlag = '-input_format';
  static const String _ffmpegMjpegInput = 'mjpeg';
  static const String _ffmpegYuyvInput = 'yuyv422';
  static const String _ffmpegVideoSizeFlag = '-video_size';
  static const String _ffmpegInputFlag = '-i';
  static const String _ffmpegFramesFlag = '-frames:v';
  static const String _ffmpegSingleFrame = '1';
  static const String _ffmpegCodecFlag = '-c:v';
  static const String _ffmpegStreamCopy = 'copy';
  static const String _ffmpegQualityFlag = '-q:v';
  static const String _v4l2ListFormatsFlag = '--list-formats-ext';
  static const String _v4l2DeviceFlag = '--device';
  static const String _v4l2SetCtrlFlag = '--set-ctrl';

  /// Standard V4L2 `V4L2_CID_FOCUS_ABSOLUTE` scale upper bound (0..255).
  static const double _v4l2FocusAbsoluteMax = 255.0;
  static const double _v4l2MaxDiopters = 10.0;
  static const double _defaultWebcamFocalMm = 3.6;
  static const double _defaultWebcamSensorWidthMm = 4.8;
  static const double _defaultWebcamSensorHeightMm = 3.6;
  static const double _defaultWebcamEquivalentFocalMm = 28.0;
  static const int _nanosPerHundredMicros = 100000;

  /// First existing `/dev/videoN` node, or `null`.
  static LinuxV4l2Camera? find() {
    if (!Platform.isLinux) {
      return null;
    }
    for (var index = 0; index < _probedDeviceCount; index++) {
      final path = '$_devicePrefix$index';
      if (File(path).existsSync()) {
        return LinuxV4l2Camera(path);
      }
    }
    return null;
  }

  /// Enumerates formats with `v4l2-ctl`; failures become a no-hardware reason.
  Future<V4l2CaptureSizes> querySizes() async {
    final ProcessResult result;
    try {
      result = await Process.run(
        _v4l2Ctl,
        <String>[_v4l2DeviceFlag, devicePath, _v4l2ListFormatsFlag],
      );
    } on ProcessException catch (err) {
      throw HardwareCaptureUnavailableException(
        '$_v4l2Ctl (v4l-utils) is required to size $devicePath: ${err.message}',
      );
    }
    if (result.exitCode != 0) {
      throw HardwareCaptureUnavailableException(
        '$_v4l2Ctl failed for $devicePath (exit ${result.exitCode}): ${result.stderr}',
      );
    }
    return parseV4l2FormatList(result.stdout.toString());
  }

  Future<HardwareCameraCapabilities> probe() async {
    final sizes = await querySizes();
    final jpeg = sizes.largestJpeg;
    if (jpeg == null) {
      return HardwareCameraCapabilities.noHardware(
        reason: '$devicePath lists neither MJPG nor YUYV frames',
      );
    }
    final bayer = sizes.largestBayer;
    return HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      deviceMake: _deviceMake,
      deviceModel: devicePath,
      cfaPattern: bayer?.fourcc ?? HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: jpeg.width,
      sensorHeight: jpeg.height,
      lensFacing: CameraLensFacing.external,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      cameraId: devicePath,
      physicalCameras: <PhysicalCameraSpec>[
        PhysicalCameraSpec(
          cameraId: devicePath,
          lensFacing: CameraLensFacing.external,
          focalLengthMm: _defaultWebcamFocalMm,
          sensorWidthMm: _defaultWebcamSensorWidthMm,
          sensorHeightMm: _defaultWebcamSensorHeightMm,
          pixelWidth: jpeg.width,
          pixelHeight: jpeg.height,
          equivalentFocalMm: _defaultWebcamEquivalentFocalMm,
        ),
      ],
      supportsManualFocus: true,
      focusDistanceCalibration: FocusScaleCalibration.uncalibrated,
      minFocusDistanceDiopters: _v4l2MaxDiopters,
      supportedLogSource: HardwareLogSource.none,
      supports10BitHdrEncode: false,
      fallbackReason: bayer == null
          ? '$devicePath has no Bayer format; capturing ${jpeg.fourcc} ${jpeg.width}x${jpeg.height} as JPEG'
          : '$devicePath lists Bayer ${bayer.fourcc} ${bayer.width}x${bayer.height}, but V4L2 Bayer→DNG '
              'capture is not implemented; capturing ${jpeg.fourcc} ${jpeg.width}x${jpeg.height} as JPEG',
    );
  }

  /// Sets V4L2 `V4L2_CID_FOCUS_ABSOLUTE` (`focus_absolute`) when manual focus or
  /// focus metering is requested (`S5`).
  Future<bool> setManualFocus(double focusDioptersOrNorm) async {
    final normalized = (focusDioptersOrNorm <= 1.0
            ? focusDioptersOrNorm
            : (focusDioptersOrNorm / _v4l2MaxDiopters))
        .clamp(0.0, 1.0);
    final focusAbsolute = (normalized * _v4l2FocusAbsoluteMax).round();
    return _setControls(
      'focus_automatic_continuous=0,focus_absolute=$focusAbsolute',
    );
  }

  /// Triggers continuous AF or sets `V4L2_CID_FOCUS_ABSOLUTE` for V4L2 webcams (`S5`).
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
  }) async {
    final distanceFromCenter = ((normX - 0.5).abs() + (normY - 0.5).abs())
        .clamp(0.0, 1.0);
    final focusAbsolute =
        ((1.0 - distanceFromCenter) * _v4l2FocusAbsoluteMax).round();
    return _setControls(
      'focus_automatic_continuous=1,focus_absolute=$focusAbsolute',
    );
  }

  /// Sets V4L2 exposure bias (`auto_exposure_bias`) (`S5`).
  Future<bool> setExposureBias(double evStops) async {
    final biasStep = (evStops * 1000.0).round();
    return _setControls('auto_exposure_bias=$biasStep');
  }

  /// Locks or unlocks V4L2 auto-exposure and continuous autofocus (`S5`).
  Future<bool> setAeAfLock({required bool locked}) async {
    final autoExposureMode = locked ? 1 : 3;
    final autoFocus = locked ? 0 : 1;
    return _setControls(
      'auto_exposure=$autoExposureMode,focus_automatic_continuous=$autoFocus',
    );
  }

  /// Sets manual exposure time (`exposure_time_absolute` in 100µs units) and ISO (`iso_sensitivity`) (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    final exposure100Us = (exposureTimeNs ~/ _nanosPerHundredMicros).clamp(
      1,
      100000,
    );
    return _setControls(
      'auto_exposure=1,exposure_time_absolute=$exposure100Us,iso_sensitivity=$iso',
    );
  }

  Future<bool> _setControls(String controlSpec) async {
    try {
      final result = await Process.run(
        _v4l2Ctl,
        <String>[
          _v4l2DeviceFlag,
          devicePath,
          '$_v4l2SetCtrlFlag=$controlSpec',
        ],
      );
      return result.exitCode == 0;
    } on ProcessException {
      return false;
    }
  }

  /// Grabs one frame at the largest JPEG-capable size into the app capture cache.
  Future<HardwareCameraPhotoPayload> captureJpeg() async {
    final sizes = await querySizes();
    final jpeg = sizes.largestJpeg;
    if (jpeg == null) {
      throw HardwareCaptureUnavailableException(
        '$devicePath lists neither MJPG nor YUYV frames',
      );
    }
    final cacheRoot = await getApplicationCacheDirectory();
    final captureDir = Directory('${cacheRoot.path}/$_captureSubdir');
    await captureDir.create(recursive: true);
    final outPath = '${captureDir.path}/$_captureFilePrefix'
        '${DateTime.now().microsecondsSinceEpoch}${NegativeKind.jpeg.fileExtension}';
    final isMjpeg = jpeg.fourcc == _mjpegFourcc;
    final result = await Process.run(_ffmpeg, <String>[
      _ffmpegOverwrite,
      _ffmpegFormatFlag,
      _ffmpegV4l2Demuxer,
      _ffmpegInputFormatFlag,
      isMjpeg ? _ffmpegMjpegInput : _ffmpegYuyvInput,
      _ffmpegVideoSizeFlag,
      '${jpeg.width}x${jpeg.height}',
      _ffmpegInputFlag,
      devicePath,
      _ffmpegFramesFlag,
      _ffmpegSingleFrame,
      if (isMjpeg) ...<String>[
        _ffmpegCodecFlag,
        _ffmpegStreamCopy
      ] else ...<String>[
        _ffmpegQualityFlag,
        _ffmpegJpegQuality
      ],
      outPath,
    ]);
    if (result.exitCode != 0 || !File(outPath).existsSync()) {
      throw HardwareCaptureFailedException(
        code: _ffmpeg,
        message:
            'ffmpeg capture from $devicePath failed (exit ${result.exitCode}): ${result.stderr}',
      );
    }
    return HardwareCameraPhotoPayload(
      tier: HardwareCameraCaptureTier.hardwareJpegFallback,
      width: jpeg.width,
      height: jpeg.height,
      deviceMake: _deviceMake,
      deviceModel: devicePath,
      negatives: <CapturedNegative>[
        FileNegative(path: outPath, kind: NegativeKind.jpeg),
      ],
      sensorOrientation: SensorMountOrientation.deg0,
      lensFacing: CameraLensFacing.external,
      fallbackReason:
          'V4L2 device $devicePath captured ${jpeg.fourcc} at ${jpeg.width}x${jpeg.height}',
    );
  }
}
