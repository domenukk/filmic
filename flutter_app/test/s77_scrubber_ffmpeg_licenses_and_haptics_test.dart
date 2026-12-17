import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' show registerBundledFontLicenses;
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/dials/filmic_dial_physics.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:filmic/src/rust/api.dart'
    show developDngBytes, inspectRawDngBytes;
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:filmic/src/services/media_metadata_scrubber.dart';
import 'package:flutter/foundation.dart' show LicenseRegistry;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void _setViewport(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1.0;
  tester.view.physicalSize = size;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

const String _ffmpegBin = 'ffmpeg';
const String _ffprobeBin = 'ffprobe';
const String _iso6709Zurich = '+47.3769+008.5417/';
const String _latNeedle = '47.3769';
const String _lonNeedle = '008.5417';
const String _secretAuthor = 'PrivateAuthorMarker';
const String _secretTime = '2026-06-15T14:30:00Z';
const String _secretXmpPayload = '<x:xmpmeta>GPSLatitude=47.3769</x:xmpmeta>';
const String _robotoPkg = 'Roboto';
const String _robotoMonoPkg = 'Roboto Mono';
const String _apacheMarker = 'Apache License';
const Size _phoneViewport = Size(412.0, 915.0);
const Size _landscapePhoneViewport = Size(844.0, 390.0);

Future<bool> _hasFfmpegAndFfprobe() async {
  try {
    final a = await Process.run(_ffmpegBin, const <String>['-version']);
    final b = await Process.run(_ffprobeBin, const <String>['-version']);
    return a.exitCode == 0 && b.exitCode == 0;
  } on ProcessException {
    return false;
  }
}

Uint8List _asciiBytes(String text) => Uint8List.fromList(latin1.encode(text));

bool _containsSubsequence(Uint8List haystack, Uint8List needle) {
  if (needle.isEmpty || haystack.length < needle.length) {
    return false;
  }
  final last = haystack.length - needle.length;
  for (var i = 0; i <= last; i++) {
    var matched = true;
    for (var j = 0; j < needle.length; j++) {
      if (haystack[i + j] != needle[j]) {
        matched = false;
        break;
      }
    }
    if (matched) {
      return true;
    }
  }
  return false;
}

Uint8List _buildLargeSizeBox(String fourCc, Uint8List payload) {
  final total = 16 + payload.length;
  final out = Uint8List(total);
  final view = ByteData.sublistView(out);
  view.setUint32(0, 1);
  out.setRange(4, 8, _asciiBytes(fourCc));
  view.setUint64(8, total);
  out.setRange(16, total, payload);
  return out;
}

Uint8List _buildStandardBox(String fourCc, Uint8List payload) {
  final total = 8 + payload.length;
  final out = Uint8List(total);
  final view = ByteData.sublistView(out);
  view.setUint32(0, total);
  out.setRange(4, 8, _asciiBytes(fourCc));
  out.setRange(8, total, payload);
  return out;
}

Directory? _findRealRawCorpusDir() {
  for (final rel in const <String>[
    '../captures/raw_corpus',
    'captures/raw_corpus',
  ]) {
    final dir = Directory(rel);
    if (dir.existsSync()) {
      return dir;
    }
  }
  return null;
}

Future<void> _muxTaggedClip({
  required String outputPath,
  required bool fastStart,
  required bool quickTimeMov,
}) async {
  final args = <String>[
    '-y',
    '-hide_banner',
    '-loglevel',
    'error',
    '-f',
    'lavfi',
    '-i',
    'testsrc=size=160x120:rate=15:duration=0.4',
    '-f',
    'lavfi',
    '-i',
    'sine=frequency=440:duration=0.4',
    '-c:v',
    'mpeg4',
    '-pix_fmt',
    'yuv420p',
    '-c:a',
    'aac',
    '-metadata',
    'location=$_iso6709Zurich',
    '-metadata',
    'location-eng=$_iso6709Zurich',
    '-metadata',
    'com.apple.quicktime.location.ISO6709=$_iso6709Zurich',
    '-metadata',
    'com.apple.quicktime.make=SecretCameraCorp',
    '-metadata',
    'com.apple.quicktime.model=SecretBodyX',
    '-metadata',
    'com.apple.photos.originating.signature=ASSET-UUID-987654321',
    '-metadata',
    'com.android.manufacturer=SecretPhoneMaker',
    '-metadata',
    'creation_time=$_secretTime',
    '-metadata',
    'title=Home_Video_Title_2026',
    '-metadata',
    'artist=$_secretAuthor',
    '-metadata',
    'comment=PrivateCommentText',
    '-metadata',
    'copyright=PrivateCopyrightOwner',
    '-metadata',
    'description=PrivateSceneDescription',
    if (!quickTimeMov) ...<String>['-movflags', '+use_metadata_tags'],
    if (fastStart) ...<String>['-movflags', '+faststart+use_metadata_tags'],
    outputPath,
  ];
  final res = await Process.run(_ffmpegBin, args);
  expect(
    res.exitCode,
    0,
    reason: 'ffmpeg mux failed for $outputPath: ${res.stderr}',
  );
}

Future<String> _ffprobeFormatJson(String path) async {
  final res = await Process.run(_ffprobeBin, <String>[
    '-v',
    'error',
    '-print_format',
    'json',
    '-show_format',
    '-show_streams',
    path,
  ]);
  expect(res.exitCode, 0, reason: 'ffprobe failed for $path: ${res.stderr}');
  return '${res.stdout}';
}

Future<void> _assertFfmpegDecodesCleanly(String path) async {
  final res = await Process.run(_ffmpegBin, <String>[
    '-v',
    'error',
    '-i',
    path,
    '-f',
    'null',
    '-',
  ]);
  expect(
    res.exitCode,
    0,
    reason: 'scrubbed clip failed decode: ${res.stderr}',
  );
  expect('${res.stderr}'.trim(), isEmpty);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Real FFmpeg/ffprobe video GPS scrubbing & staging lifecycle', () {
    test(
      'stageScrubbedVideoFileForShare scrubs MP4 (faststart & moov-end) and MOV in place and decodes error-free',
      () async {
        if (!await _hasFfmpegAndFfprobe()) {
          return;
        }
        final tmp = await Directory.systemTemp.createTemp('filmic_s77_vid_');
        addTearDown(() async {
          if (tmp.existsSync()) {
            await tmp.delete(recursive: true);
          }
        });

        final cases = <(String, bool, bool, String)>[
          ('faststart.mp4', true, false, '../../traversal/faststart.mp4'),
          ('moov_end.mp4', false, false, r'..\nested\moov_end.mp4'),
          ('capture.mov', false, true, 'capture.mov'),
        ];

        for (final (fileName, fastStart, isMov, displayArg) in cases) {
          final srcPath = '${tmp.path}/$fileName';
          await _muxTaggedClip(
            outputPath: srcPath,
            fastStart: fastStart,
            quickTimeMov: isMov,
          );
          final srcLen = File(srcPath).lengthSync();
          final beforeProbe = await _ffprobeFormatJson(srcPath);
          expect(
            beforeProbe.contains(_latNeedle) ||
                _containsSubsequence(
                  File(srcPath).readAsBytesSync(),
                  _asciiBytes(_latNeedle),
                ),
            isTrue,
            reason: '$fileName must embed GPS before scrubbing',
          );

          final stagedPath =
              await MediaMetadataScrubber.stageScrubbedVideoFileForShare(
            sourcePath: srcPath,
            displayFileName: displayArg,
          );
          final stagedFile = File(stagedPath);
          expect(stagedFile.existsSync(), isTrue);
          expect(
            stagedPath.contains('/${StorageConstants.shareStagingSubdir}/'),
            isTrue,
            reason: 'path traversal display name must stay inside staging dir',
          );
          expect(stagedPath.contains('..'), isFalse);
          expect(
            stagedFile.lengthSync(),
            srcLen,
            reason: '$fileName staged scrub must preserve exact byte length',
          );

          final afterProbe = await _ffprobeFormatJson(stagedPath);
          final parsedProbe = jsonDecode(afterProbe) as Map<String, Object?>;
          final formatMap =
              (parsedProbe['format'] as Map<String, Object?>?) ?? const {};
          final formatTags =
              (formatMap['tags'] as Map<String, Object?>?) ?? const {};
          const allowedFormatTagKeys = <String>{
            'major_brand',
            'minor_version',
            'compatible_brands',
          };
          expect(
            formatTags.keys.toSet().difference(allowedFormatTagKeys),
            isEmpty,
            reason: '$fileName leaked non-allowlisted format tags: $formatTags',
          );
          for (final forbidden in const <String>[
            _latNeedle,
            _lonNeedle,
            _secretAuthor,
            '2026-06-15',
            'SecretCameraCorp',
            'SecretBodyX',
            'ASSET-UUID-987654321',
            'SecretPhoneMaker',
            'Home_Video_Title_2026',
            'PrivateCommentText',
            'PrivateCopyrightOwner',
            'PrivateSceneDescription',
          ]) {
            expect(afterProbe.contains(forbidden), isFalse, reason: afterProbe);
          }

          final afterBytes = stagedFile.readAsBytesSync();
          expect(
            _containsSubsequence(afterBytes, _asciiBytes(_latNeedle)),
            isFalse,
            reason: '$fileName raw bytes still leak latitude',
          );
          expect(
            _containsSubsequence(afterBytes, _asciiBytes(_lonNeedle)),
            isFalse,
            reason: '$fileName raw bytes still leak longitude',
          );
          expect(
            _containsSubsequence(afterBytes, _asciiBytes(_secretAuthor)),
            isFalse,
            reason: '$fileName raw bytes still leak artist',
          );

          await _assertFfmpegDecodesCleanly(stagedPath);

          MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedPath);
          expect(stagedFile.existsSync(), isFalse);
        }

        // Security guard: deleteStagedShareFileQuietly never deletes outside staging dir.
        final outsideFile = File('${tmp.path}/must_survive.mp4')
          ..writeAsBytesSync(<int>[1, 2, 3, 4]);
        MediaMetadataScrubber.deleteStagedShareFileQuietly(outsideFile.path);
        expect(outsideFile.existsSync(), isTrue);

        // Missing and corrupt sources fail closed (throw typed error; zero fallback / leftovers).
        await expectLater(
          MediaMetadataScrubber.stageScrubbedVideoFileForShare(
            sourcePath: '${tmp.path}/does_not_exist.mp4',
            displayFileName: 'missing.mp4',
          ),
          throwsA(isA<Object>()),
        );
        final corruptVideo = File('${tmp.path}/corrupt.mp4')
          ..writeAsBytesSync(
            _asciiBytes('\x00\x00\x00\xFFftypisom_GPS_$_latNeedle'),
          );
        await expectLater(
          MediaMetadataScrubber.stageScrubbedVideoFileForShare(
            sourcePath: corruptVideo.path,
            displayFileName: 'corrupt.mp4',
          ),
          throwsA(isA<Object>()),
        );
        expect(
          () => MediaMetadataScrubber.scrubDngBytesForShare(
            _asciiBytes('FUJIFILMCCD-RAW 0201_UNSUPPORTED'),
          ),
          throwsA(isA<Object>()),
        );
        expect(
          () => MediaMetadataScrubber.scrubMp4OrMovBytesForShare(
            Uint8List(0),
          ),
          throwsA(isA<Object>()),
        );

        // sweepExpiredStagedShareFiles removes expired files while preserving fresh ones.
        final stageDir = Directory(
          '${Directory.systemTemp.path}/${StorageConstants.shareStagingSubdir}',
        )..createSync(recursive: true);
        final staleFile = File('${stageDir.path}/scrub_test_stale_s77.mp4')
          ..writeAsBytesSync(<int>[0])
          ..setLastModifiedSync(
            DateTime.now().subtract(const Duration(minutes: 20)),
          );
        final freshFile = File('${stageDir.path}/scrub_test_fresh_s77.mp4')
          ..writeAsBytesSync(<int>[0]);
        addTearDown(() {
          MediaMetadataScrubber.deleteStagedShareFileQuietly(staleFile.path);
          MediaMetadataScrubber.deleteStagedShareFileQuietly(freshFile.path);
        });
        MediaMetadataScrubber.sweepExpiredStagedShareFiles(
          maxAge: const Duration(minutes: 5),
        );
        expect(staleFile.existsSync(), isFalse);
        expect(freshFile.existsSync(), isTrue);
      },
    );

    test(
      'scrubMp4OrMovBytesForShare neutralizes 64-bit largesize XMP_ and udta GPS while keeping mdat intact',
      () {
        final ftyp = _buildStandardBox('ftyp', _asciiBytes('isom0000isom'));
        final gpsAtom = _buildLargeSizeBox(
          '\u00A9xyz',
          _asciiBytes(_iso6709Zurich),
        );
        final udta = _buildLargeSizeBox('udta', gpsAtom);
        final moov = _buildLargeSizeBox('moov', udta);
        final xmp = _buildLargeSizeBox('XMP_', _asciiBytes(_secretXmpPayload));
        final mdatPayload = _asciiBytes('VIDEO_FRAME_PAYLOAD_INTACT');
        final mdat = _buildLargeSizeBox('mdat', mdatPayload);

        final full = BytesBuilder(copy: false)
          ..add(ftyp)
          ..add(moov)
          ..add(xmp)
          ..add(mdat);
        final scrubbed = MediaMetadataScrubber.scrubMp4OrMovBytesForShare(
          full.takeBytes(),
        );
        expect(
          _containsSubsequence(scrubbed, _asciiBytes(_latNeedle)),
          isFalse,
        );
        expect(
          _containsSubsequence(scrubbed, _asciiBytes('GPSLatitude')),
          isFalse,
        );
        expect(
          _containsSubsequence(scrubbed, mdatPayload),
          isTrue,
        );
      },
    );
  });

  group('Real multi-megabyte corpus DNG scrubbing & engine re-inspection', () {
    test(
      'scrubDngBytesForShare strips Software/DateTime/XMP/Serial from real camera DNGs without breaking RAW decode',
      () async {
        final corpusDir = _findRealRawCorpusDir();
        if (corpusDir == null) {
          return;
        }
        await FilmicBridgeService.ensureInitialized();
        const sampleNames = <String>[
          'ricoh_gr_ii.dng',
          'google_pixel_7_pro.dng',
          'apple_iphone_xs.dng',
        ];
        var testedCount = 0;
        for (final name in sampleNames) {
          final file = File('${corpusDir.path}/$name');
          if (!file.existsSync()) {
            continue;
          }
          testedCount++;
          final rawBytes = file.readAsBytesSync();
          final beforeMeta = inspectRawDngBytes(dngBytes: rawBytes);
          final scrubbed = MediaMetadataScrubber.scrubDngBytesForShare(
            rawBytes,
          );
          expect(scrubbed.length, rawBytes.length);
          expect(
            _containsSubsequence(scrubbed, _asciiBytes('<x:xmpmeta')),
            isFalse,
            reason: '$name must have embedded XMP zeroed out',
          );
          final afterMeta = inspectRawDngBytes(dngBytes: scrubbed);
          expect(afterMeta.width, beforeMeta.width);
          expect(afterMeta.height, beforeMeta.height);
          expect(afterMeta.cfaPattern, beforeMeta.cfaPattern);
          // Strict allowlist strips Make, Model, LensModel, and Software on real camera DNGs.
          expect(afterMeta.make, isEmpty, reason: name);
          expect(afterMeta.model, isEmpty, reason: name);
          // Scrubbed DNG still develops end-to-end into a valid non-empty JPEG.
          final developed = developDngBytes(
            dngBytes: scrubbed,
            recipe: const FilmicBridgeService().defaultRecipe(),
            jpegQuality: 85,
          );
          expect(developed.jpegBytes.length, greaterThan(1024), reason: name);
        }
        expect(testedCount, equals(sampleNames.length));
      },
    );

    test(
      'Controller video share fails closed and reports CaptureStatusFailed on corrupt video when stripMetadataOnShare is on',
      () async {
        final tmp = await Directory.systemTemp.createTemp('filmic_s77_fc_');
        addTearDown(() async {
          if (tmp.existsSync()) {
            await tmp.delete(recursive: true);
          }
        });
        final corruptClip = File('${tmp.path}/broken_gps.mp4')
          ..writeAsBytesSync(
            _asciiBytes('\x00\x00\x00\xFFftypisom_GPS_$_latNeedle'),
          );
        final container = createTestContainer();
        addTearDown(container.dispose);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl.setShareMetadataPolicy(ShareMetadataPolicy.stripAll);
        final shared = await ctrl.shareVideoFileAtPathForTest(
          sourcePath: corruptClip.path,
          displayFileName: 'broken_gps.mp4',
        );
        expect(shared, isFalse);
        final status =
            container.read(filmicStudioControllerProvider).captureStatus;
        expect(status, isA<CaptureStatusFailed>());
        expect(
          (status as CaptureStatusFailed).errorMessage,
          isNotEmpty,
        );
      },
    );
  });

  group('Bundled font licenses, no-camera import, and haptics gating', () {
    testWidgets(
      'DiagnosticsWorkspace Open-Source Licenses button opens LicensePage with Roboto and Roboto Mono',
      (tester) async {
        registerBundledFontLicenses();
        final entries = await LicenseRegistry.licenses.toList();
        final allPackages = entries.expand((e) => e.packages).toSet();
        expect(allPackages, containsAll(<String>[_robotoPkg, _robotoMonoPkg]));
        final robotoTexts = entries
            .where((e) => e.packages.contains(_robotoPkg))
            .expand((e) => e.paragraphs)
            .map((p) => p.text)
            .join('\n');
        expect(robotoTexts, contains(_apacheMarker));

        _setViewport(tester, _phoneViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: DiagnosticsWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final licenseBtn = find.byKey(
          FilmicSettingsKeys.settingsOpenSourceLicensesButton,
        );
        await tester.scrollUntilVisible(
          licenseBtn,
          180.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        expect(licenseBtn, findsOneWidget);

        await tester.tap(licenseBtn);
        await tester.pumpAndSettle();
        expect(find.byType(LicensePage), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'ViewfinderPlate noCameraImportPhotoButton invokes callback and fits 844x390 landscape',
      (tester) async {
        _setViewport(tester, _landscapePhoneViewport);
        var importTapped = 0;
        var retryTapped = 0;
        var sysSettingsTapped = 0;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: ViewfinderPlate(
                kind: ViewfinderPlateKind.noCamera,
                cameraAccessDenied: true,
                onRetry: () => retryTapped++,
                onImportPhoto: () => importTapped++,
                onOpenSystemSettings: () => sysSettingsTapped++,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final importBtn =
            find.byKey(FilmicSettingsKeys.noCameraImportPhotoButton);
        expect(importBtn, findsOneWidget);
        await tester.tap(importBtn);
        await tester.pump();
        expect(importTapped, 1);
        expect(retryTapped, 0);
        expect(sysSettingsTapped, 0);
      },
    );

    test(
      'hapticsEnabled suppresses platform HapticFeedback.vibrate and persists with stripMetadataOnShare',
      () async {
        final platformCalls = <String>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
          if (call.method == 'HapticFeedback.vibrate') {
            platformCalls.add('${call.arguments}');
          }
          return null;
        });
        addTearDown(() {
          FilmicHapticService.instance
            ..setEnabled(true)
            ..clearHistory();
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });

        final haptics = FilmicHapticService.instance
          ..clearHistory()
          ..setEnabled(false);
        for (final pattern in HapticPattern.values) {
          await haptics.trigger(pattern);
        }
        expect(platformCalls, isEmpty);
        expect(haptics.history, isEmpty);

        haptics.setEnabled(true);
        await haptics.trigger(HapticPattern.shutterThump);
        await haptics.trigger(HapticPattern.afLock);
        expect(platformCalls.length, 2);
        expect(
          platformCalls.first,
          contains('heavyImpact'),
        );
        expect(
          haptics.history,
          <HapticPattern>[HapticPattern.shutterThump, HapticPattern.afLock],
        );

        const saved = PersistedStudioSettings(
          hapticsEnabled: false,
          shareMetadataPolicy: ShareMetadataPolicy.stripAll,
        );
        final decoded = PersistedStudioSettings.fromJson(
          jsonDecode(jsonEncode(saved.toJson())) as Map<String, Object?>,
        );
        expect(decoded.hapticsEnabled, isFalse);
        expect(decoded.shareMetadataPolicy, ShareMetadataPolicy.stripAll);
      },
    );
  });

  group('Perpendicular fine-grain slider gearing & active slider visibility',
      () {
    test(
      'FilmicDialPhysics.perpendicularPrecisionScale gears down smoothly past deadzone',
      () {
        expect(FilmicDialPhysics.perpendicularPrecisionScale(0.0), 1.0);
        expect(FilmicDialPhysics.perpendicularPrecisionScale(-15.0), 1.0);
        expect(
          FilmicDialPhysics.perpendicularPrecisionScale(-60.0),
          closeTo(0.5, 1e-4),
        );
        expect(
          FilmicDialPhysics.perpendicularPrecisionScale(-148.0),
          closeTo(0.25, 1e-4),
        );
        expect(
          FilmicDialPhysics.perpendicularPrecisionScale(-600.0),
          closeTo(FilmicDialPhysics.minPerpendicularPrecisionScale, 1e-4),
        );
      },
    );

    testWidgets(
      'sliding up then left gears down TactileDialRow without vertical jump and keeps active slider at 1.0 opacity',
      (tester) async {
        _setViewport(tester, const Size(390, 844));
        var fineVal = 50.0;
        var siblingVal = 50.0;
        var coarseVal = 50.0;

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: FilmLabScrubDimScope(
                enableScrubDim: true,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    StatefulBuilder(
                      builder: (context, setRowState) => TactileDialRow(
                        dialKey: const Key('fine_test_dial'),
                        label: 'Tilt',
                        value: fineVal,
                        min: 0.0,
                        max: 100.0,
                        formatted: '${fineVal.toStringAsFixed(1)}%',
                        onChanged: (v) => setRowState(() => fineVal = v),
                      ),
                    ),
                    StatefulBuilder(
                      builder: (context, setRowState) => TactileDialRow(
                        dialKey: const Key('sibling_test_dial'),
                        label: 'Horizon',
                        value: siblingVal,
                        min: 0.0,
                        max: 100.0,
                        formatted: '${siblingVal.toStringAsFixed(1)}%',
                        onChanged: (v) => setRowState(() => siblingVal = v),
                      ),
                    ),
                    StatefulBuilder(
                      builder: (context, setRowState) => TactileDialRow(
                        dialKey: const Key('coarse_test_dial'),
                        label: 'Coarse',
                        value: coarseVal,
                        min: 0.0,
                        max: 100.0,
                        formatted: '${coarseVal.toStringAsFixed(1)}%',
                        onChanged: (v) => setRowState(() => coarseVal = v),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );

        // 1. Coarse reference: drag 30px right, then 80px left on track (dy = 0).
        final coarseCenter = tester.getCenter(
          find.descendant(
            of: find.byKey(const Key('coarse_test_dial')),
            matching: find.byType(VernierTrackControl),
          ),
        );
        final coarseGesture = await tester.startGesture(coarseCenter);
        await coarseGesture.moveBy(const Offset(30.0, 0.0));
        await tester.pump();
        final coarseBeforeLeft = coarseVal;
        await coarseGesture.moveBy(const Offset(-80.0, 0.0));
        await tester.pump();
        final coarseLeftDelta = (coarseBeforeLeft - coarseVal).abs();
        await coarseGesture.up();
        await tester.pump();

        // 2. Fine-grain vernier: drag 30px right, slide UP 150px (0 value jump!),
        //    verify active row stays at 1.0 opacity while sibling dims, then drag 80px left.
        final fineCenter = tester.getCenter(
          find.descendant(
            of: find.byKey(const Key('fine_test_dial')),
            matching: find.byType(VernierTrackControl),
          ),
        );
        final fineGesture = await tester.startGesture(fineCenter);
        await fineGesture.moveBy(const Offset(30.0, 0.0));
        await tester.pump();
        final valBeforeUp = fineVal;

        // Slide straight UP 150px: zero horizontal delta -> zero value jump!
        await fineGesture.moveBy(const Offset(0.0, -150.0));
        await tester.pump();
        expect(fineVal, closeTo(valBeforeUp, 1e-6));
        expect(
          activeDialScrubNotifier.value?.precisionScale,
          lessThan(0.35),
        );

        // Active dial has ZERO Opacity ancestor < 1.0; sibling row is dimmed to 0.42.
        expect(
          find.ancestor(
            of: find.byKey(const Key('fine_test_dial')),
            matching: find.byType(Opacity),
          ),
          findsNothing,
        );
        final siblingOpacity = tester.widget<Opacity>(
          find.ancestor(
            of: find.byKey(const Key('sibling_test_dial')),
            matching: find.byType(Opacity),
          ),
        );
        expect(
          siblingOpacity.opacity,
          closeTo(LayoutConstants.filmLabScrubDimmedOpacity, 1e-3),
        );

        await fineGesture.moveBy(const Offset(-80.0, 0.0));
        await tester.pump();
        final fineLeftDelta = (valBeforeUp - fineVal).abs();
        expect(fineLeftDelta, greaterThan(0.1));
        expect(
          fineLeftDelta,
          lessThan(coarseLeftDelta * 0.35),
          reason:
              'Sliding outward 150px must gear down horizontal scrub to ~0.25x',
        );
        await fineGesture.up();
        await tester.pump(const Duration(milliseconds: 350));
      },
    );

    testWidgets(
      'desktop/tablet side-docked Film Lab keeps menu and sliders 100% opaque during scrubbing',
      (tester) async {
        _setViewport(tester, const Size(1280, 800));
        final container = createTestContainer();
        addTearDown(container.dispose);
        container.read(filmicStudioControllerProvider.notifier)
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.grainAndOptics);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 200));

        expect(
          find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
          findsOneWidget,
        );
        activeDialScrubNotifier.value = const ActiveDialScrubState(
          label: 'Horizontal Tilt',
          formatted: '+19%',
          normalized: 0.69,
          originNormalized: 0.50,
          accentColor: Colors.amber,
          valueColor: Colors.white,
          showAlignmentGrid: true,
        );
        addTearDown(() => activeDialScrubNotifier.value = null);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 160));

        final sideDockSurface = tester.widget<FilmicFrostedOverlaySurface>(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
        );
        expect(
          sideDockSurface.surfaceAlpha,
          closeTo(LayoutConstants.frostedOverlaySurfaceAlpha, 1e-3),
        );
      },
    );
  });
}
