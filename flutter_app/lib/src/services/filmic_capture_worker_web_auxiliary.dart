part of 'filmic_capture_worker_web.dart';

String _logSourceToRustSerde(rust_api.HardwareLogSource source) =>
    switch (source) {
      rust_api.HardwareLogSource.none => 'None',
      rust_api.HardwareLogSource.appleLog => 'AppleLog',
      rust_api.HardwareLogSource.hlg10 => 'Hlg10',
      rust_api.HardwareLogSource.filmicLogFromRaw => 'FilmicLogFromRaw',
    };

String _awbAlgoToRustSerde(AwbAlgorithm algorithm) => switch (algorithm) {
      AwbAlgorithm.grayWorld => 'GrayWorld',
      AwbAlgorithm.weightedGrayWorld => 'WeightedGrayWorld',
      AwbAlgorithm.whitePatch => 'WhitePatch',
    };

String _afModeToRustSerde(AfTrackingMode mode) => switch (mode) {
      AfTrackingMode.off => 'Off',
      AfTrackingMode.facePriority => 'FacePriority',
      AfTrackingMode.objectTracking => 'ObjectTracking',
      AfTrackingMode.faceAndObject => 'FaceAndObject',
    };

AfTrackingMode _afModeFromRustSerde(String? raw) => switch (raw) {
      'FacePriority' => AfTrackingMode.facePriority,
      'ObjectTracking' => AfTrackingMode.objectTracking,
      'FaceAndObject' => AfTrackingMode.faceAndObject,
      _ => AfTrackingMode.off,
    };

TrackedSubjectKind _subjectKindFromRustSerde(String? raw) => switch (raw) {
      'Face' => TrackedSubjectKind.face,
      'Object' => TrackedSubjectKind.object,
      _ => TrackedSubjectKind.none,
    };

/// Auxiliary off-thread Web worker operations for framed print rendering,
/// `.cube` LUT parsing, AF tracking, cached DNG preview sessions (with cached
/// half-res scrub LOD), 1:1 full-res ROI loupe crops, 10-bit Log video preview
/// grading, and scope computation.
///
/// Falls back to main-thread `_bridge` strictly when the Web Worker transport
/// is unavailable (`null`) — never re-running deterministic domain rejections,
/// timeouts, or superseded preview ticks on the browser UI thread.
mixin _WebFilmicCaptureWorkerAuxiliaryMixin
    implements AuxiliaryOffThreadCaptureWorker {
  FilmicBridgeService get _bridge;
  FilmicWebWasmWorkerHost get _workerHost;
  Future<void> _yieldFrame();

  Future<T> _runFallbackWithSyncedLut<T>(FutureOr<T> Function() action) async {
    await _yieldFrame();
    _workerHost.syncMainThreadCustomLutIfDirty(_bridge);
    return action();
  }

  @override
  Future<Uint8List> renderFramedPhoto({
    required Uint8List photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) =>
      runWebWorkerWithSafeFallback<Uint8List>(
        runWorker: () async {
          final workerOut = await _workerHost.renderFramedPhoto(
            bridge: _bridge,
            photoBytes: photoBytes,
            spec: spec,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
          );
          return (workerOut != null && workerOut.isNotEmpty) ? workerOut : null;
        },
        runMainThreadFallback: () => _runFallbackWithSyncedLut(
          () => _bridge.renderFramedPhoto(
            photoBytes: photoBytes,
            spec: spec,
            recipe: recipe,
            stockId: stockId,
            format: format,
            quality: quality,
          ),
        ),
      );

  @override
  Future<CustomLutSummary> parseCustomCubeLut(String cubeText) async {
    final trimmedEmpty = cubeText.trim().isEmpty;
    final workerSummary = await _workerHost.parseCustomCubeLut(cubeText);
    if (workerSummary != null) {
      if (trimmedEmpty) {
        _bridge.parseCustomCubeLut('');
      }
      _workerHost.rememberActiveCustomCubeLut(
        cubeText,
        appliedOnActiveWorker: true,
        appliedOnMainThread: trimmedEmpty,
      );
      return workerSummary;
    }
    if (!trimmedEmpty) {
      await _yieldFrame();
    }
    final mainSummary = _bridge.parseCustomCubeLut(cubeText);
    _workerHost.rememberActiveCustomCubeLut(
      cubeText,
      appliedOnActiveWorker: false,
      appliedOnMainThread: true,
    );
    return mainSummary;
  }

  @override
  Future<AfTrackingUpdate> evaluateAfSubjectTracking({
    required Uint8List rgbBytes,
    required AfTrackingRequest request,
  }) =>
      runWebWorkerWithSafeFallback<AfTrackingUpdate>(
        runWorker: () async {
          final raw = await _workerHost.dispatchJsonOp(
            op: FilmicWebWorkerOp.evaluateAfSubjectTracking,
            requestJson: jsonEncode(<String, Object?>{
              'mode': _afModeToRustSerde(request.mode),
              'width': request.width,
              'height': request.height,
              'hardware_faces': <Map<String, Object?>>[
                for (final face in request.hardwareFaces)
                  <String, Object?>{
                    'center_x_norm': face.centerXNorm,
                    'center_y_norm': face.centerYNorm,
                    'width_norm': face.widthNorm,
                    'height_norm': face.heightNorm,
                    'confidence': face.confidence,
                  },
              ],
              'has_anchor_point': request.hasAnchorPoint,
              'anchor_x_norm': request.anchorXNorm,
              'anchor_y_norm': request.anchorYNorm,
              'has_previous_track': request.hasPreviousTrack,
              'prev_center_x_norm': request.prevCenterXNorm,
              'prev_center_y_norm': request.prevCenterYNorm,
              'prev_width_norm': request.prevWidthNorm,
              'prev_height_norm': request.prevHeightNorm,
            }),
            bytes: rgbBytes,
            skipLutReplay: true,
          );
          if (raw == null) return null;
          final m = FilmicWebWasmWorkerHost.requireJsonObject(
            jsonDecode(raw),
            'evaluateAfSubjectTracking',
          );
          return AfTrackingUpdate(
            mode: _afModeFromRustSerde(m['mode'] as String?),
            subjectKind:
                _subjectKindFromRustSerde(m['subject_kind'] as String?),
            trackingLocked: m['tracking_locked'] == true,
            centerXNorm: (m['center_x_norm']! as num).toDouble(),
            centerYNorm: (m['center_y_norm']! as num).toDouble(),
            widthNorm: (m['width_norm']! as num).toDouble(),
            heightNorm: (m['height_norm']! as num).toDouble(),
            confidence: (m['confidence']! as num).toDouble(),
            estimatedDistanceM: (m['estimated_distance_m']! as num).toDouble(),
          );
        },
        runMainThreadFallback: () async => _bridge.evaluateAfSubjectTracking(
          rgbBytes: rgbBytes,
          request: request,
        ),
      );

  @override
  Future<DngPreviewSessionInfo> openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  }) =>
      runWebWorkerWithSafeFallback<DngPreviewSessionInfo>(
        runWorker: () async {
          final raw = await _workerHost.dispatchJsonOp(
            op: FilmicWebWorkerOp.openDngPreviewSession,
            requestJson:
                jsonEncode(<String, Object?>{'max_long_edge': maxLongEdge}),
            recipeJson: _bridge.toJson(recipe),
            bytes: dngBytes,
          );
          if (raw == null) return null;
          final m = FilmicWebWasmWorkerHost.requireJsonObject(
            jsonDecode(raw),
            'openDngPreviewSession',
          );
          return DngPreviewSessionInfo(
            sessionId: BigInt.parse(m['session_id']! as String),
            width: (m['width']! as num).toInt(),
            height: (m['height']! as num).toInt(),
            orientationDegrees: (m['orientation_degrees']! as num).toInt(),
          );
        },
        runMainThreadFallback: () => _runFallbackWithSyncedLut(
          () => _bridge.openDngPreviewSession(
            dngBytes: dngBytes,
            recipe: recipe,
            maxLongEdge: maxLongEdge,
          ),
        ),
      );

  @override
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    int scrubMaxLongEdge = 0,
  }) =>
      runWebWorkerWithSafeFallback<rust_api.DevelopedPhotoResult>(
        runWorker: () => _workerHost.dispatchPhotoOp(
          op: FilmicWebWorkerOp.gradeDngPreviewSession,
          requestJson: jsonEncode(<String, Object?>{
            'session_id': sessionId.toString(),
            'stock_id': FilmicWebWasmWorkerHost.stockIdToRustSerde(stockId),
            'quality': jpegQuality,
            'crop_factor': cropFactor,
            'scrub_max_long_edge': scrubMaxLongEdge < 0 ? 0 : scrubMaxLongEdge,
          }),
          recipeJson: _bridge.toJson(recipe),
          lane: FilmicWebWasmWorkerHost.isLivePreviewQuality(jpegQuality)
              ? FilmicWebPreviewLane.dngSession
              : null,
        ),
        runMainThreadFallback: () => _runFallbackWithSyncedLut(
          () => _bridge.gradeDngPreviewSessionWithLod(
            sessionId: sessionId,
            recipe: recipe,
            stockId: stockId,
            jpegQuality: jpegQuality,
            cropFactor: cropFactor,
            scrubMaxLongEdge: scrubMaxLongEdge,
          ),
        ),
      );

  @override
  Future<bool> closeDngPreviewSession(BigInt sessionId) =>
      runWebWorkerWithSafeFallback<bool>(
        runWorker: () async {
          final raw = await _workerHost.dispatchJsonOp(
            op: FilmicWebWorkerOp.closeDngPreviewSession,
            requestJson: jsonEncode(
                <String, Object?>{'session_id': sessionId.toString()}),
            skipLutReplay: true,
          );
          if (raw == null) return null;
          final m = FilmicWebWasmWorkerHost.requireJsonObject(
            jsonDecode(raw),
            'closeDngPreviewSession',
          );
          return m['closed'] == true;
        },
        runMainThreadFallback: () async =>
            _bridge.closeDngPreviewSession(sessionId),
      );

  @override
  Future<LoupeRoiCropResult> renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      runWebWorkerWithSafeFallback<LoupeRoiCropResult>(
        runWorker: () => _workerHost.dispatchLoupeOp(
          op: FilmicWebWorkerOp.renderEncodedPhotoRoiCropBmp,
          requestJson: jsonEncode(<String, Object?>{
            'norm_x': normX,
            'norm_y': normY,
            'out_width': outWidth,
            'out_height': outHeight,
          }),
          bytes: encodedBytes,
          skipLutReplay: true,
        ),
        runMainThreadFallback: () async {
          await _yieldFrame();
          return _bridge.renderEncodedPhotoRoiCropBmp(
            encodedBytes: encodedBytes,
            normX: normX,
            normY: normY,
            outWidth: outWidth,
            outHeight: outHeight,
          );
        },
      );

  @override
  Future<LoupeRoiCropResult> renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      runWebWorkerWithSafeFallback<LoupeRoiCropResult>(
        runWorker: () => _workerHost.dispatchLoupeOp(
          op: FilmicWebWorkerOp.renderDngFullResRoiCropBmp,
          requestJson: jsonEncode(<String, Object?>{
            'stock_id': FilmicWebWasmWorkerHost.stockIdToRustSerde(stockId),
            'norm_x': normX,
            'norm_y': normY,
            'out_width': outWidth,
            'out_height': outHeight,
          }),
          recipeJson: _bridge.toJson(recipe),
          bytes: dngBytes,
        ),
        runMainThreadFallback: () => _runFallbackWithSyncedLut(
          () => _bridge.renderDngFullResRoiCropBmp(
            dngBytes: dngBytes,
            recipe: recipe,
            stockId: stockId,
            normX: normX,
            normY: normY,
            outWidth: outWidth,
            outHeight: outHeight,
          ),
        ),
      );

  @override
  Future<LogVideoPreviewOutput> developLogVideoPreview({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  }) =>
      runWebWorkerWithSafeFallback<LogVideoPreviewOutput>(
        runWorker: () async {
          final developed = await _workerHost.dispatchPhotoOp(
            op: FilmicWebWorkerOp.developLogVideoPreview,
            requestJson: jsonEncode(<String, Object?>{
              'source': _logSourceToRustSerde(source),
              'stock_id': FilmicWebWasmWorkerHost.stockIdToRustSerde(stockId),
              'awb_algorithm': _awbAlgoToRustSerde(awbAlgorithm),
              'include_neutral_baseline': includeNeutralBaseline,
            }),
            recipeJson: _bridge.toJson(recipe),
            bytes: sourcePosterBmp,
            lane: FilmicWebPreviewLane.logVideo,
          );
          if (developed == null) return null;
          return (
            gradedBmpBytes: developed.previewBmpBytes,
            neutralBmpBytes: developed.ungradedBmpBytes.isEmpty
                ? null
                : developed.ungradedBmpBytes,
            scopes: developed.scopes,
          );
        },
        runMainThreadFallback: () => _runFallbackWithSyncedLut(
          () => _bridge.developLogVideoPreviewSync(
            sourcePosterBmp: sourcePosterBmp,
            recipe: recipe,
            source: source,
            stockId: stockId,
            awbAlgorithm: awbAlgorithm,
            includeNeutralBaseline: includeNeutralBaseline,
          ),
        ),
      );

  @override
  Future<FrameScopes?> computePreviewScopes({
    required Uint8List encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  }) async {
    if (encodedBytes.isEmpty) {
      return null;
    }
    final out = await runWebWorkerWithSafeFallback<({FrameScopes? scopes})>(
      runWorker: () async {
        final raw = await _workerHost.dispatchJsonOp(
          op: FilmicWebWorkerOp.computePreviewScopes,
          requestJson: jsonEncode(<String, Object?>{
            'awb_algorithm': _awbAlgoToRustSerde(awbAlgorithm),
          }),
          bytes: encodedBytes,
          skipLutReplay: true,
        );
        if (raw == null) return null;
        final parsed = jsonDecode(raw);
        if (parsed == null) return (scopes: null);
        return (
          scopes: FilmicWebWasmWorkerHost.decodeScopesMap(
            FilmicWebWasmWorkerHost.requireJsonObject(
              parsed,
              'computePreviewScopes',
            ),
          ),
        );
      },
      runMainThreadFallback: () async {
        await _yieldFrame();
        return (
          scopes: _bridge.computeScopesFromBmpBytes(
            encodedBytes,
            awbAlgorithm: awbAlgorithm,
          ),
        );
      },
    );
    return out.scopes;
  }
}
