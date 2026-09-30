import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'storage_locations_io.dart'
    if (dart.library.js_interop) 'storage_locations_web.dart' as platform;

/// Where Filmic keeps its persistent data.
///
/// On native platforms every field is an absolute directory path inside the
/// app's real storage (`path_provider` application-support / documents
/// directories). On the web every field is the name of an IndexedDB object
/// store inside the Filmic database.
final class StorageLocations {
  const StorageLocations({
    required this.recipesDir,
    required this.exportsDir,
    required this.rollDir,
  });

  /// Saved `.filmic` recipe library.
  final String recipesDir;

  /// User-visible exports (developed JPEG + `.filmic` sidecar + DNG bundles).
  final String exportsDir;

  /// Persistent Darkroom roll (per-frame files + roll index).
  final String rollDir;
}

/// Resolves (and creates) the platform storage locations.
///
/// Must complete before the app is started; failures propagate so the app
/// never silently writes to a temporary or invalid location.
Future<StorageLocations> resolveStorageLocations() =>
    platform.resolvePlatformStorageLocations();

/// Resolved storage locations for the running app.
///
/// `main()` overrides this with [resolveStorageLocations]; tests override it
/// with temporary directories. Reading it without an override is a
/// programming error and throws.
final storageLocationsProvider = Provider<StorageLocations>(
  (ref) => throw StateError(
    'storageLocationsProvider was read without an override. Resolve it with '
    'resolveStorageLocations() before runApp (or override it in tests).',
  ),
);
