import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _kyotoCaption = 'Kyoto Rain & Neon';
const String _paddedKyotoCaption = '  Kyoto Rain & Neon  ';
const String _whitespaceOnlyCaption = '   ';
const String _videoCaption = 'Shibuya Crossing Take 3';
const String _kyotoTimestampInput = '2025-10-14 21:30:45 +09:00';
const String _expectedExifDateTime = '2025:10:14 21:30:45';
const String _expectedExifOffset = '+09:00';
const String _expectedDefaultDateCaption = '2025-10-14 · 1A';
const String _expectedRollCaption = 'ROLL #3 · 1A';
const int _expectedRollNumber = 3;
const int _unstampedRollNumber = 0;
const int _jstUtcOffsetMinutes = 540;
const int _expectedUtcYear = 2025;
const int _expectedUtcMonth = 10;
const int _expectedUtcDay = 14;
const int _expectedUtcHour = 12;
const int _expectedUtcMinute = 30;
const int _expectedUtcSecond = 45;
const String _kyotoGpsInput = '35.0116, 135.7681, 52m';
const double _kyotoLatDeg = 35.0116;
const double _kyotoLonDeg = 135.7681;
const double _kyotoAltM = 52.0;
const double _zurichLatDeg = 47.3769;
const double _zurichLonDeg = 8.5417;
const double _zurichAltM = 408.0;
const double _gpsCoordTolerance = 1e-3;
const double _gpsAltTolerance = 0.5;
const String _xmpCaptionAttrPrefix =
    'filmic:UserCaption="Kyoto Rain &amp; Neon"';
const String _xmpGpsAttrName = 'filmic:GpsIso6709=';
const String _importedJpegFileName = 'kyoto_export.jpg';
const String _invalidTimestampInput = '2025-02-30 99:00:00';
const String _invalidGpsInput = '999.0, -999.0';

File _rollFrameFile(
  StorageLocations locations,
  String frameId,
  String fileName,
) => File(<String>[frameId, fileName].fold(locations.rollDir, joinStoragePath));

String _decodeAsciiWindow(Uint8List bytes) =>
    latin1.decode(bytes, allowInvalid: true);

Future<CapturedFrameRecord> _captureBenchFrame(
  ProviderContainer container,
  CaptureMode mode,
) async {
  final controller = container.read(filmicStudioControllerProvider.notifier);
  controller.selectCaptureMode(mode);
  await controller.triggerShutterCapture();
  final state = container.read(filmicStudioControllerProvider);
  expect(state.captureStatus, isA<CaptureStatusSucceeded>());
  return state.selectedCapture!;
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('S52.2a Roll metadata & lossless disk EXIF/XMP re-stamping', () {
    test(
      'edits RAW+JPEG and WebP caption, civil timestamp, and GPS, losslessly re-stamps disk blobs, clears GPS, and round-trips cold-boot & JPEG import',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        const bridge = FilmicBridgeService();

        final initialRawFrame = await _captureBenchFrame(
          container,
          CaptureMode.singleRawDng,
        );
        final rawFrameId = initialRawFrame.id;

        expect(
          await controller.updateSelectedRollItemCaption(_paddedKyotoCaption),
          isTrue,
        );
        expect(
          await controller.updateSelectedRollItemCaptureTimestampInput(
            _kyotoTimestampInput,
          ),
          isTrue,
        );
        expect(
          await controller.updateSelectedRollItemLocationInput(_kyotoGpsInput),
          isTrue,
        );

        final expectedUtc = DateTime.utc(
          _expectedUtcYear,
          _expectedUtcMonth,
          _expectedUtcDay,
          _expectedUtcHour,
          _expectedUtcMinute,
          _expectedUtcSecond,
        );
        final edited = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(edited.id, rawFrameId);
        expect(edited.userCaption, _kyotoCaption);
        expect(edited.capturedAt, expectedUtc);
        expect(edited.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(edited.hasUnsavedEdits, isTrue);
        expect(edited.gps, isNotNull);
        expect(
          edited.gps!.latitudeDeg,
          closeTo(_kyotoLatDeg, _gpsCoordTolerance),
        );
        expect(
          edited.gps!.longitudeDeg,
          closeTo(_kyotoLonDeg, _gpsCoordTolerance),
        );
        expect(edited.gps!.altitudeM, closeTo(_kyotoAltM, _gpsAltTolerance));

        // Verify stored developed.jpg and negative.dng on disk carry stamped EXIF + XMP.
        final jpegFile = _rollFrameFile(
          locations,
          rawFrameId,
          StorageConstants.rollDevelopedFileName,
        );
        final dngFile = _rollFrameFile(
          locations,
          rawFrameId,
          StorageConstants.rollNegativeFileName,
        );
        final diskJpegBytes = jpegFile.readAsBytesSync();
        final diskDngBytes = dngFile.readAsBytesSync();
        expect(edited.developed.developedSizeBytes, diskJpegBytes.length);

        expect(bridge.extractPhotoUserCaption(diskJpegBytes), _kyotoCaption);
        expect(bridge.extractPhotoUserCaption(diskDngBytes), _kyotoCaption);
        final jpegAscii = _decodeAsciiWindow(diskJpegBytes);
        final dngAscii = _decodeAsciiWindow(diskDngBytes);
        expect(jpegAscii, contains(_xmpCaptionAttrPrefix));
        expect(jpegAscii, contains(_xmpGpsAttrName));
        expect(jpegAscii, contains(_expectedExifDateTime));
        expect(jpegAscii, contains(_expectedExifOffset));
        expect(dngAscii, contains(_xmpCaptionAttrPrefix));
        expect(dngAscii, contains(_xmpGpsAttrName));
        final parsedDngExif = FmcExifParser.parse(diskDngBytes);
        expect(parsedDngExif.capturedAtUtc, expectedUtc);
        expect(parsedDngExif.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(parsedDngExif.gps, isNotNull);
        expect(
          parsedDngExif.gps!.latitudeDeg,
          closeTo(_kyotoLatDeg, _gpsCoordTolerance),
        );
        expect(
          parsedDngExif.gps!.longitudeDeg,
          closeTo(_kyotoLonDeg, _gpsCoordTolerance),
        );

        final parsedJpegExif = FmcExifParser.parse(diskJpegBytes);
        expect(parsedJpegExif.capturedAtUtc, expectedUtc);
        expect(parsedJpegExif.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(parsedJpegExif.gps, isNotNull);
        expect(
          parsedJpegExif.gps!.latitudeDeg,
          closeTo(_kyotoLatDeg, _gpsCoordTolerance),
        );
        expect(
          parsedJpegExif.gps!.longitudeDeg,
          closeTo(_kyotoLonDeg, _gpsCoordTolerance),
        );
        expect(
          parsedJpegExif.gps!.altitudeM,
          closeTo(_kyotoAltM, _gpsAltTolerance),
        );
        expect(bridge.inspectDngMetadata(diskDngBytes).width, greaterThan(0));

        // Importing the re-stamped JPEG into a fresh studio restores userCaption, timestamp, and GPS.
        final importContainer = createTestContainer();
        final importController = importContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        expect(
          importController.importExternalPhotoBytes(
            bytes: diskJpegBytes,
            fileName: _importedJpegFileName,
          ),
          isTrue,
        );
        final importedRecord = importContainer
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(importedRecord.userCaption, _kyotoCaption);
        expect(importedRecord.capturedAt, expectedUtc);
        expect(importedRecord.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(importedRecord.gps, isNotNull);

        // Clearing GPS removes GPS from both developed.jpg EXIF/XMP and negative.dng XMP.
        expect(await controller.clearSelectedRollItemLocation(), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).selectedCapture!.gps,
          isNull,
        );
        final clearedJpegBytes = jpegFile.readAsBytesSync();
        final clearedDngBytes = dngFile.readAsBytesSync();
        expect(FmcExifParser.parse(clearedJpegBytes).gps, isNull);
        expect(
          _decodeAsciiWindow(clearedJpegBytes),
          isNot(contains(_xmpGpsAttrName)),
        );
        expect(
          _decodeAsciiWindow(clearedDngBytes),
          isNot(contains(_xmpGpsAttrName)),
        );
        expect(bridge.extractPhotoUserCaption(clearedJpegBytes), _kyotoCaption);

        // 1-tap Quick Undo restores cleared GPS both in state and on disk!
        await controller.undoLastQuickAction();
        expect(
          container.read(filmicStudioControllerProvider).selectedCapture!.gps,
          isNotNull,
        );
        expect(FmcExifParser.parse(jpegFile.readAsBytesSync()).gps, isNotNull);
        expect(
          _decodeAsciiWindow(dngFile.readAsBytesSync()),
          contains(_xmpGpsAttrName),
        );

        // Also capture and re-stamp a WebP frame!
        controller.setPhotoFileFormat(PhotoFileFormat.webp);
        final webpFrame = await _captureBenchFrame(
          container,
          CaptureMode.singleFilmJpeg,
        );
        expect(webpFrame.photoFormat, PhotoFileFormat.webp);
        expect(
          await controller.updateSelectedRollItemCaption(_kyotoCaption),
          isTrue,
        );
        expect(
          await controller.updateSelectedRollItemCaptureTimestampInput(
            _kyotoTimestampInput,
          ),
          isTrue,
        );
        expect(
          await controller.updateSelectedRollItemLocationInput(_kyotoGpsInput),
          isTrue,
        );
        final webpFile = _rollFrameFile(
          locations,
          webpFrame.id,
          StorageConstants.rollDevelopedWebpFileName,
        );
        final diskWebpBytes = webpFile.readAsBytesSync();
        expect(bridge.extractPhotoUserCaption(diskWebpBytes), _kyotoCaption);
        final webpExif = FmcExifParser.parse(diskWebpBytes);
        expect(webpExif.capturedAtUtc, isNotNull);
        expect(webpExif.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(
          webpExif.capturedAtUtc!.millisecondsSinceEpoch,
          expectedUtc.millisecondsSinceEpoch,
        );
        expect(_decodeAsciiWindow(diskWebpBytes), contains(_xmpGpsAttrName));

        // Verify cold-boot CaptureRollStore.load() restores 1:1 across both RAW+JPEG and WebP.
        final reloadedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final restored = await reloadedStore.load();
        expect(restored.damaged, isEmpty);
        expect(restored.frames, hasLength(2));
        for (final frame in restored.frames) {
          expect(frame.userCaption, _kyotoCaption);
          expect(frame.capturedAt, expectedUtc);
          expect(frame.utcOffsetMinutes, _jstUtcOffsetMinutes);
          expect(frame.gps, isNotNull);
          expect(
            frame.gps!.latitudeDeg,
            closeTo(_kyotoLatDeg, _gpsCoordTolerance),
          );
          expect(
            frame.gps!.longitudeDeg,
            closeTo(_kyotoLonDeg, _gpsCoordTolerance),
          );
          expect(frame.gps!.altitudeM, closeTo(_kyotoAltM, _gpsAltTolerance));
        }
      },
    );

    test(
      'PhotoFrameConfig.buildSpecForCapture uses userCaption when set and reverts to ROLL/DATE fallback when cleared',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);

        await _captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await controller.updateSelectedRollItemCaptureTimestampInput(
          _kyotoTimestampInput,
        );
        await controller.updateSelectedRollItemCaption(_kyotoCaption);

        const frameConfig = PhotoFrameConfig(
          preset: PhotoFramePreset.galleryWhite,
        );
        final withCaption = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        final captionedSpec = frameConfig.buildSpecForCapture(
          withCaption,
          defaultRollNumber: _unstampedRollNumber,
        );
        expect(captionedSpec.captionLabel, _kyotoCaption);
        final captionedPreviewBmp = controller
            .resolveDarkroomDisplayPreviewBytes(withCaption);
        expect(captionedPreviewBmp, isNotEmpty);

        // Clearing caption reverts to YYYY-MM-DD · 1A (when rollNumber == 0) and ROLL #N · 1A (when roll > 0).
        expect(
          await controller.updateSelectedRollItemCaption(
            _whitespaceOnlyCaption,
          ),
          isTrue,
        );
        final cleared = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(cleared.userCaption, isNull);
        final dateFallbackSpec = frameConfig.buildSpecForCapture(
          cleared,
          defaultRollNumber: _unstampedRollNumber,
        );
        expect(dateFallbackSpec.captionLabel, _expectedDefaultDateCaption);
        final rollFallbackSpec = frameConfig.buildSpecForCapture(
          cleared,
          defaultRollNumber: _expectedRollNumber,
        );
        expect(rollFallbackSpec.captionLabel, _expectedRollCaption);
        final clearedPreviewBmp = controller.resolveDarkroomDisplayPreviewBytes(
          cleared,
        );
        expect(clearedPreviewBmp, isNot(equals(captionedPreviewBmp)));
      },
    );

    test(
      'invalid timestamp/GPS inputs and denied/unavailable device GPS fail cleanly without mutating state',
      () async {
        final gpsService = DeterministicGpsLocationService(
          initial: const GpsLocationSnapshot.denied(),
        );
        final container = createTestContainer(
          extraOverrides: <Override>[gpsLocationOverride(gpsService)],
        );
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await _captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        final before = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(
          await controller.updateSelectedRollItemCaptureTimestampInput(
            _invalidTimestampInput,
          ),
          isFalse,
        );
        expect(
          await controller.updateSelectedRollItemLocationInput(
            _invalidGpsInput,
          ),
          isFalse,
        );
        expect(await controller.applyCurrentDeviceGpsToSelectedItem(), isFalse);
        expect(
          container.read(filmicStudioControllerProvider).selectedCapture!.gps,
          isNull,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .capturedAt,
          before.capturedAt,
        );

        const lockedCoords = GpsCoordinates(
          latitudeDeg: _zurichLatDeg,
          longitudeDeg: _zurichLonDeg,
          altitudeM: _zurichAltM,
        );
        gpsService.emitSnapshot(const GpsLocationSnapshot.locked(lockedCoords));
        expect(await controller.applyCurrentDeviceGpsToSelectedItem(), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).selectedCapture!.gps,
          lockedCoords,
        );
      },
    );
  });

  group('S52.2a Quick Film-Sim & Push/Pull edits across Photo & Video + Undo', () {
    test(
      'applyQuickFilmStockToSelectedItem and applyQuickPushPullToSelectedItem update photo & video without mutating camera activeStockId, and undoLastQuickAction restores look & metadata',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        const bridge = FilmicBridgeService();

        controller.selectFilmStock(FilmStockId.chrome64);
        final capturedPhoto = await _captureBenchFrame(
          container,
          CaptureMode.singleRawDng,
        );
        await controller.updateSelectedRollItemCaption(_kyotoCaption);
        await controller.updateSelectedRollItemLocationInput(_kyotoGpsInput);
        final baselinePhoto = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;

        await controller.applyQuickFilmStockToSelectedItem(
          FilmStockId.tungsten800T,
        );
        final afterStockState = container.read(filmicStudioControllerProvider);
        expect(afterStockState.activeStockId, FilmStockId.chrome64);
        expect(afterStockState.activePushPullStop, FilmPushPullStop.boxSpeed);
        expect(
          afterStockState.selectedCapture!.stockPreset.id,
          FilmStockId.tungsten800T,
        );
        expect(afterStockState.selectedCapture!.userCaption, _kyotoCaption);
        expect(afterStockState.selectedCapture!.hasUnsavedEdits, isTrue);

        await controller.applyQuickPushPullToSelectedItem(
          FilmPushPullStop.push1,
        );
        final afterPushState = container.read(filmicStudioControllerProvider);
        expect(afterPushState.activeStockId, FilmStockId.chrome64);
        expect(afterPushState.activePushPullStop, FilmPushPullStop.boxSpeed);
        expect(
          afterPushState.selectedCapture!.pushPullStop,
          FilmPushPullStop.push1,
        );
        expect(
          afterPushState.selectedCapture!.recipeSnapshot.contrast,
          greaterThan(afterStockState.selectedCapture!.recipeSnapshot.contrast),
        );
        // Disk JPEG & DNG still retain caption + GPS after re-development!
        final redevelopedJpeg = _rollFrameFile(
          locations,
          capturedPhoto.id,
          StorageConstants.rollDevelopedFileName,
        ).readAsBytesSync();
        expect(bridge.extractPhotoUserCaption(redevelopedJpeg), _kyotoCaption);
        expect(FmcExifParser.parse(redevelopedJpeg).gps, isNotNull);

        // Undo Push +1 -> back to Normal on Cinestill 800T; Undo Stock -> back to Kodachrome 64!
        await controller.undoLastQuickAction();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .pushPullStop,
          FilmPushPullStop.boxSpeed,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .stockPreset
              .id,
          FilmStockId.tungsten800T,
        );
        await controller.undoLastQuickAction();
        final restoredPhoto = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(restoredPhoto.stockPreset.id, FilmStockId.chrome64);
        expect(restoredPhoto.userCaption, baselinePhoto.userCaption);
        expect(restoredPhoto.gps, baselinePhoto.gps);

        // Now record a VideoRollItem on Calibration Bench and edit metadata + quick stock/push-pull.
        controller.setCaptureMode(CaptureMode.video);
        await controller.startVideoCapture();
        await controller.stopVideoCapture();
        final recordedClip = container
            .read(filmicStudioControllerProvider)
            .selectedVideoClip!;
        expect(recordedClip.stockId, FilmStockId.chrome64);

        expect(
          await controller.updateSelectedRollItemCaption(_videoCaption),
          isTrue,
        );
        expect(
          await controller.updateSelectedRollItemCaptureTimestampInput(
            _kyotoTimestampInput,
          ),
          isTrue,
        );
        expect(
          await controller.updateSelectedRollItemLocationInput(_kyotoGpsInput),
          isTrue,
        );
        await controller.applyQuickFilmStockToSelectedItem(
          FilmStockId.fadedNewsprint,
        );
        await controller.applyQuickPushPullToSelectedItem(
          FilmPushPullStop.pull1,
        );

        final editedVideoState = container.read(filmicStudioControllerProvider);
        expect(editedVideoState.activeStockId, FilmStockId.chrome64);
        final editedClip = editedVideoState.selectedVideoClip!;
        expect(editedClip.userCaption, _videoCaption);
        expect(editedClip.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(editedClip.gps, isNotNull);
        expect(editedClip.stockId, FilmStockId.fadedNewsprint);
        expect(editedClip.pushPullStop, FilmPushPullStop.pull1);
        expect(editedClip.hasUnsavedEdits, isTrue);

        // Verify cold-boot video_roll_index.json persists caption, UTC offset, GPS, stock, and push/pull.
        final reloadedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final restoredVideoRoll = await reloadedStore.load();
        expect(restoredVideoRoll.videoClips, hasLength(1));
        final reloadedClip = restoredVideoRoll.videoClips.single;
        expect(reloadedClip.userCaption, _videoCaption);
        expect(reloadedClip.utcOffsetMinutes, _jstUtcOffsetMinutes);
        expect(reloadedClip.gps, isNotNull);
        expect(reloadedClip.stockId, FilmStockId.fadedNewsprint);
        expect(reloadedClip.pushPullStop, FilmPushPullStop.pull1);

        // Undo Pull -1 and Undo Faded Newsprint on VideoRollItem!
        await controller.undoLastQuickAction();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .pushPullStop,
          FilmPushPullStop.boxSpeed,
        );
        await controller.undoLastQuickAction();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .stockId,
          FilmStockId.chrome64,
        );
      },
    );
  });
}
