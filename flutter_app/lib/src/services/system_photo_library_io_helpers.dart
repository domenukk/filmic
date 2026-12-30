part of 'system_photo_library_io.dart';

/// Native channel save/staging and desktop file-system persistence helpers
/// for [SystemPhotoLibraryService].
extension _SystemPhotoLibraryIoHelpersX on SystemPhotoLibraryService {
  static int _tempStageSeq = 0;

  static bool get _runsFileIoSynchronouslyInTests =>
      Platform.environment[_SystemPhotoLibraryConstants.flutterTestEnvKey] ==
      'true';

  static Future<File> _stageTempLibraryBytes(
    String stem,
    String suffix,
    Uint8List bytes,
  ) async {
    final nonce = '${DateTime.now().microsecondsSinceEpoch}_${_tempStageSeq++}';
    final safeStem = AppConstants.safeFileStem(stem);
    final path =
        '${Directory.systemTemp.path}${Platform.pathSeparator}${_SystemPhotoLibraryConstants.tempStagePrefix}${safeStem}_$nonce$suffix';
    final file = File(path);
    try {
      if (_runsFileIoSynchronouslyInTests) {
        file.writeAsBytesSync(bytes, flush: true);
      } else {
        await file.writeAsBytes(bytes, flush: true);
      }
    } on Object {
      await _cleanupStagedTempFiles(<File>[file]);
      rethrow;
    }
    return file;
  }

  static Future<void> _cleanupStagedTempFiles(List<File> stagedFiles) async {
    final syncInTests = _runsFileIoSynchronouslyInTests;
    for (final file in stagedFiles) {
      try {
        if (syncInTests) {
          if (file.existsSync()) {
            file.deleteSync();
          }
        } else if (await file.exists()) {
          await file.delete();
        }
      } on Object catch (err, st) {
        debugPrint(
          'SystemPhotoLibraryService: failed cleaning staged temp file ${file.path}: $err\n$st',
        );
      }
    }
  }

  Future<SystemLibrarySaveResult> _saveViaNativeChannel({
    required String stem,
    required String? jpegPath,
    required String? dngPath,
    Uint8List? jpegBytes,
    Uint8List? dngBytes,
    String? videoPath,
    Uint8List? videoBytes,
    String videoExtension = _SystemPhotoLibraryConstants.mp4FileExtension,
    String? replaceJpegUri,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    int? capturedAtEpochMs,
  }) async {
    final stagedFiles = <File>[];
    try {
      var effectiveJpegPath = jpegPath;
      if ((effectiveJpegPath == null || effectiveJpegPath.isEmpty) &&
          jpegBytes != null &&
          jpegBytes.isNotEmpty) {
        final staged = await _stageTempLibraryBytes(
          stem,
          '.${photoFormat.extension}',
          jpegBytes,
        );
        stagedFiles.add(staged);
        effectiveJpegPath = staged.path;
      }

      var effectiveDngPath = dngPath;
      if ((effectiveDngPath == null || effectiveDngPath.isEmpty) &&
          dngBytes != null &&
          dngBytes.isNotEmpty) {
        final staged = await _stageTempLibraryBytes(
          stem,
          AppConstants.dngFileExtension,
          dngBytes,
        );
        stagedFiles.add(staged);
        effectiveDngPath = staged.path;
      }

      var effectiveVideoPath = videoPath;
      if ((effectiveVideoPath == null || effectiveVideoPath.isEmpty) &&
          videoBytes != null &&
          videoBytes.isNotEmpty) {
        final staged = await _stageTempLibraryBytes(
          stem,
          videoExtension,
          videoBytes,
        );
        stagedFiles.add(staged);
        effectiveVideoPath = staged.path;
      }

      final hasJpeg = effectiveJpegPath != null && effectiveJpegPath.isNotEmpty;
      final hasDng = effectiveDngPath != null && effectiveDngPath.isNotEmpty;
      final hasVideo =
          effectiveVideoPath != null && effectiveVideoPath.isNotEmpty;
      if (!hasJpeg && !hasDng && !hasVideo) {
        throw const HardwareCameraProtocolException(
          'saveToSystemLibrary requires jpegPath, dngPath, or videoPath on mobile',
        );
      }

      final raw = await _controlChannel.invokeMethod<Object?>(
        HardwareCameraMethod.saveToSystemLibrary.wire,
        encodeSaveToSystemLibrary(
          jpegPath: effectiveJpegPath,
          basename: stem,
          dngPath: effectiveDngPath,
          videoPath: effectiveVideoPath,
          replaceJpegUri: replaceJpegUri,
          replacePhotoUri: replaceJpegUri,
          capturedAtEpochMs: capturedAtEpochMs,
        ),
      );
      if (raw is Map<Object?, Object?>) {
        final saved = raw[HardwareCameraKey.saved] as bool? ?? true;
        final jpegUri = raw[HardwareCameraKey.savedJpegUri] as String?;
        final dngUri = raw[HardwareCameraKey.savedDngUri] as String?;
        final videoUri = raw[HardwareCameraKey.savedVideoUri] as String?;
        final photosUri = raw[HardwareCameraKey.savedPhotosUri] as String?;
        return SystemLibrarySaveResult(
          saved: saved,
          basename: stem,
          destinationFolder: defaultSystemLibraryRelativePath,
          savedJpegLocation: jpegUri,
          savedDngLocation: dngUri,
          savedVideoLocation: videoUri,
          savedPhotosLocation: photosUri,
        );
      }
      if (raw is bool) {
        return SystemLibrarySaveResult(
          saved: raw,
          basename: stem,
          destinationFolder: defaultSystemLibraryRelativePath,
        );
      }
      throw HardwareCameraProtocolException(
        '${HardwareCameraMethod.saveToSystemLibrary.wire}: expected Map or bool, got ${raw.runtimeType}',
      );
    } on PlatformException catch (err, st) {
      debugPrint('SystemPhotoLibraryService: native save failed: $err\n$st');
      throw HardwareCaptureFailedException(
        code: err.code,
        message: err.message ?? HardwareCameraMethod.saveToSystemLibrary.wire,
      );
    } finally {
      await _cleanupStagedTempFiles(stagedFiles);
    }
  }

  Future<SystemLibrarySaveResult> _saveToDesktopPictures({
    required String stem,
    required String? jpegPath,
    required String? dngPath,
    required Uint8List? jpegBytes,
    required Uint8List? dngBytes,
    String? replaceJpegUri,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    int? capturedAtEpochMs,
  }) async {
    final hasJpeg =
        (jpegPath != null && jpegPath.isNotEmpty) || jpegBytes != null;
    final hasDng = (dngPath != null && dngPath.isNotEmpty) || dngBytes != null;
    if (!hasJpeg && !hasDng) {
      throw const HardwareCameraProtocolException(
        'saveCapture requires jpeg or dng input on desktop',
      );
    }

    final filmicDir = _ensureDesktopFilmicDirectory();
    final photoExt = _resolveDesktopPhotoExtension(
      sourcePath: jpegPath,
      fallbackFormat: photoFormat,
    );

    String? targetJpegPath;
    if (hasJpeg) {
      targetJpegPath =
          '${filmicDir.path}${Platform.pathSeparator}$stem$photoExt';
      await _atomicPersistFile(
        targetPath: targetJpegPath,
        sourcePath: jpegPath,
        sourceBytes: jpegBytes,
        capturedAtEpochMs: capturedAtEpochMs,
      );
      _deleteSupersededDesktopReplaceFile(
        replaceUri: replaceJpegUri,
        newTargetPath: targetJpegPath,
        filmicDir: filmicDir,
      );
    }

    String? targetDngPath;
    if (hasDng) {
      targetDngPath =
          '${filmicDir.path}${Platform.pathSeparator}$stem${AppConstants.dngFileExtension}';
      await _atomicPersistFile(
        targetPath: targetDngPath,
        sourcePath: dngPath,
        sourceBytes: dngBytes,
        capturedAtEpochMs: capturedAtEpochMs,
      );
    }

    return SystemLibrarySaveResult(
      saved: true,
      basename: stem,
      destinationFolder: filmicDir.path,
      savedJpegLocation: targetJpegPath,
      savedDngLocation: targetDngPath,
    );
  }

  Future<SystemLibrarySaveResult> _saveVideoToDesktopPictures({
    required String stem,
    required String? videoPath,
    required Uint8List? videoBytes,
    required String mimeType,
    String? replaceVideoUri,
    int? capturedAtEpochMs,
  }) async {
    final hasPath = videoPath != null && videoPath.isNotEmpty;
    if (!hasPath && videoBytes == null) {
      throw const HardwareCameraProtocolException(
        'saveVideo requires videoPath or videoBytes on desktop',
      );
    }
    final filmicDir = _ensureDesktopFilmicDirectory();
    final ext = _resolveVideoExtension(
      videoPath: videoPath,
      mimeType: mimeType,
    );
    final targetVideoPath =
        '${filmicDir.path}${Platform.pathSeparator}$stem$ext';
    await _atomicPersistFile(
      targetPath: targetVideoPath,
      sourcePath: videoPath,
      sourceBytes: videoBytes,
      capturedAtEpochMs: capturedAtEpochMs,
    );
    _deleteSupersededDesktopReplaceFile(
      replaceUri: replaceVideoUri,
      newTargetPath: targetVideoPath,
      filmicDir: filmicDir,
    );
    return SystemLibrarySaveResult(
      saved: true,
      basename: stem,
      destinationFolder: filmicDir.path,
      savedVideoLocation: targetVideoPath,
    );
  }

  static String _resolveDesktopPhotoExtension({
    required String? sourcePath,
    required PhotoFileFormat fallbackFormat,
  }) {
    final lower = sourcePath?.toLowerCase() ?? '';
    if (lower.endsWith(_SystemPhotoLibraryConstants.webpFileExtension)) {
      return _SystemPhotoLibraryConstants.webpFileExtension;
    }
    if (lower.endsWith(_SystemPhotoLibraryConstants.jxlFileExtension)) {
      return _SystemPhotoLibraryConstants.jxlFileExtension;
    }
    if (lower.endsWith(AppConstants.jpegFileExtension) ||
        lower.endsWith('.jpeg')) {
      return AppConstants.jpegFileExtension;
    }
    return '.${fallbackFormat.extension}';
  }

  static void _deleteSupersededDesktopReplaceFile({
    required String? replaceUri,
    required String newTargetPath,
    required Directory filmicDir,
  }) {
    if (replaceUri == null || replaceUri.trim().isEmpty) {
      return;
    }
    final localPath = SystemPhotoLibraryService._tryResolveLocalFilePath(
      replaceUri.trim(),
    );
    if (localPath == null || localPath == newTargetPath) {
      return;
    }
    final normalizedDir = _normalizePath(filmicDir.absolute.path);
    final normalizedOld = _normalizePath(File(localPath).absolute.path);
    final normalizedNew = _normalizePath(File(newTargetPath).absolute.path);
    final isSameTarget = (Platform.isWindows || Platform.isMacOS)
        ? normalizedOld.toLowerCase() == normalizedNew.toLowerCase()
        : normalizedOld == normalizedNew;
    if (isSameTarget) {
      return;
    }
    if (SystemPhotoLibraryService._isSameOrChildPath(
      normalizedOld,
      normalizedDir,
    )) {
      final oldFile = File(localPath);
      try {
        if (oldFile.existsSync()) {
          oldFile.deleteSync();
        }
      } on Object catch (err) {
        debugPrint(
          'SystemPhotoLibraryService: skipped removing superseded $localPath: $err',
        );
      }
    }
  }

  static String _resolveVideoExtension({
    required String? videoPath,
    required String mimeType,
  }) {
    final lowerPath = videoPath?.toLowerCase() ?? '';
    if (lowerPath.endsWith(_SystemPhotoLibraryConstants.movFileExtension)) {
      return _SystemPhotoLibraryConstants.movFileExtension;
    }
    if (lowerPath.endsWith(_SystemPhotoLibraryConstants.webmFileExtension) ||
        mimeType.toLowerCase().contains('webm')) {
      return _SystemPhotoLibraryConstants.webmFileExtension;
    }
    return _SystemPhotoLibraryConstants.mp4FileExtension;
  }

  Directory _ensureDesktopFilmicDirectory() {
    final filmicDir = _resolveDesktopFilmicDirectory();
    try {
      if (!filmicDir.existsSync()) {
        filmicDir.createSync(recursive: true);
      }
    } on Object catch (err, st) {
      debugPrint('SystemPhotoLibraryService: mkdir failed: $err\n$st');
      throw HardwareCaptureFailedException(
        code: _SystemPhotoLibraryConstants.mkdirFailedCode,
        message: 'Failed to create pictures directory ${filmicDir.path}: $err',
      );
    }
    return filmicDir;
  }

  static String? _atomicPersistFileSync({
    required String targetPath,
    required String tempSuffix,
    String? sourcePath,
    Uint8List? sourceBytes,
    int? capturedAtEpochMs,
  }) {
    final tempPath =
        '$targetPath.${DateTime.now().microsecondsSinceEpoch}.$pid$tempSuffix';
    final tempFile = File(tempPath);
    try {
      if (sourcePath != null && sourcePath.isNotEmpty) {
        File(sourcePath).copySync(tempPath);
      } else if (sourceBytes != null) {
        tempFile.writeAsBytesSync(sourceBytes, flush: true);
      }
      if (Platform.isWindows && File(targetPath).existsSync()) {
        File(targetPath).deleteSync();
      }
      tempFile.renameSync(targetPath);
      if (capturedAtEpochMs != null && capturedAtEpochMs > 0) {
        try {
          File(targetPath).setLastModifiedSync(
            DateTime.fromMillisecondsSinceEpoch(capturedAtEpochMs),
          );
        } on Object catch (mtimeErr) {
          debugPrint(
            'SystemPhotoLibraryService: setLastModified note for $targetPath: $mtimeErr',
          );
        }
      }
      return null;
    } on Object catch (err, st) {
      debugPrint('SystemPhotoLibraryService: atomic persist failed: $err\n$st');
      if (tempFile.existsSync()) {
        try {
          tempFile.deleteSync();
        } on Object catch (cleanupErr, cleanupSt) {
          debugPrint(
            'SystemPhotoLibraryService: failed to cleanup temp file $tempPath: $cleanupErr\n$cleanupSt',
          );
        }
      }
      return 'Failed to atomically persist $targetPath: $err';
    }
  }

  static String? Function() _buildAtomicPersistFileTask({
    required String targetPath,
    required String tempSuffix,
    String? sourcePath,
    Uint8List? sourceBytes,
    int? capturedAtEpochMs,
  }) =>
      () => _atomicPersistFileSync(
        targetPath: targetPath,
        tempSuffix: tempSuffix,
        sourcePath: sourcePath,
        sourceBytes: sourceBytes,
        capturedAtEpochMs: capturedAtEpochMs,
      );

  Future<void> _atomicPersistFile({
    required String targetPath,
    String? sourcePath,
    Uint8List? sourceBytes,
    int? capturedAtEpochMs,
  }) async {
    if (sourcePath != null && sourcePath == targetPath) {
      return;
    }
    if ((sourcePath == null || sourcePath.isEmpty) && sourceBytes == null) {
      return;
    }
    final tempSuffix =
        '.${DateTime.now().microsecondsSinceEpoch}_${_tempStageSeq++}${StorageConstants.atomicWriteTempSuffix}';
    final persistenceFailedCode =
        _SystemPhotoLibraryConstants.persistenceFailedCode;
    final failureMessage = _runsFileIoSynchronouslyInTests
        ? _atomicPersistFileSync(
            targetPath: targetPath,
            tempSuffix: tempSuffix,
            sourcePath: sourcePath,
            sourceBytes: sourceBytes,
            capturedAtEpochMs: capturedAtEpochMs,
          )
        : await Isolate.run<String?>(
            _buildAtomicPersistFileTask(
              targetPath: targetPath,
              tempSuffix: tempSuffix,
              sourcePath: sourcePath,
              sourceBytes: sourceBytes,
              capturedAtEpochMs: capturedAtEpochMs,
            ),
          );
    if (failureMessage != null) {
      throw HardwareCaptureFailedException(
        code: persistenceFailedCode,
        message: failureMessage,
      );
    }
  }

  static bool _hasFilmicSubfolderSuffix(String path) {
    final normalized = path
        .replaceAll(r'\', Platform.pathSeparator)
        .replaceAll('/', Platform.pathSeparator);
    return normalized.endsWith(
          '${Platform.pathSeparator}$filmicAlbumSubfolder',
        ) ||
        normalized == filmicAlbumSubfolder;
  }

  static Directory _filmicSubfolderUnder(String rawBasePath) {
    final clean = _normalizePath(rawBasePath);
    if (_hasFilmicSubfolderSuffix(clean)) {
      return Directory(clean);
    }
    return Directory('$clean${Platform.pathSeparator}$filmicAlbumSubfolder');
  }

  Directory _resolveDesktopFilmicDirectory() {
    final override = _picturesDirOverride;
    if (override != null && override.trim().isNotEmpty) {
      return _filmicSubfolderUnder(override);
    }

    final rawHome =
        Platform.environment[_SystemPhotoLibraryConstants.homeEnvKey] ??
        Platform.environment[_SystemPhotoLibraryConstants.userProfileEnvKey] ??
        Directory.systemTemp.path;
    final home = _normalizePath(rawHome);

    final xdgPictures =
        Platform.environment[_SystemPhotoLibraryConstants
            .xdgPicturesDirEnvKey] ??
        _readXdgUserDirsPictures(home);
    if (xdgPictures != null && xdgPictures.trim().isNotEmpty) {
      final resolved = _expandXdgPath(xdgPictures, home);
      final clean = _normalizePath(resolved);
      if (clean.isNotEmpty) {
        return _filmicSubfolderUnder(clean);
      }
    }

    return Directory(
      '$home${Platform.pathSeparator}${_SystemPhotoLibraryConstants.picturesDirectoryName}${Platform.pathSeparator}$filmicAlbumSubfolder',
    );
  }

  static String _expandXdgPath(String raw, String home) {
    var resolved = raw.trim();
    if (resolved.length >= 2 &&
        ((resolved.startsWith('"') && resolved.endsWith('"')) ||
            (resolved.startsWith("'") && resolved.endsWith("'")))) {
      resolved = resolved.substring(1, resolved.length - 1).trim();
    }
    if (resolved == r'$HOME' || resolved == r'${HOME}' || resolved == '~') {
      return home;
    }
    for (final (prefixSlash, prefixBackslash) in const <(String, String)>[
      (
        _SystemPhotoLibraryConstants.homeVarShort,
        _SystemPhotoLibraryConstants.homeVarShortBackslash,
      ),
      (
        _SystemPhotoLibraryConstants.homeVarBraced,
        _SystemPhotoLibraryConstants.homeVarBracedBackslash,
      ),
      (
        _SystemPhotoLibraryConstants.tildeSlash,
        _SystemPhotoLibraryConstants.tildeBackslash,
      ),
    ]) {
      if (resolved.startsWith(prefixSlash) ||
          resolved.startsWith(prefixBackslash)) {
        return '$home${Platform.pathSeparator}${resolved.substring(prefixSlash.length)}';
      }
    }
    return resolved;
  }

  static String? _readXdgUserDirsPictures(String home) {
    if (!Platform.isLinux) {
      return null;
    }
    final rawConfigHome =
        Platform.environment[_SystemPhotoLibraryConstants.xdgConfigHomeEnvKey];
    final configHome = rawConfigHome != null && rawConfigHome.trim().isNotEmpty
        ? _expandXdgPath(rawConfigHome, home)
        : '$home${Platform.pathSeparator}${_SystemPhotoLibraryConstants.dotConfigFolderName}';
    final userDirsFile = File(
      '$configHome${Platform.pathSeparator}${_SystemPhotoLibraryConstants.userDirsConfigFileName}',
    );
    if (!userDirsFile.existsSync()) {
      return null;
    }
    try {
      final lines = userDirsFile.readAsLinesSync();
      for (final line in lines) {
        final trimmed = line.trim();
        if (trimmed.startsWith(
          _SystemPhotoLibraryConstants.xdgPicturesPrefix,
        )) {
          final value = trimmed
              .substring(_SystemPhotoLibraryConstants.xdgPicturesPrefix.length)
              .trim();
          return value.isNotEmpty ? value : null;
        }
      }
    } on Object catch (err, st) {
      debugPrint(
        'SystemPhotoLibraryService: failed to read user-dirs.dirs: $err\n$st',
      );
    }
    return null;
  }

  static String _normalizePath(String path) {
    var p = path.trim();
    while (p.endsWith(Platform.pathSeparator) ||
        p.endsWith('/') ||
        p.endsWith(r'\')) {
      p = p.substring(0, p.length - 1);
    }
    return p;
  }
}
