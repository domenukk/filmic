part of 'filmic_controller.dart';

/// Provider for the persistent Darkroom roll in the app's real storage.
final captureRollStoreProvider = Provider<CaptureRollStore>(
  (ref) => CaptureRollStore(
    blobs: openCaptureRollBlobs(ref.watch(storageLocationsProvider)),
    bridge: ref.watch(filmicBridgeServiceProvider),
  ),
);

/// Persistence and lazy blob loading of developed frames in the roll store.
extension FilmicStudioControllerRollX on FilmicStudioController {
  /// Writes [record] and its [developed] buffers to the roll store. A storage
  /// failure is reported as a failed capture status naming the frame, never
  /// swallowed.
  Future<void> _persistCapture(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed,
  ) {
    try {
      return _rollStore.persist(record, developed).then<void>(
        (_) {},
        onError: (Object err, StackTrace _) {
          _reportPersistFailure(record.id, err);
        },
      );
    } on Object catch (err) {
      _reportPersistFailure(record.id, err);
      return SynchronousFuture<void>(null);
    }
  }

  void _reportPersistFailure(String frameId, Object err) {
    debugPrint('FilmicStudioController: saving $frameId failed: $err');
    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusFailed(
          errorMessage: '$frameId ${StringConstants.rollSaveFailed} $err',
        ),
      ),
    );
  }

  /// Loads the ungraded preview BMP for [frameId] on demand from the roll store.
  Future<Uint8List> loadUngradedPreview(String frameId) =>
      _rollStore.readUngradedPreview(frameId);

  /// Loads the full-resolution developed JPEG for [frameId] on demand.
  Future<Uint8List> loadDevelopedJpeg(String frameId) =>
      _rollStore.readDevelopedJpeg(frameId);

  /// Loads the 16-bit DNG negative for [frameId] on demand, or `null` if none.
  Future<Uint8List?> loadNegative(String frameId) =>
      _rollStore.readNegative(frameId);

  FutureOr<(Uint8List, Uint8List?)> _loadExportBytes(
    CapturedFrameRecord record,
  ) {
    Uint8List? syncJpeg;
    Uint8List? syncDng;
    var jpegDone = false;
    var dngDone = false;
    final jpegFuture = _rollStore.readDevelopedJpeg(record.id).then((bytes) {
      syncJpeg = bytes;
      jpegDone = true;
      return bytes;
    });
    final Future<Uint8List?> dngFuture = record.summary.hasNegative
        ? _rollStore.readNegative(record.id).then((bytes) {
            syncDng = bytes;
            dngDone = true;
            return bytes;
          })
        : SynchronousFuture<Uint8List?>(null).then((bytes) {
            dngDone = true;
            return bytes;
          });
    if (jpegDone && dngDone && syncJpeg != null) {
      return (syncJpeg!, syncDng);
    }
    return jpegFuture.then(
      (jpeg) => dngFuture.then((dng) => (jpeg, dng)),
    );
  }
}
