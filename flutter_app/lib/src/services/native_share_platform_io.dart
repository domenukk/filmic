import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';

const String _flutterTestEnvKey = 'FLUTTER_TEST';
const String _xdgOpenExecutable = 'xdg-open';
const String _windowsExplorerExecutable = 'explorer.exe';
const String _windowsSelectFlagPrefix = '/select,';
const String _macosOpenExecutable = 'open';
const String _macosRevealFlag = '-R';

bool get _isFlutterTest => Platform.environment[_flutterTestEnvKey] == 'true';

bool get _hasNativeMethodChannelPlugin =>
    Platform.isIOS || Platform.isAndroid || Platform.isMacOS;

/// Returns whether native/desktop sharing is supported on the current IO host.
bool isShareSupportedPlatform({required bool debugForceEnableChannel}) {
  if (debugForceEnableChannel) {
    return true;
  }
  if (_isFlutterTest) {
    return false;
  }
  if (_hasNativeMethodChannelPlugin) {
    return true;
  }
  return Platform.isLinux || Platform.isWindows;
}

/// Returns whether direct Camera Roll / Photos library saving is supported on IO.
bool isSaveImageToPhotosSupportedPlatform({
  required bool debugForceEnableChannel,
}) {
  return debugForceEnableChannel || Platform.isIOS || Platform.isMacOS;
}

/// Returns whether `exportAndSharePhotoBundle` should also trigger `saveImageToPhotos`.
bool shouldAutoSavePhotosBeforeSharePlatform() => Platform.isIOS;

Future<bool> _tryInvokeNativeShare(
  MethodChannel channel,
  String method,
  Map<String, Object?> arguments,
) async {
  try {
    final success = await channel.invokeMethod<bool>(method, arguments);
    return success ?? false;
  } on MissingPluginException catch (err) {
    debugPrint('NativeShareService.$method MissingPluginException: $err');
    return false;
  } on Object catch (err, stack) {
    debugPrint('NativeShareService.$method error: $err\n$stack');
    return false;
  }
}

/// Shares one or more files via the platform Share Sheet (iOS / Android / macOS)
/// or desktop file manager reveal + clipboard copy (Linux / Windows).
Future<bool> shareFilesPlatform({
  required MethodChannel channel,
  required List<String> validPaths,
  required bool debugForceEnableChannel,
  List<String>? displayNames,
  String? text,
}) async {
  if (validPaths.isEmpty) {
    return false;
  }
  if (debugForceEnableChannel || _hasNativeMethodChannelPlugin) {
    final shared = await _tryInvokeNativeShare(
      channel,
      AppConstants.methodShareFiles,
      <String, Object?>{
        AppConstants.argSharePaths: validPaths,
        if (displayNames != null && displayNames.isNotEmpty)
          AppConstants.argShareDisplayNames: displayNames,
        if (text != null && text.isNotEmpty) AppConstants.argShareText: text,
      },
    );
    if (shared) {
      return true;
    }
    if (_isFlutterTest) {
      return false;
    }
  }
  if (_isFlutterTest) {
    return false;
  }
  if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
    return _shareFilesOnDesktopFallback(validPaths: validPaths, text: text);
  }
  return false;
}

/// Shares plain text or a `filmic://` deep link via the platform Share Sheet
/// (iOS / Android / macOS) or system clipboard on desktop (Linux / Windows).
Future<bool> shareTextPlatform({
  required MethodChannel channel,
  required String text,
  required bool debugForceEnableChannel,
  String? subject,
}) async {
  if (text.trim().isEmpty) {
    return false;
  }
  if (debugForceEnableChannel || _hasNativeMethodChannelPlugin) {
    final shared = await _tryInvokeNativeShare(
      channel,
      AppConstants.methodShareText,
      <String, Object?>{
        AppConstants.argShareText: text,
        if (subject != null && subject.isNotEmpty)
          AppConstants.argShareSubject: subject,
      },
    );
    if (shared) {
      return true;
    }
    if (_isFlutterTest) {
      return false;
    }
  }
  if (_isFlutterTest) {
    return false;
  }
  if (Platform.isLinux || Platform.isWindows || Platform.isMacOS) {
    try {
      await Clipboard.setData(ClipboardData(text: text));
      return true;
    } on Object catch (err, stack) {
      debugPrint(
        'NativeShareService.shareText desktop clipboard fallback failed: $err\n$stack',
      );
    }
  }
  return false;
}

/// Saves a developed JPEG photo file to the system Photos library on iOS/macOS.
Future<bool> saveImageToPhotosPlatform({
  required MethodChannel channel,
  required String path,
  required bool debugForceEnableChannel,
}) async {
  if (!isSaveImageToPhotosSupportedPlatform(
        debugForceEnableChannel: debugForceEnableChannel,
      ) ||
      path.trim().isEmpty) {
    return false;
  }
  return _tryInvokeNativeShare(
    channel,
    AppConstants.methodSaveImageToPhotos,
    <String, Object?>{AppConstants.argShareSavePath: path},
  );
}

Future<bool> _shareFilesOnDesktopFallback({
  required List<String> validPaths,
  String? text,
}) async {
  final existingFiles = validPaths
      .map((path) => File(path.trim()))
      .where((file) => file.existsSync())
      .toList(growable: false);
  if (existingFiles.isEmpty) {
    return false;
  }
  final primaryFile = existingFiles.first;
  try {
    final clipboardPayload = (text != null && text.trim().isNotEmpty)
        ? '$text\n${primaryFile.path}'
        : primaryFile.path;
    await Clipboard.setData(ClipboardData(text: clipboardPayload));
  } on Object catch (err) {
    debugPrint(
      'NativeShareService: desktop clipboard copy note for ${primaryFile.path}: $err',
    );
  }

  try {
    final (executable, args) = Platform.isLinux
        ? (_xdgOpenExecutable, <String>[primaryFile.parent.path])
        : Platform.isWindows
            ? (
                _windowsExplorerExecutable,
                <String>['$_windowsSelectFlagPrefix${primaryFile.path}'],
              )
            : Platform.isMacOS
                ? (
                    _macosOpenExecutable,
                    <String>[_macosRevealFlag, primaryFile.path],
                  )
                : (null, const <String>[]);
    if (executable != null) {
      final result = await Process.run(executable, args);
      return result.exitCode == 0;
    }
  } on Object catch (err, stack) {
    debugPrint(
      'NativeShareService: desktop file reveal failed for ${primaryFile.path}: $err\n$stack',
    );
  }
  return false;
}
