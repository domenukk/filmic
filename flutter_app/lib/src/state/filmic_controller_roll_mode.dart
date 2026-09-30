part of 'filmic_controller.dart';

/// S10 Film Roll Mode controller actions: loading a 24/36-exposure roll,
/// stock locking, exposure countdown, rewinding, push/pull lab development,
/// "No peeking" preview reveal, per-frame "Develop Fresh" toggle, and
/// bordered vs clean JPEG export.
extension FilmicStudioControllerRollModeX on FilmicStudioController {
  /// Loads a new 24- or 36-exposure film roll, locking the currently active
  /// [FilmStockId] for the duration of the roll and persisting to storage.
  Future<void> loadFilmRoll({
    required FilmRollCapacity capacity,
    FilmExpiryLevel expiry = FilmExpiryLevel.fresh,
    bool authenticLeader = false,
    bool? noPeeking,
    int? batchSeed,
  }) {
    final current = _currentState;
    final nextRollNumber = current.filmRollSession.rollNumber + 1;
    final lockedStockId = current.activeStockId;
    final lockedStockName = current.activeStockPreset.name;
    final effectiveNoPeeking = noPeeking ?? current.filmRollSession.noPeeking;
    final seed = batchSeed ??
        (nextRollNumber * 1009 +
            lockedStockId.index * 37 +
            capacity.exposures);

    final session = FilmRollSession(
      rollNumber: nextRollNumber,
      capacity: capacity,
      lockedStockId: lockedStockId,
      lockedStockName: lockedStockName,
      exposuresTaken: 0,
      phase: FilmRollPhase.active,
      character: FilmRollCharacterConfig(
        batchSeed: seed,
        expiry: expiry,
        pushPull: FilmPushPullStop.boxSpeed,
        authenticLeader: authenticLeader,
      ),
      noPeeking: effectiveNoPeeking,
      printWithBorders: current.filmRollSession.printWithBorders,
    );

    _setState(
      current.copyWith(
        filmRollSession: session,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Loaded Roll #$nextRollNumber (${capacity.label}, $lockedStockName)',
          processingTimeMs: 0.2,
        ),
      ),
    );
    _refreshViewfinder();
    return _rollStore.persistRollSession(session);
  }

  /// Toggles or sets the S10 "No peeking" mode on the current roll session.
  Future<void> setRollNoPeeking(bool enabled) {
    final updated = _currentState.filmRollSession.copyWith(noPeeking: enabled);
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

  /// Selects the push/pull stop for the current roll prior to or during development.
  Future<void> selectRollPushPull(FilmPushPullStop pushPull) {
    final session = _currentState.filmRollSession;
    final updated = session.copyWith(
      character: session.character.copyWith(pushPull: pushPull),
    );
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

  /// Rewinds the active or finished film roll.
  ///
  /// Transitions to [FilmRollPhase.rewoundUndeveloped] when `noPeeking` is active
  /// (so previews stay hidden until [developRewoundRoll] is triggered), or
  /// directly to [FilmRollPhase.developed] otherwise.
  Future<void> rewindFilmRoll() {
    final session = _currentState.filmRollSession;
    if (session.phase == FilmRollPhase.unloaded) {
      return SynchronousFuture<void>(null);
    }
    final nextPhase = session.noPeeking
        ? FilmRollPhase.rewoundUndeveloped
        : FilmRollPhase.developed;
    final updated = session.copyWith(phase: nextPhase);
    _setState(
      _currentState.copyWith(
        filmRollSession: updated,
        captureStatus: CaptureStatusSucceeded(
          summary: 'Rewound Roll #${session.rollNumber} (${session.lockedStockName})',
          processingTimeMs: 0.4,
        ),
      ),
    );
    return _rollStore.persistRollSession(updated);
  }

  /// Develops a rewound (or active) roll with the chosen [pushPull] process,
  /// revealing hidden "No peeking" previews and re-developing all frames on the
  /// roll without modifying any RAW negatives.
  Future<void> developRewoundRoll({
    required FilmPushPullStop pushPull,
  }) {
    final session = _currentState.filmRollSession;
    final updatedCharacter = session.character.copyWith(pushPull: pushPull);
    final updatedSession = session.copyWith(
      character: updatedCharacter,
      phase: FilmRollPhase.developed,
    );
    _setState(_currentState.copyWith(filmRollSession: updatedSession));

    final rollFrames = List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    Future<void> redevelopAt(int index) {
      if (index >= rollFrames.length) {
        _setState(
          _currentState.copyWith(
            capturedRoll: rollFrames,
            filmRollSession: updatedSession,
            captureStatus: CaptureStatusSucceeded(
              summary:
                  'Developed Roll #${updatedSession.rollNumber} (${pushPull.label})',
              processingTimeMs: 1.0,
            ),
          ),
        );
        return _rollStore.persistRollSession(updatedSession);
      }

      final record = rollFrames[index];
      final belongsToRoll = session.rollNumber == 0 ||
          record.rollNumber == null ||
          record.rollNumber == session.rollNumber;
      if (!belongsToRoll) {
        return redevelopAt(index + 1);
      }

      final baseRecipe = record.effectiveBaseRecipe;
      final targetRecipe = record.rollCharacterBypassed
          ? _bridge.syncActiveRecipe(baseRecipe)
          : _bridge.syncActiveRecipe(
              updatedCharacter.applyToRecipe(
                baseRecipe,
                frameNumberOneBased: record.rollFrameNumber ?? 1,
              ),
            );

      return _redevelopFrameFromArchive(
        record: record,
        targetRecipe: targetRecipe,
      ).then((pair) {
        final (updatedRecord, redevelopedResult) = pair;
        rollFrames[index] = updatedRecord;
        return _rollStore
            .persist(updatedRecord, redevelopedResult, writeNegativeFile: false)
            .then((_) => redevelopAt(index + 1));
      });
    }

    return redevelopAt(0);
  }

  /// Toggles `rollCharacterBypassed` on the frame identified by [captureId] and
  /// re-develops that frame "fresh" (or restores roll character) without
  /// modifying its archived RAW negative.
  Future<void> toggleCaptureRollCharacterFresh(String captureId) {
    final roll = List<CapturedFrameRecord>.of(_currentState.capturedRoll);
    final index = roll.indexWhere((item) => item.id == captureId);
    if (index < 0) {
      return SynchronousFuture<void>(null);
    }
    final record = roll[index];
    final nextBypassed = !record.rollCharacterBypassed;
    final baseRecipe = record.effectiveBaseRecipe;
    final session = _currentState.filmRollSession;
    final targetRecipe = nextBypassed
        ? _bridge.syncActiveRecipe(baseRecipe)
        : _bridge.syncActiveRecipe(
            session.character.applyToRecipe(
              baseRecipe,
              frameNumberOneBased: record.rollFrameNumber ?? 1,
            ),
          );

    return _redevelopFrameFromArchive(
      record: record.copyWith(rollCharacterBypassed: nextBypassed),
      targetRecipe: targetRecipe,
    ).then((pair) {
      final (updatedRecord, redevelopedResult) = pair;
      roll[index] = updatedRecord;
      _setState(
        _currentState.copyWith(
          capturedRoll: roll,
          captureStatus: CaptureStatusSucceeded(
            summary: nextBypassed
                ? 'Re-developed ${record.id} fresh (roll character off)'
                : 'Re-applied Roll #${record.rollNumber ?? session.rollNumber} character to ${record.id}',
            processingTimeMs: redevelopedResult.processingTimeMs,
          ),
        ),
      );
      return _rollStore.persist(
        updatedRecord,
        redevelopedResult,
        writeNegativeFile: false,
      );
    });
  }

  /// Enables or disables "Print with borders" for exported contact/frame JPEGs.
  Future<void> setPrintWithBorders(bool enabled) {
    final updated =
        _currentState.filmRollSession.copyWith(printWithBorders: enabled);
    _setState(_currentState.copyWith(filmRollSession: updated));
    return _rollStore.persistRollSession(updated);
  }

  Future<(CapturedFrameRecord, DevelopedPhotoResult)>
      _redevelopFrameFromArchive({
    required CapturedFrameRecord record,
    required FilmRecipe targetRecipe,
  }) {
    final hasNegative = record.summary.hasNegative;
    final Future<DevelopedPhotoResult> developFuture = hasNegative
        ? _rollStore.readNegative(record.id).then((dngBytes) {
            if (dngBytes == null || dngBytes.isEmpty) {
              throw StateError(
                'RAW negative for ${record.id} is missing from roll storage',
              );
            }
            return _bridge.developDngFileBytes(
              dngBytes: dngBytes,
              recipe: targetRecipe,
              stockId: record.stockPreset.id,
            );
          })
        : _rollStore.readUngradedPreview(record.id).then(
              (ungradedBytes) => _bridge.developEncodedPhoto(
                encodedBytes: ungradedBytes,
                recipe: targetRecipe,
                stockId: record.stockPreset.id,
              ),
            );

    return developFuture.then((redeveloped) {
      final summary = DevelopedFrameSummary(
        width: redeveloped.width,
        height: redeveloped.height,
        previewBmpBytes: redeveloped.previewBmpBytes,
        scopes: redeveloped.scopes,
        executionBackend: redeveloped.executionBackend,
        processingTimeMs: redeveloped.processingTimeMs,
        developedSizeBytes: redeveloped.jpegBytes.length,
        negativeSizeBytes: record.summary.negativeSizeBytes,
      );
      final updatedRecord = record.copyWith(
        recipeSnapshot: targetRecipe,
        developed: summary,
      );
      return (updatedRecord, redeveloped);
    });
  }

  /// Rasterizes an authentic 35mm film rebate border around the captured image,
  /// featuring a solid black rebate, KS-1870 rounded perforation sprocket notches,
  /// and lathe-engraved amber monospace latent image edge imprints (film stock,
  /// roll number, DX frame number), and embeds the `FILMIC-BORDER` comment marker.
  Future<Uint8List> _encodeBorderedExportJpeg(
    CapturedFrameRecord record,
    Uint8List cleanJpegBytes,
  ) async {
    try {
      final codec = await instantiateImageCodec(cleanJpegBytes);
      final frameInfo = await codec.getNextFrame();
      final sourceImage = frameInfo.image;

      final imgWidth = sourceImage.width;
      final imgHeight = sourceImage.height;
      if (imgWidth <= 0 || imgHeight <= 0) {
        sourceImage.dispose();
        return _injectCommentMarker(record, cleanJpegBytes);
      }

      // Compute total canvas dimensions ensuring exact proportional border strips.
      final totalWidth = (imgWidth /
              (1.0 - (2.0 * FilmRebateConstants.horizontalRebateFraction)))
          .round();
      final totalHeight = (imgHeight /
              (1.0 - (2.0 * FilmRebateConstants.verticalRebateFraction)))
          .round();

      final borderLeft = ((totalWidth - imgWidth) / 2.0).round();
      final borderTop = ((totalHeight - imgHeight) / 2.0).round();
      final borderRight = totalWidth - imgWidth - borderLeft;
      final borderBottom = totalHeight - imgHeight - borderTop;

      final recorder = PictureRecorder();
      final canvas = Canvas(
        recorder,
        Rect.fromLTWH(
          0.0,
          0.0,
          totalWidth.toDouble(),
          totalHeight.toDouble(),
        ),
      );

      // 1. Solid black rebate border surrounding the entire film frame.
      final backgroundPaint = Paint()
        ..color = FilmRebateConstants.rebateBlack
        ..style = PaintingStyle.fill;
      canvas.drawRect(
        Rect.fromLTWH(
          0.0,
          0.0,
          totalWidth.toDouble(),
          totalHeight.toDouble(),
        ),
        backgroundPaint,
      );

      // 2. Central frame area: draw original decoded image.
      canvas.drawImage(
        sourceImage,
        Offset(borderLeft.toDouble(), borderTop.toDouble()),
        Paint(),
      );

      // Subtle silver-halide inner film gate frame outline.
      final gatePaint = Paint()
        ..color = FilmRebateConstants.gateHairlineColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = FilmRebateConstants.gateHairlineThickness;
      canvas.drawRect(
        Rect.fromLTWH(
          borderLeft.toDouble(),
          borderTop.toDouble(),
          imgWidth.toDouble(),
          imgHeight.toDouble(),
        ),
        gatePaint,
      );

      // 3. Perforations / sprocket holes along top and bottom rebate strips.
      final sprocketH = borderTop * FilmRebateConstants.sprocketHeightFactor;
      final sprocketW = sprocketH * FilmRebateConstants.sprocketWidthFactor;
      final sprocketRadius =
          sprocketW * FilmRebateConstants.sprocketCornerRadiusFactor;
      final sprocketPitch = sprocketW * FilmRebateConstants.sprocketPitchFactor;
      final topSprocketY =
          borderTop.toDouble() * FilmRebateConstants.topSprocketYFactor;
      final bottomSprocketY = (totalHeight - borderBottom).toDouble() +
          (borderBottom.toDouble() * FilmRebateConstants.bottomSprocketYFactor);

      final sprocketPaint = Paint()
        ..color = FilmRebateConstants.perforationHoleColor
        ..style = PaintingStyle.fill;

      final sprocketMarginX =
          sprocketW * FilmRebateConstants.sprocketMarginXFactor;
      for (var x = sprocketMarginX;
          x + sprocketW <= totalWidth.toDouble() - sprocketMarginX;
          x += sprocketPitch) {
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(x, topSprocketY, sprocketW, sprocketH),
            Radius.circular(sprocketRadius),
          ),
          sprocketPaint,
        );
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(x, bottomSprocketY, sprocketW, sprocketH),
            Radius.circular(sprocketRadius),
          ),
          sprocketPaint,
        );
      }

      // 4. Edge imprint in amber/golden monospace style.
      final rollNum =
          record.rollNumber ?? _currentState.filmRollSession.rollNumber;
      final stockName = record.stockPreset.name.toUpperCase();
      final dxLabel = record.dxFrameLabel;

      final fontSize = (borderTop.toDouble() *
              FilmRebateConstants.imprintFontSizeFactor)
          .clamp(
        FilmRebateConstants.minImprintFontSize,
        FilmRebateConstants.maxImprintFontSize,
      );

      final topTextY =
          borderTop.toDouble() * FilmRebateConstants.topImprintYFactor;
      final bottomTextY = (totalHeight - borderBottom).toDouble() +
          (borderBottom.toDouble() * FilmRebateConstants.bottomImprintYFactor);

      // Top rebate text: Stock name (left) and Roll ID (right).
      final stockParagraph = _layoutImprintParagraph(
        '$stockName${FilmRebateConstants.safetyFilmSuffix}',
        fontSize,
        FilmRebateConstants.amberEdgeImprintColor,
      );
      canvas.drawParagraph(
        stockParagraph,
        Offset(
          borderLeft.toDouble() + FilmRebateConstants.imprintHorizontalPadding,
          topTextY,
        ),
      );

      final rollParagraph = _layoutImprintParagraph(
        'ROLL #$rollNum${FilmRebateConstants.gauge35mmSuffix}',
        fontSize,
        FilmRebateConstants.amberEdgeImprintColor,
      );
      canvas.drawParagraph(
        rollParagraph,
        Offset(
          (totalWidth - borderRight).toDouble() -
              rollParagraph.maxIntrinsicWidth -
              FilmRebateConstants.imprintHorizontalPadding,
          topTextY,
        ),
      );

      // Bottom rebate text: DX frame label (left) and Frame metadata (right).
      final dxParagraph = _layoutImprintParagraph(
        dxLabel,
        fontSize,
        FilmRebateConstants.amberEdgeImprintColor,
      );
      canvas.drawParagraph(
        dxParagraph,
        Offset(
          borderLeft.toDouble() + FilmRebateConstants.imprintHorizontalPadding,
          bottomTextY,
        ),
      );

      final metaParagraph = _layoutImprintParagraph(
        '▷ ${record.id} · ${record.captureMode.code.toUpperCase()}',
        fontSize,
        FilmRebateConstants.amberEdgeImprintColor,
      );
      canvas.drawParagraph(
        metaParagraph,
        Offset(
          (totalWidth - borderRight).toDouble() -
              metaParagraph.maxIntrinsicWidth -
              FilmRebateConstants.imprintHorizontalPadding,
          bottomTextY,
        ),
      );

      // 5. Finalize picture and render to composite image.
      final picture = recorder.endRecording();
      final compositeImage = await picture.toImage(totalWidth, totalHeight);
      sourceImage.dispose();

      // Extract raw RGBA bytes, convert to RGB, and encode to JPEG via Rust engine.
      final byteData = await compositeImage.toByteData(
        format: ImageByteFormat.rawRgba,
      );
      compositeImage.dispose();

      if (byteData == null) {
        return _injectCommentMarker(record, cleanJpegBytes);
      }

      final rgbaBytes = byteData.buffer.asUint8List();
      final pixelCount = totalWidth * totalHeight;
      final rgbBytes = Uint8List(
        pixelCount * FilmRebateConstants.rgbChannelCount,
      );
      var src = 0;
      var dst = 0;
      for (var i = 0; i < pixelCount; i++) {
        rgbBytes[dst] = rgbaBytes[src];
        rgbBytes[dst + 1] = rgbaBytes[src + 1];
        rgbBytes[dst + 2] = rgbaBytes[src + 2];
        src += FilmRebateConstants.rgbaChannelCount;
        dst += FilmRebateConstants.rgbChannelCount;
      }

      final developed = _bridge.developRgbFrame(
        rgbBytes: rgbBytes,
        width: totalWidth,
        height: totalHeight,
        recipe: _bridge.defaultRecipe(),
        stockId: null,
        jpegQuality: AppConstants.defaultJpegQuality,
      );

      final metadataSegments = _extractAppMetadataSegments(cleanJpegBytes);
      final combinedJpeg = _injectMetadataSegments(
        developed.jpegBytes,
        metadataSegments,
      );
      return _injectCommentMarker(record, combinedJpeg);
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: failed to rasterize 35mm film rebate: $err',
      );
      return _injectCommentMarker(record, cleanJpegBytes);
    }
  }

  /// Extracts all APP metadata marker segments (APP1..APP15, e.g. EXIF, XMP, IPTC)
  /// from the source JPEG so they can be preserved in the re-encoded bordered export.
  Uint8List _extractAppMetadataSegments(Uint8List jpegBytes) {
    if (jpegBytes.length < FilmRebateConstants.jpegHeaderMinLength ||
        jpegBytes[0] != FilmRebateConstants.jpegMarkerPrefix ||
        jpegBytes[1] != FilmRebateConstants.jpegSoiCode) {
      return Uint8List(0);
    }
    final metadataSegments = <int>[];
    var offset = FilmRebateConstants.jpegSoiLength;
    while (offset + FilmRebateConstants.jpegMarkerHeaderLength <=
        jpegBytes.length) {
      if (jpegBytes[offset] != FilmRebateConstants.jpegMarkerPrefix) {
        break;
      }
      final markerCode = jpegBytes[offset + 1];
      if (markerCode == FilmRebateConstants.jpegSosCode ||
          markerCode == FilmRebateConstants.jpegEoiCode) {
        break;
      }
      if (offset + FilmRebateConstants.jpegMarkerWithLengthMinSize >
          jpegBytes.length) {
        break;
      }
      final segmentLength =
          (jpegBytes[offset + 2] << FilmRebateConstants.byteShift8) |
              jpegBytes[offset + 3];
      final fullSegmentEnd =
          offset + FilmRebateConstants.jpegMarkerPrefixLength + segmentLength;
      if (fullSegmentEnd > jpegBytes.length) {
        break;
      }
      // Preserve APP1 (0xE1: EXIF/XMP) through APP15 (0xEF: ICC/IPTC/camera notes).
      if (markerCode >= FilmRebateConstants.jpegApp1Code &&
          markerCode <= FilmRebateConstants.jpegApp15Code) {
        metadataSegments.addAll(jpegBytes.sublist(offset, fullSegmentEnd));
      }
      offset = fullSegmentEnd;
    }
    return Uint8List.fromList(metadataSegments);
  }

  /// Injects preserved APP metadata segments right after the SOI marker of [targetJpeg].
  Uint8List _injectMetadataSegments(
    Uint8List targetJpeg,
    Uint8List metadataSegments,
  ) {
    if (metadataSegments.isEmpty ||
        targetJpeg.length < FilmRebateConstants.jpegSoiLength ||
        targetJpeg[0] != FilmRebateConstants.jpegMarkerPrefix ||
        targetJpeg[1] != FilmRebateConstants.jpegSoiCode) {
      return targetJpeg;
    }
    final combined = Uint8List(targetJpeg.length + metadataSegments.length);
    combined[0] = FilmRebateConstants.jpegMarkerPrefix;
    combined[1] = FilmRebateConstants.jpegSoiCode;
    combined.setRange(
      FilmRebateConstants.jpegSoiLength,
      FilmRebateConstants.jpegSoiLength + metadataSegments.length,
      metadataSegments,
    );
    combined.setRange(
      FilmRebateConstants.jpegSoiLength + metadataSegments.length,
      combined.length,
      targetJpeg,
      FilmRebateConstants.jpegSoiLength,
    );
    return combined;
  }

  /// Builds and lays out an amber monospace edge imprint paragraph.
  Paragraph _layoutImprintParagraph(
    String text,
    double fontSize,
    Color color,
  ) {
    final builder = ParagraphBuilder(
      ParagraphStyle(
        textAlign: TextAlign.left,
        textDirection: TextDirection.ltr,
        fontSize: fontSize,
        fontFamily: FilmRebateConstants.imprintFontFamily,
        fontWeight: FontWeight.w700,
      ),
    );
    builder.pushStyle(
      TextStyle(
        color: color,
        letterSpacing: FilmRebateConstants.imprintLetterSpacing,
      ),
    );
    builder.addText(text);
    final paragraph = builder.build();
    paragraph.layout(const ParagraphConstraints(width: double.infinity));
    return paragraph;
  }

  /// Embeds the `FILMIC-BORDER:` JPEG comment marker segment for metadata readers.
  Uint8List _injectCommentMarker(
    CapturedFrameRecord record,
    Uint8List jpegBytes,
  ) {
    final rollNum =
        record.rollNumber ?? _currentState.filmRollSession.rollNumber;
    final borderComment =
        '${FilmRebateConstants.borderCommentPrefix}${record.stockPreset.name}|ROLL #$rollNum|${record.dxFrameLabel}';
    final commentBytes = utf8.encode(borderComment);
    if (jpegBytes.length >= FilmRebateConstants.jpegSoiLength &&
        jpegBytes[0] == FilmRebateConstants.jpegMarkerPrefix &&
        jpegBytes[1] == FilmRebateConstants.jpegSoiCode) {
      final segLen = commentBytes.length +
          FilmRebateConstants.jpegSegmentLengthFieldSize;
      final out = Uint8List(
        jpegBytes.length +
            FilmRebateConstants.jpegComHeaderLength +
            segLen,
      );
      out[0] = FilmRebateConstants.jpegMarkerPrefix;
      out[1] = FilmRebateConstants.jpegSoiCode;
      out[2] = FilmRebateConstants.jpegMarkerPrefix;
      out[3] = FilmRebateConstants.jpegComCode;
      out[4] = (segLen >> FilmRebateConstants.byteShift8) &
          FilmRebateConstants.byteMask8;
      out[5] = segLen & FilmRebateConstants.byteMask8;
      out.setRange(
        FilmRebateConstants.jpegComPayloadOffset,
        FilmRebateConstants.jpegComPayloadOffset + commentBytes.length,
        commentBytes,
      );
      out.setRange(
        FilmRebateConstants.jpegComPayloadOffset + commentBytes.length,
        out.length,
        jpegBytes,
        FilmRebateConstants.jpegSoiLength,
      );
      return out;
    }
    return Uint8List.fromList(<int>[...jpegBytes, ...commentBytes]);
  }
}
