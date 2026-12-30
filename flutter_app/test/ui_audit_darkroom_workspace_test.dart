import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/features/darkroom/darkroom_action_pill.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/film_lab/film_lab_section_tabs.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CrossPlatformCameraService, RecordedVideoClip;
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Narrowest supported phone window (D1: the top row must not clip).
const Size _narrowPhoneWindow = Size(360, 800);
const Size _phoneWindow = Size(430, 932);
const Size _landscapePhoneWindow = Size(932, 430);
const double _edgeToEdgeTolerance = 1.0;
const EdgeInsets _portraitCutoutInsets = EdgeInsets.only(
  top: 49.0,
  bottom: 24.0,
);
const EdgeInsets _landscapeCutoutInsets = EdgeInsets.only(
  left: 49.0,
  top: 24.0,
  right: 20.0,
  bottom: 24.0,
);

const Duration _settlePump = Duration(milliseconds: 50);
const Duration _recordingElapsed = Duration(seconds: 6);
const String _logSourceLabel = 'ACEScct';

/// Bounded wait for real file I/O (photo export) inside widget tests.
const Duration _ioPollInterval = Duration(milliseconds: 20);
const int _maxIoPollAttempts = 250;

const String _hardwareClipFileName = 'VID-HW.mp4';
final Uint8List _hardwareClipBytes = Uint8List.fromList(<int>[0, 0, 0, 1]);
const int _hardwareClipWidth = 1920;
const int _hardwareClipHeight = 1080;
const int _hardwareClipFps = 30;
const double _minRowSeparationPx = 20.0;

const String _legacyBoxSpeedLabel = 'Box 0';
const String _kilobyteSuffix = ' KB';
const String _lockWhiteBalanceLabel = 'Lock WB';
const String _filesRowLabel = 'Files';
const String _plusDngInfix = ' + DNG ';

const Key _exportButtonKey = Key('darkroom_export_bundle_button');
const Key _shareButtonKey = Key('darkroom_share_button');
const Key _saveButtonKey = Key('darkroom_save_to_library_button');
const Key _compositeButtonKey = Key('darkroom_toggle_composite_button');
const Key _infoButtonKey = Key('darkroom_toggle_info_button');
const Key _videoCardKey = Key('darkroom_video_clip_card');
const Key _selectionTitleKey = Key('darkroom_selection_title');
const Key _exifSummaryKey = Key('darkroom_exif_summary');
const Key _photoLoupeKey = Key('darkroom_loupe_gesture_detector');
const Key _deepLinkToggleKey = Key('darkroom_toggle_deeplink_button');
const Key _shareRecipeLinkKey = Key('darkroom_copy_link_button');
const Key _lockWhiteBalanceKey = Key('scopes_lock_white_balance_button');

/// Menu items inside `DarkroomMoreMenu` that only apply to still photos.
const List<Key> _photoOnlyMoreMenuKeys = <Key>[
  FilmicDarkroomKeys.darkroomTogglePhotoFrameButton,
  FilmicDarkroomKeys.darkroomToggleCompositeButton,
];

void _setWindow(WidgetTester tester, Size window) {
  tester.view.physicalSize = window;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<void> _pumpScrollable(WidgetTester tester, Widget child) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(body: SingleChildScrollView(child: child)),
    ),
  );
  await tester.pump();
}

Future<ProviderContainer> _benchContainer(WidgetTester tester) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  return container;
}

Future<void> _pumpInScope(
  WidgetTester tester,
  ProviderContainer container,
  Widget child,
) async {
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(home: Scaffold(body: child)),
    ),
  );
  await tester.pump(_settlePump);
}

/// Captures one bench photo and records one video clip (video is newest).
Future<ProviderContainer> _containerWithPhotoAndVideo(
  WidgetTester tester,
) async {
  final container = await _benchContainer(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  await tester.runAsync(() async {
    await controller.triggerShutterCapture();
    await controller.startVideoCapture();
    controller.advanceRecordingElapsed(_recordingElapsed);
    await controller.stopVideoCapture();
  });
  return container;
}

/// Records one 10-bit Log clip on the bench and develops it; the developed
/// clip is selected and, like its bench source, has no recorded file.
Future<ProviderContainer> _containerWithDevelopedVideo(
  WidgetTester tester,
) async {
  final container = await _benchContainer(tester);
  await _recordAndDevelopLogClip(tester, container);
  return container;
}

Future<void> _recordAndDevelopLogClip(
  WidgetTester tester,
  ProviderContainer container,
) async {
  final controller = container.read(filmicStudioControllerProvider.notifier);
  controller
    ..setCaptureMode(CaptureMode.video)
    ..setLogRecordingCapability(
      available: true,
      logSourceLabel: _logSourceLabel,
    )
    ..toggleLogRecording();
  await tester.runAsync(() async {
    await controller.startVideoCapture();
    controller.advanceRecordingElapsed(_recordingElapsed);
    await controller.stopVideoCapture();
    final developed = await controller.developSelectedLogVideoClip();
    expect(developed, isNotNull);
  });
}

/// Camera service whose hardware recording is running and, on stop, returns
/// a clip file written to the roll (the real device path), so the clip is
/// [VideoClipFileStatus.recorded].
class _HardwareRecordingCameraService extends CrossPlatformCameraService {
  _HardwareRecordingCameraService(this._rollDir, {this.recordsLog = false});

  final String _rollDir;
  final bool recordsLog;
  bool _recording = true;

  @override
  bool get isRecordingVideo => _recording;

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final clip = File(joinStoragePath(_rollDir, _hardwareClipFileName))
      ..writeAsBytesSync(_hardwareClipBytes);
    return RecordedVideoClip(
      videoFilePath: clip.path,
      posterBmpBytes: Uint8List(0),
      width: _hardwareClipWidth,
      height: _hardwareClipHeight,
      fps: _hardwareClipFps,
      durationMs: _recordingElapsed.inMilliseconds,
      droppedFrames: 0,
      orientationDegrees: 0,
      is10BitLog: recordsLog,
      logSource: recordsLog
          ? HardwareLogSource.appleLog
          : HardwareLogSource.none,
    );
  }

  @override
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
    String? stockId,
  }) async {
    if (outputDirectoryPath == null) {
      throw ArgumentError.notNull('outputDirectoryPath');
    }
    final graded = File(outputDirectoryPath)
      ..writeAsBytesSync(_hardwareClipBytes);
    return RecordedVideoClip(
      videoFilePath: graded.path,
      posterBmpBytes: Uint8List(0),
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      durationMs: sourceClip.durationMs,
      droppedFrames: sourceClip.droppedFrames,
      orientationDegrees: sourceClip.orientationDegrees,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }
}

Future<ProviderContainer> _hardwareRecordingContainer(
  WidgetTester tester, {
  bool recordsLog = false,
}) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    final locations = createTestStorageLocations();
    container = createTestContainer(
      locations: locations,
      extraOverrides: <Override>[
        crossPlatformCameraServiceProvider.overrideWithValue(
          _HardwareRecordingCameraService(
            locations.rollDir,
            recordsLog: recordsLog,
          ),
        ),
      ],
    );
    await selectCalibrationBench(container);
  });
  return container;
}

Future<ProviderContainer> _containerWithRecordedVideo(
  WidgetTester tester,
) async {
  final container = await _hardwareRecordingContainer(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  await tester.runAsync(() async {
    await controller.startVideoCapture();
    controller.advanceRecordingElapsed(_recordingElapsed);
    await controller.stopVideoCapture();
  });
  return container;
}

Future<void> _pumpUntilFound(WidgetTester tester, Finder finder) async {
  for (
    var attempt = 0;
    attempt < _maxIoPollAttempts && finder.evaluate().isEmpty;
    attempt++
  ) {
    await tester.runAsync(() => Future<void>.delayed(_ioPollInterval));
    await tester.pump(_settlePump);
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('D1–D8 Darkroom Workspace Audit & Loupe Invariants', () {
    testWidgets(
      'D1: 1-tap Share + 1-tap Save sit on bar, secondary menu offers Save Copy + RAW, 360dp ok',
      (tester) async {
        _setWindow(tester, _narrowPhoneWindow);
        final container = await _containerWithPhotoAndVideo(tester);
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectCapturedFrame(0);
        await _pumpInScope(tester, container, const DarkroomWorkspace());

        expect(find.byKey(_shareButtonKey), findsOneWidget);
        // Inert Saved checkmark and second export menu are omitted on already-saved photos.
        expect(find.byKey(_saveButtonKey), findsNothing);
        expect(find.byKey(_exportButtonKey), findsNothing);
        expect(find.byKey(_compositeButtonKey), findsNothing);

        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pump(_settlePump);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomExportDuplicateRenderItem),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomMoreExportOriginalButton),
          findsOneWidget,
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('D2: Darkroom scopes hide Lock WB', (tester) async {
      _setWindow(tester, _phoneWindow);
      final container = await _containerWithPhotoAndVideo(tester);
      container
          .read(filmicStudioControllerProvider.notifier)
          .selectCapturedFrame(0);
      await _pumpInScope(tester, container, const DarkroomWorkspace());

      await tester.tap(find.byKey(_infoButtonKey));
      await tester.pump(_settlePump);
      expect(find.byType(ScopesHudPanel), findsOneWidget);
      expect(find.byKey(_lockWhiteBalanceKey), findsNothing);
      expect(find.text(_lockWhiteBalanceLabel), findsNothing);
    });

    testWidgets('D2: ScopesHudPanel keeps Lock WB when a callback is given', (
      tester,
    ) async {
      final container = await _containerWithPhotoAndVideo(tester);
      final scopes = container
          .read(filmicStudioControllerProvider)
          .capturedRoll
          .first
          .summary
          .scopes;
      var lockCount = 0;
      await _pumpScrollable(
        tester,
        ScopesHudPanel(
          scopes: scopes,
          displayMode: ScopeDisplayMode.dualScopes,
          onSelectDisplayMode: (_) {},
          onCalibrateOneShotAwb: () => lockCount++,
        ),
      );
      await tester.tap(find.byKey(_lockWhiteBalanceKey));
      expect(lockCount, equals(1));
    });

    testWidgets(
      'D3: roll cards show crisp `3A` DX frame number without stock/KB/FRM bloat',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _containerWithPhotoAndVideo(tester);
        final state = container.read(filmicStudioControllerProvider);
        final photo = state.capturedRoll.first;
        await _pumpInScope(
          tester,
          container,
          FilmRollContactSheet(
            studioState: state,
            controller: container.read(filmicStudioControllerProvider.notifier),
          ),
        );

        final card = find.byKey(Key('contact_sheet_item_${photo.id}'));
        expect(card, findsOneWidget);
        expect(
          find.descendant(of: card, matching: find.text(photo.dxFrameLabel)),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: card,
            matching: find.textContaining(photo.stockPreset.name),
          ),
          findsNothing,
        );
        expect(find.textContaining(_kilobyteSuffix), findsNothing);
        expect(
          find.descendant(of: card, matching: find.textContaining(photo.id)),
          findsNothing,
        );
        expect(find.byTooltip(photo.id), findsOneWidget);
        expect(
          find.ancestor(of: card, matching: find.byTooltip(photo.id)),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'D4: push/pull chips expose `Normal` tooltip, `0` code, and use silver',
      (tester) async {
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(
          () => controller.loadFilmRoll(capacity: FilmRollCapacity.exp24),
        );
        final state = container.read(filmicStudioControllerProvider);
        await _pumpInScope(
          tester,
          container,
          FilmRollModeControls(studioState: state, controller: controller),
        );

        expect(FilmPushPullStop.boxSpeed.label, isNot(_legacyBoxSpeedLabel));
        expect(find.byTooltip(FilmPushPullStop.boxSpeed.label), findsOneWidget);
        expect(find.text(StringConstants.pushPullNormalShort), findsOneWidget);
        expect(find.text(_legacyBoxSpeedLabel), findsNothing);
        final selectedChip = find.byKey(
          Key('develop_roll_push_${FilmPushPullStop.boxSpeed.name}'),
        );
        final selectedText = tester.widget<Text>(
          find.descendant(of: selectedChip, matching: find.byType(Text)),
        );
        expect(
          selectedText.style?.color,
          equals(FilmicColors.silverHalidePrimary),
        );
        expect(selectedText.style?.color, isNot(FilmicColors.tungstenBlueInfo));
        expect(
          find.descendant(
            of: selectedChip,
            matching: find.byKey(FilmicBrassTally.activeKey),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: selectedChip,
            matching: find.byWidgetPredicate(
              (widget) =>
                  widget is Container &&
                  widget.decoration is BoxDecoration &&
                  (widget.decoration! as BoxDecoration).border != null,
            ),
          ),
          findsNothing,
        );
        final row1Y = tester
            .getCenter(find.byKey(const Key('load_24_roll_button')))
            .dy;
        final rewindY = tester
            .getCenter(find.byKey(const Key('darkroom_rewind_roll_button')))
            .dy;
        final row2Y = tester
            .getCenter(find.byKey(const Key('develop_roll_confirm_button')))
            .dy;
        final freshY = tester
            .getCenter(
              find.byKey(const Key('toggle_frame_roll_character_fresh_button')),
            )
            .dy;
        expect(rewindY, closeTo(row1Y, 1.0));
        expect(freshY, closeTo(row2Y, 1.0));
        expect(row2Y, greaterThan(row1Y + _minRowSeparationPx));
      },
    );

    testWidgets(
      'D5: video transport shows only while a video is selected with zero duplicate video card',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _containerWithPhotoAndVideo(tester);
        final state = container.read(filmicStudioControllerProvider);
        final photo = state.capturedRoll.first;
        final clip = state.capturedVideoClips.first;
        await _pumpInScope(tester, container, const DarkroomWorkspace());

        expect(find.byKey(_videoCardKey), findsNothing);
        expect(
          find.byKey(DarkroomVideoPreview.transportPlayKey),
          findsOneWidget,
        );

        await tester.tap(find.byKey(Key('contact_sheet_item_${photo.id}')));
        await tester.pump(_settlePump);
        expect(find.byKey(_videoCardKey), findsNothing);
        expect(find.byKey(DarkroomVideoPreview.transportPlayKey), findsNothing);

        await tester.tap(find.byKey(Key('contact_sheet_video_${clip.id}')));
        await tester.pump(_settlePump);
        expect(find.byKey(_videoCardKey), findsNothing);
        expect(
          find.byKey(DarkroomVideoPreview.transportPlayKey),
          findsOneWidget,
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'D6: a selected video drives title, poster, EXIF bar and actions; '
      'selecting a photo restores the photo view',
      (tester) async {
        _setWindow(tester, _narrowPhoneWindow);
        final container = await _containerWithPhotoAndVideo(tester);
        final state = container.read(filmicStudioControllerProvider);
        final photo = state.capturedRoll.first;
        final clip = state.capturedVideoClips.first;
        await _pumpInScope(tester, container, const DarkroomWorkspace());

        expect(_titleText(tester), equals(clip.id));
        expect(find.byKey(DarkroomVideoPreview.posterKey), findsOneWidget);
        expect(find.byKey(_photoLoupeKey), findsNothing);
        expect(
          _exifSummaryText(tester),
          equals(
            <String>[
              clip.durationLabel,
              clip.resolutionLabel,
              clip.fpsLabel,
            ].join(StringConstants.readoutSeparator),
          ),
        );
        expect(
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
          findsOneWidget,
        );
        expect(find.byKey(_infoButtonKey), findsOneWidget);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomMoreButton),
          findsOneWidget,
        );
        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomExtractVideoStillButton),
          findsOneWidget,
        );
        for (final key in _photoOnlyMoreMenuKeys) {
          expect(find.byKey(key), findsNothing, reason: '$key is photo-only');
        }
        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        final photoCard = find.byKey(Key('contact_sheet_item_${photo.id}'));
        await tester.ensureVisible(photoCard);
        await tester.pump(_settlePump);
        await tester.tap(photoCard);
        await tester.pump(_settlePump);
        expect(_titleText(tester), equals(photo.id));
        expect(find.byKey(DarkroomVideoPreview.posterKey), findsNothing);
        expect(find.byKey(_videoCardKey), findsNothing);
        expect(find.byKey(_photoLoupeKey), findsOneWidget);
        expect(_exifSummaryText(tester), contains(photo.lensLabel));
        expect(find.byKey(_infoButtonKey), findsOneWidget);
        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomExtractVideoStillButton),
          findsNothing,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomTogglePhotoFrameButton),
          findsOneWidget,
        );
        // Single-photo roll hides Double Exposure until >= 2 photos exist.
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomToggleCompositeButton),
          findsNothing,
        );
        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('D6: 1-tap Share on a video never targets a photo and reports '
        'a failed share', (tester) async {
      _setWindow(tester, _narrowPhoneWindow);
      final container = await _containerWithRecordedVideo(tester);
      final clip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(clip.fileStatus, VideoClipFileStatus.recorded);
      expect(clip.sharePaths, contains(clip.playbackPath));
      await _pumpInScope(tester, container, const DarkroomWorkspace());

      expect(find.byKey(_shareButtonKey), findsOneWidget);
      expect(find.byKey(_saveButtonKey), findsNothing);

      await tester.tap(find.byKey(_shareButtonKey));
      final failure = find.text(StringConstants.darkroomShareVideoFailed);
      await _pumpUntilFound(tester, failure);
      expect(failure, findsOneWidget);
      expect(
        container.read(filmicStudioControllerProvider).lastExportedBundle,
        isNull,
        reason: 'sharing a video must not export the last photo',
      );
    });

    testWidgets('D6: a bench clip without a written file hides Share & Save', (
      tester,
    ) async {
      _setWindow(tester, _narrowPhoneWindow);
      final container = await _containerWithPhotoAndVideo(tester);
      final clip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(clip.fileStatus, VideoClipFileStatus.placeholder);
      expect(clip.sharePaths, isEmpty);
      await _pumpInScope(tester, container, const DarkroomWorkspace());

      expect(_titleText(tester), equals(clip.id));
      expect(find.byKey(_shareButtonKey), findsNothing);
      expect(find.byKey(_saveButtonKey), findsNothing);
      expect(find.byKey(_exportButtonKey), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('D6: developing a bench Log clip keeps it a placeholder', (
      tester,
    ) async {
      _setWindow(tester, _narrowPhoneWindow);
      final container = await _containerWithDevelopedVideo(tester);
      final developed = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;
      expect(developed.developedFromLogClipId, isNotNull);
      expect(developed.fileStatus, VideoClipFileStatus.placeholder);
      expect(developed.sharePaths, isEmpty);
      await _pumpInScope(tester, container, const DarkroomWorkspace());

      expect(_titleText(tester), equals(developed.id));
      expect(find.byKey(_shareButtonKey), findsNothing);
      expect(find.byKey(_saveButtonKey), findsNothing);
      expect(find.byKey(_exportButtonKey), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('D6: developing a recorded Log clip keeps it recorded', (
      tester,
    ) async {
      final container = await _hardwareRecordingContainer(
        tester,
        recordsLog: true,
      );
      await _recordAndDevelopLogClip(tester, container);
      final state = container.read(filmicStudioControllerProvider);
      final developed = state.selectedVideoClip!;
      final source = state.capturedVideoClips.firstWhere(
        (clip) => clip.id == developed.developedFromLogClipId,
      );
      expect(source.fileStatus, VideoClipFileStatus.recorded);
      expect(developed.fileStatus, VideoClipFileStatus.recorded);
      expect(developed.sharePaths, contains(developed.videoFilePath));
    });

    testWidgets('D6: 1-tap Share Photo reports a failed share', (tester) async {
      _setWindow(tester, _narrowPhoneWindow);
      final container = await _benchContainer(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await tester.runAsync(controller.triggerShutterCapture);
      await _pumpInScope(tester, container, const DarkroomWorkspace());

      await tester.tap(find.byKey(_shareButtonKey));
      final failure = find.text(StringConstants.darkroomSharePhotoFailed);
      await _pumpUntilFound(tester, failure);
      expect(failure, findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('D7: Share filmic:// reports a failed share', (tester) async {
      _setWindow(tester, _phoneWindow);
      final container = await _benchContainer(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await tester.runAsync(controller.triggerShutterCapture);
      await _pumpInScope(tester, container, const DarkroomWorkspace());

      await tester.tap(find.byKey(_infoButtonKey));
      await tester.pumpAndSettle();
      final deepLinkToggle = find.byKey(_deepLinkToggleKey);
      await tester.ensureVisible(deepLinkToggle);
      await tester.pump(_settlePump);
      await tester.tap(deepLinkToggle);
      await tester.pumpAndSettle();
      final shareLink = find.byKey(_shareRecipeLinkKey);
      await tester.ensureVisible(shareLink);
      await tester.pump(_settlePump);
      await tester.tap(shareLink);
      final failure = find.text(StringConstants.darkroomShareRecipeFailed);
      await _pumpUntilFound(tester, failure);
      expect(failure, findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('D6: clips without a file offer no share target', (
      tester,
    ) async {
      final container = await _containerWithPhotoAndVideo(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final clip = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips
          .first;
      expect(clip.sharePaths, isEmpty);
      expect(
        clip.copyWith(fileStatus: VideoClipFileStatus.recorded).sharePaths,
        contains(clip.videoFilePath),
      );

      controller.selectCapturedFrame(0);
      late final bool shared;
      await tester.runAsync(() async {
        shared = await controller.shareSelectedVideoClip();
      });
      expect(shared, isFalse);
      expect(
        container.read(filmicStudioControllerProvider).lastExportedBundle,
        isNull,
      );
    });

    testWidgets(
      'D8: Darkroom omits 4x Burst button and passes capture recipe snapshot framing/desqueeze into ViewfinderCanvas',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                framingMask: FramingAspectRatio.ratio2_39x1.toRust(),
                desqueezeRatio: AnamorphicDesqueezeFactor.desqueeze1_33x
                    .toRust(),
              ),
        );
        await tester.runAsync(controller.triggerShutterCapture);
        controller
          ..selectCapturedFrame(0)
          // Updating the live viewfinder recipe afterward must not bleed onto an
          // already-captured Darkroom frame's own framing/desqueeze snapshot.
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(
                  framingMask: FramingAspectRatio.openGate.toRust(),
                  desqueezeRatio: AnamorphicDesqueezeFactor.spherical1_0x
                      .toRust(),
                ),
          );
        await _pumpInScope(tester, container, const DarkroomWorkspace());

        expect(
          find.byKey(const Key('darkroom_burst_stack_button')),
          findsNothing,
        );
        final croppedCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        // Already-cropped Darkroom preview suppresses redundant framing brightlines.
        expect(
          croppedCanvas.framingAspectRatio,
          equals(FramingAspectRatio.openGate),
        );
        expect(
          croppedCanvas.desqueezeFactor,
          equals(AnamorphicDesqueezeFactor.desqueeze1_33x),
        );

        // Inspecting the uncropped full negative restores the captured frame's
        // own 2.39:1 guide mask (never leaking the live viewfinder's openGate).
        await tester.runAsync(controller.toggleSelectedCaptureFullNegative);
        await tester.pump(_settlePump);
        final fullNegativeCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        expect(
          fullNegativeCanvas.framingAspectRatio,
          equals(FramingAspectRatio.ratio2_39x1),
        );
        expect(
          fullNegativeCanvas.desqueezeFactor,
          equals(AnamorphicDesqueezeFactor.desqueeze1_33x),
        );
      },
    );

    testWidgets(
      'D9: RawMetadataInspector displays WEBP (not JPG) in Files row for WebP + DNG frames',
      (tester) async {
        _setWindow(tester, _phoneWindow);
        final container = await _benchContainer(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller
          ..setPhotoFileFormat(PhotoFileFormat.webp)
          ..selectCaptureMode(CaptureMode.singleRawDng);
        await tester.runAsync(controller.triggerShutterCapture);

        final webpFrame = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(webpFrame.photoFormat, equals(PhotoFileFormat.webp));
        expect(webpFrame.rawMetadata, isNotNull);
        expect(webpFrame.dngSizeBytes, greaterThan(0));
        expect(webpFrame.jpegSizeBytes, greaterThan(0));

        await _pumpInScope(tester, container, const DarkroomWorkspace());
        await tester.tap(find.byKey(_infoButtonKey));
        await tester.pump(_settlePump);

        final inspector = find.byType(RawMetadataInspector);
        expect(inspector, findsOneWidget);
        expect(
          find.descendant(of: inspector, matching: find.text(_filesRowLabel)),
          findsOneWidget,
        );

        final expectedWebpFilesText =
            '${PhotoFileFormat.webp.code} ${FmcByteFormat.formatBytes(webpFrame.jpegSizeBytes)}'
            '$_plusDngInfix${FmcByteFormat.formatBytes(webpFrame.dngSizeBytes)}';

        expect(
          find.descendant(
            of: inspector,
            matching: find.text(expectedWebpFilesText),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: inspector,
            matching: find.textContaining('${PhotoFileFormat.jpeg.code} '),
          ),
          findsNothing,
        );

        controller.setPhotoFileFormat(PhotoFileFormat.jpeg);
        await tester.runAsync(controller.triggerShutterCapture);
        await tester.pump(_settlePump);

        final jpegFrame = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(jpegFrame.photoFormat, equals(PhotoFileFormat.jpeg));
        expect(jpegFrame.rawMetadata, isNotNull);
        expect(jpegFrame.dngSizeBytes, greaterThan(0));

        final expectedJpegFilesText =
            '${PhotoFileFormat.jpeg.code} ${FmcByteFormat.formatBytes(jpegFrame.jpegSizeBytes)}'
            '$_plusDngInfix${FmcByteFormat.formatBytes(jpegFrame.dngSizeBytes)}';

        expect(
          find.descendant(
            of: inspector,
            matching: find.text(expectedJpegFilesText),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: inspector,
            matching: find.textContaining('${PhotoFileFormat.webp.code} '),
          ),
          findsNothing,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });

  group('S71.5 Film Lab & Darkroom Edge-to-Edge Safe-Area Geometry', () {
    Future<ProviderContainer> pumpEdgeToEdgeApp(
      WidgetTester tester, {
      required Size viewport,
      required EdgeInsets mediaPadding,
      required WorkspaceTab workspace,
    }) async {
      _setWindow(tester, viewport);
      final container = await _benchContainer(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await tester.runAsync(() async {
        await controller.triggerShutterCapture();
        await controller.waitForPendingCaptureFlushes();
      });
      controller.selectWorkspace(workspace);
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MediaQuery(
            data: MediaQueryData(
              size: viewport,
              padding: mediaPadding,
              viewPadding: mediaPadding,
            ),
            child: const FilmicCameraApp(),
          ),
        ),
      );
      await tester.pumpAndSettle();
      return container;
    }

    testWidgets(
      'FilmLabWorkspace portrait fills 0..height, extends frosted sheet to bottom edge, lifts section tabs >= 24dp, and clears 49dp top cutout for chrome toggle',
      (tester) async {
        await pumpEdgeToEdgeApp(
          tester,
          viewport: _phoneWindow,
          mediaPadding: _portraitCutoutInsets,
          workspace: WorkspaceTab.filmLab,
        );

        final workspaceRect = tester.getRect(find.byType(FilmLabWorkspace));
        expect(workspaceRect.top, closeTo(0.0, _edgeToEdgeTolerance));
        expect(
          workspaceRect.bottom,
          closeTo(_phoneWindow.height, _edgeToEdgeTolerance),
        );

        final sheetRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
        );
        expect(
          sheetRect.bottom,
          closeTo(_phoneWindow.height, _edgeToEdgeTolerance),
        );

        final tabsRect = tester.getRect(find.byType(FilmLabSectionTabs));
        expect(
          tabsRect.bottom,
          lessThanOrEqualTo(
            _phoneWindow.height -
                _portraitCutoutInsets.bottom +
                _edgeToEdgeTolerance,
          ),
        );

        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'FilmLabWorkspace landscape extends right drawer full-height edge-to-edge while padding tabs clear of cutouts',
      (tester) async {
        await pumpEdgeToEdgeApp(
          tester,
          viewport: _landscapePhoneWindow,
          mediaPadding: _landscapeCutoutInsets,
          workspace: WorkspaceTab.filmLab,
        );

        final tabsRect = tester.getRect(find.byType(FilmLabSectionTabs));
        expect(
          tabsRect.bottom,
          lessThanOrEqualTo(
            _landscapePhoneWindow.height -
                _landscapeCutoutInsets.bottom +
                _edgeToEdgeTolerance,
          ),
        );
        expect(
          tabsRect.right,
          lessThanOrEqualTo(
            _landscapePhoneWindow.width -
                _landscapeCutoutInsets.right +
                _edgeToEdgeTolerance,
          ),
        );

        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'DarkroomWorkspace portrait fills 0..height, extends frosted bottom stack to bottom edge, and lifts filmstrip & actions >= 24dp',
      (tester) async {
        await pumpEdgeToEdgeApp(
          tester,
          viewport: _phoneWindow,
          mediaPadding: _portraitCutoutInsets,
          workspace: WorkspaceTab.darkroom,
        );

        final workspaceRect = tester.getRect(find.byType(DarkroomWorkspace));
        expect(workspaceRect.top, closeTo(0.0, _edgeToEdgeTolerance));
        expect(
          workspaceRect.bottom,
          closeTo(_phoneWindow.height, _edgeToEdgeTolerance),
        );

        final bottomStackRect = tester.getRect(
          find.byType(DarkroomPortraitFrostedBottomStack),
        );
        expect(
          bottomStackRect.bottom,
          closeTo(_phoneWindow.height, _edgeToEdgeTolerance),
        );

        final filmstripRect = tester.getRect(
          find.byKey(FilmicDarkroomKeys.filmRollContactSheet),
        );
        expect(
          filmstripRect.bottom,
          lessThanOrEqualTo(
            _phoneWindow.height -
                _portraitCutoutInsets.bottom +
                _edgeToEdgeTolerance,
          ),
        );

        final actionsBarRect = tester.getRect(
          find.byType(DarkroomExifAndActionsBar),
        );
        expect(
          actionsBarRect.bottom,
          lessThanOrEqualTo(
            _phoneWindow.height -
                _portraitCutoutInsets.bottom +
                _edgeToEdgeTolerance,
          ),
        );

        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'DarkroomWorkspace landscape clears bottom/right/left/top cutouts for floating EXIF bar and right contact rail',
      (tester) async {
        await pumpEdgeToEdgeApp(
          tester,
          viewport: _landscapePhoneWindow,
          mediaPadding: _landscapeCutoutInsets,
          workspace: WorkspaceTab.darkroom,
        );

        final workspaceRect = tester.getRect(find.byType(DarkroomWorkspace));
        expect(workspaceRect.top, closeTo(0.0, _edgeToEdgeTolerance));
        expect(
          workspaceRect.bottom,
          closeTo(_landscapePhoneWindow.height, _edgeToEdgeTolerance),
        );

        final actionsBarRect = tester.getRect(
          find.byType(DarkroomExifAndActionsBar),
        );
        expect(
          actionsBarRect.bottom,
          lessThanOrEqualTo(
            _landscapePhoneWindow.height -
                _landscapeCutoutInsets.bottom +
                _edgeToEdgeTolerance,
          ),
        );
        expect(
          actionsBarRect.left,
          greaterThanOrEqualTo(
            _landscapeCutoutInsets.left - _edgeToEdgeTolerance,
          ),
        );
        expect(
          actionsBarRect.right,
          lessThanOrEqualTo(
            _landscapePhoneWindow.width -
                _landscapeCutoutInsets.right +
                _edgeToEdgeTolerance,
          ),
        );

        final contactRailRect = tester.getRect(
          find.byKey(FilmicDarkroomKeys.filmRollContactSheet),
        );
        expect(
          contactRailRect.right,
          lessThanOrEqualTo(
            _landscapePhoneWindow.width -
                _landscapeCutoutInsets.right +
                _edgeToEdgeTolerance,
          ),
        );
        expect(
          contactRailRect.top,
          greaterThanOrEqualTo(
            _landscapeCutoutInsets.top - _edgeToEdgeTolerance,
          ),
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}

String? _titleText(WidgetTester tester) =>
    tester.widget<Text>(find.byKey(_selectionTitleKey)).data;

String? _exifSummaryText(WidgetTester tester) =>
    tester.widget<Text>(find.byKey(_exifSummaryKey)).data;
