import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:web/web.dart' as web;

import '../core/constants/app_constants.dart';
import 'filmic_recipe_io_web.dart';

const String _shareProperty = 'share';
const String _canShareProperty = 'canShare';
const String _httpPrefix = 'http://';
const String _httpsPrefix = 'https://';
const String _abortErrorName = 'AbortError';

extension type _JsErrorLike._(JSObject _) implements JSObject {
  external String? get name;
}

bool _isUserAbortError(Object err) {
  try {
    if (err.isA<JSObject>()) {
      final name = (err as _JsErrorLike).name;
      if (name == _abortErrorName) {
        return true;
      }
    }
  } on Object catch (probeErr) {
    debugPrint('NativeShareService abort-error probe note: $probeErr');
  }
  return err.toString().contains(_abortErrorName);
}

@JS()
@anonymous
extension type _WebShareData._(JSObject _) implements JSObject {
  external factory _WebShareData({
    String? title,
    String? text,
    String? url,
    JSArray<web.File>? files,
  });
}

extension type _NavigatorWebShareExt._(JSObject _) implements JSObject {
  external JSPromise<JSAny?> share(_WebShareData data);
  external bool canShare(_WebShareData data);
}

bool get _hasWebShareApi =>
    (web.window.navigator as JSObject).has(_shareProperty);

bool get _hasWebCanShareApi =>
    (web.window.navigator as JSObject).has(_canShareProperty);

/// Returns whether sharing is supported on Web (via W3C Web Share API or channel override).
bool isShareSupportedPlatform({required bool debugForceEnableChannel}) {
  return debugForceEnableChannel || _hasWebShareApi;
}

/// Returns whether saving to Photos is supported on Web.
bool isSaveImageToPhotosSupportedPlatform({
  required bool debugForceEnableChannel,
}) {
  return debugForceEnableChannel;
}

/// Returns whether `exportAndSharePhotoBundle` should also trigger `saveImageToPhotos`.
bool shouldAutoSavePhotosBeforeSharePlatform() => false;

Future<bool> _invokeWebShareChannel(
  MethodChannel channel,
  String method,
  Map<String, Object?> arguments,
) async {
  try {
    final success = await channel.invokeMethod<bool>(method, arguments);
    return success ?? false;
  } on Object catch (err, stack) {
    debugPrint('NativeShareService.$method web channel error: $err\n$stack');
    return false;
  }
}

/// Shares one or more files on Web via the W3C `navigator.share` API (`files` array)
/// when supported by the browser, or triggers browser file downloads from cached export blobs.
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
  if (debugForceEnableChannel) {
    return _invokeWebShareChannel(
      channel,
      AppConstants.methodShareFiles,
      <String, Object?>{
        AppConstants.argSharePaths: validPaths,
        if (displayNames != null && displayNames.isNotEmpty)
          AppConstants.argShareDisplayNames: displayNames,
        if (text != null && text.isNotEmpty) AppConstants.argShareText: text,
      },
    );
  }

  final cachedBlobs = validPaths
      .map(lookupCachedWebExportBlob)
      .nonNulls
      .toList();
  final webFiles = <web.File>[
    for (final cached in cachedBlobs)
      web.File(
        <JSAny>[cached.bytes.toJS].toJS,
        cached.fileName,
        web.FilePropertyBag(type: cached.mimeType),
      ),
  ];

  if (_hasWebShareApi && webFiles.isNotEmpty) {
    try {
      final nav = web.window.navigator as _NavigatorWebShareExt;
      final jsFiles = webFiles.toJS;
      final shareData = (text != null && text.isNotEmpty)
          ? _WebShareData(files: jsFiles, text: text)
          : _WebShareData(files: jsFiles);
      final canShareFiles = !_hasWebCanShareApi || nav.canShare(shareData);
      if (canShareFiles) {
        await nav.share(shareData).toDart;
        return true;
      }
    } on Object catch (err, stack) {
      if (_isUserAbortError(err)) {
        return false;
      }
      debugPrint(
        'NativeShareService.shareFiles navigator.share fallback: $err\n$stack',
      );
    }
  }

  for (final cached in cachedBlobs) {
    triggerWebBrowserDownload(
      fileName: cached.fileName,
      mimeType: cached.mimeType,
      bytes: cached.bytes,
    );
  }
  return cachedBlobs.isNotEmpty;
}

/// Shares text or a `filmic://` deep link on Web via W3C `navigator.share`.
Future<bool> shareTextPlatform({
  required MethodChannel channel,
  required String text,
  required bool debugForceEnableChannel,
  String? subject,
}) async {
  final trimmed = text.trim();
  if (trimmed.isEmpty) {
    return false;
  }
  if (debugForceEnableChannel) {
    return _invokeWebShareChannel(
      channel,
      AppConstants.methodShareText,
      <String, Object?>{
        AppConstants.argShareText: text,
        if (subject != null && subject.isNotEmpty)
          AppConstants.argShareSubject: subject,
      },
    );
  }

  if (!_hasWebShareApi) {
    return false;
  }

  try {
    final nav = web.window.navigator as _NavigatorWebShareExt;
    final lower = trimmed.toLowerCase();
    final isHttpUrl =
        lower.startsWith(_httpPrefix) || lower.startsWith(_httpsPrefix);
    final shareData = _WebShareData(
      title: (subject != null && subject.isNotEmpty) ? subject : null,
      text: trimmed,
      url: isHttpUrl ? trimmed : null,
    );
    await nav.share(shareData).toDart;
    return true;
  } on Object catch (err, stack) {
    debugPrint(
      'NativeShareService.shareText navigator.share note: $err\n$stack',
    );
    return false;
  }
}

/// Saves a photo on Web (invokes channel if forced in tests).
Future<bool> saveImageToPhotosPlatform({
  required MethodChannel channel,
  required String path,
  required bool debugForceEnableChannel,
}) async {
  if (!debugForceEnableChannel || path.trim().isEmpty) {
    return false;
  }
  return _invokeWebShareChannel(
    channel,
    AppConstants.methodSaveImageToPhotos,
    <String, Object?>{AppConstants.argShareSavePath: path},
  );
}
