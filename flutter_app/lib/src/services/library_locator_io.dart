import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

import '../core/constants/app_constants.dart';

/// Locates `libfilmic_engine.so` / `.dylib` / `.dll` on desktop and `flutter test` runs,
/// or falls back to the platform bundle loader on Android and iOS.
ExternalLibrary? resolveNativeExternalLibrary() {
  final envOverride = Platform.environment[AppConstants.envLibPathKey];
  if (envOverride != null && envOverride.isNotEmpty) {
    final envFile = File(envOverride);
    if (envFile.existsSync()) {
      return ExternalLibrary.open(envFile.absolute.path);
    }
  }
  if (Platform.isIOS) {
    final executableDir = File(Platform.resolvedExecutable).parent.path;
    final bundledFramework =
        File('$executableDir/${AppConstants.iosFrameworkRelativePath}');
    if (bundledFramework.existsSync()) {
      return ExternalLibrary.open(bundledFramework.path);
    }
    try {
      return ExternalLibrary.open(AppConstants.iosFrameworkLoaderPath);
    } on Object {
      return ExternalLibrary.process(iKnowHowToUseIt: true);
    }
  }
  if (Platform.isMacOS) {
    final executableDir = File(Platform.resolvedExecutable).parent.path;
    final bundledDylib = File('$executableDir/../Frameworks/libfilmic_engine.dylib');
    if (bundledDylib.existsSync()) {
      return ExternalLibrary.open(bundledDylib.path);
    }
  }
  File? newestFile;
  DateTime? newestMtime;
  for (final candidate in AppConstants.desktopLibrarySearchPaths) {
    final file = File(candidate);
    if (file.existsSync()) {
      final mtime = file.lastModifiedSync();
      if (newestMtime == null || mtime.isAfter(newestMtime)) {
        newestFile = file;
        newestMtime = mtime;
      }
    }
  }
  if (newestFile != null) {
    return ExternalLibrary.open(newestFile.absolute.path);
  }
  return null;
}
