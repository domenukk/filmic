import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import '../constants/layout_constants.dart';
import '../../features/film_lab/film_lab_interactive_edit_scope.dart'
    show isFilmLabActivelyEditingNotifier;
import '../theme/filmic_colors.dart';

final class _CachedDecodedBmp {
  _CachedDecodedBmp({required this.bytes, required this.image});

  final Uint8List bytes;
  final ui.Image image;
}

typedef GaplessBmpFrameBuilder =
    Widget Function(
      BuildContext context,
      Widget child,
      Object? displayedMetadata,
    );

/// Gapless single-use BMP/image decoder widget that decodes straight through
/// `ui.instantiateImageCodec`, bypassing `ImageCache` churn on live 60fps
/// viewfinder and focus-loupe frames while retaining the previous `ui.Image`
/// until the new frame finishes decoding.
class GaplessBmpImage extends StatefulWidget {
  const GaplessBmpImage({
    super.key,
    required this.bmpBytes,
    this.fit = BoxFit.cover,
    this.filterQuality = FilterQuality.medium,
    this.checkImageCache = false,
    this.frameMetadata,
    this.frameBuilder,
  });

  final Uint8List bmpBytes;
  final BoxFit fit;
  final FilterQuality filterQuality;
  final bool checkImageCache;
  final Object? frameMetadata;
  final GaplessBmpFrameBuilder? frameBuilder;

  /// Pre-decodes [bytes] into the bounded Darkroom/Film-Lab LRU cache so
  /// switching frames or holding for `Before` resolves synchronously on the
  /// first build without waiting for `ui.instantiateImageCodec`.
  static Future<void> prewarmCache(Uint8List bytes) =>
      _GaplessBmpImageState._prewarmCache(bytes);

  /// Evicts [bytes] from the bounded decoded BMP caches and Flutter's
  /// global [ImageCache] when non-empty.
  static void evict(Uint8List bytes) => _GaplessBmpImageState._evict(bytes);

  /// Clears every decoded image from the bounded LRU and recent-stream caches
  /// (invoked automatically under OS memory pressure via [WidgetsBindingObserver]).
  static void clearCaches() => _GaplessBmpImageState._clearCaches();

  /// Test-only count of images currently retained in the bounded LRU cache.
  @visibleForTesting
  static int get debugCachedImageCount =>
      _GaplessBmpImageState._lruCache.length;

  /// Test-only count of images currently retained in the recent-stream cache.
  @visibleForTesting
  static int get debugRecentStreamCacheCount =>
      _GaplessBmpImageState._recentStreamCache.length;

  /// Optional test-only decoder override for deterministic verification of
  /// post-dispose image cleanup and memory-pressure cancellation.
  @visibleForTesting
  static Future<ui.Image?> Function(Uint8List bytes)? debugImageDecoderOverride;

  @override
  State<GaplessBmpImage> createState() => _GaplessBmpImageState();
}

final class _GaplessBmpMemoryPressureObserver with WidgetsBindingObserver {
  @override
  void didHaveMemoryPressure() {
    _GaplessBmpImageState._clearCaches();
  }
}

class _GaplessBmpImageState extends State<GaplessBmpImage> {
  static const int _maxCachedImages = 16;
  static const int _maxRecentStreamImages = 2;
  static final List<_CachedDecodedBmp> _lruCache = <_CachedDecodedBmp>[];
  static final List<_CachedDecodedBmp> _recentStreamCache =
      <_CachedDecodedBmp>[];
  static final _GaplessBmpMemoryPressureObserver _memoryPressureObserver =
      _GaplessBmpMemoryPressureObserver();
  static bool _memoryPressureObserverRegistered = false;
  static int _cacheEpoch = 0;

  static void _ensureMemoryPressureObserverRegistered() {
    if (_memoryPressureObserverRegistered) {
      return;
    }
    WidgetsBinding.instance.addObserver(_memoryPressureObserver);
    _memoryPressureObserverRegistered = true;
  }

  static void _clearCaches() {
    _cacheEpoch += 1;
    for (final entry in _lruCache) {
      _disposeImageAfterFrame(entry.image);
    }
    _lruCache.clear();
    for (final entry in _recentStreamCache) {
      _disposeImageAfterFrame(entry.image);
    }
    _recentStreamCache.clear();
  }

  static Future<ui.Image?> _decodeImageBytes(
    Uint8List bytes, {
    bool Function()? isCancelled,
  }) async {
    final override = GaplessBmpImage.debugImageDecoderOverride;
    if (override != null) {
      return override(bytes);
    }
    final codec = await ui.instantiateImageCodec(bytes);
    try {
      if (isCancelled?.call() ?? false) {
        return null;
      }
      final frame = await codec.getNextFrame();
      return frame.image;
    } finally {
      codec.dispose();
    }
  }

  static ui.Image? _lookupCachedClone(Uint8List bytes) {
    if (bytes.isEmpty) {
      return null;
    }
    for (var i = _lruCache.length - 1; i >= 0; i--) {
      final entry = _lruCache[i];
      if (_sameFrameBytes(bytes, entry.bytes)) {
        if (i != _lruCache.length - 1) {
          _lruCache
            ..removeAt(i)
            ..add(entry);
        }
        return entry.image.clone();
      }
    }
    for (var i = _recentStreamCache.length - 1; i >= 0; i--) {
      final entry = _recentStreamCache[i];
      if (_sameFrameBytes(bytes, entry.bytes)) {
        return entry.image.clone();
      }
    }
    return null;
  }

  static void _storeRecentStreamFrame(Uint8List bytes, ui.Image image) {
    if (bytes.isEmpty) {
      return;
    }
    _ensureMemoryPressureObserverRegistered();
    for (var i = _recentStreamCache.length - 1; i >= 0; i--) {
      if (_sameFrameBytes(bytes, _recentStreamCache[i].bytes)) {
        final existing = _recentStreamCache.removeAt(i);
        _recentStreamCache.add(existing);
        return;
      }
    }
    while (_recentStreamCache.length >= _maxRecentStreamImages) {
      final evicted = _recentStreamCache.removeAt(0);
      _disposeImageAfterFrame(evicted.image);
    }
    _recentStreamCache.add(
      _CachedDecodedBmp(bytes: bytes, image: image.clone()),
    );
  }

  static void _storeInCache(Uint8List bytes, ui.Image image) {
    if (bytes.isEmpty) {
      return;
    }
    _ensureMemoryPressureObserverRegistered();
    for (var i = _lruCache.length - 1; i >= 0; i--) {
      if (_sameFrameBytes(bytes, _lruCache[i].bytes)) {
        final existing = _lruCache.removeAt(i);
        _lruCache.add(existing);
        return;
      }
    }
    while (_lruCache.length >= _maxCachedImages) {
      final evicted = _lruCache.removeAt(0);
      _disposeImageAfterFrame(evicted.image);
    }
    _lruCache.add(_CachedDecodedBmp(bytes: bytes, image: image.clone()));
  }

  static Future<void> _prewarmCache(Uint8List bytes) async {
    if (bytes.isEmpty) {
      return;
    }
    _ensureMemoryPressureObserverRegistered();
    final existing = _lookupCachedClone(bytes);
    if (existing != null) {
      existing.dispose();
      return;
    }
    final epoch = _cacheEpoch;
    try {
      final decoded = await _decodeImageBytes(
        bytes,
        isCancelled: () => _cacheEpoch != epoch,
      );
      if (decoded == null) {
        return;
      }
      try {
        if (_cacheEpoch == epoch) {
          _storeInCache(bytes, decoded);
        }
      } finally {
        decoded.dispose();
      }
    } on Object catch (error, stackTrace) {
      debugPrint('GaplessBmpImage: prewarm decode error: $error\n$stackTrace');
    }
  }

  static void _evict(Uint8List bytes) {
    if (bytes.isEmpty) {
      return;
    }
    for (var i = _lruCache.length - 1; i >= 0; i--) {
      if (_sameFrameBytes(bytes, _lruCache[i].bytes)) {
        final removed = _lruCache.removeAt(i);
        _disposeImageAfterFrame(removed.image);
      }
    }
    for (var i = _recentStreamCache.length - 1; i >= 0; i--) {
      if (_sameFrameBytes(bytes, _recentStreamCache[i].bytes)) {
        final removed = _recentStreamCache.removeAt(i);
        _disposeImageAfterFrame(removed.image);
      }
    }
    final imageCache = PaintingBinding.instance.imageCache;
    final memoryProvider = MemoryImage(bytes);
    final resizedProvider = ResizeImage.resizeIfNeeded(
      LayoutConstants.contactSheetThumbCacheWidth,
      null,
      memoryProvider,
    );
    imageCache.evict(memoryProvider);
    unawaited(resizedProvider.evict(cache: imageCache));
  }

  static void _disposeImageAfterFrame(ui.Image? image) {
    if (image == null) {
      return;
    }
    final binding = WidgetsBinding.instance;
    if (binding.schedulerPhase != SchedulerPhase.idle) {
      binding.addPostFrameCallback((_) => image.dispose());
    } else {
      image.dispose();
    }
  }

  /// Bytes currently being decoded (or last decoded).
  Uint8List? _decodingBytes;
  Object? _decodingMetadata;

  /// Latest bytes that arrived while a decode was in flight (latest-wins).
  Uint8List? _queuedBytes;
  Object? _queuedMetadata;
  Object? _displayedMetadata;
  ui.Image? _image;
  bool _isDecoding = false;
  bool _isDisposed = false;

  @override
  void initState() {
    super.initState();
    _ensureMemoryPressureObserverRegistered();
    _displayedMetadata = widget.frameMetadata;
    _requestDecode(widget.bmpBytes, widget.frameMetadata, isInitialMount: true);
  }

  @override
  void didUpdateWidget(covariant GaplessBmpImage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(widget.bmpBytes, oldWidget.bmpBytes)) {
      _requestDecode(widget.bmpBytes, widget.frameMetadata);
    } else if (!_isDecoding && _queuedBytes == null) {
      _displayedMetadata = widget.frameMetadata;
    }
  }

  static const int _bmpHeaderBytes = 54;
  static const int _sampleCount = 16;
  static const int _maxLruCachedPixelCount = 4000000;

  /// True when [a] and [b] hold the same encoded frame.
  ///
  /// A cheap sampled probe rejects different frames quickly; a sampled match is
  /// then confirmed byte-for-byte, so two same-sized previews of a similar scene
  /// (common for back-to-back shots) are never mistaken for each other, which
  /// used to show the wrong photo or keep a stale one on screen.
  static bool _sameFrameBytes(Uint8List a, Uint8List? b) {
    if (identical(a, b)) {
      return true;
    }
    if (b == null || a.length != b.length) {
      return false;
    }
    if (a.isEmpty) {
      return true;
    }
    final len = a.length;
    final start = len > _bmpHeaderBytes ? _bmpHeaderBytes : 0;
    final span = len - start;
    if (span > _sampleCount) {
      final step = span ~/ _sampleCount;
      for (var i = 0; i < _sampleCount; i++) {
        final idx = start + i * step;
        if (a[idx] != b[idx]) {
          return false;
        }
      }
      if (a[len - 1] != b[len - 1]) {
        return false;
      }
    }
    return _bytesEqual(a, b);
  }

  static bool _bytesEqual(Uint8List a, Uint8List b) {
    final len = a.length;
    var i = 0;
    // 32-bit words: `Uint64List` is unavailable when compiled to JavaScript.
    if (a.offsetInBytes % 4 == 0 && b.offsetInBytes % 4 == 0) {
      final words = len ~/ 4;
      final wa = a.buffer.asUint32List(a.offsetInBytes, words);
      final wb = b.buffer.asUint32List(b.offsetInBytes, words);
      for (var w = 0; w < words; w++) {
        if (wa[w] != wb[w]) {
          return false;
        }
      }
      i = words * 4;
    }
    for (; i < len; i++) {
      if (a[i] != b[i]) {
        return false;
      }
    }
    return true;
  }

  void _requestDecode(
    Uint8List bytes,
    Object? metadata, {
    bool isInitialMount = false,
  }) {
    if (_sameFrameBytes(bytes, _decodingBytes)) {
      // The wanted frame is already shown or decoding: drop any frame queued in
      // between so it cannot replace the wanted one when the decode finishes.
      _queuedBytes = null;
      _queuedMetadata = null;
      if (_isDecoding) {
        _decodingMetadata = metadata;
      } else {
        _displayedMetadata = metadata;
      }
      return;
    }
    if (_sameFrameBytes(bytes, _queuedBytes)) {
      _queuedMetadata = metadata;
      return;
    }
    if (bytes.isNotEmpty) {
      final cachedClone = _lookupCachedClone(bytes);
      if (cachedClone != null) {
        final previous = _image;
        _decodingBytes = bytes;
        _decodingMetadata = metadata;
        _displayedMetadata = metadata;
        _queuedBytes = null;
        _queuedMetadata = null;
        _image = cachedClone;
        _disposeImageAfterFrame(previous);
        if (mounted && !isInitialMount) {
          setState(() {});
        }
        return;
      }
      if (isInitialMount || widget.checkImageCache) {
        final provider = MemoryImage(bytes);
        final cacheStatus = PaintingBinding.instance.imageCache.statusForKey(
          provider,
        );
        if (cacheStatus.keepAlive || cacheStatus.live) {
          final stream = provider.resolve(ImageConfiguration.empty);
          late final ImageStreamListener listener;
          listener = ImageStreamListener((info, synchronousCall) {
            if (!mounted || _isDisposed) {
              return;
            }
            final cloned = info.image.clone();
            final previous = _image;
            _decodingBytes = bytes;
            _decodingMetadata = metadata;
            _displayedMetadata = metadata;
            _image = cloned;
            _disposeImageAfterFrame(previous);
            if (!synchronousCall) {
              setState(() {});
            }
          });
          stream.addListener(listener);
          stream.removeListener(listener);
          if (identical(_decodingBytes, bytes)) {
            return;
          }
        }
      }
    }
    if (_isDecoding) {
      _queuedBytes = bytes;
      _queuedMetadata = metadata;
      return;
    }
    unawaited(_decode(bytes, metadata));
  }

  Future<void> _decode(Uint8List bytes, Object? metadata) async {
    _isDecoding = true;
    _decodingBytes = bytes;
    _decodingMetadata = metadata;
    final epoch = _cacheEpoch;
    ui.Image? decoded;
    try {
      if (bytes.isNotEmpty) {
        decoded = await _decodeImageBytes(
          bytes,
          isCancelled: () => !mounted || _isDisposed,
        );
      }
    } on Object catch (error, stackTrace) {
      debugPrint('GaplessBmpImage: frame decode error: $error\n$stackTrace');
    }
    _isDecoding = false;
    if (!mounted || _isDisposed) {
      decoded?.dispose();
      return;
    }
    if (decoded != null && _cacheEpoch == epoch) {
      final isOversizedFullRes =
          decoded.width * decoded.height > _maxLruCachedPixelCount;
      if (widget.checkImageCache &&
          !isOversizedFullRes &&
          !isFilmLabActivelyEditingNotifier.value) {
        _storeInCache(bytes, decoded);
      } else {
        _storeRecentStreamFrame(bytes, decoded);
      }
    }
    if (!identical(_decodingBytes, bytes)) {
      decoded?.dispose();
    } else if (decoded != null) {
      final previous = _image;
      final resolvedMeta = _decodingMetadata;
      setState(() {
        _image = decoded;
        _displayedMetadata = resolvedMeta;
      });
      _disposeImageAfterFrame(previous);
    } else if (bytes.isEmpty && _image != null && _queuedBytes == null) {
      // An empty frame means "nothing to show": never keep a previous photo up.
      final previous = _image;
      setState(() {
        _image = null;
        _displayedMetadata = metadata;
      });
      _disposeImageAfterFrame(previous);
    }
    final next = _queuedBytes;
    if (next != null) {
      final nextMeta = _queuedMetadata;
      _queuedBytes = null;
      _queuedMetadata = null;
      unawaited(_decode(next, nextMeta));
    }
  }

  @override
  void dispose() {
    _isDisposed = true;
    _decodingBytes = null;
    _decodingMetadata = null;
    _queuedBytes = null;
    _queuedMetadata = null;
    _disposeImageAfterFrame(_image);
    _image = null;
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final image = _image;
    final Widget rawChild = image == null
        ? const SizedBox.expand()
        : ColoredBox(
            color: FilmicColors.obsidianChassis,
            child: ValueListenableBuilder<bool>(
              valueListenable: isFilmLabActivelyEditingNotifier,
              builder: (context, isActivelyEditing, _) => RawImage(
                image: image,
                fit: widget.fit,
                filterQuality: isActivelyEditing
                    ? FilterQuality.low
                    : widget.filterQuality,
              ),
            ),
          );
    final builder = widget.frameBuilder;
    if (builder == null) {
      return rawChild;
    }
    return builder(
      context,
      rawChild,
      image != null ? _displayedMetadata : widget.frameMetadata,
    );
  }
}
