import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/constants/storage_constants.dart';
import 'storage_locations_io.dart'
    if (dart.library.js_interop) 'storage_locations_web.dart' as platform;

/// Joins a storage directory and child name with the active platform's path
/// separator (`Platform.pathSeparator` on native IO, `'/'` on the web).
String joinPlatformStoragePath(String directory, String child) =>
    platform.joinStoragePath(directory, child);

/// Normalizes Windows backslashes to forward slashes for cross-platform path
/// segment checks (e.g. matching `/Library/Caches/` or `/cache/captures/`).
String normalizeStoragePathSeparators(String path) => path.replaceAll(
      StorageConstants.windowsPathSeparator,
      StorageConstants.rollKeySeparator,
    );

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

  /// Persistent Darkroom video clip folder inside [rollDir].
  String get videoNegativesDir =>
      platform.joinStoragePath(rollDir, StorageConstants.videoNegativesSubdir);
}

/// Resolves (and creates) the platform storage locations.
///
/// Must complete before the app is started; failures propagate so the app
/// never silently writes to a temporary or invalid location.
Future<StorageLocations> resolveStorageLocations() =>
    platform.resolvePlatformStorageLocations();

/// Registers a UI-facing callback invoked when browser IndexedDB storage hits
/// `QuotaExceededError`.
void setWebStorageQuotaExceededHandler(
  void Function(String message)? handler,
) =>
    platform.setWebStorageQuotaExceededHandler(handler);

/// Unregisters [handler] only if it is currently the active quota-exceeded
/// callback, preventing a disposed controller from clobbering a newer one.
void clearWebStorageQuotaExceededHandlerIfMatches(
  void Function(String message) handler,
) =>
    platform.clearWebStorageQuotaExceededHandlerIfMatches(handler);

/// Invokes the currently registered web storage quota-exceeded callback from
/// tests so Dart VM and Web tests can verify controller error surfacing.
@visibleForTesting
void triggerWebStorageQuotaExceededForTesting(String message) =>
    platform.notifyWebStorageQuotaExceededForTest(message);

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
