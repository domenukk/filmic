/// Why a persisted roll entry could not be restored.
enum RollDamageKind {
  /// `roll_index.json` itself was unreadable; it was moved aside intact.
  indexUnreadable('Roll index unreadable'),

  /// A frame entry in the index is missing fields or has invalid values.
  indexEntryInvalid('Roll entry invalid'),

  /// A file listed for the frame is missing from storage.
  missingFile('File missing'),

  /// The frame's `manifest.json` failed to decode (corrupt or unsupported).
  manifestUnreadable('Manifest unreadable'),

  /// The frame's `.filmic` recipe sidecar failed to decode.
  recipeUnreadable('Recipe unreadable'),

  /// A crash-recovered pending photo capture exceeded max retries; raw input is preserved.
  pendingCaptureFailed('Pending capture preserved');

  const RollDamageKind(this.label);

  /// Short user-facing label shown on the damaged roll tile.
  final String label;
}

/// A roll entry that exists in storage but could not be restored.
///
/// Damaged entries are listed in the Darkroom, their files are left untouched,
/// and they stay in the roll index so nothing on disk is silently forgotten.
final class DamagedRollEntry {
  const DamagedRollEntry({
    required this.id,
    required this.kind,
    required this.detail,
    required this.location,
  });

  /// Frame id (`FRM-0007`) or the index file name for [RollDamageKind.indexUnreadable].
  final String id;
  final RollDamageKind kind;

  /// Underlying error message.
  final String detail;

  /// Where the damaged data lives (absolute path natively, IndexedDB key on web).
  final String location;
}
