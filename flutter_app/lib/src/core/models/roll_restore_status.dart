/// Progress of loading the persistent Darkroom roll at startup.
sealed class RollRestoreStatus {
  const RollRestoreStatus();
}

/// The roll index and frame summaries are being read from storage.
final class RollRestoring extends RollRestoreStatus {
  const RollRestoring();
}

/// The roll is loaded; new captures can be numbered and saved.
final class RollRestored extends RollRestoreStatus {
  const RollRestored();
}

/// The roll storage could not be read; captures are refused so the existing
/// index is never overwritten.
final class RollRestoreFailed extends RollRestoreStatus {
  const RollRestoreFailed({required this.reason});
  final String reason;
}
