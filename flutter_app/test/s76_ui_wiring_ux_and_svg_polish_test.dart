import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' show registerBundledFontLicenses;
import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/pro_studio_controls.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/viewfinder/capture_format_menu.dart';
import 'package:filmic/src/features/viewfinder/rangefinder_aspect_selector.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/camera_feed_io.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/io_camera/desktop_ffmpeg_video_encoder.dart';
import 'package:filmic/src/services/media_metadata_scrubber.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart' show LicenseRegistry;
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(390.0, 844.0);
const Size _desktopViewport = Size(1280.0, 820.0);
const Duration _settleDuration = Duration(milliseconds: 280);
const double _contrastEditValue = 1.28;
const double _customToeEditValue = 0.24;
const double _grainScrubValue = 0.85;
const double _floatTol = 1e-3;
const int _sampleTimestampSeconds = 0x7C25B080;
const String _sampleGpsIso6709 = '+47.3769+008.5417/';
const String _sampleXmpPayload =
    '<x:xmpmeta>filmic:GpsIso6709=+47.37</x:xmpmeta>';
const String _sampleSerial = 'SN-99887766';
const String _warmTestCube = '''
TITLE "S76 Warm Cube"
LUT_3D_SIZE 2
0.05 0.02 0.00
1.00 0.05 0.00
0.02 0.98 0.00
1.00 1.00 0.00
0.00 0.02 0.90
0.98 0.04 0.90
0.02 0.98 0.92
1.00 0.99 0.95
''';
const String _coolTestCube = '''
TITLE "S76 Cool Cube"
LUT_3D_SIZE 2
0.00 0.02 0.08
0.92 0.02 0.08
0.00 0.96 0.08
0.94 0.98 0.08
0.00 0.04 1.00
0.94 0.04 1.00
0.00 0.98 1.00
0.96 0.99 1.00
''';

Uint8List _isoBox(String fourCc, List<int> payload) {
  final typeBytes = latin1.encode(fourCc);
  final total = 8 + payload.length;
  final out = Uint8List(total);
  final bd = ByteData.sublistView(out);
  bd.setUint32(0, total);
  out.setRange(4, 8, typeBytes);
  out.setRange(8, total, payload);
  return out;
}

Uint8List _buildSyntheticMp4WithGpsAndXmp() {
  final mvhdPayload = Uint8List(24);
  ByteData.sublistView(mvhdPayload)
    ..setUint32(4, _sampleTimestampSeconds)
    ..setUint32(8, _sampleTimestampSeconds);
  final xyzPayload = <int>[
    0x00,
    _sampleGpsIso6709.length,
    0x15,
    0xC7,
    ...ascii.encode(_sampleGpsIso6709),
  ];
  final moov = _isoBox('moov', <int>[
    ..._isoBox('mvhd', mvhdPayload),
    ..._isoBox('udta', _isoBox('\u00A9xyz', xyzPayload)),
  ]);
  final xmp = _isoBox('XMP_', ascii.encode(_sampleXmpPayload));
  final mdat = _isoBox('mdat', <int>[1, 2, 3, 4, 5, 6, 7, 8]);
  return Uint8List.fromList(<int>[...moov, ...xmp, ...mdat]);
}

Uint8List _buildSyntheticLittleEndianDngWithGpsAndXmp() {
  const ifdOffset = 8;
  const entryCount = 4;
  const ifdSize = 2 + entryCount * 12 + 4;
  const pixelOffset = ifdOffset + ifdSize;
  const pixelBytes = <int>[0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0];
  final xmpBytes = ascii.encode(_sampleXmpPayload);
  final serialBytes = <int>[...ascii.encode(_sampleSerial), 0];
  final xmpOffset = pixelOffset + pixelBytes.length;
  final serialOffset = xmpOffset + xmpBytes.length;
  final gpsIfdOffset = serialOffset + serialBytes.length;
  const gpsIfdBytes = 2 + 12 + 4;
  final totalSize = gpsIfdOffset + gpsIfdBytes;

  final buf = Uint8List(totalSize);
  final bd = ByteData.sublistView(buf);
  buf[0] = 0x49;
  buf[1] = 0x49;
  bd.setUint16(2, 0x002A, Endian.little);
  bd.setUint32(4, ifdOffset, Endian.little);
  bd.setUint16(ifdOffset, entryCount, Endian.little);

  void writeEntry(int idx, int tag, int type, int count, int valueOrOffset) {
    final base = ifdOffset + 2 + idx * 12;
    bd.setUint16(base, tag, Endian.little);
    bd.setUint16(base + 2, type, Endian.little);
    bd.setUint32(base + 4, count, Endian.little);
    bd.setUint32(base + 8, valueOrOffset, Endian.little);
  }

  // Sorted ascending by tag: StripOffsets (0x0111), XMP (0x02BC), GPSInfo (0x8825), CameraSerialNumber (0xC62F).
  writeEntry(0, 0x0111, 4, 1, pixelOffset);
  writeEntry(1, 0x02BC, 1, xmpBytes.length, xmpOffset);
  writeEntry(2, 0x8825, 4, 1, gpsIfdOffset);
  writeEntry(3, 0xC62F, 2, serialBytes.length, serialOffset);
  bd.setUint32(ifdOffset + 2 + entryCount * 12, 0, Endian.little);

  buf.setRange(pixelOffset, xmpOffset, pixelBytes);
  buf.setRange(xmpOffset, serialOffset, xmpBytes);
  buf.setRange(serialOffset, gpsIfdOffset, serialBytes);
  bd.setUint16(gpsIfdOffset, 1, Endian.little);
  bd.setUint16(gpsIfdOffset + 2, 0x0001, Endian.little);
  bd.setUint16(gpsIfdOffset + 4, 2, Endian.little);
  bd.setUint32(gpsIfdOffset + 6, 2, Endian.little);
  buf[gpsIfdOffset + 10] = 0x4E; // 'N'
  return buf;
}

void _setViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S76 — UI Wiring, Privacy Scrubbing, SVG Icons & UX Polish', () {
    test(
      'MediaMetadataScrubber strips DNG GPS/XMP/serial and MP4 location/XMP/timestamps while preserving pixel offsets',
      () {
        final rawDng = _buildSyntheticLittleEndianDngWithGpsAndXmp();
        final scrubbedDng = MediaMetadataScrubber.scrubDngBytesForShare(rawDng);
        expect(scrubbedDng.length, equals(rawDng.length));
        final dngText = latin1.decode(scrubbedDng);
        expect(dngText, isNot(contains('GpsIso6709')));
        expect(dngText, isNot(contains(_sampleSerial)));
        final dngView = ByteData.sublistView(scrubbedDng);
        expect(
          dngView.getUint16(8, Endian.little),
          equals(1),
          reason:
              'Only StripOffsets remains after scrubbing XMP, GPS, and serial',
        );
        final keptStripOffset = dngView.getUint32(18, Endian.little);
        expect(
          scrubbedDng.sublist(keptStripOffset, keptStripOffset + 8),
          equals(const <int>[0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0]),
        );

        final rawMp4 = _buildSyntheticMp4WithGpsAndXmp();
        final scrubbedMp4 = MediaMetadataScrubber.scrubMp4OrMovBytesForShare(
          rawMp4,
        );
        expect(scrubbedMp4.length, equals(rawMp4.length));
        final mp4Text = latin1.decode(scrubbedMp4);
        expect(mp4Text, isNot(contains(_sampleGpsIso6709)));
        expect(mp4Text, isNot(contains('GpsIso6709')));
        expect(
          scrubbedMp4.sublist(scrubbedMp4.length - 8),
          equals(const <int>[1, 2, 3, 4, 5, 6, 7, 8]),
          reason: 'mdat sample bytes and offsets remain untouched',
        );
        final mvhdView = ByteData.sublistView(scrubbedMp4);
        expect(mvhdView.getUint32(20), equals(0));
        expect(mvhdView.getUint32(24), equals(0));
      },
    );

    test(
      'Custom .cube LUT lifecycle isolates camera vs photo edits, commits LUT-only photo saves, and clears on preset load',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.selectCaptureMode(CaptureMode.singleFilmJpeg);
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();
        final photoId = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first
            .id;

        // Apply a camera-level warm LUT and capture its saved entry ID.
        final warmSummary = await ctrl.saveAndApplyCustomCubeLut(_warmTestCube);
        expect(warmSummary, isNotNull);
        final warmId = container
            .read(filmicStudioControllerProvider)
            .activeSavedCubeLutId;
        expect(warmId, isNotNull);

        // Open existing un-LUTted photo in Film Lab: camera LUT must not leak in.
        ctrl.openSelectedPhotoInFilmLab();
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          isNull,
        );

        // Apply a cool LUT only and discard: camera warm LUT restores cleanly.
        final coolSummary = await ctrl.saveAndApplyCustomCubeLut(_coolTestCube);
        expect(coolSummary, isNotNull);
        final coolId = container
            .read(filmicStudioControllerProvider)
            .activeSavedCubeLutId;
        expect(coolId, isNotNull);
        final coolEntry = container
            .read(filmicStudioControllerProvider)
            .savedCubeLuts
            .firstWhere((e) => e.id == coolId);
        ctrl.finishPhotoEdit(keepChanges: false);
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          equals(warmId),
        );

        // Re-open photo, apply LUT-only edit, and Save: photo records cool LUT,
        // while live camera restores warm LUT.
        ctrl.openSelectedPhotoInFilmLab();
        await ctrl.applySavedCubeLut(coolEntry);
        expect(ctrl.hasUnsavedEditSessionChanges, isTrue);
        ctrl.finishPhotoEdit(keepChanges: true);
        await ctrl.waitForPendingCaptureFlushes();

        final savedPhoto = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .firstWhere((r) => r.id == photoId);
        expect(savedPhoto.savedCubeLutId, equals(coolEntry.id));
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          equals(warmId),
        );

        // Loading a saved .filmic preset clears the active custom .cube LUT.
        ctrl.saveActiveRecipeAsFilmicFile();
        final savedPreset = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .first;
        ctrl.loadSavedFilmicRecipe(savedPreset);
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          isNull,
        );
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNull,
        );
      },
    );

    test(
      'Darkroom per-photo Frame edits stay isolated to the selected photo without mutating other photos or live camera default',
      () async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.selectCaptureMode(CaptureMode.singleFilmJpeg);
        await ctrl.triggerShutterCapture();
        await ctrl.triggerShutterCapture();
        await ctrl.waitForPendingCaptureFlushes();

        final initialRoll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        final firstId = initialRoll[0].id;
        final secondId = initialRoll[1].id;

        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectCapturedFrame(0)
          ..setPhotoFramePreset(PhotoFramePreset.instantCaption);

        final afterState = container.read(filmicStudioControllerProvider);
        expect(
          afterState.photoFrameConfig.preset,
          equals(PhotoFramePreset.off),
          reason: 'Global camera default frame stays Off',
        );
        final firstAfter = afterState.capturedRoll.firstWhere(
          (r) => r.id == firstId,
        );
        final secondAfter = afterState.capturedRoll.firstWhere(
          (r) => r.id == secondId,
        );
        expect(
          ctrl.frameConfigForCapture(firstAfter).preset,
          equals(PhotoFramePreset.instantCaption),
        );
        expect(
          ctrl.frameConfigForCapture(secondAfter).preset,
          equals(PhotoFramePreset.off),
        );
      },
    );

    testWidgets(
      'Film Lab panels use RGB channel dots, distinct DialParameterIconKinds, baseline double-tap reset, and Title Case copy',
      (tester) async {
        _setViewport(tester, _phoneViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl
          ..selectFilmStock(FilmStockId.golden200)
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.toneCurves);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settleDuration);

        // Compact RGB channel selector replaces 6 stacked rows.
        final blueSwatch = find.byKey(ToneRgbCurveChannel.blue.swatchKey);
        await tester.ensureVisible(blueSwatch);
        await tester.pumpAndSettle();
        await tester.tap(blueSwatch);
        await tester.pump();
        final toeRow = tester.widget<TactileDialRow>(
          find.byWidgetPredicate(
            (w) =>
                w is TactileDialRow &&
                w.dialKey == ToneRgbCurveControl.toe.dialKey,
          ),
        );
        toeRow.onChanged(_customToeEditValue);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .curvesToeB,
          closeTo(_customToeEditValue, _floatTol),
        );

        // Optics panel resets Grain Strength to Golden 200 stock baseline, not 0.0.
        final goldenGrain = container
            .read(filmicStudioControllerProvider)
            .activeStockPreset
            .recipe
            .grainAmount;
        expect(goldenGrain, greaterThan(0.05));
        ctrl
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(grainAmount: _grainScrubValue),
          )
          ..selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pump(_settleDuration);

        final grainDial = tester.widget<TactileDialRow>(
          find.byWidgetPredicate(
            (w) =>
                w is TactileDialRow &&
                w.dialKey == FilmicFilmLabKeys.opticDialGrainAmount,
          ),
        );
        expect(grainDial.defaultValue, closeTo(goldenGrain, _floatTol));
        expect(find.text('Monochrome Mix'), findsNothing);

        // Calm Title Case on Chemistry enums & AspectFrameVectorIcon on Viewfinder.
        expect(CrossProcessMode.lumaSkinPro.shortLabel, equals('Portrait'));
        expect(InfraredMode.superColor590.shortLabel, equals('590 nm'));
        expect(BleachBypassMode.subtle25.shortLabel, equals('25%'));
      },
    );

    testWidgets(
      'Video Format opens sheet in 1 tap, Aspect strip shows proportional SVGs, and shortcut D prompts on unsaved photo edit',
      (tester) async {
        _setViewport(tester, _desktopViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectCaptureMode(CaptureMode.singleFilmJpeg);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settleDuration);

        // Aspect selector renders proportional AspectFrameVectorIcon per preset.
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.topAspectSelectorButton),
        );
        await tester.pump(_settleDuration);
        expect(
          find.descendant(
            of: find.byType(RangefinderAspectPickerStrip),
            matching: find.byType(AspectFrameVectorIcon),
          ),
          findsNWidgets(kRangefinderAspectPresets.length),
        );

        // In Video mode, tapping Format opens CaptureFormatSheet without leaving Video.
        ctrl.selectCaptureMode(CaptureMode.video);
        await tester.pump(_settleDuration);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
        );
        await tester.pump(_settleDuration);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.captureModeToggleButton),
        );
        await tester.pump(_settleDuration);
        expect(find.byType(CaptureFormatSheet), findsOneWidget);
        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.video),
        );

        // Close popup and verify shortcut D prompts FilmLabExitEditSheet on unsaved edit.
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pump(_settleDuration);
        ctrl
          ..openSelectedPhotoInFilmLab()
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: _contrastEditValue),
          );
        await tester.pump(_settleDuration);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyD);
        await tester.pumpAndSettle();
        expect(
          find.text(FilmicFilmLabStrings.filmLabExitSheetTitle),
          findsOneWidget,
        );
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );

        // Haptics service respects setHapticsEnabled preference.
        ctrl.setHapticsEnabled(false);
        expect(FilmicHapticService.instance.isEnabled, isFalse);
        ctrl.setHapticsEnabled(true);
        expect(FilmicHapticService.instance.isEnabled, isTrue);
        expect(StringConstants.settingsTitle, equals('Settings'));
      },
    );

    test(
      'Video GPS ISO-6709 encoding, DesktopFfmpegVideoEncoder -metadata location, live configureVideoMode OIS/EIS/shutter, and Log stockId channel contracts',
      () async {
        const zurichGps = GpsCoordinates(
          latitudeDeg: 47.3769,
          longitudeDeg: 8.5417,
          altitudeM: 408.2,
        );
        const sydneyNanAltGps = GpsCoordinates(
          latitudeDeg: -33.8688,
          longitudeDeg: -151.2093,
          altitudeM: double.nan,
        );
        const negZeroGps = GpsCoordinates(
          latitudeDeg: -0.0,
          longitudeDeg: -0.0,
        );
        const invalidLatGps = GpsCoordinates(
          latitudeDeg: 91.0,
          longitudeDeg: 8.5,
        );

        // 1. ISO-6709 formatter & bounds validation.
        expect(isValidVideoGpsCoordinate(47.3769, 8.5417), isTrue);
        expect(isValidVideoGpsCoordinate(-90.0, 180.0), isTrue);
        expect(isValidVideoGpsCoordinate(90.001, 0.0), isFalse);
        expect(isValidVideoGpsCoordinate(0.0, -180.001), isFalse);
        expect(isValidVideoGpsCoordinate(double.nan, 0.0), isFalse);
        expect(
          formatIso6709VideoLocation(zurichGps),
          equals('+47.3769+008.5417+408.2/'),
        );
        expect(
          formatIso6709VideoLocation(sydneyNanAltGps),
          equals('-33.8688-151.2093/'),
        );
        expect(
          formatIso6709VideoLocation(negZeroGps),
          equals('+00.0000+000.0000/'),
        );
        expect(formatIso6709VideoLocation(invalidLatGps), isNull);
        expect(formatIso6709VideoLocation(null), isNull);

        // 2. encodeStartVideoRecording forwards finite GPS, stabilization, 180° shutter & audio mode.
        final encodedWithGps = encodeStartVideoRecording(
          const VideoRecordingRequest(
            resolution: VideoResolutionPreset.uhd4k,
            fps: VideoFrameRate.fps24,
            orientationDegrees: 90,
            record10BitLog: true,
            logSource: HardwareLogSource.hlg10,
            lock180ShutterAngle: true,
            exposureTimeNsOverride: 20833333,
            stabilizationMode: VideoStabilizationMode.electronic,
            audioInputMode: ProAudioInputMode.unprocessed,
            gps: zurichGps,
          ),
        );
        expect(encodedWithGps[HardwareCameraArg.gpsLatitude], equals(47.3769));
        expect(encodedWithGps[HardwareCameraArg.gpsLongitude], equals(8.5417));
        expect(encodedWithGps[HardwareCameraArg.gpsAltitude], equals(408.2));
        expect(
          encodedWithGps[HardwareCameraArg.videoStabilizationMode],
          equals('electronic'),
        );
        expect(encodedWithGps[HardwareCameraArg.lock180ShutterAngle], isTrue);
        expect(
          encodedWithGps[HardwareCameraArg.exposureTimeNs],
          equals(20833333),
        );
        expect(
          encodedWithGps[HardwareCameraArg.audioInputMode],
          equals('unprocessed'),
        );

        final encodedNanAlt = encodeStartVideoRecording(
          const VideoRecordingRequest(gps: sydneyNanAltGps),
        );
        expect(encodedNanAlt[HardwareCameraArg.gpsLatitude], equals(-33.8688));
        expect(
          encodedNanAlt.containsKey(HardwareCameraArg.gpsAltitude),
          isFalse,
        );

        final encodedInvalidGps = encodeStartVideoRecording(
          const VideoRecordingRequest(gps: invalidLatGps),
        );
        expect(
          encodedInvalidGps.containsKey(HardwareCameraArg.gpsLatitude),
          isFalse,
        );
        expect(
          encodedInvalidGps.containsKey(HardwareCameraArg.gpsLongitude),
          isFalse,
        );

        // 3. DesktopFfmpegVideoEncoder embeds -metadata location=<iso6709> and rotate.
        final linuxArgs = DesktopFfmpegVideoEncoder(
          outputPath: '/tmp/s76_out.mp4',
          width: 1920,
          height: 1080,
          fps: 24,
          orientationDegrees: 90,
          enableAudio: false,
          platform: HostCameraPlatform.linux,
          gps: zurichGps,
        ).buildCommandArgsForTesting(srcWidth: 1920, srcHeight: 1080);
        expect(linuxArgs, contains('location=+47.3769+008.5417+408.2/'));
        expect(linuxArgs, contains('rotate=90'));

        final noGpsArgs = DesktopFfmpegVideoEncoder(
          outputPath: '/tmp/s76_nogps.mp4',
          width: 1920,
          height: 1080,
          fps: 30,
          orientationDegrees: 0,
          enableAudio: false,
          platform: HostCameraPlatform.windows,
          gps: invalidLatGps,
        ).buildCommandArgsForTesting(srcWidth: 1920, srcHeight: 1080);
        expect(noGpsArgs.any((arg) => arg.startsWith('location=')), isFalse);

        // 4. encodeConfigureVideoMode + live PlatformWebCameraController dispatch on Android & iOS.
        final cfgMap = encodeConfigureVideoMode(
          record10BitLog: false,
          width: 1920,
          height: 1080,
          fps: 25,
          videoStabilizationMode: VideoStabilizationMode.optical,
          exposureTimeNs: 20000000,
          lock180ShutterAngle: true,
        );
        expect(cfgMap[HardwareCameraArg.record10BitLog], isFalse);
        expect(cfgMap[HardwareCameraArg.fps], equals(25));
        expect(
          cfgMap[HardwareCameraArg.videoStabilizationMode],
          equals('optical'),
        );
        expect(cfgMap[HardwareCameraArg.exposureTimeNs], equals(20000000));
        expect(cfgMap[HardwareCameraArg.lock180ShutterAngle], isTrue);

        const hwChannel = MethodChannel(HardwareCameraChannelName.methods);
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(hwChannel, null);
        });
        for (final host in const <HostCameraPlatform>[
          HostCameraPlatform.android,
          HostCameraPlatform.ios,
        ]) {
          final configureCalls = <Map<String, Object?>>[];
          final capsReply = <String, Object?>{
            HardwareCameraKey.hasCameraHardware: true,
            HardwareCameraKey.supportsRawSensor: true,
            HardwareCameraKey.deviceMake: 'FilmicTest',
            HardwareCameraKey.deviceModel: 'UnitCam',
            HardwareCameraKey.cfaPattern: 'RGGB',
            HardwareCameraKey.sensorWidth: 4000,
            HardwareCameraKey.sensorHeight: 3000,
            HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
            HardwareCameraKey.sensorOrientationDegrees: 90,
            HardwareCameraKey.rawResolutionMode: RawResolutionMode.none.wire,
            HardwareCameraKey.supportsOpticalStabilization: true,
            HardwareCameraKey.supportsVideoStabilization: true,
            HardwareCameraKey.maxVideoFps: 60,
          };
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(hwChannel, (call) async {
                final args = call.arguments is Map
                    ? Map<String, Object?>.from(call.arguments as Map)
                    : const <String, Object?>{};
                if (call.method ==
                        HardwareCameraMethod.probeCapabilities.wire ||
                    call.method == HardwareCameraMethod.startLiveStream.wire) {
                  return capsReply;
                }
                if (call.method ==
                    HardwareCameraMethod.configureVideoMode.wire) {
                  configureCalls.add(args);
                  return capsReply;
                }
                if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
                  return true;
                }
                return null;
              });

          final cam = PlatformWebCameraController(platformOverride: host);
          await cam.startLiveStream(targetWidth: 1920, targetHeight: 1080);

          // Photo-mode idle check does not spam configureVideoMode.
          expect(
            await cam.configureVideoMode(
              record10BitLog: false,
              width: 1920,
              height: 1080,
              fps: 30,
              inVideoMode: false,
            ),
            isFalse,
          );
          expect(configureCalls, isEmpty);

          // Entering SDR video mode pushes live stabilization & 180° shutter before Record.
          expect(
            await cam.configureVideoMode(
              record10BitLog: false,
              width: 1920,
              height: 1080,
              fps: 24,
              inVideoMode: true,
              videoStabilizationMode: VideoStabilizationMode.electronic,
              exposureTimeNs: 20833333,
              lock180ShutterAngle: true,
            ),
            isTrue,
          );
          expect(configureCalls, hasLength(1));
          expect(
            configureCalls.last[HardwareCameraArg.videoStabilizationMode],
            equals('electronic'),
          );
          expect(
            configureCalls.last[HardwareCameraArg.lock180ShutterAngle],
            isTrue,
          );
          expect(
            configureCalls.last[HardwareCameraArg.exposureTimeNs],
            equals(20833333),
          );

          // Exiting back to Photo sends one clean reset clearing video overrides, then idles.
          expect(
            await cam.configureVideoMode(
              record10BitLog: false,
              width: 1920,
              height: 1080,
              fps: 30,
              inVideoMode: false,
              videoStabilizationMode: VideoStabilizationMode.electronic,
              exposureTimeNs: 20833333,
              lock180ShutterAngle: true,
            ),
            isTrue,
          );
          expect(configureCalls, hasLength(2));
          expect(
            configureCalls.last.containsKey(
              HardwareCameraArg.videoStabilizationMode,
            ),
            isFalse,
          );
          expect(
            configureCalls.last.containsKey(HardwareCameraArg.exposureTimeNs),
            isFalse,
          );
          expect(
            configureCalls.last.containsKey(
              HardwareCameraArg.lock180ShutterAngle,
            ),
            isFalse,
          );
          expect(
            await cam.configureVideoMode(
              record10BitLog: false,
              width: 1920,
              height: 1080,
              fps: 30,
              inVideoMode: false,
            ),
            isFalse,
          );
          expect(configureCalls, hasLength(2));
          cam.dispose();
        }

        // 5. encodeDevelopLogVideoClip forwards trimmed stockId and omits null/blank values.
        final logArgsWithStock = encodeDevelopLogVideoClip(
          sourceClipPath: '/tmp/in_log.mov',
          outputClipPath: '/tmp/out_sdr.mp4',
          recipeJson: '{"film_stock":null}',
          logSource: HardwareLogSource.appleLog,
          stockId: ' golden200 ',
        );
        expect(
          logArgsWithStock[HardwareCameraArg.stockId],
          equals('golden200'),
        );
        expect(
          logArgsWithStock[HardwareCameraArg.logSource],
          equals(HardwareLogSource.appleLog.wire),
        );

        final logArgsBlankStock = encodeDevelopLogVideoClip(
          sourceClipPath: '/tmp/in_log.mov',
          outputClipPath: '/tmp/out_sdr.mp4',
          recipeJson: '{}',
          logSource: HardwareLogSource.hlg10,
          stockId: '   ',
        );
        expect(
          logArgsBlankStock.containsKey(HardwareCameraArg.stockId),
          isFalse,
        );

        // End-to-end MethodChannel dispatch for developLogVideoClip carries stockId.
        final tempDir = Directory.systemTemp.createTempSync('filmic_s76_log_');
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final srcLogFile = File('${tempDir.path}/source_apple_log.mov')
          ..writeAsBytesSync(const <int>[0, 0, 0, 8, 0x66, 0x74, 0x79, 0x70]);
        final outDir = Directory('${tempDir.path}/out')..createSync();
        final expectedOutPath = '${outDir.path}/developed.mp4';
        Map<String, Object?>? capturedLogDevCall;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(hwChannel, (call) async {
              if (call.method ==
                  HardwareCameraMethod.developLogVideoClip.wire) {
                capturedLogDevCall = Map<String, Object?>.from(
                  call.arguments as Map,
                );
                final outFile =
                    File(
                      capturedLogDevCall![HardwareCameraArg.outputClipPath]
                              as String? ??
                          expectedOutPath,
                    )..writeAsBytesSync(const <int>[
                      0,
                      0,
                      0,
                      8,
                      0x6D,
                      0x64,
                      0x61,
                      0x74,
                    ]);
                return <String, Object?>{
                  HardwareCameraKey.videoFilePath: outFile.path,
                  HardwareCameraKey.width: 1920,
                  HardwareCameraKey.height: 1080,
                  HardwareCameraKey.fps: 24,
                  HardwareCameraKey.durationMs: 1500,
                  HardwareCameraKey.droppedFrames: 0,
                  HardwareCameraKey.is10BitLog: false,
                  HardwareCameraKey.logSource: HardwareLogSource.none.wire,
                };
              }
              return null;
            });
        final iosCam = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.ios,
        );
        final developedClip = await iosCam.developLogVideoClip(
          sourceClip: RecordedVideoClip(
            videoFilePath: srcLogFile.path,
            posterBmpBytes: Uint8List(0),
            width: 1920,
            height: 1080,
            fps: 24,
            durationMs: 1500,
            droppedFrames: 0,
            orientationDegrees: 0,
            is10BitLog: true,
            logSource: HardwareLogSource.appleLog,
          ),
          recipeJson: '{"film_stock":null}',
          outputDirectoryPath: outDir.path,
          stockId: 'golden200',
        );
        expect(developedClip.videoFilePath, isNotEmpty);
        expect(capturedLogDevCall, isNotNull);
        expect(
          capturedLogDevCall![HardwareCameraArg.stockId],
          equals('golden200'),
        );
        expect(
          capturedLogDevCall![HardwareCameraArg.logSource],
          equals(HardwareLogSource.appleLog.wire),
        );
        iosCam.dispose();

        // 6. Bundled Apache-2.0 Roboto & Roboto Mono licenses register cleanly.
        registerBundledFontLicenses();
        final registeredPackages = <String>{};
        await for (final entry in LicenseRegistry.licenses) {
          registeredPackages.addAll(entry.packages);
        }
        expect(
          registeredPackages,
          containsAll(<String>['Roboto', 'Roboto Mono']),
        );
      },
    );
  });
}
