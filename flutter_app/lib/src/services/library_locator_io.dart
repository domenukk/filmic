import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

import '../core/constants/app_constants.dart';

const int _maxParentDirectoryTraversalDepth = 12;

/// Locates `libfilmic_engine.so` / `.dylib` / `.dll` on desktop and `flutter test` runs,
/// or falls back to the platform bundle loader on Android and iOS.
ExternalLibrary? resolveNativeExternalLibrary() {
  final envOverride = Platform.environment[AppConstants.envLibPathKey];
  if (envOverride != null && envOverride.isNotEmpty) {
    final envFile = File(envOverride);
    if (!envFile.existsSync()) {
      throw StateError(
        '${AppConstants.envLibPathKey} was set to "$envOverride" but the file does not exist.',
      );
    }
    return ExternalLibrary.open(envFile.absolute.path);
  }
  if (Platform.isAndroid) {
    // Android loads `libfilmic_engine.so` directly from the APK's native library
    // directory via the platform linker (`RustLib.init` default). Returning early
    // avoids 48 synchronous parent-directory `existsSync()` syscalls on cold start.
    return null;
  }
  final executableParent = File(Platform.resolvedExecutable).parent;
  final executableDir = executableParent.path;
  if (Platform.isIOS) {
    final bundledFramework = File(
      '$executableDir/${AppConstants.iosFrameworkRelativePath}',
    );
    if (bundledFramework.existsSync()) {
      return ExternalLibrary.open(bundledFramework.path);
    }
    try {
      return ExternalLibrary.open(AppConstants.iosFrameworkLoaderPath);
    } on Object catch (err, st) {
      debugPrint(
        'library_locator_io: failed to open iOS loader path: $err\n$st',
      );
      return ExternalLibrary.process(iKnowHowToUseIt: true);
    }
  }
  if (Platform.isMacOS) {
    final bundledDylib = File(
      '$executableDir/${AppConstants.macosBundledFrameworksSubdir}/${AppConstants.macosDylibName}',
    );
    if (bundledDylib.existsSync()) {
      return ExternalLibrary.open(bundledDylib.path);
    }
  }
  final candidatePaths = <String>[
    if (Platform.isLinux)
      '$executableDir/${AppConstants.linuxBundledLibSubdir}/${AppConstants.linuxSoName}',
    if (Platform.isWindows) '$executableDir/${AppConstants.windowsDllName}',
    ...AppConstants.desktopLibrarySearchPaths,
  ];
  var currentDir = executableParent;
  for (var i = 0; i < _maxParentDirectoryTraversalDepth; i++) {
    for (final rel in AppConstants.desktopLibrarySearchPaths) {
      final absolutePath = '${currentDir.path}/$rel';
      if (!candidatePaths.contains(absolutePath)) {
        candidatePaths.add(absolutePath);
      }
    }
    final parent = currentDir.parent;
    if (parent.path == currentDir.path) break;
    currentDir = parent;
  }
  File? newestFile;
  DateTime? newestMtime;
  for (final candidate in candidatePaths) {
    final file = File(candidate);
    if (file.existsSync()) {
      try {
        final mtime = file.lastModifiedSync();
        if (newestMtime == null || mtime.isAfter(newestMtime)) {
          newestFile = file;
          newestMtime = mtime;
        }
      } on Object catch (err, st) {
        debugPrint(
          'library_locator_io: failed to read mtime for $candidate: $err\n$st',
        );
        newestFile ??= file;
      }
    }
  }
  if (newestFile != null) {
    return ExternalLibrary.open(newestFile.absolute.path);
  }
  if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
    final expectedLibName = Platform.isWindows
        ? AppConstants.windowsDllName
        : (Platform.isMacOS
              ? AppConstants.macosDylibName
              : AppConstants.linuxSoName);
    throw StateError(
      'Could not find $expectedLibName on desktop. '
      'Checked candidate paths:\n  - ${candidatePaths.join('\n  - ')}\n'
      'Ensure the Rust engine is built with `cargo build` or set ${AppConstants.envLibPathKey}.',
    );
  }
  return null;
}
