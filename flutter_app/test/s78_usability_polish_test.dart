import 'dart:typed_data';

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_action_pill.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_transport_widgets.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet_widgets.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'darkroom_stack_switcher_test_support.dart'
    show loadBundledRobotoMonoFontForTest;
import 'test_support.dart';

const double _unitDpr = 1.0;
const double _gestureInsetBottom = 24.0;
const double _geomEpsilonPx = 0.5;
const double _scaleEpsilon = 0.01;
const double _sideDockWidth340 = 340.0;
const double _coverSheetWidth360 = 360.0;
const double _infoSheetHeight560 = 560.0;
const double _zeroProgress = 0.0;
const double _modifiedContrast = 1.18;
const double _pixelFoldApertureF = 1.7;
const double _pixelFoldFocalMm = 24.0;
const double _wbRedGain = 2.05;
const double _wbBlueGain = 1.48;

const int _twoVersions = 2;
const int _threeVersions = 3;
const int _singleVersion = 1;
const int _photoWidth3000 = 3000;
const int _photoHeight4000 = 4000;
const int _videoWidth1080 = 1080;
const int _videoHeight1920 = 1920;
const int _videoFps30 = 30;
const int _jpegSize2_1Mb = 2202010;
const int _dngSize9_3Mb = 9751757;
const double _processingMs = 12.0;
const int _blackLevel64 = 64;
const int _whiteLevel1023 = 1023;
const int _cetOffsetMinutes = 60;
const int _utcYear2026 = 2026;
const int _utcMonthDec = 12;
const int _utcDay1 = 1;
const int _utcHour12 = 12;
const int _utcMinute29 = 29;
const int _utcSecond50 = 50;

const Size _unfoldedViewport = Size(1104.0, 920.0);
const Size _coverPortraitViewport = Size(390.0, 844.0);
const Duration _settleDuration = Duration(milliseconds: 280);
const Duration _videoClipDuration = Duration(seconds: 77);
const Duration _shortClipElapsed = Duration(seconds: 3);

const String _videoClipId = 'VID-0036';
const String _developingVideoId = 'VID-0037';
const String _rawVideoId = 'VID-0038';
const String _recordedLogVideoId = 'VID-0039';
const String _placeholderLogVideoId = 'VID-0040';
const String _logSourceLabelHlg10 = 'HLG10';
const String _transportZeroTimecode = '0:00';
const String _transportEndTimecode = '1:17';
const String _photoFrameId = 'FRM-0041';
const String _sampleVideoCaption = '01:17 · 1080p';
const String _samplePhotoCaption = 'FRM-0041';
const String _sampleVideoPath = 'filmic_s78_test_clip.mp4';
const String _pixelMake = 'Google';
const String _pixelModel = 'Pixel Fold';
const String _cfaRggb = 'RGGB';
const String _backendCpu = 'CPU';
const String _expectedFriendlyCetText = '1 Dec 2026 · 13:29';
const String _expectedEditableCetText = '2026-12-01 13:29:50 +01:00';
const String _expectedPhotoResolution = '12.0 MP · 3000×4000 · 3:4';
const String _expectedVideoResolution = '2.1 MP · 1080×1920 · 9:16';
const String _expectedPhotoFiles = 'JPG 2.1 MB + DNG 9.3 MB';
const String _expectedHighlightRollLabel = 'Highlight Roll';
const String _expectedStackCountTwo = '2';
const String _expectedZeroPercent = '0%';
const String _sampleTimestampIso = '2026-12-01T12:29:50Z';
const String _developingRenderId = 'FRM-DEV-0002';

void _configureViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = _unitDpr;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

double _effectiveHorizontalScaleOfText(WidgetTester tester, Finder textFinder) {
  final textBox = tester.renderObject<RenderBox>(textFinder);
  final transform = textBox.getTransformTo(null);
  return transform.storage[0];
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await loadBundledRobotoMonoFontForTest();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S78 Darkroom & Film Lab usability polish', () {
    testWidgets(
      '1. ContactSheetRollCard renders [⧉ N] stack badge on stacked video clips while hiding during developing and keeping RAW badge photo-only',
      (tester) async {
        const emptySession = FilmRollSession.unloaded();
        final emptyBytes = Uint8List(0);

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Row(
                children: <Widget>[
                  ContactSheetRollCard(
                    cardKey: FilmicDarkroomKeys.contactSheetVideo(_videoClipId),
                    frameId: _videoClipId,
                    caption: _sampleVideoCaption,
                    isSelected: true,
                    isCompositeSelected: false,
                    isVideoClip: true,
                    isDeveloping: false,
                    stackRenderCount: _twoVersions,
                    onTap: () {},
                    session: emptySession,
                    previewBytes: emptyBytes,
                  ),
                  ContactSheetRollCard(
                    cardKey: FilmicDarkroomKeys.contactSheetVideo(
                      _developingVideoId,
                    ),
                    frameId: _developingVideoId,
                    caption: _sampleVideoCaption,
                    isSelected: false,
                    isCompositeSelected: false,
                    isVideoClip: true,
                    isDeveloping: true,
                    stackRenderCount: _twoVersions,
                    onTap: () {},
                    session: emptySession,
                    previewBytes: emptyBytes,
                  ),
                  ContactSheetRollCard(
                    cardKey: FilmicDarkroomKeys.contactSheetVideo(_rawVideoId),
                    frameId: _rawVideoId,
                    caption: _sampleVideoCaption,
                    isSelected: false,
                    isCompositeSelected: false,
                    isVideoClip: true,
                    isDeveloping: false,
                    isRawOnly: true,
                    stackRenderCount: _singleVersion,
                    onTap: () {},
                    session: emptySession,
                    previewBytes: emptyBytes,
                  ),
                  ContactSheetRollCard(
                    cardKey: FilmicDarkroomKeys.contactSheetItem(_photoFrameId),
                    frameId: _photoFrameId,
                    caption: _samplePhotoCaption,
                    isSelected: false,
                    isCompositeSelected: false,
                    isVideoClip: false,
                    isDeveloping: false,
                    stackRenderCount: _twoVersions,
                    onTap: () {},
                    session: emptySession,
                    previewBytes: emptyBytes,
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();

        final videoCardFinder = find.byKey(
          FilmicDarkroomKeys.contactSheetVideo(_videoClipId),
        );
        final videoBadgeFinder = find.byKey(
          FilmicDarkroomKeys.contactSheetStackBadge(_videoClipId),
        );
        expect(videoBadgeFinder, findsOneWidget);
        expect(
          find.descendant(
            of: videoBadgeFinder,
            matching: find.text(_expectedStackCountTwo),
          ),
          findsOneWidget,
        );
        final videoTopOffset = tester.getTopLeft(videoBadgeFinder).dy -
            tester.getTopLeft(videoCardFinder).dy;
        expect(
          videoTopOffset,
          closeTo(
            LayoutConstants.space4,
            _geomEpsilonPx,
          ),
        );

        // Suppressed while developing, and isRawOnly remains photo-only.
        expect(
          find.byKey(
            FilmicDarkroomKeys.contactSheetStackBadge(_developingVideoId),
          ),
          findsNothing,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.contactSheetRawOnlyBadge(_rawVideoId)),
          findsNothing,
        );

        // Stacked photo still offsets below top 35mm sprocket band.
        final photoCardFinder = find.byKey(
          FilmicDarkroomKeys.contactSheetItem(_photoFrameId),
        );
        final photoBadgeFinder = find.byKey(
          FilmicDarkroomKeys.contactSheetStackBadge(_photoFrameId),
        );
        expect(photoBadgeFinder, findsOneWidget);
        final photoTopOffset = tester.getTopLeft(photoBadgeFinder).dy -
            tester.getTopLeft(photoCardFinder).dy;
        expect(
          photoTopOffset,
          closeTo(
            LayoutConstants.contactStripSprocketHeight + LayoutConstants.space2,
            _geomEpsilonPx,
          ),
        );
      },
    );

    testWidgets(
      '2. Film Lab header displays active category text title next to < (no duplicate tab icon) and ToneCurvesPanel labels Highlight Roll',
      (tester) async {
        _configureViewport(tester, _unfoldedViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.selectWorkspace(WorkspaceTab.filmLab);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        );
        await tester.pump(_settleDuration);

        for (final section in const <FilmLabSection>[
          FilmLabSection.toneCurves,
          FilmLabSection.hslColorMixer,
          FilmLabSection.splitToning,
          FilmLabSection.grainAndOptics,
          FilmLabSection.rawSensorPreDemosaic,
        ]) {
          await tester.tap(
            find.byKey(FilmicFilmLabKeys.filmLabSection(section.code)),
          );
          await tester.pump(_settleDuration);

          final titleFinder = find.byKey(FilmicFilmLabKeys.filmLabTitle);
          expect(titleFinder, findsOneWidget);
          expect(
            tester.widget<Semantics>(titleFinder).properties.label,
            equals(section.title),
          );
          final titleTextFinder = find.descendant(
            of: titleFinder,
            matching: find.text(section.title),
          );
          expect(titleTextFinder, findsOneWidget);
          expect(
            tester.widget<Text>(titleTextFinder).style?.color,
            equals(FilmicColors.silverHalidePrimary),
          );
          expect(
            find.descendant(
              of: find.byType(FilmLabHeaderBar),
              matching: find.byType(FilmLabSectionVectorIcon),
            ),
            findsNothing,
          );
        }

        // Switch back to Tone and verify Highlight Roll dial label + Edit History title.
        await tester.tap(
          find.byKey(
            FilmicFilmLabKeys.filmLabSection(FilmLabSection.toneCurves.code),
          ),
        );
        await tester.pump(_settleDuration);
        expect(find.byType(ToneCurvesPanel), findsOneWidget);
        expect(
          FilmicFilmLabStrings.toneHighlightsLabel,
          equals(_expectedHighlightRollLabel),
        );
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.toneDialHighlights),
            matching: find.text(_expectedHighlightRollLabel),
          ),
          findsOneWidget,
        );

        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: _modifiedContrast),
        );
        await tester.pump(_settleDuration);
        await tester.longPress(
          find.byKey(FilmicFilmLabKeys.filmLabUndoButton),
        );
        await tester.pump(_settleDuration);
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabTitle),
            matching: find.text(FilmicFilmLabStrings.filmLabHistorySheetTitle),
          ),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '3. Video capture stamps utcOffsetMinutes, civil date/time renders human-friendly local form, collapsed caption shows Add caption…, and wide Resolution/Files rows render at 1.0× scale',
      (tester) async {
        final utcInstant = DateTime.utc(
          _utcYear2026,
          _utcMonthDec,
          _utcDay1,
          _utcHour12,
          _utcMinute29,
          _utcSecond50,
        );
        expect(
          DarkroomOverviewInfoSheet.formatCivilCaptureDateTime(
            utcInstant,
            utcOffsetMinutes: _cetOffsetMinutes,
          ),
          equals(_expectedFriendlyCetText),
        );
        expect(
          DarkroomOverviewInfoSheet.formatEditableCaptureDateTime(
            utcInstant,
            utcOffsetMinutes: _cetOffsetMinutes,
          ),
          equals(_expectedEditableCetText),
        );

        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier)
              ..setGpsTaggingMode(GpsTaggingMode.off)
              ..setCaptureMode(CaptureMode.video);

        await tester.runAsync(() async {
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(_shortClipElapsed);
          await controller.stopVideoCapture();
        });
        final recordedClip = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .last;
        expect(recordedClip.utcOffsetMinutes, isNotNull);
        expect(
          recordedClip.utcOffsetMinutes,
          equals(DateTime.now().timeZoneOffset.inMinutes),
        );

        // Verify collapsed '+ Add caption…' hint on narrow 360dp sheet width.
        final state = container.read(filmicStudioControllerProvider);
        final scrollCtrl = ScrollController();
        addTearDown(scrollCtrl.dispose);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: SizedBox(
                  width: _coverSheetWidth360,
                  height: _infoSheetHeight560,
                  child: DarkroomOverviewInfoSheet(
                    scrollController: scrollCtrl,
                    studioState: state,
                    controller: controller,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final expandCaptionBtn = find.byKey(
          DarkroomOverviewInfoSheet.expandCaptionButtonKey,
        );
        expect(expandCaptionBtn, findsOneWidget);
        expect(
          find.descendant(
            of: expandCaptionBtn,
            matching: find.text(StringConstants.darkroomCaptionInputHint),
          ),
          findsOneWidget,
        );
        await tester.tap(expandCaptionBtn);
        await tester.pump();
        expect(
          find.byKey(DarkroomOverviewInfoSheet.captionFieldKey),
          findsOneWidget,
        );

        // Verify wide Resolution & Files rows render at 1.0× scale in 340dp side dock.
        final preset = state.filmStockCatalog.first;
        final liveScopes = state.liveFrame!.scopes;
        final samplePhoto = CapturedFrameRecord(
          id: _photoFrameId,
          timestampIso: _sampleTimestampIso,
          capturedAt: utcInstant,
          utcOffsetMinutes: _cetOffsetMinutes,
          recipeSnapshot: preset.recipe,
          stockPreset: preset,
          captureMode: CaptureMode.singleRawDng,
          shutterSpeedS: AppConstants.defaultShutterSpeedS,
          focusDistanceM: AppConstants.defaultFocusDistanceM,
          lensFocalMm: _pixelFoldFocalMm,
          lensApertureF: _pixelFoldApertureF,
          cameraMake: _pixelMake,
          cameraModel: _pixelModel,
          rawMetadata: RawMetadataInfo(
            width: _photoWidth3000,
            height: _photoHeight4000,
            cfaPattern: _cfaRggb,
            make: _pixelMake,
            model: _pixelModel,
            wbCoeffs: Float32List.fromList(
              const <double>[_wbRedGain, 1.0, _wbBlueGain, 1.0],
            ),
            blackLevels: Uint16List.fromList(
              const <int>[
                _blackLevel64,
                _blackLevel64,
                _blackLevel64,
                _blackLevel64,
              ],
            ),
            whiteLevels: Uint16List.fromList(
              const <int>[
                _whiteLevel1023,
                _whiteLevel1023,
                _whiteLevel1023,
                _whiteLevel1023,
              ],
            ),
          ),
          developed: DevelopedFrameSummary(
            width: _photoWidth3000,
            height: _photoHeight4000,
            previewBmpBytes: Uint8List(0),
            scopes: liveScopes,
            executionBackend: _backendCpu,
            processingTimeMs: _processingMs,
            developedSizeBytes: _jpegSize2_1Mb,
            negativeSizeBytes: _dngSize9_3Mb,
          ),
        );
        final sampleVideo = VideoRollItem(
          id: _videoClipId,
          capturedAt: utcInstant,
          utcOffsetMinutes: _cetOffsetMinutes,
          videoFilePath: _sampleVideoPath,
          fileStatus: VideoClipFileStatus.placeholder,
          posterBmpBytes: Uint8List(0),
          width: _videoWidth1080,
          height: _videoHeight1920,
          fps: _videoFps30,
          duration: _videoClipDuration,
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: '',
          stockId: preset.id,
          recipeSnapshot: preset.recipe,
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: _sideDockWidth340,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    RawMetadataInspector(
                      capture: samplePhoto,
                      fallbackDngMetadata: null,
                    ),
                    RawMetadataInspector(
                      capture: null,
                      fallbackDngMetadata: null,
                      videoClip: sampleVideo,
                      videoStockLabel: preset.name,
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        expect(
          _effectiveHorizontalScaleOfText(
            tester,
            find.text(_expectedPhotoResolution),
          ),
          closeTo(1.0, _scaleEpsilon),
        );
        expect(
          _effectiveHorizontalScaleOfText(
            tester,
            find.text(_expectedPhotoFiles),
          ),
          closeTo(1.0, _scaleEpsilon),
        );
        expect(
          _effectiveHorizontalScaleOfText(
            tester,
            find.text(_expectedVideoResolution),
          ),
          closeTo(1.0, _scaleEpsilon),
        );
      },
    );

    testWidgets(
      '4. Unfolded Darkroom bottom frosted dock sits flush to screen bottom with zero scrubber seam, and developing badge is inset & suppressed behind Details drawer',
      (tester) async {
        _configureViewport(tester, _unfoldedViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setCaptureMode(CaptureMode.video);

        await tester.runAsync(() async {
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(_shortClipElapsed);
          await controller.stopVideoCapture();
        });
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: MediaQuery(
                data: const MediaQueryData(
                  size: _unfoldedViewport,
                  padding: EdgeInsets.only(bottom: _gestureInsetBottom),
                ),
                child: const Scaffold(body: DarkroomWorkspace()),
              ),
            ),
          ),
        );
        await tester.pump(_settleDuration);

        final exifFinder = find.byType(DarkroomExifAndActionsBar);
        final transportFinder = find.byType(DarkroomVideoTransportCapsule);
        expect(exifFinder, findsOneWidget);
        expect(transportFinder, findsOneWidget);

        final bottomSurfaceFinder = find.ancestor(
          of: exifFinder,
          matching: find.byType(FilmicFrostedOverlaySurface),
        );
        expect(bottomSurfaceFinder, findsOneWidget);
        expect(
          find.ancestor(
            of: transportFinder,
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
          findsOneWidget,
        );

        final surfaceRect = tester.getRect(bottomSurfaceFinder);
        final exifRect = tester.getRect(exifFinder);
        final transportRect = tester.getRect(transportFinder);
        expect(surfaceRect.left, closeTo(0.0, _geomEpsilonPx));
        expect(
          surfaceRect.right,
          closeTo(_unfoldedViewport.width, _geomEpsilonPx),
        );
        expect(
          surfaceRect.bottom,
          closeTo(_unfoldedViewport.height, _geomEpsilonPx),
        );
        expect(
          _unfoldedViewport.height - exifRect.bottom,
          closeTo(_gestureInsetBottom, _geomEpsilonPx),
        );
        expect(
          (exifRect.top - transportRect.bottom).abs(),
          lessThan(_geomEpsilonPx),
        );

        // Standalone DarkroomVideoDevelopingBadge suppresses under DarkroomVideoOverlayScope
        // and uses an inset progress indicator (zero wall-to-wall hairline border).
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(
              body: SizedBox(
                width: _coverSheetWidth360,
                child: DarkroomVideoOverlayScope(
                  suppressCenterPlayOverlay: true,
                  child: DarkroomVideoDevelopingBadge(progress: _zeroProgress),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(find.byKey(DarkroomVideoDevelopingBadge.badgeKey), findsNothing);

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(
              body: SizedBox(
                width: _coverSheetWidth360,
                child: DarkroomVideoOverlayScope(
                  suppressCenterPlayOverlay: false,
                  child: DarkroomVideoDevelopingBadge(progress: _zeroProgress),
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        final badgeRect =
            tester.getRect(find.byKey(DarkroomVideoDevelopingBadge.badgeKey));
        final indicatorRect =
            tester.getRect(find.byType(LinearProgressIndicator));
        expect(find.text(_expectedZeroPercent), findsOneWidget);
        expect(
          indicatorRect.left - badgeRect.left,
          closeTo(LayoutConstants.space14, _geomEpsilonPx),
        );
        expect(
          badgeRect.right - indicatorRect.right,
          closeTo(LayoutConstants.space14, _geomEpsilonPx),
        );

        // Portrait Darkroom suppresses embedded developing badge when Details opens.
        _configureViewport(tester, _coverPortraitViewport);
        final activeClip =
            container.read(filmicStudioControllerProvider).selectedVideoClip!;
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: DarkroomWorkspace()),
            ),
          ),
        );
        await tester.pump(_settleDuration);
        expect(activeClip.id, isNotEmpty);
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
        );
        await tester.pumpAndSettle();
        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byKey(DarkroomVideoDevelopingBadge.badgeKey), findsNothing);
      },
    );

    testWidgets(
      '4b. Unfolded/landscape Darkroom preserves transport bridge and bottom clearance for recorded 10-bit Log (isLogOnly) clips when native transport becomes ready',
      (tester) async {
        _configureViewport(tester, _unfoldedViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final preset = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog
            .first;
        final capturedAt = DateTime.utc(
          _utcYear2026,
          _utcMonthDec,
          _utcDay1,
          _utcHour12,
          _utcMinute29,
          _utcSecond50,
        );
        final recordedLogClip = VideoRollItem(
          id: _recordedLogVideoId,
          capturedAt: capturedAt,
          utcOffsetMinutes: _cetOffsetMinutes,
          videoFilePath: _sampleVideoPath,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: Uint8List(0),
          width: _videoWidth1080,
          height: _videoHeight1920,
          fps: _videoFps30,
          duration: _videoClipDuration,
          droppedFrames: 0,
          is10BitLog: true,
          logSourceLabel: _logSourceLabelHlg10,
          stockId: preset.id,
          recipeSnapshot: preset.recipe,
        );
        expect(recordedLogClip.isLogOnly, isTrue);

        controller
          ..seedVideoRollItemsForTest(
            <VideoRollItem>[recordedLogClip],
            selectedClipId: recordedLogClip.id,
          )
          ..selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: MediaQuery(
                data: const MediaQueryData(
                  size: _unfoldedViewport,
                  padding: EdgeInsets.only(bottom: _gestureInsetBottom),
                ),
                child: const Scaffold(body: DarkroomWorkspace()),
              ),
            ),
          ),
        );
        await tester.pump(_settleDuration);

        final recordedPreview = tester.widget<DarkroomVideoPreview>(
          find.byType(DarkroomVideoPreview),
        );
        final bridge = recordedPreview.transportBridge;
        expect(bridge, isNotNull);
        final expectedRecordedClearance =
            LayoutConstants.darkroomExifBarHeight +
                _gestureInsetBottom +
                kMinInteractiveDimension +
                LayoutConstants.space8;
        expect(
          recordedPreview.bottomOverlayClearance,
          closeTo(expectedRecordedClearance, _geomEpsilonPx),
        );

        final bridgeOwner = Object();
        addTearDown(() => bridge!.detachSource(bridgeOwner));
        bridge!.attachSource(
          bridgeOwner,
          () => DarkroomVideoTransportCapsule(
            playTooltip: FilmicDarkroomStrings.videoTransportPlayTooltip,
            playIconKind: VideoTransportIconKind.play,
            onTogglePlayPause: () {},
            elapsedLabel: _transportZeroTimecode,
            durationLabel: _transportEndTimecode,
            progressFraction: _zeroProgress,
            keyframeFractions: const <double>[],
            embeddedInSheet: true,
          ),
        );
        bridge.notifyPlaybackChanged();
        await tester.pump();

        final exifFinder = find.byType(DarkroomExifAndActionsBar);
        final transportFinder = find.byType(DarkroomVideoTransportCapsule);
        expect(transportFinder, findsOneWidget);
        expect(
          find.ancestor(
            of: transportFinder,
            matching: find.byType(FilmicFrostedOverlaySurface),
          ),
          findsOneWidget,
        );
        final exifRect = tester.getRect(exifFinder);
        final transportRect = tester.getRect(transportFinder);
        expect(
          (exifRect.top - transportRect.bottom).abs(),
          lessThan(_geomEpsilonPx),
        );

        // Placeholder isLogOnly clips omit extra transport clearance when no recorded file exists.
        bridge.detachSource(bridgeOwner);
        final placeholderLogClip = recordedLogClip.copyWith(
          id: _placeholderLogVideoId,
          fileStatus: VideoClipFileStatus.placeholder,
        );
        expect(placeholderLogClip.isLogOnly, isTrue);
        controller.seedVideoRollItemsForTest(
          <VideoRollItem>[placeholderLogClip],
          selectedClipId: placeholderLogClip.id,
        );
        await tester.pump(_settleDuration);

        final placeholderPreview = tester.widget<DarkroomVideoPreview>(
          find.byType(DarkroomVideoPreview),
        );
        final expectedPlaceholderClearance =
            LayoutConstants.darkroomExifBarHeight +
                _gestureInsetBottom +
                LayoutConstants.space8;
        expect(
          placeholderPreview.bottomOverlayClearance,
          closeTo(expectedPlaceholderClearance, _geomEpsilonPx),
        );
        expect(find.byType(DarkroomVideoTransportCapsule), findsNothing);
      },
    );

    testWidgets(
      '5. Long-press on Versions chip opens borderless Duplicate / Delete Version menu with Quick Undo, disabled while developing',
      (tester) async {
        _configureViewport(tester, _unfoldedViewport);
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        final firstPhoto =
            container.read(filmicStudioControllerProvider).capturedRoll.first;
        await tester.runAsync(
          () => controller.duplicateCaptureAsNewRender(
            sourceRenderId: firstPhoto.id,
          ),
        );
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        final secondPhoto = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .firstWhere((r) => r.id != firstPhoto.id);
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: DarkroomWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final chip1 = find.byKey(
          DarkroomStackSwitcherPill.renderChipKey(firstPhoto.id),
        );
        expect(chip1, findsOneWidget);

        // Long-press first photo chip -> Duplicate grows stack 2 -> 3.
        await tester.longPress(chip1);
        await tester.pumpAndSettle();
        expect(
            find.byKey(DarkroomStackSwitcherPill.chipMenuKey), findsOneWidget);
        expect(
          find.byKey(DarkroomStackSwitcherPill.chipDuplicateItemKey),
          findsOneWidget,
        );
        expect(
          find.byKey(DarkroomStackSwitcherPill.chipDeleteItemKey),
          findsOneWidget,
        );

        await tester.tap(
          find.byKey(DarkroomStackSwitcherPill.chipDuplicateItemKey),
        );
        await tester.pump();
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        await tester.pump(_settleDuration);
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(_threeVersions),
        );

        // Long-press second photo chip -> Delete Version trashes that specific renderId + Undo restores.
        final chip2 = find.byKey(
          DarkroomStackSwitcherPill.renderChipKey(secondPhoto.id),
        );
        await tester.longPress(chip2);
        await tester.pump(_settleDuration);
        await tester.tap(
          find.byKey(DarkroomStackSwitcherPill.chipDeleteItemKey),
        );
        await tester.pump();
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        await tester.pump(_settleDuration);

        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .any((r) => r.id == secondPhoto.id),
          isFalse,
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(_twoVersions),
        );
        expect(find.byType(DarkroomQuickUndoBanner), findsOneWidget);

        await tester.tap(find.byKey(DarkroomQuickUndoBanner.undoButtonKey));
        await tester.pump();
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        await tester.pump(_settleDuration);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .any((r) => r.id == secondPhoto.id),
          isTrue,
        );

        // Video stack chip long-press also supports Duplicate & Delete Version.
        controller.setCaptureMode(CaptureMode.video);
        await tester.runAsync(() async {
          await controller.startVideoCapture();
          controller.advanceRecordingElapsed(_shortClipElapsed);
          await controller.stopVideoCapture();
        });
        final vid1 = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .last;
        await tester.runAsync(
          () => controller.duplicateVideoClipAsNewRender(sourceClipId: vid1.id),
        );
        final vid2 = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .firstWhere((c) => c.id != vid1.id);
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_settleDuration);

        await tester.longPress(
          find.byKey(DarkroomStackSwitcherPill.renderChipKey(vid2.id)),
        );
        await tester.pump(_settleDuration);
        await tester.tap(
          find.byKey(DarkroomStackSwitcherPill.chipDeleteItemKey),
        );
        await tester.pump();
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        await tester.pump(_settleDuration);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedVideoClips
              .any((c) => c.id == vid2.id),
          isFalse,
        );
        expect(find.byType(DarkroomQuickUndoBanner), findsOneWidget);
        await tester.tap(find.byKey(DarkroomQuickUndoBanner.undoButtonKey));
        await tester.pump();
        await tester.runAsync(controller.waitForPendingCaptureFlushes);
        await tester.pump(_settleDuration);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedVideoClips
              .any((c) => c.id == vid2.id),
          isTrue,
        );

        // Developing variant chip disables long-press quick actions completely.
        final developingVariant = firstPhoto.copyWith(
          id: _developingRenderId,
          isDeveloping: true,
        );
        final developingStack = PhotoRollItem(
          photo: firstPhoto,
          capturedAt: firstPhoto.capturedAt ?? DateTime.now().toUtc(),
          stackRenders: <CapturedFrameRecord>[firstPhoto, developingVariant],
        );
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: DarkroomStackSwitcherPill(
                  item: developingStack,
                  selectedCapture: firstPhoto,
                  controller: controller,
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        await tester.longPress(
          find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(_developingRenderId),
          ),
        );
        await tester.pump(_settleDuration);
        expect(find.byKey(DarkroomStackSwitcherPill.chipMenuKey), findsNothing);
      },
    );
  });
}
