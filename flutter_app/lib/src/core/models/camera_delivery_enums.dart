part of 'camera_enums.dart';

/// B&W optical contrast filter glass chips for monochrome stocks (S9).
enum MonoContrastGlassFilter {
  none(
    label: 'None',
    code: 'NONE',
    glassColor: MonoContrastGlassColors.noneClearGlass,
  ),
  yellow(
    label: 'Yellow',
    code: 'Y8',
    glassColor: MonoContrastGlassColors.yellowY8Glass,
  ),
  orange(
    label: 'Orange',
    code: 'O21',
    glassColor: MonoContrastGlassColors.orangeO21Glass,
  ),
  red(
    label: 'Red',
    code: 'R25',
    glassColor: MonoContrastGlassColors.redR25Glass,
  ),
  green(
    label: 'Green',
    code: 'G11',
    glassColor: MonoContrastGlassColors.greenG11Glass,
  );

  const MonoContrastGlassFilter({
    required this.label,
    required this.code,
    required this.glassColor,
  });

  final String label;
  final String code;
  final Color glassColor;
}

/// UI metadata extensions on Rust `AwbAlgorithm`.
extension AwbAlgorithmUiX on AwbAlgorithm {
  static const String balancedLabel = 'Balanced';
  static const String naturalLabel = 'Natural';
  static const String highlightsLabel = 'Highlights';

  String get code => switch (this) {
        AwbAlgorithm.grayWorld => balancedLabel,
        AwbAlgorithm.weightedGrayWorld => naturalLabel,
        AwbAlgorithm.whitePatch => highlightsLabel,
      };

  String get label => switch (this) {
        AwbAlgorithm.grayWorld => balancedLabel,
        AwbAlgorithm.weightedGrayWorld => naturalLabel,
        AwbAlgorithm.whitePatch => highlightsLabel,
      };
}

/// Clean Title Case pill labels on Rust `AfTrackingMode` for Camera Settings.
extension AfTrackingModeSettingsUiX on AfTrackingMode {
  String get settingsPillLabel => switch (this) {
        AfTrackingMode.off => StringConstants.afTrackingOffLabel,
        AfTrackingMode.facePriority => StringConstants.afTrackingFaceLabel,
        AfTrackingMode.objectTracking => StringConstants.afTrackingObjectLabel,
        AfTrackingMode.faceAndObject =>
          StringConstants.afTrackingFaceAndObjectLabel,
      };
}

/// Viewfinder framing preview mode for prime lens crop factors (S3).
enum FramingViewMode {
  cropView(code: 'CROP', label: 'Crop'),
  frameLines(code: 'LINES', label: 'Frame Lines');

  const FramingViewMode({required this.code, required this.label});

  final String code;
  final String label;
}

/// Configurable shutter & primary thumb-control placement on tablet / wide viewports.
enum TabletShutterPlacement {
  rightSide(code: 'Right', label: 'Right Thumb'),
  leftSide(code: 'Left', label: 'Left Thumb'),
  bottomBar(code: 'Bottom', label: 'Bottom Bar');

  const TabletShutterPlacement({required this.code, required this.label});

  final String code;
  final String label;

  bool get isSideDock =>
      this == TabletShutterPlacement.rightSide ||
      this == TabletShutterPlacement.leftSide;
}

/// UI metadata extensions on Rust `OutputResolution` (S2).
extension OutputResolutionUiX on OutputResolution {
  String get code => switch (this) {
        OutputResolution.native => StringConstants.outputResolutionNativeCode,
        OutputResolution.mp24 => StringConstants.outputResolutionMp24Code,
        OutputResolution.mp16 => StringConstants.outputResolutionMp16Code,
        OutputResolution.mp12 => StringConstants.outputResolutionMp12Code,
      };

  String get label => switch (this) {
        OutputResolution.native => StringConstants.outputResolutionNativeLabel,
        OutputResolution.mp24 => StringConstants.outputResolutionMp24Label,
        OutputResolution.mp16 => StringConstants.outputResolutionMp16Label,
        OutputResolution.mp12 => StringConstants.outputResolutionMp12Label,
      };
}

/// UI metadata extensions on Rust `LensRoute` (S3).
extension LensRouteUiX on LensRoute {
  double get effectiveMp => effectiveMegapixels;
}

/// UI metadata extensions on Rust `CaptureOrientation` (S4).
extension CaptureOrientationUiX on CaptureOrientation {
  int get degrees => switch (this) {
        CaptureOrientation.deg0 => 0,
        CaptureOrientation.deg90 => 90,
        CaptureOrientation.deg180 => 180,
        CaptureOrientation.deg270 => 270,
      };

  double get counterRotationTurns => switch (this) {
        CaptureOrientation.deg0 => 0.0,
        CaptureOrientation.deg90 => -LayoutConstants.counterRotationQuarterTurn,
        CaptureOrientation.deg180 => LayoutConstants.counterRotationHalfTurn,
        CaptureOrientation.deg270 => LayoutConstants.counterRotationQuarterTurn,
      };

  /// Quarter-turn count (`RotatedBox.quarterTurns`) for rotating gallery media
  /// sideways when a portrait-locked phone is held in landscape.
  int get sidewaysGalleryQuarterTurns => switch (this) {
        CaptureOrientation.deg0 || CaptureOrientation.deg180 => 0,
        CaptureOrientation.deg90 => -1,
        CaptureOrientation.deg270 => 1,
      };
}

/// Self-timer shutter delay options in the camera UI.
enum SelfTimerDuration {
  off(seconds: 0, code: 'Off', label: 'Timer Off'),
  sec3(seconds: 3, code: '3s', label: '3s Timer'),
  sec10(seconds: 10, code: '10s', label: '10s Timer');

  const SelfTimerDuration({
    required this.seconds,
    required this.code,
    required this.label,
  });

  final int seconds;
  final String code;
  final String label;
}

/// Mathematical blend modes for multi-exposure composites.
enum CompositeBlendMode {
  additive(
    code: 'ADD',
    label: 'Additive',
    description: 'Sums exposures. Classic double exposure.',
  ),
  average(
    code: 'AVG',
    label: 'Average',
    description: 'Equal weight. Prevents highlight clipping.',
  ),
  darken(
    code: 'DARK',
    label: 'Darken',
    description: 'Keeps darker pixels and silhouettes.',
  ),
  lighten(
    code: 'LIGHT',
    label: 'Lighten',
    description: 'Keeps brighter pixels and light trails.',
  ),
  screen(
    code: 'SCRN',
    label: 'Screen',
    description: 'Soft highlight blend with open midtones.',
  ),
  multiply(
    code: 'MULT',
    label: 'Multiply',
    description: 'Stacked-slide subtractive blend.',
  ),
  photometric(
    code: 'PHOTO',
    label: 'Photometric',
    description: 'Radiance-weighted HDR exposure merge.',
  );

  const CompositeBlendMode({
    required this.code,
    required this.label,
    required this.description,
  });

  final String code;
  final String label;
  final String description;

  MultiExposureBlendMode get toRust => switch (this) {
        CompositeBlendMode.additive => MultiExposureBlendMode.additive,
        CompositeBlendMode.average => MultiExposureBlendMode.average,
        CompositeBlendMode.darken => MultiExposureBlendMode.darken,
        CompositeBlendMode.lighten => MultiExposureBlendMode.lighten,
        CompositeBlendMode.screen => MultiExposureBlendMode.screen,
        CompositeBlendMode.multiply => MultiExposureBlendMode.multiply,
        CompositeBlendMode.photometric => MultiExposureBlendMode.photometric,
      };
}

/// Real-time acquisition status of the device GPS / geolocation hardware.
enum GpsFixStatus {
  off(
    code: 'OFF',
    label: 'Off',
    subtitle: 'Location metadata off',
  ),
  acquiring(
    code: 'SYNC',
    label: 'Acquiring',
    subtitle: 'Searching for signal',
  ),
  locked(
    code: 'LOCK',
    label: 'Locked',
    subtitle: 'Coordinate fix active',
  ),
  denied(
    code: 'DENIED',
    label: 'Denied',
    subtitle: 'Location permission declined',
  ),
  unavailable(
    code: 'UNAVAIL',
    label: 'Unavailable',
    subtitle: 'No location signal',
  );

  const GpsFixStatus({
    required this.code,
    required this.label,
    required this.subtitle,
  });

  final String code;
  final String label;
  final String subtitle;

  /// Whether valid physical coordinates are currently held.
  bool get hasFix => this == GpsFixStatus.locked;
}

/// How live viewfinder pixels reach the screen.
enum LivePreviewSurface {
  /// Graded BMP frames shown as images (native frame streams, Calibration Bench).
  bitmapFrames(
    label: 'Bitmap Frames',
    description: 'Graded BMP frames shown as images.',
  ),

  /// WebGPU canvas graded in place and shown through `HtmlElementView`; the
  /// state's live frames then only carry the async scope readbacks.
  gpuCanvas(
    label: 'WebGPU Canvas',
    description: 'WebGPU canvas graded in place through HtmlElementView.',
  ),

  /// Platform Texture(textureId) zero-copy surface.
  flutterTexture(
    label: 'Zero-Copy Texture',
    description: 'Platform Texture(textureId) zero-copy surface.',
  );

  const LivePreviewSurface({
    required this.label,
    required this.description,
  });

  final String label;
  final String description;
}

/// Output image file format for developed photos (`JPEG`, `WebP`, or hardware-SIMD `JPEG XL`).
enum PhotoFileFormat {
  jpeg(
    code: 'JPG',
    label: 'JPEG',
    extension: 'jpg',
    mimeType: 'image/jpeg',
    defaultQuality: StorageConstants.defaultPhotoCompressionQuality,
  ),
  webp(
    code: 'WEBP',
    label: 'Lossy WebP',
    extension: 'webp',
    mimeType: 'image/webp',
    defaultQuality: StorageConstants.defaultPhotoCompressionQuality,
  ),
  jxl(
    code: 'JXL',
    label: StringConstants.photoFormatJxlLabel,
    extension: 'jxl',
    mimeType: 'image/jxl',
    defaultQuality: StorageConstants.defaultPhotoCompressionQuality,
  );

  const PhotoFileFormat({
    required this.code,
    required this.label,
    required this.extension,
    required this.mimeType,
    required this.defaultQuality,
  });

  final String code;

  /// Encoder quality on this format's own scale (`88` Balanced, `95` Archival).
  final int defaultQuality;
  final String label;
  final String extension;
  final String mimeType;

  PhotoDeliveryFormat get toRust => switch (this) {
        PhotoFileFormat.jpeg => PhotoDeliveryFormat.jpeg,
        PhotoFileFormat.webp => PhotoDeliveryFormat.webp,
        PhotoFileFormat.jxl => PhotoDeliveryFormat.jxl,
      };

  static PhotoFileFormat fromRust(PhotoDeliveryFormat format) =>
      switch (format) {
        PhotoDeliveryFormat.jpeg => PhotoFileFormat.jpeg,
        PhotoDeliveryFormat.webp => PhotoFileFormat.webp,
        PhotoDeliveryFormat.jxl => PhotoFileFormat.jxl,
      };

  static PhotoFileFormat fromNameOrJpeg(Object? raw) {
    if (raw is String) {
      for (final fmt in values) {
        if (fmt.name == raw) {
          return fmt;
        }
      }
    }
    return PhotoFileFormat.jpeg;
  }
}

/// Canonical lossy compression quality presets (`95` Maximum, `88` Standard, `80` Compact).
enum PhotoQualityTier {
  archival95(
    quality: 95,
    code: '95',
    label: 'Maximum',
  ),
  balanced88(
    quality: 88,
    code: '88',
    label: 'Standard',
  ),
  compact80(
    quality: 80,
    code: '80',
    label: 'Compact',
  );

  const PhotoQualityTier({
    required this.quality,
    required this.code,
    required this.label,
  });

  final int quality;
  final String code;
  final String label;

  static int normalizeQuality(
    Object? raw, {
    int fallback = StorageConstants.defaultPhotoCompressionQuality,
  }) {
    if (raw is int) {
      for (final tier in values) {
        if (tier.quality == raw) {
          return tier.quality;
        }
      }
      return raw.clamp(60, 100);
    }
    return fallback;
  }

  static PhotoQualityTier fromQuality(int quality) {
    if (quality >= 92) {
      return PhotoQualityTier.archival95;
    }
    if (quality >= 84) {
      return PhotoQualityTier.balanced88;
    }
    return PhotoQualityTier.compact80;
  }
}
