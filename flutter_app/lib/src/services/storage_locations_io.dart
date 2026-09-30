import 'dart:io';

import 'package:path_provider/path_provider.dart';

import '../core/constants/storage_constants.dart';
import 'storage_locations.dart';

/// Resolves Filmic's storage directories inside the app's real storage:
/// recipes and the roll live in the application-support directory, exports in
/// the user's documents directory. Every directory is created up front so a
/// missing or read-only location fails at startup instead of at capture time.
Future<StorageLocations> resolvePlatformStorageLocations() async {
  final support = await getApplicationSupportDirectory();
  final documents = await getApplicationDocumentsDirectory();
  return createStorageLocationsUnder(
    supportDir: support.path,
    documentsDir: documents.path,
  );
}

/// Builds and creates the Filmic storage layout under explicit roots.
///
/// Used by [resolvePlatformStorageLocations] with `path_provider` roots and by
/// tests with temporary directories, so both exercise the same layout.
StorageLocations createStorageLocationsUnder({
  required String supportDir,
  required String documentsDir,
}) {
  final locations = StorageLocations(
    recipesDir: joinStoragePath(
      supportDir,
      StorageConstants.recipesLocationName,
    ),
    exportsDir: joinStoragePath(
      documentsDir,
      StorageConstants.exportsLocationName,
    ),
    rollDir: joinStoragePath(supportDir, StorageConstants.rollLocationName),
  );
  for (final path in <String>[
    locations.recipesDir,
    locations.exportsDir,
    locations.rollDir,
  ]) {
    Directory(path).createSync(recursive: true);
  }
  return locations;
}

/// Joins a directory and a child name with the platform path separator.
String joinStoragePath(String directory, String child) =>
    '$directory${Platform.pathSeparator}$child';

/// Writes [bytes] to [target] atomically: the data goes to a sibling temp file
/// that is flushed and then renamed over the target, so a crash mid-write
/// never leaves a truncated file behind.
void writeFileAtomically(File target, List<int> bytes) {
  target.parent.createSync(recursive: true);
  final temp = _atomicTempFile(target);
  temp.writeAsBytesSync(bytes, flush: true);
  temp.renameSync(target.path);
}

/// Asynchronous [writeFileAtomically] for large files (roll frames, exports)
/// written from the UI isolate.
Future<void> writeFileAtomicallyAsync(File target, List<int> bytes) async {
  await target.parent.create(recursive: true);
  final temp = _atomicTempFile(target);
  await temp.writeAsBytes(bytes, flush: true);
  await temp.rename(target.path);
}

File _atomicTempFile(File target) =>
    File('${target.path}${StorageConstants.atomicWriteTempSuffix}');
