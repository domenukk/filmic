import 'package:video_player/video_player.dart';

const String _httpUriPrefix = 'http://';
const String _httpsUriPrefix = 'https://';
const String _blobUriPrefix = 'blob:';

/// Returns whether a Web HTML5 `<video>` `video_player` backend is available.
bool hasPlatformVideoPlayerBackend() => true;

/// Creates a [VideoPlayerController] for a Web `blob:` or `http(s)://` URL.
VideoPlayerController? createPlatformVideoPlayerController(String path) {
  final trimmed = path.trim();
  if (trimmed.isEmpty) {
    return null;
  }
  if (trimmed.startsWith(_blobUriPrefix) ||
      trimmed.startsWith(_httpUriPrefix) ||
      trimmed.startsWith(_httpsUriPrefix)) {
    return VideoPlayerController.networkUrl(Uri.parse(trimmed));
  }
  return null;
}
