/// Storage directory names and on-disk file names for Filmic's persistent data.
library;

abstract final class StorageConstants {
  /// Sub-directory (native) / object store (web) for saved `.filmic` recipes.
  static const String recipesLocationName = 'recipes';

  /// Sub-directory (native) / object store (web) for the persistent Darkroom roll.
  static const String rollLocationName = 'roll';

  /// Sub-directory of the user's documents directory for exported bundles.
  /// On the web exports are browser downloads; the name labels that location.
  static const String exportsLocationName = 'Filmic';

  /// Suffix of the temporary file written before an atomic rename.
  static const String atomicWriteTempSuffix = '.tmp';

  /// Roll index file at the root of the roll location.
  static const String rollIndexFileName = 'roll_index.json';

  /// Schema version written into (and required from) the roll index.
  static const int rollIndexFormatVersion = 1;

  /// Suffix appended when an unreadable roll index is moved aside.
  static const String damagedFileSuffix = '.damaged';

  /// Separator of roll keys (`FRM-0001/developed.jpg`), on every platform.
  static const String rollKeySeparator = '/';

  /// Per-frame file names inside `roll/<frame id>/`.
  static const String rollNegativeFileName = 'negative.dng';
  static const String rollDevelopedFileName = 'developed.jpg';
  static const String rollPreviewFileName = 'preview.bmp';
  static const String rollUngradedFileName = 'ungraded.bmp';
  static const String rollRecipeFileName = 'recipe.filmic';
  static const String rollManifestFileName = 'manifest.json';

  /// IndexedDB database name and schema version on the web.
  static const String indexedDbDatabaseName = 'filmic';
  static const int indexedDbSchemaVersion = 1;

  /// Prefix of human-readable IndexedDB locations (`indexeddb:roll/FRM-0001/...`).
  static const String indexedDbLocationPrefix = 'indexeddb:';

  /// IndexedDB transaction modes.
  static const String indexedDbReadOnly = 'readonly';
  static const String indexedDbReadWrite = 'readwrite';
}
