part of 'filmic_controller.dart';

typedef _ShutterInstant = ({
  DateTime instant,
  CaptureTimestamp timestamp,
});

/// Delivery-aware capture development, lossless archival DNG compression,
/// shutter-fire timestamp snapshotting, and temporary burst/multi-exposure
/// staging cleanup helpers for [FilmicStudioController].
extension FilmicStudioControllerDeliveryX on FilmicStudioController {
  /// Captures a single unified [_ShutterInstant] (`unixEpochMs` + local civil
  /// `utcOffsetMinutes`) at the moment the shutter fires.
  _ShutterInstant _snapshotShutterInstant() {
    final now = _clockNow();
    return (
      instant: now,
      timestamp: FmcMediaNaming.captureTimestampFrom(now),
    );
  }

  /// Builds Rust [CaptureDeliveryOptions] for [format], [quality], and optional [timestamp].
  CaptureDeliveryOptions _buildDeliveryOptions({
    required PhotoFileFormat format,
    required int quality,
    CaptureTimestamp? timestamp,
  }) =>
      CaptureDeliveryOptions(
        format: format.toRust,
        quality: quality,
        captureTimestamp: timestamp,
      );

  /// Deletes temporary `cache/captures/*` or OS scratch files excluding [keepPaths].
  void _deleteTempCaptureFiles(
    Iterable<String?> candidates, {
    Set<String> keepPaths = const <String>{},
  }) {
    for (final candidate in candidates) {
      if (candidate != null &&
          !keepPaths.contains(candidate) &&
          _isTemporaryCaptureCachePath(candidate)) {
        _recipeIo.deleteFileIfExists(candidate);
      }
    }
  }

  /// Develops a single staged DNG or JPEG via Rust [`developCaptureFileWithDelivery`],
  /// automatically recompressing uncompressed source DNGs into lossless Deflate
  /// archival DNGs (`Compression = 8`, `Predictor = 2`) and encoding `.jpg` or `.webp`
  /// with unified local `DateTimeOriginal` + `OffsetTimeOriginal`.
  Future<DevelopedCaptureFile> _developCaptureFileDelivered({
    required String inputPath,
    required String outputPhotoPath,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required CaptureFinishing finishing,
    required PhotoFileFormat format,
    required int quality,
    CaptureTimestamp? captureTimestamp,
  }) =>
      developCaptureFileWithDelivery(
        inputPath: inputPath,
        outputPhotoPath: outputPhotoPath,
        recipe: recipe,
        stockId: stockId,
        finishing: finishing,
        delivery: _buildDeliveryOptions(
          format: format,
          quality: quality,
          timestamp: captureTimestamp,
        ),
      ).then((delivered) => delivered.developed);

  /// Merges and develops a RAW burst or multi-exposure stack via Rust
  /// [`mergeAndDevelopBurstDngFilesWithDelivery`], unconditionally deleting
  /// temporary source DNGs in `cache/captures/` once merged or if development fails.
  Future<DevelopedCaptureFile> _mergeAndDevelopBurstDelivered({
    required List<String> inputPaths,
    required String outputPhotoPath,
    required String? outputDngPath,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required CaptureFinishing finishing,
    required PhotoFileFormat format,
    required int quality,
    CaptureTimestamp? captureTimestamp,
  }) async {
    final keep = <String>{
      outputPhotoPath,
      if (outputDngPath != null) outputDngPath,
    };
    try {
      final delivered = await mergeAndDevelopBurstDngFilesWithDelivery(
        inputPaths: inputPaths,
        outputPhotoPath: outputPhotoPath,
        outputDngPath: outputDngPath,
        recipe: recipe,
        stockId: stockId,
        finishing: finishing,
        delivery: _buildDeliveryOptions(
          format: format,
          quality: quality,
          timestamp: captureTimestamp,
        ),
      );
      return delivered.developed;
    } finally {
      _deleteTempCaptureFiles(inputPaths, keepPaths: keep);
    }
  }

  int get _clampedMultiExposureTargetFrames =>
      _currentState.multiExposureSession.targetFrames.clamp(
        _minMultiExposureTargetFrames,
        _maxMultiExposureTargetFrames,
      );

  bool get _isHardwareLatentMultiExposurePass =>
      _currentState.multiExposureSession.latentFrames.length + 1 <
      _clampedMultiExposureTargetFrames;

  FilmRecipe _resolveHardwareMultiExposureRecipe(FilmRecipe recipe) {
    final session = _currentState.multiExposureSession;
    final targetFrames = _clampedMultiExposureTargetFrames;
    if (session.latentFrames.length + 1 >= targetFrames) {
      final evOffset = _additiveMultiExposureEvOffset(
        frameCount: targetFrames,
        autoEv: session.autoEvCompensation,
        blendMode: session.blendMode,
      );
      if (evOffset != 0.0) {
        return recipe.copyWith(
          exposureCompensation: recipe.exposureCompensation + evOffset,
        );
      }
    }
    return recipe;
  }

  void _recordHardwareLatentExposureFrame({
    required Uint8List previewBytes,
    required FilmRecipe recipe,
    required double processingTimeMs,
    String? rawNegativePath,
    Uint8List? rawNegativeBytes,
  }) {
    final currentSession = _currentState.multiExposureSession;
    final passIndex = currentSession.latentFrames.length + 1;
    final targetFrames = _clampedMultiExposureTargetFrames;
    final latentFrame = LatentExposureFrame(
      frameIndex: passIndex,
      previewJpegBytes: previewBytes,
      rawNegativePath: rawNegativePath,
      rawNegativeBytes: rawNegativeBytes,
      exposureTimeSec: _currentState.shutterSpeedS,
      iso: recipe.iso,
      evCompensation: recipe.exposureCompensation,
      capturedAt: _clockNow().toUtc(),
    );
    final updatedSession = currentSession.copyWith(
      targetFrames: targetFrames,
      latentFrames: <LatentExposureFrame>[
        ...currentSession.latentFrames,
        latentFrame,
      ],
      showGhostOverlay: true,
    );
    _setState(
      _currentState.copyWith(
        multiExposureSession: updatedSession,
        clearInFlightCaptureFrameId: true,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Latent frame $passIndex/$targetFrames stored (${processingTimeMs.toStringAsFixed(1)} ms) — frame pass ${passIndex + 1} in Viewfinder',
          processingTimeMs: processingTimeMs,
        ),
      ),
    );
  }

  bool _consumeMultiExposureLatentPassOrClear({
    required CaptureMode mode,
    required Uint8List previewBytes,
    required FilmRecipe recipe,
    required double processingTimeMs,
    String? rawNegativePath,
    Uint8List? rawNegativeBytes,
  }) {
    if (mode != CaptureMode.multiExposure2x) {
      return false;
    }
    if (_isHardwareLatentMultiExposurePass) {
      _recordHardwareLatentExposureFrame(
        previewBytes: previewBytes,
        recipe: recipe,
        processingTimeMs: processingTimeMs,
        rawNegativePath: rawNegativePath,
        rawNegativeBytes: rawNegativeBytes,
      );
      return true;
    }
    _setState(_currentState.copyWith(clearMultiExposureSession: true));
    return false;
  }
}
