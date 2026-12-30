part of 'filmic_controller.dart';

const Duration _qrScanMinInterval = Duration(milliseconds: 400);
const Duration _qrDetectionHoldDuration = Duration(milliseconds: 1500);
const Duration _qrDismissSuppressionDuration = Duration(seconds: 6);
const int _defaultStockCatalogThumbnailMaxEdgePx = 96;
const int _webQrScanMaxLongEdgePx = 640;
const int _androidVulkanScopeThumbMaxEdgePx = 200;
const int _qrBoundsNormElementCount = 4;
const int _rgbChannelsPerPixel = 3;
const int _maxCustomRecipeThumbnails = 32;
const String _pngShareMimeType = 'image/png';
const String _pngShareFileExtension = '.png';
const String _recipeCardFileSuffix = '-recipe-card';
const String _filmicJsonShareMimeType = 'application/json';
const Set<String> _safeExternalQrSchemes = <String>{
  'https',
  'http',
  'mailto',
  'tel',
};

QrScanDetection? Function() _buildScanQrFromRgb8Task({
  required Uint8List rgbBytes,
  required int width,
  required int height,
}) =>
    () => const FilmicBridgeService().scanQrFromRgb8(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
    );

QrScanDetection? Function() _buildScanQrFromEncodedTask(
  Uint8List encodedBytes,
) =>
    () => const FilmicBridgeService().scanQrFromEncodedImage(encodedBytes);

Uint8List Function() _buildRenderRecipeQrCardTask({
  required FilmRecipe recipe,
  required Uint8List? samplePhotoBytes,
  required String shareUrl,
  required RecipeQrCardStyle style,
}) =>
    () => const FilmicBridgeService().renderRecipeQrCardPng(
      recipe: recipe,
      samplePhotoBytes: samplePhotoBytes,
      shareUrl: shareUrl,
      style: style,
    );

List<StockCatalogThumbnail> Function() _buildRenderStockThumbnailsTask({
  required Uint8List sourceImageBytes,
  required List<FilmRecipe> customRecipes,
  required int maxEdgePx,
}) =>
    () => const FilmicBridgeService().renderStockCatalogThumbnails(
      sourceImageBytes: sourceImageBytes,
      customRecipes: customRecipes,
      maxEdgePx: maxEdgePx,
    );

/// Viewfinder QR code detection, safe payload activation, shareable PNG Recipe
/// QR Cards, `.filmic` file sharing, and live Film Lab stock mini-thumbnails.
extension FilmicStudioControllerQrAndShareX on FilmicStudioController {
  /// Enables or disables live viewfinder QR code detection (persisted across launches).
  void setQrScannerEnabled(bool enabled) {
    if (_currentState.qrScannerEnabled == enabled) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    unawaited(_cameraService.setQrScannerEnabled(enabled: enabled));
    _setState(
      _currentState.copyWith(
        qrScannerEnabled: enabled,
        clearDetectedViewfinderQr: !enabled,
      ),
    );
    if (!enabled) {
      _lastQrDetectedAt = null;
    }
  }

  /// Dismisses the currently visible viewfinder QR action pill and suppresses
  /// re-detecting the same payload for a short cooldown window.
  void dismissDetectedQr() {
    final active = _currentState.detectedViewfinderQr;
    if (active == null) {
      return;
    }
    _dismissQrPayload(active.payload);
  }

  void _dismissQrPayload(String payload) {
    _dismissedQrPayload = payload;
    _dismissedQrUntil = _clockNow().add(_qrDismissSuppressionDuration);
    _lastQrDetectedAt = null;
    if (_currentState.detectedViewfinderQr != null) {
      _setState(_currentState.copyWith(clearDetectedViewfinderQr: true));
    }
  }

  /// Runs the viewfinder QR detector immediately on an explicit frame (RGB8 or
  /// encoded BMP/PNG/JPEG) and updates [FilmicStudioState.detectedViewfinderQr].
  Future<QrScanDetection?> scanViewfinderFrameForQr({
    Uint8List? rgbBytes,
    int width = 0,
    int height = 0,
    Uint8List? encodedImageBytes,
  }) async {
    if (!_currentState.qrScannerEnabled ||
        _currentState.activeWorkspace != WorkspaceTab.viewfinder) {
      return null;
    }
    final session = _session;
    if (session == null) {
      return null;
    }
    final hasValidRgb =
        rgbBytes != null &&
        width > 0 &&
        height > 0 &&
        rgbBytes.length == width * height * _rgbChannelsPerPixel;
    final hasEncoded =
        encodedImageBytes != null && encodedImageBytes.isNotEmpty;
    if (!hasValidRgb && !hasEncoded) {
      return null;
    }
    try {
      final QrScanDetection? detection;
      if (isNativeRustOffloadSynchronous ||
          _captureWorker.runsSynchronouslyInTests) {
        detection = hasValidRgb
            ? _bridge.scanQrFromRgb8(
                rgbBytes: rgbBytes,
                width: width,
                height: height,
              )
            : _bridge.scanQrFromEncodedImage(encodedImageBytes!);
      } else {
        detection = await runNativeRustOffload(
          hasValidRgb
              ? _buildScanQrFromRgb8Task(
                  rgbBytes: rgbBytes,
                  width: width,
                  height: height,
                )
              : _buildScanQrFromEncodedTask(encodedImageBytes!),
          interactive: false,
        );
      }
      if (!identical(_session, session)) {
        return null;
      }
      _applyQrScanDetectionResult(detection);
      return _currentState.detectedViewfinderQr;
    } on Object catch (err) {
      debugPrint('FilmicStudioController: viewfinder QR scan failed: $err');
      return null;
    }
  }

  static QrPayloadKind? _parseNativeQrKind(Object? raw) => switch (raw) {
    'FilmicRecipe' => QrPayloadKind.filmicRecipe,
    'WebUrl' => QrPayloadKind.webUrl,
    'Mailto' => QrPayloadKind.mailto,
    'Tel' => QrPayloadKind.tel,
    'PlainText' => QrPayloadKind.plainText,
    _ => null,
  };

  static QrScanDetection? _decodeNativeQrDetectionJson(String rawJson) {
    try {
      final decoded = jsonDecode(rawJson);
      if (decoded is! Map<String, dynamic>) {
        return null;
      }
      final payload = decoded['payload'];
      final kind = _parseNativeQrKind(decoded['kind']);
      final displayLabel = decoded['display_label'];
      final subtitle = decoded['subtitle'];
      final recipeJson = decoded['recipe_json'];
      final rawBounds = decoded['bounds_norm'];
      if (payload is! String ||
          payload.isEmpty ||
          kind == null ||
          displayLabel is! String ||
          subtitle is! String ||
          (recipeJson != null && recipeJson is! String) ||
          rawBounds is! List<dynamic> ||
          rawBounds.length != _qrBoundsNormElementCount) {
        return null;
      }
      final bounds = Float32List(_qrBoundsNormElementCount);
      for (var i = 0; i < _qrBoundsNormElementCount; i++) {
        final v = rawBounds[i];
        if (v is! num || !v.isFinite) {
          return null;
        }
        bounds[i] = v.toDouble().clamp(0.0, 1.0);
      }
      return QrScanDetection(
        payload: payload,
        kind: kind,
        displayLabel: displayLabel,
        subtitle: subtitle,
        recipeJson: recipeJson as String?,
        boundsNorm: F32Array4(bounds),
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: native QR detection JSON decode failed: $err',
      );
      return null;
    }
  }

  /// Applies a JSON-encoded `QrScanDetection` delivered from Android's full-res
  /// off-thread Camera2 `Y`-plane Rust JNI scanner.
  @visibleForTesting
  void applyNativeQrDetectionJsonForTesting(String rawJson) {
    final detection = _decodeNativeQrDetectionJson(rawJson);
    if (detection != null) {
      _applyQrScanDetectionResult(detection);
    }
  }

  void _maybeScanViewfinderFrameForQr({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    Uint8List? fallbackEncodedBytes,
    String? nativeQrDetectionJson,
    QrScanRgbFrame? Function()? highResWebSampler,
  }) {
    if (!_currentState.qrScannerEnabled ||
        _currentState.activeWorkspace != WorkspaceTab.viewfinder ||
        _currentState.isRecordingVideo ||
        _isCapturingStill) {
      return;
    }
    if (nativeQrDetectionJson != null && nativeQrDetectionJson.isNotEmpty) {
      final nativeDetection = _decodeNativeQrDetectionJson(
        nativeQrDetectionJson,
      );
      if (nativeDetection != null) {
        _lastQrScanAt = _clockNow();
        _applyQrScanDetectionResult(nativeDetection);
        return;
      }
    }
    if (_qrScanInFlight) {
      return;
    }
    final now = _clockNow();
    final lastScan = _lastQrScanAt;
    if (lastScan != null && now.difference(lastScan) < _qrScanMinInterval) {
      return;
    }
    var scanRgb = rgbBytes;
    var scanWidth = width;
    var scanHeight = height;
    if (highResWebSampler != null &&
        math.max(scanWidth, scanHeight) < _webQrScanMaxLongEdgePx) {
      final sampled = highResWebSampler();
      if (sampled != null &&
          sampled.width > 0 &&
          sampled.height > 0 &&
          sampled.rgbBytes.length ==
              sampled.width * sampled.height * _rgbChannelsPerPixel) {
        scanRgb = sampled.rgbBytes;
        scanWidth = sampled.width;
        scanHeight = sampled.height;
      }
    }
    // On Android with zero-copy Vulkan preview active, `cameraFrame.rgbBytes` is empty and
    // the fallback BMP is only a 160 px scope thumbnail; skip the redundant low-res scan
    // because Android's full-res Camera2 Y-plane Rust JNI scanner runs off-thread at ~2 Hz.
    if (scanRgb.isEmpty &&
        math.max(scanWidth, scanHeight) <= _androidVulkanScopeThumbMaxEdgePx &&
        !kIsWeb) {
      return;
    }
    final hasValidRgb =
        scanWidth > 0 &&
        scanHeight > 0 &&
        scanRgb.length == scanWidth * scanHeight * _rgbChannelsPerPixel;
    final hasEncoded =
        fallbackEncodedBytes != null && fallbackEncodedBytes.isNotEmpty;
    if (!hasValidRgb && !hasEncoded) {
      return;
    }
    final session = _session;
    if (session == null) {
      return;
    }
    _qrScanInFlight = true;
    _lastQrScanAt = now;
    if (isNativeRustOffloadSynchronous ||
        _captureWorker.runsSynchronouslyInTests) {
      try {
        final detection = hasValidRgb
            ? _bridge.scanQrFromRgb8(
                rgbBytes: scanRgb,
                width: scanWidth,
                height: scanHeight,
              )
            : _bridge.scanQrFromEncodedImage(fallbackEncodedBytes!);
        if (identical(_session, session)) {
          _applyQrScanDetectionResult(detection);
        }
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: sync viewfinder QR scan failed: $err',
        );
      } finally {
        _qrScanInFlight = false;
      }
      return;
    }
    unawaited(
      runNativeRustOffload(
            hasValidRgb
                ? _buildScanQrFromRgb8Task(
                    rgbBytes: scanRgb,
                    width: scanWidth,
                    height: scanHeight,
                  )
                : _buildScanQrFromEncodedTask(fallbackEncodedBytes!),
            interactive: false,
          )
          .then<void>(
            (detection) {
              if (identical(_session, session)) {
                _applyQrScanDetectionResult(detection);
              }
            },
            onError: (Object err) {
              debugPrint(
                'FilmicStudioController: async viewfinder QR scan failed: $err',
              );
            },
          )
          .whenComplete(() {
            _qrScanInFlight = false;
          }),
    );
  }

  void _applyQrScanDetectionResult(QrScanDetection? detection) {
    if (!_currentState.qrScannerEnabled ||
        _currentState.activeWorkspace != WorkspaceTab.viewfinder) {
      if (_currentState.detectedViewfinderQr != null) {
        _setState(_currentState.copyWith(clearDetectedViewfinderQr: true));
      }
      return;
    }
    final now = _clockNow();
    if (detection != null) {
      if (_dismissedQrPayload == detection.payload &&
          _dismissedQrUntil != null &&
          now.isBefore(_dismissedQrUntil!)) {
        return;
      }
      _lastQrDetectedAt = now;
      if (_currentState.detectedViewfinderQr != detection) {
        _setState(_currentState.copyWith(detectedViewfinderQr: detection));
      }
      return;
    }
    final current = _currentState.detectedViewfinderQr;
    if (current != null) {
      final lastSeen = _lastQrDetectedAt;
      if (lastSeen == null ||
          now.difference(lastSeen) >= _qrDetectionHoldDuration) {
        _setState(_currentState.copyWith(clearDetectedViewfinderQr: true));
      }
    }
  }

  /// Executes the safe action for the currently detected viewfinder QR code:
  /// - [QrPayloadKind.filmicRecipe]: applies & saves the Film Sim live in the viewfinder.
  /// - [QrPayloadKind.webUrl] / [QrPayloadKind.mailto] / [QrPayloadKind.tel]:
  ///   re-validates the allowlisted scheme and opens externally.
  /// - [QrPayloadKind.plainText]: copies text safely to clipboard.
  Future<bool> activateDetectedQrAction() async {
    final detection = _currentState.detectedViewfinderQr;
    if (detection == null) {
      return false;
    }
    switch (detection.kind) {
      case QrPayloadKind.filmicRecipe:
        final payload = detection.recipeJson ?? detection.payload;
        final ok = importRecipeDeepLinkOrJson(payload, saveToLibrary: true);
        if (ok) {
          unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
          _dismissQrPayload(detection.payload);
          _setState(
            _currentState.copyWith(
              captureStatus: CaptureStatusSucceeded(
                summary:
                    '${FilmicQrAndExposureStrings.viewfinderQrAppliedPrefix}: ${detection.displayLabel}',
                processingTimeMs:
                    AppConstants.nominalFastActionProcessingTimeMs,
              ),
            ),
          );
        }
        return ok;
      case QrPayloadKind.webUrl:
      case QrPayloadKind.mailto:
      case QrPayloadKind.tel:
        final uri = Uri.tryParse(detection.payload.trim());
        if (uri == null ||
            !_safeExternalQrSchemes.contains(uri.scheme.toLowerCase())) {
          await _recipeIo.copyTextToClipboard(detection.payload);
          _dismissQrPayload(detection.payload);
          _setState(
            _currentState.copyWith(
              captureStatus: const CaptureStatusSucceeded(
                summary: FilmicQrAndExposureStrings.viewfinderQrCopiedSummary,
                processingTimeMs:
                    AppConstants.nominalFastActionProcessingTimeMs,
              ),
            ),
          );
          return true;
        }
        try {
          final launcher = debugQrUrlLauncherOverride;
          final opened = launcher != null
              ? await launcher(uri)
              : await launchUrl(uri, mode: LaunchMode.externalApplication);
          if (opened) {
            unawaited(
              FilmicHapticService.instance.trigger(HapticPattern.dialDetent),
            );
            _dismissQrPayload(detection.payload);
            return true;
          }
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: QR launchUrl(${uri.scheme}) failed: $err',
          );
        }
        _setState(
          _currentState.copyWith(
            captureStatus: const CaptureStatusFailed(
              errorMessage:
                  FilmicQrAndExposureStrings.viewfinderQrOpenFailedSummary,
            ),
          ),
        );
        return false;
      case QrPayloadKind.plainText:
        await _recipeIo.copyTextToClipboard(detection.payload);
        unawaited(
          FilmicHapticService.instance.trigger(HapticPattern.dialDetent),
        );
        _dismissQrPayload(detection.payload);
        _setState(
          _currentState.copyWith(
            captureStatus: const CaptureStatusSucceeded(
              summary: FilmicQrAndExposureStrings.viewfinderQrCopiedSummary,
              processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
            ),
          ),
        );
        return true;
    }
  }

  /// Resolves the sanitized, shot-independent Film Simulation recipe for QR sharing.
  FilmRecipe resolveShareableRecipeForQr({
    FilmRecipe? recipeOverride,
    bool preferSelectedRollItem = false,
  }) {
    if (recipeOverride != null) {
      return _bridge.sanitize(
        recipeOverride.extractFilmSim(defaultNeutral: _bridge.defaultRecipe()),
      );
    }
    return _resolveShareableFilmSimRecipe(
      preferSelectedRollItem: preferSelectedRollItem,
    );
  }

  /// Builds the clickable `https://` share link for [recipe] (and encodes its QR matrix).
  String buildPreferredShareLinkForRecipe(FilmRecipe recipe) =>
      _bridge.preferredShareLink(recipe);

  /// Encodes a deterministic QR module matrix for [payload] via Rust SSOT.
  QrMatrix encodeQrMatrixForPayload(String payload) =>
      _bridge.encodeQrMatrix(payload);

  /// Copies the clickable Film Sim share link to the system clipboard.
  Future<String> copyRecipeShareLink({
    FilmRecipe? recipeOverride,
    bool preferSelectedRollItem = false,
  }) async {
    final target = resolveShareableRecipeForQr(
      recipeOverride: recipeOverride,
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final link = _bridge.preferredShareLink(target);
    await _recipeIo.copyTextToClipboard(link);
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: link,
        captureStatus: const CaptureStatusSucceeded(
          summary: FilmicQrAndExposureStrings.shareSheetCopiedLinkSummary,
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    return link;
  }

  /// Shares the clickable Film Sim link via the platform share sheet and copies it.
  Future<bool> shareRecipeLink({
    FilmRecipe? recipeOverride,
    bool preferSelectedRollItem = false,
  }) async {
    final target = resolveShareableRecipeForQr(
      recipeOverride: recipeOverride,
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final link = _bridge.preferredShareLink(target);
    final shared = await const NativeShareService().shareText(
      text: target.formatShareableRecipeText(link),
      subject: 'Filmic Recipe: ${target.name}',
    );
    await _recipeIo.copyTextToClipboard(link);
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: link,
        captureStatus: CaptureStatusSucceeded(
          summary: shared
              ? StringConstants.recipeSharedLinkSummary
              : FilmicQrAndExposureStrings.shareSheetCopiedLinkSummary,
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    return shared;
  }

  Uint8List? _resolveRecipeCardSamplePhotoBytes({
    required bool preferSelectedRollItem,
  }) {
    if (preferSelectedRollItem || _currentState.filmLabGradesSelectedPhoto) {
      final selectedPhoto = _currentState.selectedCapture;
      if (selectedPhoto != null &&
          selectedPhoto.summary.previewBmpBytes.isNotEmpty) {
        return selectedPhoto.summary.previewBmpBytes;
      }
      final selectedVideo = _currentState.selectedVideoClip;
      if (selectedVideo != null && selectedVideo.posterBmpBytes.isNotEmpty) {
        return selectedVideo.posterBmpBytes;
      }
    }
    final liveFrame = _currentState.liveFrame;
    if (liveFrame != null && liveFrame.gradedBmpBytes.isNotEmpty) {
      return liveFrame.gradedBmpBytes;
    }
    final latestPhoto = _currentState.capturedRoll.firstOrNull;
    if (latestPhoto != null && latestPhoto.summary.previewBmpBytes.isNotEmpty) {
      return latestPhoto.summary.previewBmpBytes;
    }
    return null;
  }

  /// Renders a museum-grade `1080×1350` PNG Film Sim Recipe Card with embedded
  /// QR code and Filmic XMP metadata off-thread in Rust.
  Future<Uint8List?> renderRecipeQrCardBytes({
    FilmRecipe? recipeOverride,
    bool preferSelectedRollItem = false,
    RecipeQrCardStyle style = RecipeQrCardStyle.obsidian,
  }) async {
    final target = resolveShareableRecipeForQr(
      recipeOverride: recipeOverride,
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final shareUrl = _bridge.preferredShareLink(target);
    final sampleBytes = _resolveRecipeCardSamplePhotoBytes(
      preferSelectedRollItem: preferSelectedRollItem,
    );
    try {
      if (isNativeRustOffloadSynchronous ||
          _captureWorker.runsSynchronouslyInTests) {
        return _bridge.renderRecipeQrCardPng(
          recipe: target,
          samplePhotoBytes: sampleBytes,
          shareUrl: shareUrl,
          style: style,
        );
      }
      return await runNativeRustOffload(
        _buildRenderRecipeQrCardTask(
          recipe: target,
          samplePhotoBytes: sampleBytes,
          shareUrl: shareUrl,
          style: style,
        ),
        interactive: false,
      );
    } on Object catch (err) {
      _reportIoError('renderRecipeQrCardBytes', err);
      return null;
    }
  }

  /// Renders and shares a `1080×1350` PNG Film Sim Recipe Card via the OS Share Sheet.
  Future<bool> shareRecipeQrCard({
    FilmRecipe? recipeOverride,
    bool preferSelectedRollItem = false,
    RecipeQrCardStyle style = RecipeQrCardStyle.obsidian,
  }) async {
    final target = resolveShareableRecipeForQr(
      recipeOverride: recipeOverride,
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final shareUrl = _bridge.preferredShareLink(target);
    final pngBytes = await renderRecipeQrCardBytes(
      recipeOverride: target,
      preferSelectedRollItem: preferSelectedRollItem,
      style: style,
    );
    if (pngBytes == null || pngBytes.isEmpty) {
      return false;
    }
    String? stagedPath;
    try {
      final stem = AppConstants.safeFileStem(
        target.name.trim().isEmpty ? 'filmic-sim' : target.name.trim(),
      );
      final fileName = '$stem$_recipeCardFileSuffix$_pngShareFileExtension';
      stagedPath = await _recipeIo.stageShareFileAsync(
        fileName: fileName,
        mimeType: _pngShareMimeType,
        bytes: pngBytes,
      );
      final shared = await const NativeShareService().shareFiles(
        paths: <String>[stagedPath],
        displayNames: <String>[fileName],
        text: target.formatShareableRecipeText(shareUrl),
      );
      if (shared) {
        _scheduleDeferredStagedShareCleanup(stagedPath);
      } else {
        await _recipeIo.copyTextToClipboard(shareUrl);
      }
      _setState(
        _currentState.copyWith(
          lastExportedDeepLink: shareUrl,
          captureStatus: CaptureStatusSucceeded(
            summary: shared
                ? FilmicQrAndExposureStrings.shareSheetSharedCardSummary
                : FilmicQrAndExposureStrings.shareSheetCopiedLinkSummary,
            processingTimeMs: AppConstants.nominalRecipeProcessingTimeMs,
          ),
        ),
      );
      return shared;
    } on Object catch (err) {
      MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedPath);
      _reportIoError('shareRecipeQrCard', err);
      return false;
    }
  }

  /// Stages and shares a portable `.filmic` JSON recipe file via the OS Share Sheet.
  Future<bool> shareRecipeFilmicFile({
    FilmRecipe? recipeOverride,
    bool preferSelectedRollItem = false,
  }) async {
    final target = resolveShareableRecipeForQr(
      recipeOverride: recipeOverride,
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final jsonText = _bridge.toJson(target);
    final fileName = AppConstants.slugifyFilmicFilename(target.name);
    String? stagedPath;
    try {
      stagedPath = await _recipeIo.stageShareFileAsync(
        fileName: fileName,
        mimeType: _filmicJsonShareMimeType,
        bytes: Uint8List.fromList(utf8.encode(jsonText)),
      );
      final shared = await const NativeShareService().shareFiles(
        paths: <String>[stagedPath],
        displayNames: <String>[fileName],
      );
      if (shared) {
        _scheduleDeferredStagedShareCleanup(stagedPath);
      } else {
        await _recipeIo.copyTextToClipboard(jsonText);
      }
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary: shared
                ? FilmicQrAndExposureStrings.shareSheetSharedFileSummary
                : 'Copied "$fileName" recipe to clipboard',
            processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
          ),
        ),
      );
      return shared;
    } on Object catch (err) {
      MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedPath);
      _reportIoError('shareRecipeFilmicFile', err);
      return false;
    }
  }

  Uint8List? _resolveStockThumbnailSourceImageBytes() {
    if (_currentState.filmLabGradesSelectedPhoto) {
      final selectedPhoto = _currentState.selectedCapture;
      if (selectedPhoto != null) {
        if (selectedPhoto.summary.ungradedBmpBytes.isNotEmpty) {
          return selectedPhoto.summary.ungradedBmpBytes;
        }
        if (selectedPhoto.summary.previewBmpBytes.isNotEmpty) {
          return selectedPhoto.summary.previewBmpBytes;
        }
      }
      final selectedVideo = _currentState.selectedVideoClip;
      if (selectedVideo != null) {
        final ungradedPoster = selectedVideo.ungradedPosterBmpBytes;
        if (ungradedPoster != null && ungradedPoster.isNotEmpty) {
          return ungradedPoster;
        }
        if (selectedVideo.posterBmpBytes.isNotEmpty) {
          return selectedVideo.posterBmpBytes;
        }
      }
    }
    final liveFrame = _currentState.liveFrame;
    if (liveFrame != null) {
      if (liveFrame.ungradedBmpBytes.isNotEmpty) {
        return liveFrame.ungradedBmpBytes;
      }
      if (liveFrame.gradedBmpBytes.isNotEmpty) {
        return liveFrame.gradedBmpBytes;
      }
    }
    return null;
  }

  /// Generates compact graded BMP mini-thumbnails across all 12 built-in film
  /// stocks and saved custom recipes from the active photo or live viewfinder frame.
  Future<Map<String, Uint8List>> renderStockCatalogThumbnailsForCurrentSource({
    int maxEdgePx = _defaultStockCatalogThumbnailMaxEdgePx,
  }) async {
    final sourceBytes = _resolveStockThumbnailSourceImageBytes();
    if (sourceBytes == null || sourceBytes.isEmpty) {
      return const <String, Uint8List>{};
    }
    final builtInLower = <String>{
      for (final preset in _currentState.filmStockCatalog)
        preset.name.trim().toLowerCase(),
    };
    final customRecipes = <FilmRecipe>[
      for (final entry in _currentState.savedFilmicRecipes)
        if (entry.recipe.name.trim().isNotEmpty &&
            !builtInLower.contains(entry.recipe.name.trim().toLowerCase()))
          entry.recipe,
    ].take(_maxCustomRecipeThumbnails).toList(growable: false);
    try {
      final List<StockCatalogThumbnail> thumbs;
      if (isNativeRustOffloadSynchronous ||
          _captureWorker.runsSynchronouslyInTests) {
        thumbs = _bridge.renderStockCatalogThumbnails(
          sourceImageBytes: sourceBytes,
          customRecipes: customRecipes,
          maxEdgePx: maxEdgePx,
        );
      } else {
        thumbs = await runNativeRustOffload(
          _buildRenderStockThumbnailsTask(
            sourceImageBytes: sourceBytes,
            customRecipes: customRecipes,
            maxEdgePx: maxEdgePx,
          ),
          interactive: false,
        );
      }
      return Map<String, Uint8List>.unmodifiable(<String, Uint8List>{
        for (final thumb in thumbs)
          if (thumb.bmpBytes.isNotEmpty) thumb.key: thumb.bmpBytes,
      });
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: renderStockCatalogThumbnails failed: $err',
      );
      return const <String, Uint8List>{};
    }
  }
}
