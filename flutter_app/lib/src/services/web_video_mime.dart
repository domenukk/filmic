/// Canonical MIME-type, file-extension, and IndexedDB storage-key helpers for
/// browser and cross-platform video import, export, and sharing.
const String _extMp4 = 'mp4';
const String _extMov = 'mov';
const String _extM4v = 'm4v';
const String _extWebm = 'webm';

const String _mimeMp4 = 'video/mp4';
const String _mimeQuicktime = 'video/quicktime';
const String _mimeM4v = 'video/x-m4v';
const String _mimeWebm = 'video/webm';

const String _developedWebClipKeySuffix = '__developed';

const List<String> _knownVideoDotExtensions = <String>[
  '.$_extMp4',
  '.$_extMov',
  '.$_extM4v',
  '.$_extWebm',
];

/// Maps a video container MIME type (including optional `;codecs=...` suffix)
/// to its canonical lowercase extension without a leading dot.
String extensionForWebVideoMime(String mimeType) {
  final base = mimeType.toLowerCase().split(';').first.trim();
  if (base.contains('quicktime') || base.endsWith('/$_extMov')) {
    return _extMov;
  }
  if (base.contains('x-m4v') || base.endsWith('/$_extM4v')) {
    return _extM4v;
  }
  if (base.contains(_extMp4)) {
    return _extMp4;
  }
  return _extWebm;
}

/// Maps a video filename or path extension to its canonical MIME type.
String mimeTypeForVideoFileName(String fileNameOrPath) {
  final clean = fileNameOrPath.trim().split('#').first.split('?').first;
  final lower = clean.toLowerCase();
  if (lower.endsWith('.$_extMov')) {
    return _mimeQuicktime;
  }
  if (lower.endsWith('.$_extM4v')) {
    return _mimeM4v;
  }
  if (lower.endsWith('.$_extWebm')) {
    return _mimeWebm;
  }
  return _mimeMp4;
}

/// Ensures [displayFileName] ends with the extension matching [mimeType] when
/// sharing a browser video blob (e.g. `.webm` for WebM MediaRecorder output,
/// `.mov` for QuickTime imports).
String normalizeWebVideoShareFileName(String displayFileName, String mimeType) {
  final trimmed = displayFileName.trim();
  if (trimmed.isEmpty) {
    return 'clip.${extensionForWebVideoMime(mimeType)}';
  }
  final targetExt = '.${extensionForWebVideoMime(mimeType)}';
  final lower = trimmed.toLowerCase();
  if (lower.endsWith(targetExt)) {
    return trimmed;
  }
  for (final ext in _knownVideoDotExtensions) {
    if (lower.endsWith(ext)) {
      return '${trimmed.substring(0, trimmed.length - ext.length)}$targetExt';
    }
  }
  return '$trimmed$targetExt';
}

/// IndexedDB persistence key for the developed (graded/trimmed/retimed) copy
/// of a browser video clip, separate from the untouched source key [clipId].
String webDevelopedVideoStorageKey(String clipId) =>
    '${clipId.trim()}$_developedWebClipKeySuffix';

/// Resolves the IndexedDB video persistence key matching [sourcePath].
String webVideoStorageKeyForPath({
  required String clipId,
  required String sourcePath,
  String? developedVideoPath,
}) {
  final dev = developedVideoPath?.trim();
  if (dev != null && dev.isNotEmpty && sourcePath.trim() == dev) {
    return webDevelopedVideoStorageKey(clipId);
  }
  return clipId.trim();
}
