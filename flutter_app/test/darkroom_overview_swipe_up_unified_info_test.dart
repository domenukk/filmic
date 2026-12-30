import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_frame_style_bar.dart';
import 'package:filmic/src/features/darkroom/darkroom_location_map_card.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace_panels.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/services/gps_location_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _unitDpr = 1.0, _earthG = 9.81;
const double _flingPx = 190.0, _flingSpeed = 980.0, _hdrDragPx = 64.0;
const double _uncoveredPhotoFracX = 0.25, _uncoveredPhotoFracY = 0.20;
const double _sidewaysHighFrac = 0.72, _sidewaysLowFrac = 0.28;
const double _zurichLat = 47.3769, _zurichLon = 8.5417, _zurichAltM = 408.0;
const double _kyotoLat = 35.0116, _kyotoLon = 135.7681, _gpsEps = 1e-3;
const int _expYear = 2025, _expMonth = 10, _expDay = 14;
const int _expHour = 12, _expMin = 30, _expSec = 45, _jstOffMins = 540;
const Duration _settle = Duration(milliseconds: 240);
const Duration _redevelopPoll = Duration(milliseconds: 20);
const Duration _horizonSettleDrain = Duration(milliseconds: 950);
const Duration _clipElapsed = Duration(seconds: 5);
const int _maxRedevelopPolls = 250;

const Size _portrait390 = Size(390.0, 844.0);
const Size _landscape640 = Size(640.0, 360.0);
const Size _tablet1024 = Size(1024.0, 768.0);
const Size _desktop1440 = Size(1440.0, 900.0);

const String _editedCaption = 'Geneva Dusk Walk';
const String _kyotoDtInput = '2025-10-14 21:30:45 +09:00';
const String _expectedCivilText = '14 Oct 2025 · 21:30';
final RegExp _friendlyCivilTimestampPattern = RegExp(
  r'^\d{1,2} [A-Z][a-z]{2} \d{4} · \d{2}:\d{2}$',
);
const String _expectedStemPrefix = 'FMC_20251014_213045';
const String _invalidDtInput = '2025-02-30 99:88:77';
const String _kyotoCoordsInput = '35.0116, 135.7681';
const String _utcZuluSuffix = 'Z';
final RegExp _rawIsoTimestampPattern = RegExp(r'\dT\d');

const Key _loupeKey = Key('darkroom_loupe_gesture_detector');
const Key _exifTapKey = Key('darkroom_exif_summary_tap_target');
const Key _infoBtnKey = Key('darkroom_toggle_info_button');

Offset _screenVecForLocalDy(double localDy, int quarterTurns) =>
    switch (((quarterTurns % 4) + 4) % 4) {
      1 => Offset(-localDy, 0.0),
      2 => Offset(0.0, -localDy),
      3 => Offset(localDy, 0.0),
      _ => Offset(0.0, localDy),
    };

File _rollFile(StorageLocations loc, String id, String name) =>
    File(<String>[id, name].fold(loc.rollDir, joinStoragePath));

Future<void> _tapVisible(WidgetTester tester, Finder target) async {
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
}

Future<(ProviderContainer, StorageLocations)> _pumpStudio(
  WidgetTester tester,
  Size viewport, {
  GpsLocationSnapshot initialGps = const GpsLocationSnapshot.off(),
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitDpr;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final locations = createTestStorageLocations();
  final gpsSvc = DeterministicGpsLocationService(initial: initialGps);
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer(
      locations: locations,
      extraOverrides: <Override>[gpsLocationOverride(gpsSvc)],
    );
    await selectCalibrationBench(container);
  });
  addTearDown(container.dispose);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settle);
  return (container, locations);
}

Future<void> _waitForPhotoState(
  WidgetTester tester,
  ProviderContainer container,
  FilmicStudioController ctrl,
  bool Function(CapturedFrameRecord photo) predicate,
) async {
  await tester.runAsync(() async {
    for (var i = 0; i < _maxRedevelopPolls; i++) {
      final photo = container
          .read(filmicStudioControllerProvider)
          .selectedCapture;
      if (photo != null && predicate(photo)) {
        break;
      }
      await Future<void>.delayed(_redevelopPoll);
    }
    await ctrl.waitForPendingCaptureFlushes();
  });
  await tester.pumpAndSettle();
}

Future<void> _captureRawAndOpenDarkroom(
  WidgetTester tester,
  FilmicStudioController ctrl,
) async {
  await tester.runAsync(() async {
    ctrl.selectCaptureMode(CaptureMode.singleRawDng);
    await ctrl.triggerShutterCapture();
    await ctrl.waitForPendingCaptureFlushes();
  });
  ctrl.selectWorkspace(WorkspaceTab.darkroom);
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S52.2b Unified Overview Swipe-Up Sheet & Reversible Swipe-Down UX', () {
    testWidgets(
      '1. Swipe-up opens Overview (even from hidden chrome), swipe-down closes Overview before exiting Darkroom, header drag & EXIF tap work across viewports + deg90/deg270, and VideoRollItem swipe-up works',
      (tester) async {
        for (final vp in const <Size>[
          _portrait390,
          _landscape640,
          _tablet1024,
          _desktop1440,
        ]) {
          final (container, _) = await _pumpStudio(tester, vp);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await _captureRawAndOpenDarkroom(tester, ctrl);

          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
          // Single-tap on photo canvas hides chrome smoothly without any [⛶] circle.
          await tester.tapAt(
            Offset(
              vp.width * _uncoveredPhotoFracX,
              vp.height * _uncoveredPhotoFracY,
            ),
          );
          await tester.pump(_settle);
          for (final wrapper in tester.widgetList<FilmicAnimatedStudioChrome>(
            find.byType(FilmicAnimatedStudioChrome),
          )) {
            expect(wrapper.isHidden, isTrue);
          }

          // Swipe UP unhides chrome & opens Scopes-first Overview Info!
          await tester.fling(
            find.byKey(_loupeKey),
            const Offset(0.0, -_flingPx),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          for (final wrapper in tester.widgetList<FilmicAnimatedStudioChrome>(
            find.byType(FilmicAnimatedStudioChrome),
          )) {
            expect(wrapper.isHidden, isFalse);
          }
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
          expect(find.byType(ScopesHudPanel), findsOneWidget);
          expect(find.byType(RawMetadataInspector), findsOneWidget);
          expect(find.byType(DarkroomFilmSimQuickEditor), findsOneWidget);

          // 1st swipe DOWN on uncovered photo canvas closes Overview Info while staying in Darkroom!
          await tester.flingFrom(
            Offset(
              vp.width * _uncoveredPhotoFracX,
              vp.height * _uncoveredPhotoFracY,
            ),
            const Offset(0.0, _flingPx),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.darkroom),
          );

          // Verify Photo Border drawer opens cleanly via More menu & fits all 8 borderless tiles on 1 row on $vp!
          await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
          await tester.pumpAndSettle();
          await _tapVisible(
            tester,
            find.byKey(FilmicDarkroomKeys.darkroomTogglePhotoFrameButton),
          );
          await tester.pumpAndSettle();
          ctrl.setPhotoFramePreset(PhotoFramePreset.galleryWhite);
          await tester.pumpAndSettle();
          await tester.ensureVisible(find.byType(DarkroomFrameStyleBar));
          await tester.pumpAndSettle();
          final allFrameKeys = <Key>[
            for (final preset in PhotoFramePreset.values)
              Key('darkroom_frame_preset_${preset.name}'),
            const Key('darkroom_frame_field_film_sim'),
            const Key('darkroom_frame_field_exif'),
            const Key('darkroom_frame_field_caption'),
          ];
          final firstTop = tester.getRect(find.byKey(allFrameKeys.first)).top;
          for (final tileKey in allFrameKeys) {
            final tileRect = tester.getRect(find.byKey(tileKey));
            expect(
              tileRect.width,
              equals(LayoutConstants.minTouchTargetSize),
              reason: '$tileKey must preserve 44dp touch target on $vp',
            );
            expect(
              tileRect.top,
              equals(firstTop),
              reason:
                  'All 8 DarkroomFrameStyleBar tiles must fit on 1 row on $vp',
            );
          }
          ctrl.setPhotoFramePreset(PhotoFramePreset.off);
          await tester.tap(
            find.byKey(const Key('darkroom_close_active_drawer_button')),
          );
          await tester.pumpAndSettle();

          // Tapping EXIF summary opens Overview; dragging down on sheet header closes it!
          await tester.tap(find.byKey(_exifTapKey));
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);

          await tester.drag(
            find.byKey(DarkroomInfoInspectorHeaderAndBody.headerDragKey),
            const Offset(0.0, _hdrDragPx),
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.darkroom),
          );

          // 2nd swipe DOWN dismisses Darkroom back to Viewfinder!
          await tester.fling(
            find.byKey(_loupeKey),
            const Offset(0.0, _flingPx),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          await tester.pump(_horizonSettleDrain);
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.viewfinder),
          );
          expect(tester.takeException(), isNull);
        }

        // Sideways-rotated phone (`CaptureOrientation.deg90` & `deg270`) + VideoRollItem!
        final (sideC, _) = await _pumpStudio(tester, _portrait390);
        final sideCtrl = sideC.read(filmicStudioControllerProvider.notifier);
        await _captureRawAndOpenDarkroom(tester, sideCtrl);

        for (final gx in const <double>[_earthG, -_earthG]) {
          sideCtrl.updateGravity(
            GravityVector(x: gx, y: 0.0, z: 0.0, source: GravitySource.gravity),
          );
          await tester.pumpAndSettle();
          final turns = sideC
              .read(filmicStudioControllerProvider)
              .captureOrientation
              .sidewaysGalleryQuarterTurns;
          expect(turns.abs(), equals(1));

          final sidewaysPt = turns > 0
              ? Offset(
                  _portrait390.width * _sidewaysHighFrac,
                  _portrait390.height * _sidewaysLowFrac,
                )
              : Offset(
                  _portrait390.width * _sidewaysLowFrac,
                  _portrait390.height * _sidewaysHighFrac,
                );
          await tester.flingFrom(
            sidewaysPt,
            _screenVecForLocalDy(-_flingPx, turns),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);

          await tester.flingFrom(
            sidewaysPt,
            _screenVecForLocalDy(_flingPx, turns),
            _flingSpeed,
          );
          await tester.pumpAndSettle();
          expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
          expect(
            sideC.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.darkroom),
          );
        }

        // Reset upright and verify VideoRollItem swipe-up + inline look edit + reversible swipe-down!
        sideCtrl.updateGravity(
          const GravityVector(
            x: 0.0,
            y: -_earthG,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.runAsync(() async {
          sideCtrl.setCaptureMode(CaptureMode.video);
          await sideCtrl.startVideoCapture();
          sideCtrl.advanceRecordingElapsed(_clipElapsed);
          await sideCtrl.stopVideoCapture();
        });
        sideCtrl.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        final poster = find.byKey(DarkroomVideoPreview.posterKey);
        expect(poster, findsOneWidget);
        expect(find.byKey(_infoBtnKey), findsOneWidget);

        await tester.fling(poster, const Offset(0.0, -_flingPx), _flingSpeed);
        await tester.pumpAndSettle();
        expect(find.byType(DarkroomOverviewInfoSheet), findsOneWidget);
        expect(find.byKey(RawMetadataInspector.videoTableKey), findsOneWidget);
        expect(find.byType(DarkroomFilmSimQuickEditor), findsOneWidget);
        expect(find.byType(DarkroomFrameStyleBar), findsNothing);
        await _tapVisible(
          tester,
          find.byKey(DarkroomOverviewInfoSheet.expandLocationButtonKey),
        );
        await tester.pumpAndSettle();
        expect(find.byType(DarkroomLocationMapCard), findsOneWidget);

        await _tapVisible(
          tester,
          find.byKey(
            DarkroomFilmSimQuickEditor.stockPillKey(FilmStockId.fadedNewsprint),
          ),
        );
        await tester.runAsync(sideCtrl.waitForPendingCaptureFlushes);
        await tester.pumpAndSettle();
        expect(
          sideC.read(filmicStudioControllerProvider).selectedVideoClip!.stockId,
          equals(FilmStockId.fadedNewsprint),
        );

        await tester.flingFrom(
          Offset(
            _portrait390.width * _uncoveredPhotoFracX,
            _portrait390.height * _uncoveredPhotoFracY,
          ),
          const Offset(0.0, _flingPx),
          _flingSpeed,
        );
        await tester.pumpAndSettle();
        expect(find.byType(DarkroomOverviewInfoSheet), findsNothing);
        expect(
          sideC.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );

        await tester.fling(poster, const Offset(0.0, _flingPx), _flingSpeed);
        await tester.pumpAndSettle();
        await tester.pump(_horizonSettleDrain);
        expect(
          sideC.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );
      },
    );

    testWidgets(
      '2. Inline Film Simulation, Push/Pull & Photo Frame editing in Overview re-develops in place without mutating camera activeStockId and supports Quick Undo + Fine-Tune',
      (tester) async {
        final (container, _) = await _pumpStudio(tester, _tablet1024);
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..selectFilmStock(FilmStockId.chrome64);
        await _captureRawAndOpenDarkroom(tester, ctrl);

        await tester.tap(find.byKey(_infoBtnKey));
        await tester.pumpAndSettle();

        String? textOf(Key k) => tester.widget<Text>(find.byKey(k)).data;
        FilmicStudioState state() =>
            container.read(filmicStudioControllerProvider);

        expect(
          textOf(DarkroomFilmSimQuickEditor.activeStockLabelKey),
          equals('Chrome 64'),
        );
        expect(
          textOf(DarkroomFilmSimQuickEditor.recipeSummaryLabelKey),
          isNotEmpty,
        );

        await _tapVisible(
          tester,
          find.byKey(
            DarkroomFilmSimQuickEditor.stockPillKey(FilmStockId.tungsten800T),
          ),
        );
        await _waitForPhotoState(
          tester,
          container,
          ctrl,
          (p) => p.stockPreset.id == FilmStockId.tungsten800T,
        );

        expect(state().activeStockId, equals(FilmStockId.chrome64));
        expect(
          state().selectedCapture!.stockPreset.id,
          equals(FilmStockId.tungsten800T),
        );
        expect(find.byType(DarkroomQuickUndoBanner), findsOneWidget);
        expect(find.byType(DarkroomFrameStyleBar), findsNothing);
        expect(
          tester.getTopLeft(find.byType(ScopesHudPanel)).dy,
          lessThan(tester.getTopLeft(find.byType(RawMetadataInspector)).dy),
        );

        await tester.tap(find.byKey(DarkroomQuickUndoBanner.undoButtonKey));
        await _waitForPhotoState(
          tester,
          container,
          ctrl,
          (p) => p.stockPreset.id == FilmStockId.chrome64,
        );

        expect(
          state().selectedCapture!.stockPreset.id,
          equals(FilmStockId.chrome64),
        );
        expect(
          state().selectedCapture!.pushPullStop,
          equals(FilmPushPullStop.boxSpeed),
        );

        await _tapVisible(
          tester,
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
        );
        await tester.pumpAndSettle();
        expect(state().activeWorkspace, equals(WorkspaceTab.filmLab));
        expect(state().filmLabGradesSelectedPhoto, isTrue);
      },
    );

    testWidgets(
      '3. Inline editable Caption, Civil Date/Time & Interactive Location Map guard all keyboard shortcuts and persist immediately to framed border & disk EXIF/XMP',
      (tester) async {
        const zurich = GpsCoordinates(
          latitudeDeg: _zurichLat,
          longitudeDeg: _zurichLon,
          altitudeM: _zurichAltM,
        );
        final (container, locations) = await _pumpStudio(
          tester,
          _tablet1024,
          initialGps: const GpsLocationSnapshot.locked(zurich),
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..setPhotoFramePreset(PhotoFramePreset.galleryWhite);
        const bridge = FilmicBridgeService();
        await _captureRawAndOpenDarkroom(tester, ctrl);

        final capId = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .id;
        await tester.tap(find.byKey(_infoBtnKey));
        await tester.pumpAndSettle();

        final initCivil = tester
            .widget<Text>(
              find.byKey(DarkroomOverviewInfoSheet.civilDateTimeTextKey),
            )
            .data!;
        expect(_friendlyCivilTimestampPattern.hasMatch(initCivil), isTrue);
        expect(
          initCivil,
          isNot(contains(StringConstants.darkroomCivilUtcPrefix)),
        );
        expect(_rawIsoTimestampPattern.hasMatch(initCivil), isFalse);
        expect(initCivil.endsWith(_utcZuluSuffix), isFalse);

        final insp = find.byType(RawMetadataInspector);
        for (final lbl in <String>[
          StringConstants.rawInspectorExposureBiasLabel,
          StringConstants.rawInspectorFocusLabel,
          StringConstants.rawInspectorLensLabel,
        ]) {
          expect(
            find.descendant(of: insp, matching: find.text(lbl)),
            findsOneWidget,
          );
        }
        expect(
          find.descendant(of: insp, matching: find.text('Location')),
          findsNothing,
        );

        CallbackShortcuts ancestorShortcutsOf(Finder target) =>
            tester.widget<CallbackShortcuts>(
              find.ancestor(
                of: target,
                matching: find.byType(CallbackShortcuts),
              ),
            );

        Future<void> verifyGuard(Finder field) async {
          await _tapVisible(tester, field);
          await tester.pump();
          final editableFinder = find.descendant(
            of: field,
            matching: find.byType(EditableText),
          );
          final initialText = tester
              .widget<EditableText>(editableFinder)
              .controller
              .text;
          final scrollableState = Scrollable.maybeOf(tester.element(field));
          final savedScrollOffset = scrollableState?.position.pixels;
          expect(FilmicCameraApp.isTextInputActive(), isTrue);
          expect(ancestorShortcutsOf(field).bindings, isEmpty);

          FocusManager.instance.primaryFocus?.unfocus();
          await tester.pumpAndSettle();
          expect(FilmicCameraApp.isTextInputActive(), isFalse);
          expect(ancestorShortcutsOf(field).bindings, isNotEmpty);

          await _tapVisible(tester, field);
          await tester.pump();
          expect(FilmicCameraApp.isTextInputActive(), isTrue);
          expect(ancestorShortcutsOf(field).bindings, isEmpty);

          for (final k in const <LogicalKeyboardKey>[
            LogicalKeyboardKey.backspace,
            LogicalKeyboardKey.delete,
            LogicalKeyboardKey.space,
            LogicalKeyboardKey.keyC,
            LogicalKeyboardKey.keyV,
          ]) {
            await tester.sendKeyEvent(k);
            await tester.pump();
          }
          // Tab and F are guarded from hiding studio chrome while editing text.
          await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
          await tester.pump();
          await tester.sendKeyEvent(LogicalKeyboardKey.tab);
          await tester.pump();
          final cur = container.read(filmicStudioControllerProvider);
          expect(cur.activeWorkspace, equals(WorkspaceTab.darkroom));
          expect(cur.trashedRoll, isEmpty);
          for (final wrapper in tester.widgetList<FilmicAnimatedStudioChrome>(
            find.byType(FilmicAnimatedStudioChrome),
          )) {
            expect(wrapper.isHidden, isFalse);
          }
          if (scrollableState != null &&
              savedScrollOffset != null &&
              scrollableState.position.pixels != savedScrollOffset) {
            scrollableState.position.jumpTo(savedScrollOffset);
            await tester.pump();
          }
          await _tapVisible(tester, field);
          await tester.pumpAndSettle();
          expect(ancestorShortcutsOf(field).bindings, isEmpty);
          if (tester.widget<EditableText>(editableFinder).controller.text !=
              initialText) {
            await tester.enterText(field, initialText);
            await tester.pumpAndSettle();
          }
        }

        // (a) Caption guard + save
        final expandCapBtn = find.byKey(
          DarkroomOverviewInfoSheet.expandCaptionButtonKey,
        );
        if (expandCapBtn.evaluate().isNotEmpty) {
          await _tapVisible(tester, expandCapBtn);
          await tester.pumpAndSettle();
        }
        final capField = find.byKey(DarkroomOverviewInfoSheet.captionFieldKey);
        await verifyGuard(capField);
        await tester.enterText(capField, _editedCaption);
        await tester.pump();
        final saveCapBtn = find.byKey(
          DarkroomOverviewInfoSheet.saveCaptionButtonKey,
        );
        expect(saveCapBtn, findsOneWidget);
        await tester.ensureVisible(saveCapBtn);
        await tester.pumpAndSettle();
        await tester.runAsync(() => tester.tap(saveCapBtn));
        await tester.runAsync(ctrl.waitForPendingCaptureFlushes);
        await tester.pumpAndSettle();

        // (b) Date/Time guard + validation error + civil update
        await tester.tap(
          find.byKey(DarkroomOverviewInfoSheet.editDateTimeButtonKey),
        );
        await tester.pump();
        final dtField = find.byKey(DarkroomOverviewInfoSheet.dateTimeFieldKey);
        await verifyGuard(dtField);

        await tester.enterText(dtField, _invalidDtInput);
        await tester.tap(
          find.byKey(DarkroomOverviewInfoSheet.applyDateTimeButtonKey),
        );
        await tester.pump();
        expect(
          find.byKey(DarkroomOverviewInfoSheet.dateTimeErrorTextKey),
          findsOneWidget,
        );

        await tester.enterText(dtField, _kyotoDtInput);
        await tester.runAsync(
          () => tester.tap(
            find.byKey(DarkroomOverviewInfoSheet.applyDateTimeButtonKey),
          ),
        );
        await tester.runAsync(ctrl.waitForPendingCaptureFlushes);
        await tester.pumpAndSettle();
        expect(
          find.byKey(DarkroomOverviewInfoSheet.dateTimeErrorTextKey),
          findsNothing,
        );
        expect(
          tester
              .widget<Text>(
                find.byKey(DarkroomOverviewInfoSheet.civilDateTimeTextKey),
              )
              .data,
          equals(_expectedCivilText),
        );
        expect(
          find.byKey(DarkroomOverviewInfoSheet.fileStemTextKey),
          findsNothing,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .effectiveExportBasename,
          startsWith(_expectedStemPrefix),
        );

        // (c) Location Map: enter edit mode (since tagged map tap opens Maps), tap-to-pin, text input, Use GPS, and Clear!
        final editLocBtn = find.byKey(
          DarkroomLocationMapCard.editLocationButtonKey,
        );
        await _tapVisible(tester, editLocBtn);
        await tester.pump();
        final mapCanvas = find.byKey(DarkroomLocationMapCard.mapCanvasKey);
        await tester.ensureVisible(mapCanvas);
        await tester.pump();
        await tester.tapAt(tester.getCenter(mapCanvas));
        await tester.pump();

        final locField = find.byKey(DarkroomLocationMapCard.locationFieldKey);
        await verifyGuard(locField);
        final applyLocBtn = find.byKey(
          DarkroomLocationMapCard.applyLocationButtonKey,
        );
        await tester.ensureVisible(applyLocBtn);
        await tester.pump();
        await tester.runAsync(() => tester.tap(applyLocBtn));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).selectedCapture!.gps,
          isNotNull,
        );

        await _tapVisible(tester, editLocBtn);
        await tester.pump();
        await tester.enterText(locField, _kyotoCoordsInput);
        await tester.ensureVisible(applyLocBtn);
        await tester.pump();
        await tester.runAsync(() => tester.tap(applyLocBtn));
        await tester.pumpAndSettle();
        final kyotoGps = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!
            .gps!;
        expect(kyotoGps.latitudeDeg, closeTo(_kyotoLat, _gpsEps));
        expect(kyotoGps.longitudeDeg, closeTo(_kyotoLon, _gpsEps));

        await _tapVisible(tester, editLocBtn);
        await tester.pump();
        final useGpsBtn = find.byKey(
          DarkroomLocationMapCard.useCurrentGpsButtonKey,
        );
        await tester.ensureVisible(useGpsBtn);
        await tester.pump();
        await tester.runAsync(() => tester.tap(useGpsBtn));
        await tester.runAsync(ctrl.waitForPendingCaptureFlushes);
        await tester.pumpAndSettle();

        final updated = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(updated.userCaption, equals(_editedCaption));
        expect(
          updated.capturedAt,
          equals(
            DateTime.utc(
              _expYear,
              _expMonth,
              _expDay,
              _expHour,
              _expMin,
              _expSec,
            ),
          ),
        );
        expect(updated.utcOffsetMinutes, equals(_jstOffMins));
        expect(updated.gps!.latitudeDeg, closeTo(_zurichLat, _gpsEps));
        expect(updated.gps!.longitudeDeg, closeTo(_zurichLon, _gpsEps));

        final spec = container
            .read(filmicStudioControllerProvider)
            .photoFrameConfig
            .buildSpecForCapture(updated, defaultRollNumber: 0);
        expect(spec.captionLabel, equals(_editedCaption));

        late final Uint8List diskJpeg, diskDng;
        await tester.runAsync(() async {
          diskJpeg = _rollFile(
            locations,
            capId,
            StorageConstants.rollDevelopedFileName,
          ).readAsBytesSync();
          diskDng = _rollFile(
            locations,
            capId,
            StorageConstants.rollNegativeFileName,
          ).readAsBytesSync();
        });
        expect(bridge.extractPhotoUserCaption(diskJpeg), _editedCaption);
        expect(bridge.extractPhotoUserCaption(diskDng), _editedCaption);
        final parsedExif = FmcExifParser.parse(diskJpeg);
        expect(parsedExif.utcOffsetMinutes, equals(_jstOffMins));
        expect(parsedExif.gps!.latitudeDeg, closeTo(_zurichLat, _gpsEps));
        expect(
          latin1.decode(diskDng, allowInvalid: true),
          contains('filmic:GpsIso6709='),
        );

        final clearBtn = find.byKey(
          DarkroomLocationMapCard.clearLocationButtonKey,
        );
        await tester.ensureVisible(clearBtn);
        await tester.pump();
        await tester.runAsync(() => tester.tap(clearBtn));
        await tester.runAsync(ctrl.waitForPendingCaptureFlushes);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).selectedCapture!.gps,
          isNull,
        );
        late final Uint8List clearedJpeg;
        await tester.runAsync(() async {
          clearedJpeg = _rollFile(
            locations,
            capId,
            StorageConstants.rollDevelopedFileName,
          ).readAsBytesSync();
        });
        expect(FmcExifParser.parse(clearedJpeg).gps, isNull);
        expect(tester.takeException(), isNull);
      },
    );
  });
}
