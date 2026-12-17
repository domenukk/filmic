import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:video_player/video_player.dart';

const String _contentUriPrefix = 'content://';
const String _httpUriPrefix = 'http://';
const String _httpsUriPrefix = 'https://';
const String _blobUriPrefix = 'blob:';

/// Returns whether a native `video_player` backend is available on this IO platform.
bool hasPlatformVideoPlayerBackend() {
  return defaultTargetPlatform == TargetPlatform.macOS ||
      defaultTargetPlatform == TargetPlatform.iOS ||
      defaultTargetPlatform == TargetPlatform.android;
}

/// Creates a [VideoPlayerController] for a local file path, `content://` URI, or HTTP/blob URL.
VideoPlayerController? createPlatformVideoPlayerController(String path) {
  final trimmed = path.trim();
  if (trimmed.isEmpty || !hasPlatformVideoPlayerBackend()) {
    return null;
  }
  if (trimmed.startsWith(_contentUriPrefix)) {
    return VideoPlayerController.contentUri(Uri.parse(trimmed));
  }
  if (trimmed.startsWith(_httpUriPrefix) ||
      trimmed.startsWith(_httpsUriPrefix) ||
      trimmed.startsWith(_blobUriPrefix)) {
    return VideoPlayerController.networkUrl(Uri.parse(trimmed));
  }
  return VideoPlayerController.file(File(trimmed));
}
