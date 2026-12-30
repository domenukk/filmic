/// One pixel format listed by `v4l2-ctl --list-formats-ext` with its largest frame size.
final class V4l2FormatSize {
  const V4l2FormatSize({
    required this.fourcc,
    required this.width,
    required this.height,
    this.maxFps,
  });

  final String fourcc;
  final int width;
  final int height;
  final double? maxFps;

  int get pixelCount => width * height;
}

/// Largest Bayer and JPEG-capable sizes of a V4L2 device.
final class V4l2CaptureSizes {
  const V4l2CaptureSizes({
    required this.largestBayer,
    required this.largestJpeg,
  });

  /// Largest Bayer (`RGGB`, `BA81`, `RG10`, ...) frame, if the device lists one.
  final V4l2FormatSize? largestBayer;

  /// Largest frame that can become a JPEG negative (`MJPG` preferred, else `YUYV`).
  final V4l2FormatSize? largestJpeg;
}

/// Linux V4L2 capability bitmasks (`<linux/videodev2.h>`).
const int v4l2CapVideoCapture = 0x00000001;
const int v4l2CapVideoOutput = 0x00000002;
const int v4l2CapVideoOverlay = 0x00000004;
const int v4l2CapVbiCapture = 0x00000010;
const int v4l2CapVbiOutput = 0x00000020;
const int v4l2CapSlicedVbiCapture = 0x00000040;
const int v4l2CapSlicedVbiOutput = 0x00000080;
const int v4l2CapVideoCaptureMplane = 0x00001000;
const int v4l2CapVideoOutputMplane = 0x00002000;
const int v4l2CapVideoM2mMplane = 0x00004000;
const int v4l2CapVideoM2m = 0x00008000;
const int v4l2CapTuner = 0x00010000;
const int v4l2CapAudio = 0x00020000;
const int v4l2CapRadio = 0x00040000;
const int v4l2CapModulator = 0x00080000;
const int v4l2CapSdrCapture = 0x00100000;
const int v4l2CapExtPixFormat = 0x00200000;
const int v4l2CapSdrOutput = 0x00400000;
const int v4l2CapMetaCapture = 0x00800000;
const int v4l2CapReadWrite = 0x01000000;
const int v4l2CapEdid = 0x02000000;
const int v4l2CapStreaming = 0x04000000;
const int v4l2CapMetaOutput = 0x08000000;
const int v4l2CapTouch = 0x10000000;
const int v4l2CapIoMc = 0x20000000;
const int v4l2CapExtendedDeviceCaps = 0x80000000;

const int _v4l2CaptureMask = v4l2CapVideoCapture | v4l2CapVideoCaptureMplane;
const int _v4l2RejectMask =
    v4l2CapVideoOutput |
    v4l2CapVideoOutputMplane |
    v4l2CapVideoOverlay |
    v4l2CapVideoM2m |
    v4l2CapVideoM2mMplane |
    v4l2CapTouch |
    v4l2CapRadio |
    v4l2CapTuner |
    v4l2CapModulator |
    v4l2CapAudio |
    v4l2CapEdid |
    v4l2CapSdrCapture |
    v4l2CapSdrOutput |
    v4l2CapMetaOutput |
    v4l2CapVbiCapture |
    v4l2CapVbiOutput |
    v4l2CapSlicedVbiCapture |
    v4l2CapSlicedVbiOutput;

/// Canonical V4L2 MJPEG FourCC (`'MJPG'`).
const String v4l2MjpegFourcc = 'MJPG';
const String _yuyvFourcc = 'YUYV';
const String _yvyuFourcc = 'YVYU';
const String _uyvyFourcc = 'UYVY';
const String _vyuyFourcc = 'VYUY';
const String _nv12Fourcc = 'NV12';
const String _nv21Fourcc = 'NV21';
const String _yv12Fourcc = 'YV12';
const String _yu12Fourcc = 'YU12';
const String _rgb24Fourcc = 'RGB24';
const String _rgb3Fourcc = 'RGB3';
const String _bgr24Fourcc = 'BGR24';
const String _bgr3Fourcc = 'BGR3';
const String _bgr0Fourcc = 'BGR0';
const String _rgb0Fourcc = 'RGB0';
const String _greyFourcc = 'GREY';
const String _y16Fourcc = 'Y16 ';
const String _y16ShortFourcc = 'Y16';

const List<String> _formatPriorityLadder = <String>[
  v4l2MjpegFourcc,
  _yuyvFourcc,
  _yvyuFourcc,
  _uyvyFourcc,
  _vyuyFourcc,
  _nv12Fourcc,
  _nv21Fourcc,
  _yv12Fourcc,
  _yu12Fourcc,
  _bgr0Fourcc,
  _rgb0Fourcc,
  _rgb24Fourcc,
  _rgb3Fourcc,
  _bgr24Fourcc,
  _bgr3Fourcc,
  _greyFourcc,
  _y16Fourcc,
  _y16ShortFourcc,
];

const String _ffmpegMjpegInput = 'mjpeg';
const String _ffmpegYuyvInput = 'yuyv422';
const String _ffmpegYvyuInput = 'yvyu422';
const String _ffmpegUyvyInput = 'uyvy422';
const String _ffmpegVyuyInput = 'vyuy422';
const String _ffmpegNv12Input = 'nv12';
const String _ffmpegNv21Input = 'nv21';
const String _ffmpegYv12Input = 'yv12';
const String _ffmpegYu12Input = 'yuv420p';
const String _ffmpegRgb24Input = 'rgb24';
const String _ffmpegBgr24Input = 'bgr24';
const String _ffmpegBgr0Input = 'bgr0';
const String _ffmpegRgb0Input = 'rgb0';
const String _ffmpegGreyInput = 'gray';
const String _ffmpegY16Input = 'gray16le';

/// Mapping from V4L2 FourCC codes to `ffmpeg -input_format` names.
const Map<String, String> v4l2ToFfmpegInputFormat = <String, String>{
  v4l2MjpegFourcc: _ffmpegMjpegInput,
  _yuyvFourcc: _ffmpegYuyvInput,
  _yvyuFourcc: _ffmpegYvyuInput,
  _uyvyFourcc: _ffmpegUyvyInput,
  _vyuyFourcc: _ffmpegVyuyInput,
  _nv12Fourcc: _ffmpegNv12Input,
  _nv21Fourcc: _ffmpegNv21Input,
  _yv12Fourcc: _ffmpegYv12Input,
  _yu12Fourcc: _ffmpegYu12Input,
  _rgb24Fourcc: _ffmpegRgb24Input,
  _rgb3Fourcc: _ffmpegRgb24Input,
  _bgr24Fourcc: _ffmpegBgr24Input,
  _bgr3Fourcc: _ffmpegBgr24Input,
  _bgr0Fourcc: _ffmpegBgr0Input,
  _rgb0Fourcc: _ffmpegRgb0Input,
  _greyFourcc: _ffmpegGreyInput,
  _y16Fourcc: _ffmpegY16Input,
  _y16ShortFourcc: _ffmpegY16Input,
};

const Set<String> _bayerFourccs = <String>{
  'RGGB', 'GRBG', 'GBRG', 'BGGR', 'BA81', 'GB12', 'BA12', 'RG10', 'RG12',
  'RG16', //
  'BG10', 'BG12', 'BG16', 'GB10', 'GB16', 'GR10', 'GR12', 'GR16', 'BYR2',
  'BA10', 'BA14', 'BA16', 'RG14', 'BG14', 'GB14', 'GR14',
};

/// Parses `v4l2-ctl --list-formats-ext` output into the largest size per role.
///
/// Discrete sizes (`Size: Discrete 1920x1080`) and stepwise ranges
/// (`Size: Stepwise 16x16 - 4208x3120 with step 8/8`) are both handled; for a
/// range the upper bound is used.
V4l2CaptureSizes parseV4l2FormatList(String listFormatsExtOutput) {
  final largestPerFormat = <String, V4l2FormatSize>{};
  String? currentFourcc;
  V4l2FormatSize? currentCandidate;

  void commitCandidate() {
    final candidate = currentCandidate;
    final fourcc = currentFourcc;
    if (candidate != null &&
        fourcc != null &&
        candidate.width > 0 &&
        candidate.height > 0) {
      final previous = largestPerFormat[fourcc];
      if (previous == null ||
          candidate.pixelCount > previous.pixelCount ||
          (candidate.pixelCount == previous.pixelCount &&
              (candidate.maxFps ?? 0) > (previous.maxFps ?? 0))) {
        largestPerFormat[fourcc] = candidate;
      }
    }
  }

  for (final line in listFormatsExtOutput.split('\n')) {
    final formatMatch = _formatLine.firstMatch(line);
    if (formatMatch != null) {
      commitCandidate();
      currentCandidate = null;
      currentFourcc = formatMatch.group(1);
      continue;
    }
    final sizeMatch =
        _discreteSize.firstMatch(line) ?? _stepwiseMax.firstMatch(line);
    final fourcc = currentFourcc;
    if (sizeMatch != null && fourcc != null) {
      commitCandidate();
      currentCandidate = V4l2FormatSize(
        fourcc: fourcc,
        width: int.tryParse(sizeMatch.group(1) ?? '') ?? 0,
        height: int.tryParse(sizeMatch.group(2) ?? '') ?? 0,
      );
      continue;
    }
    final candidate = currentCandidate;
    if (candidate != null) {
      final intervalMatch =
          _intervalDiscrete.firstMatch(line) ??
          _intervalContinuous.firstMatch(line);
      if (intervalMatch != null) {
        final fpsStr = intervalMatch.group(1);
        if (fpsStr != null) {
          final fps = double.tryParse(fpsStr);
          if (fps != null &&
              (candidate.maxFps == null || fps > candidate.maxFps!)) {
            currentCandidate = V4l2FormatSize(
              fourcc: candidate.fourcc,
              width: candidate.width,
              height: candidate.height,
              maxFps: fps,
            );
          }
        }
      }
    }
  }
  commitCandidate();

  V4l2FormatSize? bestJpeg;
  for (final format in _formatPriorityLadder) {
    if (largestPerFormat.containsKey(format)) {
      bestJpeg = largestPerFormat[format];
      break;
    }
  }
  bestJpeg ??= _largestOf(
    largestPerFormat.values.where(
      (f) =>
          !_bayerFourccs.contains(f.fourcc) &&
          v4l2ToFfmpegInputFormat.containsKey(f.fourcc),
    ),
  );

  return V4l2CaptureSizes(
    largestBayer: _largestOf(
      largestPerFormat.values.where((f) => _bayerFourccs.contains(f.fourcc)),
    ),
    largestJpeg: bestJpeg,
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

final RegExp _formatLine = RegExp(r"^\s*\[\d+\]:\s*'([^']+)'");
final RegExp _discreteSize = RegExp(r'Size:\s*Discrete\s+(\d+)x(\d+)');
final RegExp _stepwiseMax = RegExp(
  r'Size:\s*(?:Stepwise|Continuous)\s+\d+x\d+\s*-\s*(\d+)x(\d+)',
);
final RegExp _intervalDiscrete = RegExp(
  r'Interval:\s*Discrete\s+[\d\.]+s\s+\(([\d\.]+)\s*fps\)',
);
final RegExp _intervalContinuous = RegExp(
  r'Interval:\s*(?:Continuous|Stepwise)\s+[\d\.]+s\s*-\s*[\d\.]+s(?:\s+with\s+step\s+[\d\.]+s)?\s+\([\d\.]+\s*-\s*([\d\.]+)\s*fps\)',
);
final RegExp _driverNameLine = RegExp(
  r'Driver name\s*:\s*(.+)$',
  caseSensitive: false,
);
final RegExp _cardNameLine = RegExp(
  r'Card type\s*:\s*(.+)$',
  caseSensitive: false,
);
final RegExp _busInfoLine = RegExp(
  r'Bus info\s*:\s*(.+)$',
  caseSensitive: false,
);
final RegExp _deviceCapsHeader = RegExp(
  r'Device Caps\s*:(?:\s*(0x[0-9a-fA-F]+))?',
  caseSensitive: false,
);
final RegExp _capabilitiesHeader = RegExp(
  r'(?:Driver )?Capabilities\s*:(?:\s*(0x[0-9a-fA-F]+))?',
  caseSensitive: false,
);
final RegExp _hexCapsLine = RegExp(r'^\s*(0x[0-9a-fA-F]+)$');

/// Information about a discovered Linux V4L2 video device.
final class V4l2DeviceInfo {
  const V4l2DeviceInfo({
    required this.devicePath,
    required this.cardName,
    required this.driverName,
    required this.busInfo,
    required this.isCaptureDevice,
  });

  final String devicePath;
  final String cardName;
  final String driverName;
  final String busInfo;
  final bool isCaptureDevice;

  String get displayName => cardName.isNotEmpty ? cardName : devicePath;
}

abstract final class _V4l2TextConstants {
  static const String metadata = 'metadata';
  static const String touch = 'touch';
  static const String videoCapture = 'Video Capture';
  static const String videoCaptureMultiplanar = 'Video Capture Multiplanar';
  static const String metadataCapture = 'Metadata Capture';
  static const String videoMemoryToMemory = 'Video Memory-to-Memory';
  static const String memoryToMemory = 'Memory-to-Memory';
  static const String touchDevice = 'Touch Device';
  static const String touchCapture = 'Touch Capture';
  static const String vbiCapture = 'VBI Capture';
  static const String vbi = 'VBI';
  static const String videoOutput = 'Video Output';
  static const String videoOutputMultiplanar = 'Video Output Multiplanar';
}

bool _isExcludedNodeName(String card, String driver) {
  final lowerCard = card.toLowerCase();
  final lowerDriver = driver.toLowerCase();
  return lowerCard.contains(_V4l2TextConstants.metadata) ||
      lowerDriver.contains(_V4l2TextConstants.metadata) ||
      lowerCard.contains(_V4l2TextConstants.touch) ||
      lowerDriver.contains(_V4l2TextConstants.touch);
}

final class _CapsSectionState {
  int? hexCaps;
  bool hasCapture = false;
  bool isM2m = false;
  bool isTouch = false;
  bool isOutput = false;

  void applyHeaderHex(String? hex) {
    if (hex != null) {
      hexCaps = int.tryParse(hex);
    }
  }

  void applyLine(String line) {
    final hexMatch = _hexCapsLine.firstMatch(line.trim());
    if (hexMatch != null) {
      applyHeaderHex(hexMatch.group(1));
    }
    if ((line.contains(_V4l2TextConstants.videoCapture) ||
            line.contains(_V4l2TextConstants.videoCaptureMultiplanar)) &&
        !line.contains(_V4l2TextConstants.metadataCapture)) {
      hasCapture = true;
    }
    if (line.contains(_V4l2TextConstants.videoMemoryToMemory) ||
        line.contains(_V4l2TextConstants.memoryToMemory)) {
      isM2m = true;
    }
    if (line.contains(_V4l2TextConstants.touchDevice) ||
        line.contains(_V4l2TextConstants.touchCapture) ||
        line.contains(_V4l2TextConstants.touch) ||
        line.contains(_V4l2TextConstants.vbiCapture) ||
        line.contains(_V4l2TextConstants.vbi)) {
      isTouch = true;
    }
    if (line.contains(_V4l2TextConstants.videoOutput) ||
        line.contains(_V4l2TextConstants.videoOutputMultiplanar)) {
      isOutput = true;
    }
  }

  bool isSupportedCapture() {
    final hex = hexCaps;
    if (hex != null) {
      final hasCaptureFlag = (hex & _v4l2CaptureMask) != 0;
      final hasRejectFlag = (hex & _v4l2RejectMask) != 0;
      return hasCaptureFlag && !hasRejectFlag;
    }
    return hasCapture && !isM2m && !isTouch && !isOutput;
  }
}

/// Parses `v4l2-ctl --info` output into [V4l2DeviceInfo].
V4l2DeviceInfo parseV4l2Info(String devicePath, String infoOutput) {
  var driverName = '';
  var cardName = '';
  var busInfo = '';
  final deviceCaps = _CapsSectionState();
  final driverCaps = _CapsSectionState();
  var hasDeviceCapsSection = false;
  var inDeviceCapsSection = false;
  var inDriverCapsSection = false;

  for (final rawLine in infoOutput.split('\n')) {
    final line = rawLine.trimRight();
    final driverMatch = _driverNameLine.firstMatch(line);
    if (driverMatch != null) {
      driverName = driverMatch.group(1)?.trim() ?? '';
      continue;
    }
    final cardMatch = _cardNameLine.firstMatch(line);
    if (cardMatch != null) {
      cardName = cardMatch.group(1)?.trim() ?? '';
      continue;
    }
    final busMatch = _busInfoLine.firstMatch(line);
    if (busMatch != null) {
      busInfo = busMatch.group(1)?.trim() ?? '';
      continue;
    }

    final devMatch = _deviceCapsHeader.firstMatch(line);
    if (devMatch != null) {
      inDeviceCapsSection = true;
      inDriverCapsSection = false;
      hasDeviceCapsSection = true;
      deviceCaps.applyHeaderHex(devMatch.group(1));
      continue;
    }
    final drvMatch = _capabilitiesHeader.firstMatch(line);
    if (drvMatch != null) {
      inDriverCapsSection = true;
      inDeviceCapsSection = false;
      driverCaps.applyHeaderHex(drvMatch.group(1));
      continue;
    }

    if (line.isNotEmpty && !line.startsWith('\t') && !line.startsWith(' ')) {
      inDeviceCapsSection = false;
      inDriverCapsSection = false;
    }

    if (inDeviceCapsSection) {
      deviceCaps.applyLine(line);
    } else if (inDriverCapsSection) {
      driverCaps.applyLine(line);
    }
  }

  final isCapture =
      (hasDeviceCapsSection
          ? deviceCaps.isSupportedCapture()
          : driverCaps.isSupportedCapture()) &&
      !_isExcludedNodeName(cardName, driverName);

  return V4l2DeviceInfo(
    devicePath: devicePath,
    cardName: cardName,
    driverName: driverName,
    busInfo: busInfo,
    isCaptureDevice: isCapture,
  );
}

/// Inclusive integer range for a probed V4L2 camera control (`min..=max` with `step`).
final class V4l2IntControlRange {
  const V4l2IntControlRange({
    required this.min,
    required this.max,
    required this.step,
  });

  final int min;
  final int max;
  final int step;

  bool get isNonEmpty => max > min && step > 0;
}

/// Hardware controls advertised by `v4l2-ctl --list-ctrls` on a V4L2 video node.
final class V4l2ControlInventory {
  const V4l2ControlInventory({
    this.hasAutoExposure = false,
    this.hasAutoFocus = false,
    this.autoExposureBiasRange,
    this.exposureTime100UsRange,
    this.isoRange,
    this.focusAbsoluteRange,
  });

  static const V4l2ControlInventory empty = V4l2ControlInventory();

  final bool hasAutoExposure;
  final bool hasAutoFocus;
  final V4l2IntControlRange? autoExposureBiasRange;
  final V4l2IntControlRange? exposureTime100UsRange;
  final V4l2IntControlRange? isoRange;
  final V4l2IntControlRange? focusAbsoluteRange;

  bool get hasFocusAbsolute =>
      focusAbsoluteRange != null && focusAbsoluteRange!.isNonEmpty;
}

final RegExp _v4l2CtrlDeclLine = RegExp(
  r'^\s*([a-z0-9_]+)\s+0x[0-9a-fA-F]+\s+\(([a-z0-9]+)\)\s*:\s*(.*)$',
);
final RegExp _v4l2CtrlMinToken = RegExp(r'\bmin=(-?\d+)\b');
final RegExp _v4l2CtrlMaxToken = RegExp(r'\bmax=(-?\d+)\b');
final RegExp _v4l2CtrlStepToken = RegExp(r'\bstep=(\d+)\b');
final RegExp _v4l2CtrlFlagsToken = RegExp(r'\bflags=([a-z0-9_,-]+)\b');

const String _ctrlNameAutoExposure = 'auto_exposure';
const String _ctrlNameAutoExposureBias = 'auto_exposure_bias';
const String _ctrlNameExposureAbsolute = 'exposure_time_absolute';
const String _ctrlNameIso = 'iso_sensitivity';
const String _ctrlNameAutoFocus = 'focus_automatic_continuous';
const String _ctrlNameFocusAbsolute = 'focus_absolute';
const String _ctrlFlagInactive = 'inactive';
const String _ctrlFlagReadOnly = 'read-only';
const String _ctrlFlagDisabled = 'disabled';

bool _isWritableControl(String spec, {bool allowInactive = false}) {
  final flags = _v4l2CtrlFlagsToken.firstMatch(spec)?.group(1) ?? '';
  if (flags.contains(_ctrlFlagReadOnly) || flags.contains(_ctrlFlagDisabled)) {
    return false;
  }
  if (!allowInactive && flags.contains(_ctrlFlagInactive)) {
    return false;
  }
  return true;
}

V4l2IntControlRange? _parseControlRange(String spec) {
  final minVal = int.tryParse(
    _v4l2CtrlMinToken.firstMatch(spec)?.group(1) ?? '',
  );
  final maxVal = int.tryParse(
    _v4l2CtrlMaxToken.firstMatch(spec)?.group(1) ?? '',
  );
  if (minVal == null || maxVal == null || maxVal <= minVal) {
    return null;
  }
  final parsedStep =
      int.tryParse(_v4l2CtrlStepToken.firstMatch(spec)?.group(1) ?? '') ?? 1;
  return V4l2IntControlRange(
    min: minVal,
    max: maxVal,
    step: parsedStep > 0 ? parsedStep : 1,
  );
}

/// Parses `v4l2-ctl --list-ctrls` output into a typed [V4l2ControlInventory].
///
/// Note: `exposure_time_absolute`, `iso_sensitivity`, and `focus_absolute` often carry
/// `flags=inactive` while automatic AE/AF is active and become writable once manual mode
/// is selected, so inactive range controls are retained whereas `read-only`/`disabled` are excluded.
V4l2ControlInventory parseV4l2ControlList(String listCtrlsOutput) {
  var hasAutoExposure = false;
  var hasAutoFocus = false;
  V4l2IntControlRange? biasRange;
  V4l2IntControlRange? exposureRange;
  V4l2IntControlRange? isoRange;
  V4l2IntControlRange? focusRange;

  for (final rawLine in listCtrlsOutput.split('\n')) {
    final match = _v4l2CtrlDeclLine.firstMatch(rawLine);
    if (match == null) {
      continue;
    }
    final name = match.group(1) ?? '';
    final spec = match.group(3) ?? '';
    switch (name) {
      case _ctrlNameAutoExposure:
        if (_isWritableControl(spec)) {
          hasAutoExposure = true;
        }
      case _ctrlNameAutoFocus:
        if (_isWritableControl(spec)) {
          hasAutoFocus = true;
        }
      case _ctrlNameAutoExposureBias:
        if (_isWritableControl(spec, allowInactive: true)) {
          biasRange = _parseControlRange(spec);
        }
      case _ctrlNameExposureAbsolute:
        if (_isWritableControl(spec, allowInactive: true)) {
          exposureRange = _parseControlRange(spec);
        }
      case _ctrlNameIso:
        if (_isWritableControl(spec, allowInactive: true)) {
          isoRange = _parseControlRange(spec);
        }
      case _ctrlNameFocusAbsolute:
        if (_isWritableControl(spec, allowInactive: true)) {
          focusRange = _parseControlRange(spec);
        }
    }
  }

  return V4l2ControlInventory(
    hasAutoExposure: hasAutoExposure,
    hasAutoFocus: hasAutoFocus,
    autoExposureBiasRange: biasRange,
    exposureTime100UsRange: exposureRange,
    isoRange: isoRange,
    focusAbsoluteRange: focusRange,
  );
}
