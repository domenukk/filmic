part of 'filmic_controller.dart';

/// In-flight persistence or background development futures keyed by frame ID.
/// Used to guarantee all file I/O has flushed to disk before export or sharing.
final Map<String, Future<void>> _inFlightCaptureFlushes =
    <String, Future<void>>{};

/// Known disk paths for hardware/file-backed captures, serving as a zero-copy
/// or recovery fallback if the roll store has not indexed the frame yet.
final Map<String, ({String jpegPath, String? dngPath})> _fileBackedCapturePaths =
    <String, ({String jpegPath, String? dngPath})>{};

/// System photo library service instance for exporting captures to native camera roll.
final SystemPhotoLibraryService _systemPhotoLibraryService =
    SystemPhotoLibraryService();

/// `.filmic` recipe I/O, custom `.cube` LUT import, clipboard export,
/// deep-link import, capture bundle export, and external photo import methods
/// for [FilmicStudioController].
extension FilmicStudioControllerIoX on FilmicStudioController {
  /// Parses, validates, and activates a custom `.cube` 3D LUT in Rust
  /// and refreshes the live viewfinder immediately.
  CustomLutSummary? importCustomCubeLut(String cubeText) {
    try {
      final summary = _bridge.parseCustomCubeLut(cubeText);
      _setState(
        _currentState.copyWith(
          customLutSummary: summary.latticePoints > 0 ? summary : null,
          clearCustomLutSummary: summary.latticePoints == 0,
          captureStatus: CaptureStatusSucceeded(
            summary: summary.latticePoints > 0
                ? 'Applied 3D LUT "${summary.title}" (${summary.dimension}³)'
                : 'Cleared custom 3D LUT; restored built-in film stock LUT',
            processingTimeMs: 0.5,
          ),
        ),
      );
      _refreshViewfinder();
      return summary;
    } on Object catch (err) {
      debugPrint('FilmicStudioController: importCustomCubeLut failed: $err');
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return null;
    }
  }

  /// Loads a `.cube` 3D LUT file from disk and applies it to the grading pipeline.
  CustomLutSummary? importCustomCubeLutFromFile(String filePath) {
    try {
      final text = _recipeIo.readTextFile(filePath);
      return importCustomCubeLut(text);
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: importCustomCubeLutFromFile($filePath) failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return null;
    }
  }

  /// Clears any active custom `.cube` 3D LUT and restores the selected stock's 33³ LUT.
  void clearCustomCubeLut() {
    importCustomCubeLut('');
  }

  /// Serializes the active [FilmRecipe] into the canonical `.filmic` JSON document format.
  String serializeActiveRecipeAsFilmicJson() {
    return _bridge.toJson(_currentState.activeRecipe);
  }

  /// Saves/exports the active [FilmRecipe] to a `.filmic` file on disk (or browser download)
  /// and refreshes the saved `.filmic` recipe library.
  String? saveActiveRecipeAsFilmicFile({String? customPath}) {
    try {
      final activeRecipe = _currentState.activeRecipe;
      final serialized = _bridge.toJson(activeRecipe);
      final savedPath = _recipeIo.saveRecipeToFilmicFile(
        recipe: activeRecipe,
        serializedFilmicJson: serialized,
        customPath: customPath,
      );
      final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      _setState(
        _currentState.copyWith(
          savedFilmicRecipes: updatedList,
          lastSavedFilmicPath: savedPath,
          lastExportedDeepLink: _bridge.encodeDeepLink(activeRecipe),
          captureStatus: CaptureStatusSucceeded(
            summary: 'Saved "${activeRecipe.name}" to library',
            processingTimeMs: 0.4,
          ),
        ),
      );
      return savedPath;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: saveActiveRecipeAsFilmicFile failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return null;
    }
  }

  /// Copies the active `.filmic` recipe document JSON to the clipboard for sharing.
  Future<String> copyActiveRecipeFilmicJsonToClipboard() async {
    final activeRecipe = _currentState.activeRecipe;
    final json = _bridge.toJson(activeRecipe);
    await _recipeIo.copyTextToClipboard(json);
    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Copied "${activeRecipe.name}${AppConstants.filmicFileExtension}" recipe to clipboard',
          processingTimeMs: 0.2,
        ),
      ),
    );
    return json;
  }

  /// Copies the `filmic://recipe?json=...` share link for the active recipe to the clipboard.
  Future<String> copyActiveRecipeDeepLinkToClipboard() async {
    final activeRecipe = _currentState.activeRecipe;
    final link = _bridge.encodeDeepLink(activeRecipe);
    await _recipeIo.copyTextToClipboard(link);
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: link,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Copied filmic:// share link for "${activeRecipe.name}" to clipboard',
          processingTimeMs: 0.2,
        ),
      ),
    );
    return link;
  }

  /// Loads a saved [SavedFilmicRecipeEntry] from the `.filmic` library into the active studio.
  void loadSavedFilmicRecipe(SavedFilmicRecipeEntry entry) {
    updateRecipe(entry.recipe);
    _setState(
      _currentState.copyWith(
        lastSavedFilmicPath: entry.filePath,
        captureStatus: CaptureStatusSucceeded(
          summary: 'Loaded ${entry.fileName} ("${entry.recipe.name}")',
          processingTimeMs: 0.3,
        ),
      ),
    );
  }

  /// Deletes a saved `.filmic` recipe file from disk and refreshes the library list.
  bool deleteSavedFilmicRecipe(String filePath) {
    try {
      final deleted = _recipeIo.deleteSavedFilmicRecipe(filePath);
      final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      _setState(
        _currentState.copyWith(
          savedFilmicRecipes: updatedList,
          captureStatus: CaptureStatusSucceeded(
            summary: deleted
                ? 'Removed $filePath from .filmic library'
                : 'Refreshed .filmic library',
            processingTimeMs: 0.2,
          ),
        ),
      );
      return deleted;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: deleteSavedFilmicRecipe($filePath) failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return false;
    }
  }

  /// Reloads the list of `.filmic` recipe files from disk.
  void refreshSavedFilmicRecipes() {
    final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
    _setState(_currentState.copyWith(savedFilmicRecipes: updatedList));
  }

  /// Imports a `.filmic` file path on disk, `.filmic` JSON payload, or `filmic://recipe?json=...`
  /// deep-link URL and applies it immediately.
  bool importRecipeDeepLinkOrJson(
    String input, {
    bool saveToLibrary = false,
  }) {
    final trimmed = input.trim();
    if (trimmed.isEmpty) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage:
                'Provide a .filmic file path, .filmic JSON, or filmic:// link',
          ),
        ),
      );
      return false;
    }
    try {
      final imported =
          trimmed.startsWith(AppConstants.recipeDeepLinkSchemePrefix)
              ? _bridge.decodeDeepLink(trimmed)
              : _bridge.fromJson(trimmed);
      updateRecipe(imported);
      if (saveToLibrary) {
        saveActiveRecipeAsFilmicFile();
      } else {
        final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
        _setState(
          _currentState.copyWith(
            savedFilmicRecipes: updatedList,
            captureStatus: CaptureStatusSucceeded(
              summary:
                  'Imported "${imported.name}" (${AppConstants.filmicFileExtension})',
              processingTimeMs: 0.4,
            ),
          ),
        );
      }
      return true;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: importRecipeDeepLinkOrJson failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return false;
    }
  }

  /// Exports the currently selected Darkroom capture as a `.jpg` + `.filmic` sidecar (+ `.dng` if RAW)
  /// and saves it into the system camera roll (DCIM/Filmic on Android, Photos on iOS, Pictures/Filmic on desktop).
  Future<ExportedPhotoBundle?> exportSelectedCaptureBundle({
    String? exportDirOverride,
  }) async {
    final current = _currentState.selectedCapture;
    if (current == null) {
      return null;
    }
    final safeId = AppConstants.safeFileStem(current.id);

    Future<ExportedPhotoBundle> writeBundle(
      (Uint8List, Uint8List?) loaded,
    ) async {
      final (cleanJpegBytes, dngBytes) = loaded;
      final jpegBytes = _currentState.filmRollSession.printWithBorders
          ? await _encodeBorderedExportJpeg(current, cleanJpegBytes)
          : cleanJpegBytes;
      final serializedFilmic = _bridge.toJson(current.recipeSnapshot);
      final bundle = _recipeIo.exportCaptureBundle(
        frameId: current.id,
        jpegBytes: jpegBytes,
        serializedFilmicJson: serializedFilmic,
        dngBytes: dngBytes,
        exportDirOverride: exportDirOverride,
      );

      String? cameraRollLocation;
      try {
        final saveResult = await _systemPhotoLibraryService.saveCapture(
          basename: safeId,
          stem: safeId,
          jpegPath: bundle.jpgPath,
          dngPath: bundle.dngPath,
        );
        cameraRollLocation =
            saveResult.savedJpegLocation ?? saveResult.destinationFolder;
        debugPrint(
          'FilmicStudioController: saved capture $safeId to system library ($cameraRollLocation)',
        );
      } on Object catch (saveErr) {
        debugPrint(
          'FilmicStudioController: non-fatal system library save failed for $safeId: $saveErr',
        );
      }

      final rollNotice = cameraRollLocation != null
          ? ' & Camera Roll ($cameraRollLocation)'
          : '';
      _setState(
        _currentState.copyWith(
          lastExportedBundle: bundle,
          captureStatus: CaptureStatusSucceeded(
            summary:
                'Exported ${bundle.jpgPath}${bundle.dngPath != null ? ", ${bundle.dngPath}" : ""} & ${bundle.filmicSidecarPath}$rollNotice',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
      return bundle;
    }

    ExportedPhotoBundle? handleError(Object err) {
      debugPrint(
        'FilmicStudioController: exportSelectedCaptureBundle failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return null;
    }

    try {
      final inFlight = _inFlightCaptureFlushes[current.id];
      if (inFlight != null) {
        try {
          await inFlight;
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: inFlight flush completed with error: $err',
          );
        }
      }
      final loaded = await _safeLoadExportBytes(current);
      return await writeBundle(loaded);
    } on Object catch (err) {
      return handleError(err);
    }
  }

  FutureOr<(Uint8List, Uint8List?)> _safeLoadExportBytes(
    CapturedFrameRecord record,
  ) {
    try {
      final loaded = _loadExportBytes(record);
      if (loaded is Future<(Uint8List, Uint8List?)>) {
        return loaded.catchError((Object err) {
          final fallback = _fallbackCaptureFileBytes(record.id);
          if (fallback != null) {
            return fallback;
          }
          throw err;
        });
      }
      return loaded;
    } on Object {
      final fallback = _fallbackCaptureFileBytes(record.id);
      if (fallback != null) {
        return fallback;
      }
      rethrow;
    }
  }

  (Uint8List, Uint8List?)? _fallbackCaptureFileBytes(String frameId) {
    final paths = _fileBackedCapturePaths[frameId];
    if (paths == null) {
      return null;
    }
    final jpegBytes = _recipeIo.tryReadBinaryFile(paths.jpegPath);
    if (jpegBytes == null) {
      return null;
    }
    final dngBytes = paths.dngPath != null
        ? _recipeIo.tryReadBinaryFile(paths.dngPath!)
        : null;
    return (jpegBytes, dngBytes);
  }

  /// Imports an external `.dng`, `.jpg`, `.png`, or `.bmp` file from disk into the Darkroom roll
  /// and develops it with the active [FilmRecipe].
  bool importExternalPhotoFile(String filePath) {
    final trimmed = filePath.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    try {
      final bytes = _recipeIo.readBinaryFile(trimmed);
      final isDng = trimmed.toLowerCase().endsWith('.dng');
      final RawMetadataInfo? metadata =
          isDng ? _bridge.inspectDngMetadata(bytes) : null;
      final current = _currentState;
      final developed = isDng
          ? _bridge.developDngFileBytes(
              dngBytes: bytes,
              recipe: current.activeRecipe,
              stockId: current.activeStockId,
            )
          : _bridge.developEncodedPhoto(
              encodedBytes: bytes,
              recipe: current.activeRecipe,
              stockId: current.activeStockId,
            );
      final persistFuture = _recordCapture(
        mode: isDng ? CaptureMode.singleRawDng : CaptureMode.singleFilmJpeg,
        stockPreset: current.activeStockPreset,
        recipe: current.activeRecipe,
        developed: developed,
        rawMetadata: metadata,
        summary:
            'Imported & developed $trimmed (${developed.width}x${developed.height}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
      );
      final frameId = _currentState.capturedRoll.firstOrNull?.id;
      if (frameId != null) {
        _inFlightCaptureFlushes[frameId] = persistFuture;
        persistFuture.whenComplete(() {
          if (_inFlightCaptureFlushes[frameId] == persistFuture) {
            _inFlightCaptureFlushes.remove(frameId);
          }
        });
      }
      return true;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: importExternalPhotoFile($trimmed) failed: $err',
      );
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusFailed(errorMessage: err.toString()),
        ),
      );
      return false;
    }
  }

  rust_orientation.LensFacing _toRustLensFacing(CameraLensFacing facing) =>
      switch (facing) {
        CameraLensFacing.back => rust_orientation.LensFacing.back,
        CameraLensFacing.front => rust_orientation.LensFacing.front,
        CameraLensFacing.external => rust_orientation.LensFacing.external_,
      };

  /// Captures a still photo or burst from the active device camera stack.
  ///
  /// The native side writes the negative(s) into the app capture cache and
  /// returns [CapturedNegative]s: 16-bit `RAW_SENSOR` DNG first, the hardware
  /// JPEG tier when the lens has no RAW. A missing camera stack or a failed
  /// capture is a typed [HardwareCameraException]; preview frames are never
  /// saved as photos.
  Future<void> _captureFromActiveHardwareCamera({
    required CaptureMode mode,
    required FilmRecipe recipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
  }) async {
    final effectiveRecipe = mode == CaptureMode.bracketHdr3x
        ? recipe.copyWith(
            hdrIntensity:
                recipe.hdrIntensity > 0.05 ? recipe.hdrIntensity : 0.65,
            localTonemapStrength: recipe.localTonemapStrength > 0.05
                ? recipe.localTonemapStrength
                : 0.55,
            tonemapMode: TonemapCurveMode.agxDefault.id,
          )
        : recipe;

    final snapshottedOrientation = _currentState.captureOrientation;
    final snapshottedOutputResolution = _currentState.outputResolution;
    final snapshottedCropFactor =
        _currentState.routeForPreset(_currentState.focalLens)?.cropFactor ??
            LayoutConstants.unscaledCropFactor;
    final initialCaps = _currentState.hardwareCapabilities;
    final requestTiffOrientation = dngTiffOrientation(
      sensorOrientationDegrees: initialCaps.sensorOrientation.degrees,
      lensFacing: _toRustLensFacing(initialCaps.lensFacing),
      captureOrientation: snapshottedOrientation,
    );

    final payload = await _cameraService.captureStillPhoto(
      HardwareCaptureRequest(
        mode: mode,
        iso: effectiveRecipe.iso,
        shutterSpeedS: _currentState.shutterSpeedS,
        tiffOrientation: TiffOrientation.fromRust(requestTiffOrientation),
      ),
    );
    if (payload == null) {
      final caps = _currentState.hardwareCapabilities;
      throw HardwareCaptureUnavailableException(
        'No full-resolution camera stack for ${caps.deviceMake} ${caps.deviceModel}',
      );
    }

    final payloadTiffOrientation = dngTiffOrientation(
      sensorOrientationDegrees: payload.sensorOrientationDegrees,
      lensFacing: _toRustLensFacing(payload.lensFacing),
      captureOrientation: snapshottedOrientation,
    );

    final finishing = CaptureFinishing(
      framing: FramingSpec(
        cropFactor: snapshottedCropFactor,
        aspect: AspectFrame.native,
      ),
      orientation: payloadTiffOrientation,
      output: snapshottedOutputResolution,
    );

    switch (payload.tier) {
      case HardwareCameraCaptureTier.hardwareRaw16Dng:
        switch (payload.negatives.single) {
          case FileNegative(:final path):
            final developedFile = await developCaptureFile(
              inputPath: path,
              outputJpegPath: '$path.developed.jpg',
              recipe: effectiveRecipe,
              stockId: stockId,
              finishing: finishing,
              jpegQuality: AppConstants.defaultJpegQuality,
            );
            final metadata = developedFile.manifest.rawMetadata;
            _recordDevelopedFileCapture(
              mode: mode,
              stockPreset: stockPreset,
              recipe: effectiveRecipe,
              developedFile: developedFile,
              negativePath: path,
              captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
              captureOrientation: snapshottedOrientation,
              summary:
                  'Developed 16-bit Hardware RAW DNG (${payload.deviceMake} ${payload.deviceModel}, ${metadata?.cfaPattern ?? "RAW"}) in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
            );
          case InMemoryNegative(:final bytes):
            final metadata = _bridge.inspectDngMetadata(bytes);
            final developed = _bridge.developDngFileBytes(
              dngBytes: bytes,
              recipe: effectiveRecipe,
              stockId: stockId,
            );
            await _recordCapture(
              mode: mode,
              stockPreset: stockPreset,
              recipe: effectiveRecipe,
              developed: developed,
              rawMetadata: metadata,
              captureTier: HardwareCameraCaptureTier.hardwareRaw16Dng,
              captureOrientation: snapshottedOrientation,
              summary:
                  'Developed 16-bit Hardware RAW DNG (${payload.deviceMake} ${payload.deviceModel}, ${metadata.cfaPattern}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
            );
        }
      case HardwareCameraCaptureTier.hardwareBayerBurst16:
        final inputPaths = <String>[
          for (final negative in payload.negatives)
            switch (negative) {
              FileNegative(:final path) => path,
              InMemoryNegative() =>
                throw const HardwareCaptureUnavailableException(
                  'Burst RAW merge requires file-backed DNG negatives',
                ),
            },
        ];
        if (inputPaths.isEmpty) {
          throw const HardwareCaptureUnavailableException(
            'Burst capture returned zero DNG negatives',
          );
        }
        final firstPath = inputPaths.first;
        final outputDngPath = '$firstPath.merged.dng';
        final developedFile = await mergeAndDevelopBurstDngFiles(
          inputPaths: inputPaths,
          outputJpegPath: '$firstPath.merged.jpg',
          outputDngPath: outputDngPath,
          recipe: effectiveRecipe,
          stockId: stockId,
          finishing: finishing,
          jpegQuality: AppConstants.defaultJpegQuality,
        );
        _recordDevelopedFileCapture(
          mode: mode,
          stockPreset: stockPreset,
          recipe: effectiveRecipe,
          developedFile: developedFile,
          negativePath: outputDngPath,
          captureTier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          captureOrientation: snapshottedOrientation,
          summary:
               'Stacked & merged ${inputPaths.length}× 16-bit Hardware RAW DNG (${payload.deviceMake} ${payload.deviceModel}) in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
        );
      case HardwareCameraCaptureTier.hardwareJpegFallback:
        final fallbackReason = payload.fallbackReason ??
            _currentState.hardwareCapabilities.fallbackReason;
        switch (payload.negatives.single) {
          case FileNegative(:final path):
            final developedFile = await developCaptureFile(
              inputPath: path,
              outputJpegPath: '$path.developed.jpg',
              recipe: effectiveRecipe,
              stockId: stockId,
              finishing: finishing,
              jpegQuality: AppConstants.defaultJpegQuality,
            );
            _recordDevelopedFileCapture(
              mode: mode,
              stockPreset: stockPreset,
              recipe: effectiveRecipe,
              developedFile: developedFile,
              negativePath: null,
              captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
              captureOrientation: snapshottedOrientation,
              fallbackReason: fallbackReason,
              summary:
                  'Developed Hardware JPEG (${payload.deviceMake} ${payload.deviceModel}, ${developedFile.manifest.width}x${developedFile.manifest.height}) in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
            );
          case InMemoryNegative(:final bytes):
            final developed = _bridge.developEncodedPhoto(
              encodedBytes: bytes,
              recipe: effectiveRecipe,
              stockId: stockId,
            );
            await _recordCapture(
              mode: mode,
              stockPreset: stockPreset,
              recipe: effectiveRecipe,
              developed: developed,
              captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
              captureOrientation: snapshottedOrientation,
              fallbackReason: fallbackReason,
              summary:
                  'Developed Hardware JPEG (${payload.deviceMake} ${payload.deviceModel}, ${developed.width}x${developed.height}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
            );
        }
    }
  }

  /// Records a file-developed capture into the Darkroom roll without reading
  /// full-resolution JPEG or DNG buffers into Dart memory.
  void _recordDevelopedFileCapture({
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required DevelopedCaptureFile developedFile,
    required String? negativePath,
    required HardwareCameraCaptureTier captureTier,
    required CaptureOrientation captureOrientation,
    required String summary,
    String? fallbackReason,
  }) {
    final manifest = developedFile.manifest;
    final frameNumber = _captureCounter;
    final frameId = formatRollFrameId(frameNumber);
    _captureCounter += 1;
    final session = _currentState.filmRollSession;
    final isRollActive = session.phase == FilmRollPhase.active;
    final rollNumber = isRollActive
        ? session.rollNumber
        : (session.rollNumber > 0 ? session.rollNumber : null);
    final rollFrameNumber =
        isRollActive ? (session.exposuresTaken + 1) : frameNumber;
    final updatedSession = isRollActive
        ? session.copyWith(
            exposuresTaken: session.exposuresTaken + 1,
            phase: (session.exposuresTaken + 1) >= session.capacity.exposures
                ? FilmRollPhase.readyToRewind
                : FilmRollPhase.active,
          )
        : session;
    final record = CapturedFrameRecord(
      id: frameId,
      timestampIso:
          '${captureTier.code} · ${mode.code} · ${stockPreset.code} · ISO ${recipe.iso}',
      captureMode: mode,
      stockPreset: stockPreset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: stockPreset.recipe,
      developed: DevelopedFrameSummary(
        width: manifest.width,
        height: manifest.height,
        previewBmpBytes: developedFile.previewJpegBytes,
        scopes: manifest.scopes,
        executionBackend: manifest.executionBackend,
        processingTimeMs: manifest.processingTimeMs,
        developedSizeBytes:
            fileNegativeLengthBytes(developedFile.outputJpegPath),
        negativeSizeBytes:
            negativePath != null ? fileNegativeLengthBytes(negativePath) : null,
      ),
      shutterSpeedS: _currentState.shutterSpeedS,
      focusDistanceM: _currentState.focusDistanceM,
      lensPreset: _currentState.lensPreset,
      rawMetadata: manifest.rawMetadata,
      captureTier: captureTier,
      fallbackReason: fallbackReason,
      captureOrientation: captureOrientation,
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
    );
    final updatedRoll = <CapturedFrameRecord>[
      record,
      ..._currentState.capturedRoll,
    ];
    _setState(
      _currentState.copyWith(
        capturedRoll: updatedRoll,
        filmRollSession: updatedSession,
        selectedCaptureIndex: 0,
        inspectedDngMetadata: manifest.rawMetadata,
        clearInspectedDngMetadata: manifest.rawMetadata == null,
        captureStatus: CaptureStatusSucceeded(
          summary: summary,
          processingTimeMs: manifest.processingTimeMs,
        ),
      ),
    );
    // Track known file paths on disk for zero-copy export or fallback recovery.
    _fileBackedCapturePaths[frameId] = (
      jpegPath: developedFile.outputJpegPath,
      dngPath: negativePath,
    );

    // Persist developed photo into roll store so roll loader & export always find files.
    final jpegBytes =
        _recipeIo.tryReadBinaryFile(developedFile.outputJpegPath) ??
            Uint8List(0);
    final negativeBytes =
        negativePath != null ? _recipeIo.tryReadBinaryFile(negativePath) : null;
    final developedPhoto = DevelopedPhotoResult(
      width: manifest.width,
      height: manifest.height,
      jpegBytes: jpegBytes,
      previewBmpBytes: developedFile.previewJpegBytes,
      ungradedBmpBytes: developedFile.ungradedPreviewJpegBytes,
      scopes: manifest.scopes,
      executionBackend: manifest.executionBackend,
      processingTimeMs: manifest.processingTimeMs,
      dngBytes: negativeBytes,
    );
    final persistCaptureFuture = _persistCapture(record, developedPhoto);
    final persistSessionFuture = !identical(updatedSession, session)
        ? _rollStore.persistRollSession(updatedSession)
        : null;

    final flushFuture = persistSessionFuture != null
        ? Future.wait([persistCaptureFuture, persistSessionFuture])
        : persistCaptureFuture;

    _inFlightCaptureFlushes[frameId] = flushFuture;
    flushFuture.whenComplete(() {
      if (_inFlightCaptureFlushes[frameId] == flushFuture) {
        _inFlightCaptureFlushes.remove(frameId);
      }
    });
  }

  /// Shares the currently selected photo and its film recipe via the native Share Sheet.
  Future<bool> shareSelectedCapture() async {
    final current = _currentState.selectedCapture;
    if (current == null) {
      return false;
    }
    final inFlight = _inFlightCaptureFlushes[current.id];
    if (inFlight != null) {
      try {
        await inFlight;
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: shareSelectedCapture flush wait failed: $err',
        );
      }
    }
    final bundle = await exportSelectedCaptureBundle();
    if (bundle == null) {
      return false;
    }
    return const NativeShareService().exportAndSharePhotoBundle(bundle);
  }

  /// Shares the active recipe deep link and metadata via the native Share Sheet.
  Future<bool> shareActiveRecipe() async {
    final activeRecipe = _currentState.activeRecipe;
    final link = _bridge.encodeDeepLink(activeRecipe);
    return const NativeShareService().shareText(
      text: link,
      subject: 'Filmic Recipe: ${activeRecipe.name}',
    );
  }
}
