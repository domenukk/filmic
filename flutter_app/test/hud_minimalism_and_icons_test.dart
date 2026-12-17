import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/services/native_share_service.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/pro_tools_hud.dart';
import 'package:filmic/src/features/viewfinder/roll_thumbnail_button.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/host_camera_platform.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(430.0, 932.0);
const double _unitPixelRatio = 1.0;
const Duration _pumpStep = Duration(milliseconds: 60);
const int _iconCanvasPx = 48;
const int _fixtureWidth = 24;
const int _fixtureHeight = 18;
const int _rgbChannels = 3;
const int _seedR = 140;
const int _seedG = 110;
const int _seedB = 82;
const int _rollCapacityExp24 = 24;
const int _staleTempBytesCount = 4096;
const MethodChannel _shareChannel =
    MethodChannel(AppConstants.cameraMethodChannel);
const String _mockLibraryChannelName = 'co.dmnk.filmic.test/s42_hud_library';
const String _mockSavedJpegUri = 'content://media/external/images/media/901234';

final class _GatedReadBlobs implements CaptureRollBlobs {
  _GatedReadBlobs(this._inner);

  final CaptureRollBlobs _inner;
  Completer<void>? readIndexGate;

  @override
  Future<Uint8List?> read(String key) async {
    if ((key == 'roll_index.json' || key == 'studio_settings.json') &&
        readIndexGate != null) {
      await readIndexGate!.future;
    }
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) => _inner.write(key, bytes);

  @override
  Future<void> move(String fromKey, String toKey) =>
      _inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) => _inner.delete(key);

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

Future<Uint8List> _rasterizeIconWidget(
  WidgetTester tester,
  Widget icon,
) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(
              width: _iconCanvasPx.toDouble(),
              height: _iconCanvasPx.toDouble(),
              child: Center(child: icon),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  final boundary =
      boundaryKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  late final Uint8List rgba;
  await tester.runAsync(() async {
    final img = await boundary.toImage(pixelRatio: _unitPixelRatio);
    final bd = await img.toByteData(format: ui.ImageByteFormat.rawRgba);
    img.dispose();
    rgba = bd!.buffer.asUint8List();
  });
  return rgba;
}

void _configurePhone(WidgetTester tester) {
  tester.view.physicalSize = _phoneViewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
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

  tearDown(() {
    NativeShareService.debugForceEnableChannel = false;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(_shareChannel, null);
  });

  group(
      'Track S42.2 Minimalist HUD, Distinct Geometric Icons & Darkroom/Storage UX',
      () {
    testWidgets(
      '1. Item 6 & Item 12 (UI): Startup RollRestoring shows calm Restoring roll… across empty states and skips fake shutter snap & stock banner flash on restore',
      (tester) async {
        _configurePhone(tester);

        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.tungsten800T);
        final rgb = Uint8List(_fixtureWidth * _fixtureHeight * _rgbChannels);
        for (var i = 0; i < rgb.length; i += _rgbChannels) {
          rgb[i] = _seedR;
          rgb[i + 1] = _seedG;
          rgb[i + 2] = _seedB;
        }
        final dev = bridge.developRgbFrame(
          rgbBytes: rgb,
          width: _fixtureWidth,
          height: _fixtureHeight,
          recipe: preset.recipe,
          stockId: preset.id,
        );
        final seedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        await tester.runAsync(() async {
          await seedStore.persistStudioSettings(
            const PersistedStudioSettings(
              activeStockId: FilmStockId.tungsten800T,
            ),
          );
          await seedStore.persist(
            CapturedFrameRecord(
              id: 'FRM-0001',
              timestampIso: 'JPEG · 800T',
              captureMode: CaptureMode.singleFilmJpeg,
              stockPreset: preset,
              recipeSnapshot: preset.recipe,
              developed: DevelopedFrameSummary.of(dev),
              shutterSpeedS: AppConstants.defaultShutterSpeedS,
              focusDistanceM: AppConstants.defaultFocusDistanceM,
              lensFocalMm: 24.0,
              capturedAt: DateTime.utc(2026, 11, 15, 12),
            ),
            dev,
          );
        });

        final gatedBlobs = _GatedReadBlobs(openCaptureRollBlobs(locations))
          ..readIndexGate = Completer<void>();
        final gatedStore = CaptureRollStore(blobs: gatedBlobs, bridge: bridge);
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            captureRollStoreProvider.overrideWithValue(gatedStore),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        // While RollRestoring and capturedRoll.isEmpty:
        expect(
          container.read(filmicStudioControllerProvider).isRollRestoring,
          isTrue,
        );
        expect(
          find.byKey(const Key('roll_thumbnail_restoring_indicator')),
          findsOneWidget,
        );

        // DarkroomEmptyRollState shows 'Restoring roll…' instead of 'No photos yet'.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();
        expect(
          find.text(StringConstants.plateRestoringRollTitle),
          findsWidgets,
        );
        expect(find.text(StringConstants.plateEmptyRollTitle), findsNothing);

        // FilmLabWorkspace mounts cleanly without stale empty-roll warnings during restore.
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pump();
        expect(find.byType(FilmLabWorkspace), findsOneWidget);
        expect(find.text(StringConstants.plateEmptyRollTitle), findsNothing);

        // Return to Viewfinder, switch to Calibration Bench, and release the restore gate:
        // Neither _startShutterSnapAnimation nor _flashStockBanner may fire!
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
        });
        await tester.pump();
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );

        gatedBlobs.readIndexGate!.complete();
        await tester.runAsync(() async {
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 120));

        expect(
          container.read(filmicStudioControllerProvider).isRollRestoring,
          isFalse,
        );
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(FilmStockId.tungsten800T),
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          hasLength(1),
        );
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
          reason:
              'Startup roll hydration must never play a fake shutter snap animation',
        );
        final bannerFinder = find.byKey(const Key('viewfinder_stock_banner'));
        expect(
          tester.widget<AnimatedOpacity>(bannerFinder).opacity,
          equals(0.0),
          reason: 'Startup restore must not flash a stock-change toast',
        );
      },
    );

    testWidgets(
      '2. Item 8 & Item 9 (UI): Minimal Leica/Fujifilm HUD, blocked shutter tap feedback, and 1-tap Rewind & Load New Roll banner',
      (tester) async {
        _configurePhone(tester);

        // First test blocked shutter tap when no camera is connected:
        final noCamContainer = createTestContainer();
        await tester.runAsync(
          () => noCamContainer
              .read(filmicStudioControllerProvider.notifier)
              .waitForPendingCaptureFlushes(),
        );
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: noCamContainer,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_pumpStep);

        expect(
          noCamContainer.read(filmicStudioControllerProvider).canReleaseShutter,
          isFalse,
        );
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();
        expect(
          noCamContainer.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusFailed>(),
          reason: 'Blocked shutter tap must emit immediate status feedback',
        );
        noCamContainer
            .read(filmicStudioControllerProvider.notifier)
            .clearFailedCaptureStatus();

        // Now test Calibration Bench HUD minimalism + strict No-Peeking roll rewind banner:
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Top plate omits lens engraving, DR x EV, and 'HIST' text; shows 1 HistogramVectorIcon.
        expect(
          find.byKey(const Key('viewfinder_rangefinder_top_plate_band')),
          findsOneWidget,
        );
        expect(find.textContaining('DR '), findsNothing);
        expect(find.text('HIST'), findsNothing);
        expect(find.byType(HistogramVectorIcon), findsOneWidget);

        // Main TopTelemetryPlate omits JPG+DNG in single-shot mode; ••• hosts capture_mode_toggle_button.
        expect(find.text('JPG+DNG'), findsNothing);
        expect(
          find.byKey(const Key('capture_mode_toggle_button')),
          findsNothing,
        );
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();
        expect(find.byType(ProToolsHudBar), findsOneWidget);
        expect(
          find.byKey(const Key('capture_mode_toggle_button')),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();

        // Gallery thumbnail shows FrameStackVectorIcon when empty and no '28'/'31' badge after digital shots.
        expect(find.byType(FrameStackVectorIcon), findsOneWidget);
        await tester.runAsync(() async {
          for (var i = 0; i < 4; i++) {
            await controller.triggerShutterCapture();
          }
        });
        await tester.pumpAndSettle();
        expect(find.byType(FrameStackVectorIcon), findsNothing);
        expect(find.byKey(const Key('exp_counter_mode_toggle')), findsNothing);
        expect(find.text('28'), findsNothing);

        // Load strict No-Peeking 24-exp Film Roll: counter shows exposuresTaken/capacity ('0' + '/24').
        controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
        await tester.runAsync(
          () => controller.loadFilmRoll(
            capacity: FilmRollCapacity.exp24,
            noPeeking: true,
          ),
        );
        await tester.pumpAndSettle();
        expect(
          find.descendant(
            of: find.byType(RollThumbnailButton),
            matching: find.text('0'),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byType(RollThumbnailButton),
            matching: find.text('/24'),
          ),
          findsOneWidget,
        );

        // Shoot all 24 frames to reach readyToRewind:
        await tester.runAsync(() async {
          for (var i = 0; i < _rollCapacityExp24; i++) {
            await controller.triggerShutterCapture();
          }
        });
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).filmRollSession.phase,
          equals(FilmRollPhase.readyToRewind),
        );
        expect(
            find.byKey(const Key('rewind_film_roll_button')), findsOneWidget);

        // Tap shutter while blocked by strict No-Peeking roll -> surfaces Rewind & Load New Roll banner!
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .showRewindRollPromptBanner,
          isTrue,
        );
        expect(find.byType(ViewfinderRewindRollBanner), findsOneWidget);
        expect(
          find.byKey(ViewfinderRewindRollBanner.actionButtonKey),
          findsOneWidget,
        );

        // Dismiss button hides the prompt cleanly, and another blocked tap brings it back.
        await tester
            .tap(find.byKey(ViewfinderRewindRollBanner.dismissButtonKey));
        await tester.pumpAndSettle();
        expect(find.byType(ViewfinderRewindRollBanner), findsNothing);

        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pumpAndSettle();
        expect(find.byType(ViewfinderRewindRollBanner), findsOneWidget);

        // 1-tap Rewind & Load New Roll develops the finished roll and loads Roll #2!
        await tester.runAsync(() async {
          final onTap = tester
              .widget<InkWell>(
                find.byKey(ViewfinderRewindRollBanner.actionButtonKey),
              )
              .onTap!;
          onTap();
          await Future<void>.delayed(_pumpStep);
        });
        await tester.pumpAndSettle();
        final nextRollState = container.read(filmicStudioControllerProvider);
        expect(nextRollState.showRewindRollPromptBanner, isFalse);
        expect(find.byType(ViewfinderRewindRollBanner), findsNothing);
        expect(nextRollState.filmRollSession.rollNumber, equals(2));
        expect(
          nextRollState.filmRollSession.phase,
          equals(FilmRollPhase.active),
        );
      },
    );

    testWidgets(
      '3. Item 10: All 7 core geometric vector icons render non-empty, pairwise-distinct glyphs with zero tray+arrow collisions',
      (tester) async {
        _configurePhone(tester);
        const iconSize = 28.0;
        final iconSpecs = <(String, Widget)>[
          (
            'ImportPhoto',
            const ImportPhotoVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
          (
            'SaveToLibrary',
            const SaveToLibraryVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
          (
            'Share',
            const ShareVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
          (
            'RawNegative',
            const RawNegativeVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
          (
            'RecipeLink',
            const RecipeLinkVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
          (
            'SettingsGear',
            const SettingsGearVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
          (
            'FrameStack',
            const FrameStackVectorIcon(
              size: iconSize,
              color: Colors.white,
            ),
          ),
        ];

        final rasters = <(String, Uint8List)>[];
        for (final (name, widget) in iconSpecs) {
          final pixels = await _rasterizeIconWidget(tester, widget);
          var litPixels = 0;
          for (var i = 0; i < pixels.length; i += 4) {
            if (pixels[i] > 16 || pixels[i + 1] > 16 || pixels[i + 2] > 16) {
              litPixels += 1;
            }
          }
          expect(
            litPixels,
            greaterThan(20),
            reason: '$name must paint visible crisp strokes',
          );
          rasters.add((name, pixels));
        }

        for (var i = 0; i < rasters.length; i++) {
          for (var j = i + 1; j < rasters.length; j++) {
            expect(
              rasters[i].$2,
              isNot(equals(rasters[j].$2)),
              reason:
                  '${rasters[i].$1} and ${rasters[j].$1} must have distinct geometric glyphs',
            );
          }
        }
      },
    );

    testWidgets(
      '4. Item 11 (UI) & Items 1e/3 (UI): Streamlined Darkroom 1-tap Share (0 library writes) + 1-tap Save (warm highlight -> ✓ Saved no-op) + Settings Delivery Format & Storage breakdown',
      (tester) async {
        _configurePhone(tester);

        NativeShareService.debugForceEnableChannel = true;
        final shareCalls = <MethodCall>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(_shareChannel, (call) async {
          shareCalls.add(call);
          return true;
        });

        const libChannel = MethodChannel(_mockLibraryChannelName);
        var librarySaveCallCount = 0;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(libChannel, (call) async {
          if (call.method == 'saveToSystemLibrary') {
            librarySaveCallCount += 1;
            return <String, Object?>{
              'saved': true,
              'savedJpegUri': _mockSavedJpegUri,
            };
          }
          return true;
        });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(libChannel, null);
        });

        final locations = createTestStorageLocations();
        // Seed a stale temp cache file so Clear Temp Cache is testable in Settings.
        final tempCapturesDir =
            Directory(joinStoragePath(locations.exportsDir, 'stale_cache'))
              ..createSync(recursive: true);
        File(joinStoragePath(tempCapturesDir.path, 'orphan.tmp'))
            .writeAsBytesSync(List<int>.filled(_staleTempBytesCount, 0x2A));

        final container = createTestContainer(
          locations: locations,
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(
              SystemPhotoLibraryService(
                platformOverride: HostCameraPlatform.android,
                controlChannelOverride: libChannel,
              ),
            ),
          ],
        );
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        final initialLibrarySaves = librarySaveCallCount;
        expect(initialLibrarySaves, equals(1));

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Photo was auto-saved cleanly at capture -> inert Saved checkmark is omitted!
        final saveBtn =
            find.byKey(const Key('darkroom_save_to_library_button'));
        final shareBtn = find.byKey(const Key('darkroom_share_button'));
        expect(saveBtn, findsNothing);
        expect(shareBtn, findsOneWidget);

        // Tapping 1-tap Share shares the photo with ZERO system library writes!
        await tester.runAsync(() async {
          final onTap = tester.widget<InkWell>(shareBtn).onTap!;
          onTap();
          await Future<void>.delayed(_pumpStep);
        });
        await tester.pumpAndSettle();
        expect(shareCalls, hasLength(1));
        expect(librarySaveCallCount, equals(initialLibrarySaves));

        // Edit the photo look -> hasUnsavedEdits becomes true and Save pill switches to warm SaveToLibraryVectorIcon!
        controller.selectFilmStock(FilmStockId.tungsten800T);
        await tester.runAsync(() async {
          await controller.redevelopSelectedCaptureWithActiveRecipe();
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .hasUnsavedEdits,
          isTrue,
        );
        expect(
          find.descendant(
            of: saveBtn,
            matching: find.byType(SaveToLibraryVectorIcon),
          ),
          findsOneWidget,
        );

        // Tap 1-tap Save -> saves in place via saveSelectedCaptureToLibrary (NOT exportSelectedCaptureBundle) and returns to ✓!
        await tester.runAsync(() async {
          final onTap = tester.widget<InkWell>(saveBtn).onTap!;
          onTap();
          await Future<void>.delayed(_pumpStep);
        });
        await tester.pumpAndSettle();
        expect(librarySaveCallCount, equals(initialLibrarySaves + 1));
        expect(
          container.read(filmicStudioControllerProvider).lastExportedBundle,
          isNull,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .hasUnsavedEdits,
          isFalse,
        );
        expect(saveBtn, findsNothing);

        // Open Settings (DiagnosticsWorkspace): verify auto-refreshed STORAGE section + Photo Format & Quality!
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump();
        await tester.runAsync(() => Future<void>.delayed(_pumpStep));
        await tester.pumpAndSettle();

        expect(find.byType(DiagnosticsWorkspace), findsOneWidget);
        expect(
          find.byKey(const Key('settings_photo_delivery_format_row')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_photo_quality_row')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_storage_section')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_storage_total_row')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_storage_raw_negatives_row')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_storage_developed_roll_row')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_storage_video_clips_row')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('settings_storage_temp_cache_row')),
          findsOneWidget,
        );

        // Toggle Photo Format to WebP and Photo Quality to Balanced 88:
        final webpPill = find.byKey(const Key('photo_delivery_format_webp'));
        await tester.ensureVisible(webpPill);
        await tester.tap(webpPill);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).photoFileFormat,
          equals(PhotoFileFormat.webp),
        );

        final balancedPill = find.byKey(const Key('photo_quality_balanced_88'));
        await tester.ensureVisible(balancedPill);
        await tester.tap(balancedPill);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .photoCompressionQuality,
          equals(PhotoQualityTier.balanced88.quality),
        );

        // Clear Temp Cache pill clears exportsDir/temp cache and updates storageBreakdown:
        final clearCacheBtn =
            find.byKey(const Key('settings_clear_temp_cache_button'));
        expect(clearCacheBtn, findsOneWidget);
        await tester.ensureVisible(clearCacheBtn);
        await tester.runAsync(() async {
          final onTap = tester.widget<InkWell>(clearCacheBtn).onTap!;
          onTap();
          await Future<void>.delayed(_pumpStep);
        });
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .storageBreakdown
              .tempAndCacheBytes,
          equals(0),
        );
      },
    );
  });
}
