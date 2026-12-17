import '../../rust/api.dart' hide TiffOrientation;
import '../../rust/api/ssot_recipe/edit_doc_api.dart';
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../services/cross_platform_camera_service.dart';
import '../constants/layout_constants.dart';
import '../utils/fmc_media_naming.dart';
import 'camera_enums.dart';
import 'developed_frame_summary.dart';
import 'film_roll_session.dart';
import 'pro_studio_controls.dart' show ProStudioPreferences;

/// Sealed class hierarchy representing shutter / darkroom processing status.
sealed class CameraCaptureStatus {
  const CameraCaptureStatus();
}

final class CaptureStatusIdle extends CameraCaptureStatus {
  const CaptureStatusIdle();
}

final class CaptureStatusInProgress extends CameraCaptureStatus {
  const CaptureStatusInProgress({required this.stageDescription});
  final String stageDescription;
}

final class CaptureStatusSucceeded extends CameraCaptureStatus {
  const CaptureStatusSucceeded({
    required this.summary,
    required this.processingTimeMs,
  });
  final String summary;
  final double processingTimeMs;
}

final class CaptureStatusFailed extends CameraCaptureStatus {
  const CaptureStatusFailed({required this.errorMessage});
  final String errorMessage;
}

/// Immutable record of a developed still frame or burst RAW capture in the
/// darkroom roll. Holds only the in-memory [DevelopedFrameSummary]; the
/// negative, developed JPEG, and ungraded preview live in roll storage.
class CapturedFrameRecord {
  CapturedFrameRecord({
    required this.id,
    required this.timestampIso,
    required this.captureMode,
    required this.stockPreset,
    required this.recipeSnapshot,
    required this.developed,
    required this.shutterSpeedS,
    required this.focusDistanceM,
    required this.lensFocalMm,
    this.hasCalibratedFocalLength = true,
    this.lensApertureF,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.capturedAt,
    this.utcOffsetMinutes,
    String? userCaption,
    this.cameraMake,
    this.cameraModel,
    this.rawMetadata,
    this.captureTier,
    this.fallbackReason,
    this.captureOrientation = CaptureOrientation.deg0,
    this.showFullNegative = false,
    this.rollNumber,
    this.rollFrameNumber,
    this.rollCharacterBypassed = false,
    this.pushPullStop = FilmPushPullStop.boxSpeed,
    this.baseRecipeSnapshot,
    this.gps,
    this.isDeveloping = false,
    this.exportBasename,
    this.savedJpegLibraryUri,
    this.savedDngLibraryUri,
    this.savedPhotosLibraryUri,
    this.savedRecipeHash,
    this.hasUnsavedEdits = false,
    this.isImported = false,
    this.photoFormat = PhotoFileFormat.jpeg,
    this.trashedAt,
    this.stackId,
    this.rawOwnerId,
    int renderOrdinal = _primaryRenderOrdinal,
    this.isRawOnly = false,
    String? savedCubeLutId,
    double? customLutMixStrength,
    this.frameConfigOverride,
    this.editDocument,
  })  : renderOrdinal = renderOrdinal < _primaryRenderOrdinal
            ? _primaryRenderOrdinal
            : renderOrdinal,
        savedCubeLutId = normalizeUserCaption(savedCubeLutId),
        customLutMixStrength = _normalizeLutMixStrength(customLutMixStrength),
        userCaption = normalizeUserCaption(userCaption);

  static const String _rawArchiveFormatCode = 'RAW';
  static const int _primaryRenderOrdinal = 1;

  static double? _normalizeLutMixStrength(double? value) {
    if (value == null || !value.isFinite) {
      return null;
    }
    return value.clamp(
      ProStudioPreferences.minCustomLutMixStrength,
      ProStudioPreferences.maxCustomLutMixStrength,
    );
  }

  /// Trims [raw] and normalizes empty or whitespace-only captions to `null`.
  static String? normalizeUserCaption(String? raw) {
    if (raw == null) {
      return null;
    }
    final trimmed = raw.trim();
    return trimmed.isEmpty ? null : trimmed;
  }

  final String id;
  final String timestampIso;
  final CaptureMode captureMode;
  final FilmStockPreset stockPreset;
  final FilmRecipe recipeSnapshot;
  final DevelopedFrameSummary developed;
  final double shutterSpeedS;
  final double focusDistanceM;

  /// 35 mm-equivalent focal length the frame was framed at (camera focal × digital crop).
  final double lensFocalMm;

  /// `true` iff [lensFocalMm] came from calibrated hardware optics or real EXIF rather than a
  /// webcam/UVC placeholder.
  final bool hasCalibratedFocalLength;

  /// `true` when [lensFocalMm] is positive and genuinely calibrated by hardware/EXIF.
  bool get hasKnownLensFocalMm =>
      hasCalibratedFocalLength && lensFocalMm.isFinite && lensFocalMm > 0.0;

  /// Hardware-reported maximum aperture of the capturing camera, when known.
  final double? lensApertureF;

  /// Non-destructive digital crop factor (`>= 1.0`) applied to the full-sensor RAW negative.
  final double cropFactor;

  /// Short focal label for roll metadata (e.g. `24mm`), or `''` when focal length was not reported.
  String get lensLabel => hasKnownLensFocalMm ? '${lensFocalMm.round()}mm' : '';

  /// Whether this frame is still actively developing in the background queue (S6).
  final bool isDeveloping;

  /// Capture timestamp used for sorting in `FilmicStudioState.unifiedRollItems`.
  final DateTime? capturedAt;

  /// Local civil UTC offset in minutes at capture time, when recorded.
  final int? utcOffsetMinutes;

  /// Optional user-authored frame caption (trimmed, `null` when empty).
  final String? userCaption;

  /// Source camera manufacturer make from EXIF (including imported JPEG/WebP/PNG), when known.
  final String? cameraMake;

  /// Source camera model from EXIF (including imported JPEG/WebP/PNG), when known.
  final String? cameraModel;

  /// Metadata of this frame's own DNG negative; `null` for frames without one.
  final RawMetadataInfo? rawMetadata;
  final HardwareCameraCaptureTier? captureTier;
  final String? fallbackReason;

  /// Snapshotted device orientation at shutter release (S4).
  final CaptureOrientation captureOrientation;

  /// Whether the Darkroom displays/re-develops the uncropped full sensor negative (S3).
  final bool showFullNegative;

  /// S10 film roll number this frame was exposed on, if any.
  final int? rollNumber;

  /// 1-based exposure index within the film roll (`1..=24` or `1..=36`).
  final int? rollFrameNumber;

  /// Whether S10 roll character (expiry/batch/push-pull/leader) is bypassed for "fresh" development.
  final bool rollCharacterBypassed;

  /// Per-image push/pull development stop applied in Film Lab (`Normal` by default).
  final FilmPushPullStop pushPullStop;

  /// Optional parsed 3-layer [FrbPhotoEditDocument] preserving Layer-1/2/3 boundaries.
  final FrbPhotoEditDocument? editDocument;

  /// Clean base recipe before S10 roll character was applied.
  final FilmRecipe? baseRecipeSnapshot;

  /// Geographic coordinates at time of exposure, if geotagging was enabled and locked.
  final GpsCoordinates? gps;

  /// Canonical `FMC_YYYYMMDD_HHMMSS` stem assigned at capture and shared across JPEG, WebP, DNG, and `.filmic`.
  final String? exportBasename;

  /// System photo library / disk URI where the developed JPEG/WebP was last saved (`null` if never saved).
  final String? savedJpegLibraryUri;

  /// System photo library / disk URI where the 16-bit DNG negative was last saved (`null` if never saved).
  final String? savedDngLibraryUri;

  /// Secondary Apple Photos (`ph://`) asset URI when macOS saves both `Pictures/Filmic` and `PHPhotoLibrary` (`S38.3`).
  final String? savedPhotosLibraryUri;

  /// Hash of the serialized recipe at the time [savedJpegLibraryUri] was last written.
  final int? savedRecipeHash;

  /// True when re-developed/edited since the last library save, or when imported externally and not yet saved.
  final bool hasUnsavedEdits;

  /// True when imported from an external photo/RAW file rather than shot with the Filmic shutter.
  final bool isImported;

  /// Chosen photo compression container (`JPEG` or `WebP`) for this frame.
  final PhotoFileFormat photoFormat;

  /// Soft-delete timestamp (UTC) when moved to the Darkroom Trash Bin, or `null` when active.
  final DateTime? trashedAt;

  /// Optional stack group identifier linking sibling renders of the same exposure (`null` -> [id]).
  final String? stackId;

  /// Optional frame identifier of the sibling entry that owns the shared RAW/DNG negative (`null` -> [id]).
  final String? rawOwnerId;

  /// 1-based ordinal of this render variant within its stack (`>= 1`).
  final int renderOrdinal;

  /// True when this record holds an undeveloped RAW/DNG negative without a rendered JPEG/WebP.
  final bool isRawOnly;

  /// Optional saved `.cube` 3D LUT library identifier scoped to this frame.
  final String? savedCubeLutId;

  /// Optional `.cube` 3D LUT mix strength (`[0.0, 1.0]`) scoped to this frame.
  final double? customLutMixStrength;

  /// Optional per-photo photographic border configuration overriding camera defaults.
  final PhotoFrameConfig? frameConfigOverride;

  /// Canonical stack identifier (`stackId` when non-empty, otherwise [id]).
  String get effectiveStackId =>
      (stackId != null && stackId!.isNotEmpty) ? stackId! : id;

  /// Canonical frame ID owning the shared RAW/DNG negative (`rawOwnerId` when non-empty, otherwise [id]).
  String get effectiveRawOwnerId =>
      (rawOwnerId != null && rawOwnerId!.isNotEmpty) ? rawOwnerId! : id;

  /// True when a rendered positive (`developed.jpg` / `developed.webp`) exists for this record.
  bool get hasRenderedOutput =>
      !isRawOnly && !isDeveloping && summary.developedSizeBytes > 0;

  /// True when this record references an internal RAW negative and has a rendered output so pruning is safe.
  bool get canPruneRawNegative =>
      summary.hasNegative && hasRenderedOutput && !isDeveloping;

  /// True when this frame has been soft-deleted into the Darkroom Trash Bin.
  bool get isTrashed => trashedAt != null;

  /// Resolved `FMC_YYYYMMDD_HHMMSS` basename, falling back deterministically to [capturedAt] for v1 entries.
  String get effectiveExportBasename =>
      (exportBasename != null && exportBasename!.isNotEmpty)
          ? exportBasename!
          : FmcMediaNaming.formatBasename(
              capturedAt ?? DateTime.fromMillisecondsSinceEpoch(0, isUtc: true),
              utcOffsetMinutes: utcOffsetMinutes,
            );

  /// True when a developed copy has been saved to the system photo library / disk.
  bool get isSavedToLibrary =>
      savedJpegLibraryUri != null && savedJpegLibraryUri!.isNotEmpty;

  /// True when a developed JPEG/WebP or RAW `.dng` export has been saved to the library or disk.
  bool get hasSavedExport =>
      (savedJpegLibraryUri != null && savedJpegLibraryUri!.isNotEmpty) ||
      (savedDngLibraryUri != null && savedDngLibraryUri!.isNotEmpty) ||
      (savedPhotosLibraryUri != null && savedPhotosLibraryUri!.isNotEmpty);

  /// Format badge reflecting what is actually retained in the internal archive (`RAW`, `JPG`, or `WEBP`) (`S38.3`).
  String get archiveFormatBadge => (isRawOnly || summary.hasNegative)
      ? _rawArchiveFormatCode
      : photoFormat.code;

  /// True when 1-tap Save should highlight in warm brass (unsaved edits, imported photo, or unsaved web frame).
  bool get needsLibrarySave => hasUnsavedEdits || !isSavedToLibrary;

  /// True when [developed.previewBmpBytes] is currently resident in memory.
  bool get hasLoadedPreview => developed.previewBmpBytes.isNotEmpty;

  /// Edge-print DX frame number label (`1A`, `2A`, ...).
  String get dxFrameLabel => '${rollFrameNumber ?? 1}A';

  /// Base recipe used when re-developing "fresh" without roll character.
  FilmRecipe get effectiveBaseRecipe => baseRecipeSnapshot ?? recipeSnapshot;

  DevelopedFrameSummary get summary => developed;
  int get jpegSizeBytes => developed.developedSizeBytes;
  int get dngSizeBytes => developed.negativeSizeBytes ?? 0;

  CapturedFrameRecord copyWith({
    String? id,
    String? timestampIso,
    CaptureMode? captureMode,
    FilmStockPreset? stockPreset,
    FilmRecipe? recipeSnapshot,
    DevelopedFrameSummary? developed,
    double? shutterSpeedS,
    double? focusDistanceM,
    double? lensFocalMm,
    double? lensApertureF,
    double? cropFactor,
    DateTime? capturedAt,
    bool clearCapturedAt = false,
    int? utcOffsetMinutes,
    bool clearUtcOffsetMinutes = false,
    String? userCaption,
    bool clearUserCaption = false,
    String? cameraMake,
    String? cameraModel,
    RawMetadataInfo? rawMetadata,
    bool clearRawMetadata = false,
    HardwareCameraCaptureTier? captureTier,
    String? fallbackReason,
    CaptureOrientation? captureOrientation,
    bool? showFullNegative,
    int? rollNumber,
    int? rollFrameNumber,
    bool? rollCharacterBypassed,
    FilmPushPullStop? pushPullStop,
    FilmRecipe? baseRecipeSnapshot,
    GpsCoordinates? gps,
    bool clearGps = false,
    bool? isDeveloping,
    String? exportBasename,
    String? savedJpegLibraryUri,
    bool clearSavedJpegLibraryUri = false,
    String? savedDngLibraryUri,
    bool clearSavedDngLibraryUri = false,
    String? savedPhotosLibraryUri,
    bool clearSavedPhotosLibraryUri = false,
    int? savedRecipeHash,
    bool? hasUnsavedEdits,
    bool? isImported,
    PhotoFileFormat? photoFormat,
    DateTime? trashedAt,
    bool clearTrashedAt = false,
    String? stackId,
    bool clearStackId = false,
    String? rawOwnerId,
    bool clearRawOwnerId = false,
    int? renderOrdinal,
    bool? isRawOnly,
    bool? hasCalibratedFocalLength,
    String? savedCubeLutId,
    bool clearSavedCubeLutId = false,
    double? customLutMixStrength,
    bool clearCustomLutMixStrength = false,
    PhotoFrameConfig? frameConfigOverride,
    bool clearFrameConfigOverride = false,
    FrbPhotoEditDocument? editDocument,
    bool clearEditDocument = false,
  }) {
    return CapturedFrameRecord(
      id: id ?? this.id,
      timestampIso: timestampIso ?? this.timestampIso,
      captureMode: captureMode ?? this.captureMode,
      stockPreset: stockPreset ?? this.stockPreset,
      recipeSnapshot: recipeSnapshot ?? this.recipeSnapshot,
      developed: developed ?? this.developed,
      shutterSpeedS: shutterSpeedS ?? this.shutterSpeedS,
      focusDistanceM: focusDistanceM ?? this.focusDistanceM,
      lensFocalMm: lensFocalMm ?? this.lensFocalMm,
      hasCalibratedFocalLength:
          hasCalibratedFocalLength ?? this.hasCalibratedFocalLength,
      lensApertureF: lensApertureF ?? this.lensApertureF,
      cropFactor: cropFactor ?? this.cropFactor,
      capturedAt: clearCapturedAt ? null : (capturedAt ?? this.capturedAt),
      utcOffsetMinutes: (clearCapturedAt || clearUtcOffsetMinutes)
          ? null
          : (utcOffsetMinutes ?? this.utcOffsetMinutes),
      userCaption: clearUserCaption
          ? null
          : (userCaption != null
              ? normalizeUserCaption(userCaption)
              : this.userCaption),
      cameraMake: cameraMake ?? this.cameraMake,
      cameraModel: cameraModel ?? this.cameraModel,
      rawMetadata: clearRawMetadata ? null : (rawMetadata ?? this.rawMetadata),
      captureTier: captureTier ?? this.captureTier,
      fallbackReason: fallbackReason ?? this.fallbackReason,
      captureOrientation: captureOrientation ?? this.captureOrientation,
      showFullNegative: showFullNegative ?? this.showFullNegative,
      rollNumber: rollNumber ?? this.rollNumber,
      rollFrameNumber: rollFrameNumber ?? this.rollFrameNumber,
      rollCharacterBypassed:
          rollCharacterBypassed ?? this.rollCharacterBypassed,
      pushPullStop: pushPullStop ?? this.pushPullStop,
      baseRecipeSnapshot: baseRecipeSnapshot ?? this.baseRecipeSnapshot,
      gps: clearGps ? null : (gps ?? this.gps),
      isDeveloping: isDeveloping ?? this.isDeveloping,
      exportBasename: exportBasename ?? this.exportBasename,
      savedJpegLibraryUri: clearSavedJpegLibraryUri
          ? null
          : (savedJpegLibraryUri ?? this.savedJpegLibraryUri),
      savedDngLibraryUri: clearSavedDngLibraryUri
          ? null
          : (savedDngLibraryUri ?? this.savedDngLibraryUri),
      savedPhotosLibraryUri: clearSavedPhotosLibraryUri
          ? null
          : (savedPhotosLibraryUri ?? this.savedPhotosLibraryUri),
      savedRecipeHash: savedRecipeHash ?? this.savedRecipeHash,
      hasUnsavedEdits: hasUnsavedEdits ?? this.hasUnsavedEdits,
      isImported: isImported ?? this.isImported,
      photoFormat: photoFormat ?? this.photoFormat,
      trashedAt: clearTrashedAt ? null : (trashedAt ?? this.trashedAt),
      stackId: clearStackId ? null : (stackId ?? this.stackId),
      rawOwnerId: clearRawOwnerId ? null : (rawOwnerId ?? this.rawOwnerId),
      renderOrdinal: renderOrdinal ?? this.renderOrdinal,
      isRawOnly: isRawOnly ?? this.isRawOnly,
      savedCubeLutId: clearSavedCubeLutId
          ? null
          : (savedCubeLutId != null
              ? normalizeUserCaption(savedCubeLutId)
              : this.savedCubeLutId),
      customLutMixStrength: clearCustomLutMixStrength
          ? null
          : (customLutMixStrength != null
              ? _normalizeLutMixStrength(customLutMixStrength)
              : this.customLutMixStrength),
      frameConfigOverride: clearFrameConfigOverride
          ? null
          : (frameConfigOverride ?? this.frameConfigOverride),
      editDocument:
          clearEditDocument ? null : (editDocument ?? this.editDocument),
    );
  }
}
