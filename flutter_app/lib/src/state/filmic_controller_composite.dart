part of 'filmic_controller.dart';

const int _minMultiExposureTargetFrames = 2;
const int _maxMultiExposureTargetFrames = 9;

double _additiveMultiExposureEvOffset({
  required int frameCount,
  required bool autoEv,
  required CompositeBlendMode blendMode,
}) =>
    multiExposureEvOffset(
      frameCount: frameCount < 1 ? 1 : frameCount,
      autoEv: autoEv,
      blendMode: blendMode.toRust,
    );

/// Extension on [FilmicStudioController] for multi-exposure capture sequences,
/// live Viewfinder ghost overlays, EV energy attenuation, and Darkroom multi-frame composites.
extension FilmicStudioControllerCompositeX on FilmicStudioController {
  void _updateMultiExposureSession(
    MultiExposureSession Function(MultiExposureSession session) update,
  ) {
    final session = _currentState.multiExposureSession;
    _setState(
      _currentState.copyWith(
        multiExposureSession: update(session),
      ),
    );
  }

  /// Cycles through available [CompositeBlendMode]s for multi-exposure capture or Darkroom blending.
  void cycleMultiExposureBlendMode() {
    final currentMode = _currentState.multiExposureSession.blendMode;
    final modes = CompositeBlendMode.values;
    final nextIdx = (modes.indexOf(currentMode) + 1) % modes.length;
    setMultiExposureBlendMode(modes[nextIdx]);
  }

  /// Sets the active [CompositeBlendMode] for multi-exposure capture or Darkroom composites.
  void setMultiExposureBlendMode(CompositeBlendMode mode) {
    _updateMultiExposureSession((s) => s.copyWith(blendMode: mode));
  }

  /// Toggles the live Viewfinder ghost exposure overlay on or off.
  void toggleMultiExposureGhostOverlay() {
    _updateMultiExposureSession(
      (s) => s.copyWith(showGhostOverlay: !s.showGhostOverlay),
    );
  }

  /// Toggles auto EV compensation (1/N energy attenuation) for multi-exposure composites.
  void toggleMultiExposureAutoEv() {
    _updateMultiExposureSession(
      (s) => s.copyWith(autoEvCompensation: !s.autoEvCompensation),
    );
  }

  /// Sets the target number of exposures (`2..9`) for a multi-exposure composite session.
  void setMultiExposureTargetFrames(int targetFrames) {
    final clamped = targetFrames.clamp(
      _minMultiExposureTargetFrames,
      _maxMultiExposureTargetFrames,
    );
    _updateMultiExposureSession((s) => s.copyWith(targetFrames: clamped));
  }

  /// Cancels the ongoing multi-exposure session, discarding accumulated latent
  /// frames and deleting any temporary `cache/captures/*.dng` staging files.
  void cancelMultiExposureSession() {
    final latentPaths = <String?>[
      for (final frame in _currentState.multiExposureSession.latentFrames)
        frame.rawNegativePath,
    ];
    _deleteTempCaptureFiles(latentPaths);
    _setState(
      _currentState.copyWith(
        clearMultiExposureSession: true,
        captureStatus: const CaptureStatusIdle(),
      ),
    );
  }

  /// Handles multi-exposure capture execution during shutter release.
  Future<void> _handleMultiExposureCapture({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe baseRecipe,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final currentSession = _currentState.multiExposureSession;
    final latentFrames = currentSession.latentFrames;
    final targetFrames = currentSession.targetFrames.clamp(
      _minMultiExposureTargetFrames,
      _maxMultiExposureTargetFrames,
    );

    if (latentFrames.length + 1 < targetFrames) {
      await _recordLatentPass1Frame(
        scene: scene,
        width: width,
        height: height,
        baseRecipe: baseRecipe,
        recipe: recipe,
        stockId: stockId,
        currentSession: currentSession,
      );
      return;
    }

    await _finishMultiExposurePass2(
      scene: scene,
      width: width,
      height: height,
      baseRecipe: baseRecipe,
      recipe: recipe,
      stockId: stockId,
      stockPreset: stockPreset,
      currentSession: currentSession,
      latentFrames: latentFrames,
      shutterInstant: shutterInstant,
      autoLoadedRollNumber: autoLoadedRollNumber,
      preallocatedFrameNumber: preallocatedFrameNumber,
      onInputSnapshotted: onInputSnapshotted,
    );
  }

  Future<void> _recordLatentPass1Frame({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe baseRecipe,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required MultiExposureSession currentSession,
  }) async {
    final cropFactor = _currentState.effectiveViewfinderCropFactor;
    final output = await _captureWorker.captureSyntheticRawDngCropped(
      scene: scene,
      width: width,
      height: height,
      iso: baseRecipe.iso,
      shutterSpeedS: _currentState.shutterSpeedS,
      focusDistanceM: _currentState.focusDistanceM,
      recipe: recipe,
      stockId: stockId,
      cropFactor: cropFactor,
    );
    _recordHardwareLatentExposureFrame(
      previewBytes: output.developed.previewBmpBytes,
      recipe: recipe,
      processingTimeMs: output.developed.processingTimeMs,
      rawNegativeBytes: output.dngBytes,
    );
  }

  Future<void> _finishMultiExposurePass2({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe baseRecipe,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required FilmStockPreset stockPreset,
    required MultiExposureSession currentSession,
    required List<LatentExposureFrame> latentFrames,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onInputSnapshotted,
  }) async {
    final cur = _currentState;
    final cropFactor = cur.effectiveViewfinderCropFactor;
    final lensFocalMm = cur.effectiveLensFocalMm;
    final lensApertureF = cur.activeLensApertureF;
    final shutterSpeedS = cur.shutterSpeedS;
    final focusDistanceM = cur.focusDistanceM;
    final captureOrientation = cur.captureOrientation;
    final totalFrames = (latentFrames.length + 1).clamp(
      _minMultiExposureTargetFrames,
      _maxMultiExposureTargetFrames,
    );
    final evOffset = _additiveMultiExposureEvOffset(
      frameCount: totalFrames,
      autoEv: currentSession.autoEvCompensation,
      blendMode: currentSession.blendMode,
    );
    final compositeRecipe = evOffset != 0.0
        ? recipe.copyWith(
            exposureCompensation: recipe.exposureCompensation + evOffset,
          )
        : recipe;

    final latentDngBuffers = <Uint8List>[
      for (final f in latentFrames)
        if (f.rawNegativeBytes != null && f.rawNegativeBytes!.isNotEmpty)
          f.rawNegativeBytes!,
    ];

    final photoFormat = cur.photoFileFormat;
    final photoQuality = cur.photoCompressionQuality;
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);

    _setState(
      _currentState.copyWith(
        clearMultiExposureSession: true,
      ),
    );
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: CaptureMode.multiExposure2x,
      stockPreset: stockPreset,
      recipe: recipe,
      baseRecipe: baseRecipe,
      captureOrientation: captureOrientation,
      snapshottedOptics: (
        focalMm: lensFocalMm,
        apertureF: lensApertureF,
        cropFactor: cropFactor,
      ),
      shutterInstant: shutterInstant,
      widthOverride: width,
      heightOverride: height,
    );
    onInputSnapshotted?.call();

    final output = await _runQueuedCaptureTask(
      frameNumber: frameNumber,
      frameId: frameId,
      task: () async {
        if (latentDngBuffers.length == latentFrames.length) {
          final finalPass = await _captureWorker.captureSyntheticRawDngCropped(
            scene: scene,
            width: width,
            height: height,
            iso: baseRecipe.iso,
            shutterSpeedS: shutterSpeedS,
            focusDistanceM: focusDistanceM,
            recipe: recipe,
            stockId: stockId,
            cropFactor: cropFactor,
            format: photoFormat.toRust,
            quality: photoQuality,
          );
          return _captureWorker.compositeMultiExposureFrames(
            frames: <Uint8List>[...latentDngBuffers, finalPass.dngBytes],
            blendMode: currentSession.blendMode.toRust,
            autoEv: currentSession.autoEvCompensation,
            recipe: recipe,
            stockId: stockId,
            format: photoFormat.toRust,
            quality: photoQuality,
            cropFactor: cropFactor,
          );
        }
        return _captureWorker.captureSyntheticMultiExposurePass2Cropped(
          scene: scene,
          width: width,
          height: height,
          pass1Iso: latentFrames.first.iso,
          pass1ShutterSpeedS: latentFrames.first.exposureTimeSec,
          pass2Iso: baseRecipe.iso,
          pass2ShutterSpeedS: shutterSpeedS,
          focusDistanceM: focusDistanceM,
          compositeRecipe: compositeRecipe,
          stockId: stockId,
          cropFactor: cropFactor,
          format: photoFormat.toRust,
          quality: photoQuality,
        );
      },
    );
    if (output == null) {
      return;
    }

    await _recordCapture(
      mode: CaptureMode.multiExposure2x,
      stockPreset: stockPreset,
      recipe: recipe,
      baseRecipe: baseRecipe,
      shutterInstant: shutterInstant,
      photoFormatOverride: photoFormat,
      preallocatedFrameNumber: frameNumber,
      developed: output.developed,
      rawMetadata: output.metadata,
      captureOrientation: captureOrientation,
      cropFactor: cropFactor,
      lensFocalMm: lensFocalMm,
      lensApertureF: lensApertureF,
      summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
        autoLoadedRollNumber,
        'Composited $totalFrames× Multi-Exposure (${currentSession.blendMode.label}${currentSession.autoEvCompensation ? ", Auto-EV" : ""}) in ${output.developed.processingTimeMs.toStringAsFixed(1)} ms',
      ),
    );
  }

  Future<Uint8List> _resolveCompositeFrameBytes(
    CapturedFrameRecord record,
  ) async {
    await _awaitInFlightCaptureFlush(record.id);

    final filePaths = _fileBackedCapturePaths[record.id];
    Uint8List? dngBytes;
    if (filePaths?.dngPath != null) {
      dngBytes = await _recipeIo.tryReadBinaryFileAsync(filePaths!.dngPath!);
    }
    dngBytes ??= await _rollStore.readNegative(record.id);
    if (dngBytes != null && dngBytes.isNotEmpty) {
      return dngBytes;
    }

    Uint8List? ungraded;
    if (filePaths?.originalJpegPath != null) {
      ungraded = await _recipeIo.tryReadBinaryFileAsync(
        filePaths!.originalJpegPath!,
      );
    }
    if (ungraded == null || ungraded.isEmpty) {
      try {
        ungraded = await _rollStore.readUngradedPreview(record.id);
      } on Object catch (err, st) {
        debugPrint(
          '[FilmicControllerComposite] Failed to read ungraded preview for ${record.id}: $err\n$st',
        );
        ungraded = null;
      }
    }
    if (ungraded != null && ungraded.isNotEmpty) {
      return ungraded;
    }

    if (filePaths?.jpegPath != null) {
      final diskJpeg = await _recipeIo.tryReadBinaryFileAsync(
        filePaths!.jpegPath,
      );
      if (diskJpeg != null && diskJpeg.isNotEmpty) {
        return diskJpeg;
      }
    }
    try {
      final storedJpeg = await _rollStore.readDevelopedJpeg(record.id);
      if (storedJpeg.isNotEmpty) {
        return storedJpeg;
      }
    } on Object catch (err) {
      debugPrint(
        '[FilmicControllerComposite] Failed to read developed JPEG for ${record.id}: $err',
      );
    }

    return record.summary.previewBmpBytes;
  }

  /// Darkroom action: combines 2 or more selected captures from the contact sheet
  /// into a new developed composite with an immediate `t = 0ms` provisional tile.
  Future<void> developDarkroomComposite({
    required List<CapturedFrameRecord> selectedFrames,
    required CompositeBlendMode blendMode,
    required bool autoEv,
  }) async {
    if (selectedFrames.length < 2) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: 'Select at least 2 frames to composite in Darkroom',
          ),
        ),
      );
      return;
    }

    final cur = _currentState;
    final shutterInstant = _snapshotShutterInstant();
    final frameNumber = _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    final activeRecipe = cur.activeRecipe;
    final stockPreset = cur.activeStockPreset;
    final stockId = cur.activeStockId;
    final photoFormat = cur.photoFileFormat;
    final photoQuality = cur.photoCompressionQuality;
    final anchor = selectedFrames.first;

    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: CaptureMode.multiExposure2x,
      stockPreset: stockPreset,
      recipe: activeRecipe,
      baseRecipe: activeRecipe,
      captureOrientation: anchor.captureOrientation,
      snapshottedOptics: (
        focalMm: anchor.lensFocalMm,
        apertureF: anchor.lensApertureF,
        cropFactor: anchor.cropFactor,
      ),
      shutterInstant: shutterInstant,
      previewBytesOverride: anchor.summary.previewBmpBytes,
      previewScopes: anchor.summary.scopes,
      widthOverride: anchor.summary.width,
      heightOverride: anchor.summary.height,
      explicitForegroundAction: true,
      stageDescriptionOverride: 'Compositing frames in Darkroom…',
    );

    try {
      final result = await _runQueuedCaptureTask(
        frameNumber: frameNumber,
        frameId: frameId,
        task: () async {
          final sourceFrames =
              await _loadValidCompositeSourceFrames(selectedFrames);
          if (sourceFrames == null) {
            throw StateError(
              'Could not load source image buffers for Darkroom composite',
            );
          }
          final composited = await _captureWorker.compositeMultiExposureFrames(
            frames: sourceFrames,
            blendMode: blendMode.toRust,
            autoEv: autoEv,
            recipe: activeRecipe,
            stockId: stockId,
            format: photoFormat.toRust,
            quality: photoQuality,
          );
          return (composited: composited, count: sourceFrames.length);
        },
      );
      if (result == null) {
        return;
      }
      await _recordCapture(
        mode: CaptureMode.multiExposure2x,
        stockPreset: stockPreset,
        recipe: activeRecipe,
        baseRecipe: activeRecipe,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        developed: result.composited.developed,
        rawMetadata: result.composited.metadata,
        summary:
            'Composited ${result.count}× Darkroom frames (${blendMode.label}${autoEv ? ", Auto-EV" : ""}) in ${result.composited.developed.processingTimeMs.toStringAsFixed(1)} ms',
      );
    } on Object catch (err) {
      _removeProvisionalCaptureOnErrorOrCancel(
        _peekProvisionalFrameId(frameNumber),
        frameNumber: frameNumber,
      );
      _reportIoError('developDarkroomComposite', err);
    }
  }

  Future<List<Uint8List>?> _loadValidCompositeSourceFrames(
    List<CapturedFrameRecord> selectedFrames,
  ) async {
    final frames = <Uint8List>[];
    for (final record in selectedFrames) {
      final frameBytes = await _resolveCompositeFrameBytes(record);
      if (frameBytes.isNotEmpty) {
        frames.add(frameBytes);
      }
    }
    return frames.length >= 2 ? frames : null;
  }
}
