import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/utils/photo_metadata_stripper.dart';
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/features/film_lab/film_lab_lut_library_shelf.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/viewfinder/capture_format_menu.dart';
import 'package:filmic/src/features/viewfinder/pro_av_hud_controls.dart';
import 'package:filmic/src/features/viewfinder/video_recording_hud_bar.dart';
import 'package:filmic/src/rust/api.dart' show LiveViewfinderFrame;
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

FrameScopes _emptyScopes() => FrameScopes(
  lumaHistogram: Uint32List(256),
  redHistogram: Uint32List(256),
  greenHistogram: Uint32List(256),
  blueHistogram: Uint32List(256),
  waveformColumns: const <WaveformColumn>[],
  shadowClippingRatio: 0.0,
  highlightClippingRatio: 0.0,
  meanLumaIre: 45.0,
  dynamicRangeStops: 6.0,
  focusSharpnessScore: 10.0,
  estimatedTemperatureK: 5500.0,
  estimatedTint: 0.0,
  vectorscopeBins: Float32List(0),
  rgbParadeBins: Float32List(0),
);

LiveViewfinderFrame _dummyLiveFrame(int tag) => LiveViewfinderFrame(
  width: 4,
  height: 4,
  gradedBmpBytes: Uint8List.fromList(<int>[tag, 0, 0, 0]),
  ungradedBmpBytes: Uint8List.fromList(<int>[0, tag, 0, 0]),
  scopes: _emptyScopes(),
  executionBackend: 'Test',
  processingTimeMs: 1.0,
);

String _sampleWarmCubeLut() => '''
TITLE "Amber Test"
LUT_3D_SIZE 2
0.000000 0.000000 0.000000
1.000000 0.100000 0.000000
0.100000 0.900000 0.000000
1.000000 0.900000 0.000000
0.000000 0.000000 0.800000
1.000000 0.100000 0.800000
0.100000 0.900000 0.800000
1.000000 0.950000 0.850000
''';

Uint8List _buildSyntheticJpegWithExifIccAndCom() {
  final out = BytesBuilder();
  out.add(const <int>[0xFF, 0xD8]); // SOI
  // APP1 EXIF/GPS (should be stripped)
  final exifPayload = Uint8List.fromList('Exif\x00\x00GPS_SECRET'.codeUnits);
  final app1Len = exifPayload.length + 2;
  out.add(<int>[0xFF, 0xE1, (app1Len >> 8) & 0xFF, app1Len & 0xFF]);
  out.add(exifPayload);
  // APP2 ICC_PROFILE (must be preserved)
  final iccPayload = Uint8List.fromList('ICC_PROFILE\x00P3DATA'.codeUnits);
  final app2Len = iccPayload.length + 2;
  out.add(<int>[0xFF, 0xE2, (app2Len >> 8) & 0xFF, app2Len & 0xFF]);
  out.add(iccPayload);
  // COM marker (should be stripped)
  final comPayload = Uint8List.fromList('FILMIC-BORDER:TEST'.codeUnits);
  final comLen = comPayload.length + 2;
  out.add(<int>[0xFF, 0xFE, (comLen >> 8) & 0xFF, comLen & 0xFF]);
  out.add(comPayload);
  // SOS + scan payload + EOI (must be preserved)
  out.add(const <int>[0xFF, 0xDA, 0x00, 0x04, 0x11, 0x22, 0x33, 0xFF, 0xD9]);
  return out.takeBytes();
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('S67 Riverpod workspace selectors', () {
    test(
      'high-frequency liveFrame and IMU updates do not invalidate Diagnostics, Recipe Studio, Darkroom, or Photo-mode Film Lab slices',
      () {
        final container = createTestContainer();

        final base = container
            .read(filmicStudioControllerProvider)
            .copyWith(
              filmLabGradesSelectedPhoto: true,
              liveFrame: _dummyLiveFrame(1),
            );
        final nextTick = base.copyWith(
          liveFrame: _dummyLiveFrame(2),
          horizonRollDegrees: 7.25,
          gyroMotionMagnitude: 1.4,
          simulationTimeSec: base.simulationTimeSec + 0.033,
          rangefinderPatch: const RangefinderPatchState(
            offsetNorm: 0.25,
            currentSharpness: 42.0,
            peakSharpness: 60.0,
            aligned: false,
          ),
        );

        expect(
          FilmicStudioWorkspaceSelectorsX.selectDiagnosticsSlice(base),
          equals(
            FilmicStudioWorkspaceSelectorsX.selectDiagnosticsSlice(nextTick),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectRecipeStudioSlice(base),
          equals(
            FilmicStudioWorkspaceSelectorsX.selectRecipeStudioSlice(nextTick),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(base),
          equals(FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(nextTick)),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(base),
          equals(FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(nextTick)),
        );
        // Viewfinder MUST update on liveFrame tick!
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(nextTick),
            ),
          ),
        );
        // Live-mode Film Lab MUST update on liveFrame tick!
        final liveFilmLabA = base.copyWith(filmLabGradesSelectedPhoto: false);
        final liveFilmLabB = nextTick.copyWith(
          filmLabGradesSelectedPhoto: false,
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(liveFilmLabA),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(liveFilmLabB),
            ),
          ),
        );
      },
    );
  });

  group('S67 PhotoMetadataStripper & .cube LUT mix', () {
    test(
      'strips JPEG APP1 EXIF/GPS and COM while preserving APP2 ICC and scan',
      () {
        final jpeg = _buildSyntheticJpegWithExifIccAndCom();
        final stripped = PhotoMetadataStripper.stripForShare(jpeg);
        final text = String.fromCharCodes(stripped);

        expect(stripped[0], 0xFF);
        expect(stripped[1], 0xD8);
        expect(text.contains('GPS_SECRET'), isFalse);
        expect(text.contains('FILMIC-BORDER'), isFalse);
        expect(text.contains('ICC_PROFILE'), isTrue);
        expect(text.contains('P3DATA'), isTrue);
        expect(stripped.sublist(stripped.length - 2), const <int>[0xFF, 0xD9]);
      },
    );

    test('blends .cube 3D LUT toward identity at 0% and 50%', () {
      final src = _sampleWarmCubeLut();
      final atZero = blendCubeLutTextStrength(src, 0.0);
      expect(atZero, contains('1.000000 0.000000 0.000000'));
      expect(atZero, contains('0.000000 1.000000 0.000000'));
      expect(atZero, contains('1.000000 1.000000 1.000000'));

      final atHalf = blendCubeLutTextStrength(src, 0.5);
      expect(atHalf, contains('1.000000 0.050000 0.000000'));
      expect(atHalf, contains('1.000000 0.975000 0.925000'));

      final atFull = blendCubeLutTextStrength(src, 1.0);
      expect(atFull, equals(src));
    });
  });

  group('S67 Pro Studio controller & Pro-AV HUD', () {
    test(
      'Darkroom Copy/Paste Look, Strip-Metadata toggle, and Pro Video angle lock',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.setShareMetadataPolicy(ShareMetadataPolicy.stripAll);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .proStudioPrefs
              .shareMetadataPolicy,
          ShareMetadataPolicy.stripAll,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .proStudioPrefs
              .stripMetadataOnShare,
          isTrue,
        );

        // Shutter angle lock 180° at 24 fps -> 1/48 s; switching to 60 fps -> 1/120 s.
        controller.setProVideoFrameRate(ProVideoFrameRate.fps24);
        controller.setProVideoShutterAngle(ProVideoShutterAngle.deg180);
        expect(
          container.read(filmicStudioControllerProvider).shutterSpeedS,
          closeTo(1.0 / 48.0, 1e-5),
        );
        controller.setProVideoFrameRate(ProVideoFrameRate.fps60);
        expect(
          container.read(filmicStudioControllerProvider).shutterSpeedS,
          closeTo(1.0 / 120.0, 1e-5),
        );

        // Persistent .cube LUT library round-trip & mix strength.
        final summary = await controller.saveAndApplyCustomCubeLut(
          _sampleWarmCubeLut(),
        );
        expect(summary, isNotNull);
        expect(summary!.dimension, 2);
        final savedLuts = container
            .read(filmicStudioControllerProvider)
            .savedCubeLuts;
        expect(savedLuts, isNotEmpty);
        await controller.setCustomLutMixStrength(0.5);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .proStudioPrefs
              .customLutMixStrength,
          closeTo(0.5, 1e-6),
        );
        controller.deleteSavedCubeLut(savedLuts.first.id);
        expect(
          container.read(filmicStudioControllerProvider).activeSavedCubeLutId,
          isNull,
        );

        // Darkroom Copy/Paste Look across two synthetic captures.
        controller.selectFilmStock(FilmStockId.vivid400);
        await controller.triggerShutterCapture();
        controller.selectFilmStock(FilmStockId.classicBw);
        await controller.triggerShutterCapture();
        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(roll.length, greaterThanOrEqualTo(2));

        controller.selectCapturedFrame(0);
        expect(controller.copySelectedCaptureLook(), isTrue);
        final copied = container
            .read(filmicStudioControllerProvider)
            .copiedDarkroomLook;
        expect(copied, isNotNull);
        expect(copied!.stockId, FilmStockId.classicBw);

        final pastedCount = await controller.pasteLookToCaptures(<String>[
          roll[1].id,
        ]);
        expect(pastedCount, 1);
        final updatedSecond = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .firstWhere((r) => r.id == roll[1].id);
        expect(updatedSecond.stockPreset.id, FilmStockId.classicBw);
      },
    );

    testWidgets(
      'VideoRecordingHudBar renders capability-gated Pro-AV controls and fixed-width tabular dBFS VU meter',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectCaptureMode(CaptureMode.video);
        controller.updateLiveAudioTelemetry(
          LiveAudioLevelTelemetry.fromLinearAmplitude(
            rmsLinear: 0.25,
            peakLinear: 0.5,
          ),
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: Center(
                  child: Consumer(
                    builder: (context, ref, _) => VideoRecordingHudBar(
                      studioState: ref.watch(filmicStudioControllerProvider),
                      controller: controller,
                    ),
                  ),
                ),
              ),
            ),
          ),
        );

        expect(
          find.byKey(FilmicViewfinderKeys.proVideoFpsChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proVideoShutterAngleChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proVideoStabilizationChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proAudioInputModeChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proAudioVuMeter),
          findsOneWidget,
        );

        // Width of fixed-width VU meter stays constant even as telemetry shifts to clipping!
        final initialWidth = tester
            .getSize(find.byKey(FilmicViewfinderKeys.proAudioVuMeter))
            .width;
        controller.updateLiveAudioTelemetry(
          const LiveAudioLevelTelemetry(
            rmsDbfs: -2.0,
            peakDbfs: -0.2,
            isClipping: true,
          ),
        );
        await tester.pump();
        final clipWidth = tester
            .getSize(find.byKey(FilmicViewfinderKeys.proAudioVuMeter))
            .width;
        expect(clipWidth, equals(initialWidth));

        // Capability gating hides unsupported stabilization on live hardware without OIS/EIS.
        final gatedState = container
            .read(filmicStudioControllerProvider)
            .copyWith(
              feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
              hardwareCapabilities: const HardwareCameraCapabilities(
                hasCameraHardware: true,
                supportsRawSensor: false,
                deviceMake: 'Test',
                deviceModel: 'BasicCam',
                cfaPattern: HardwareCameraCapabilities.noCfaPattern,
                lensFacing: CameraLensFacing.back,
                sensorOrientation: SensorMountOrientation.deg90,
                rawResolutionMode: RawResolutionMode.standard,
                maxVideoFps: 30,
                supportsOpticalStabilization: false,
                supportsVideoStabilization: false,
              ),
            );
        expect(
          ProVideoHudControlRow.supportedStabilizationModesFor(gatedState),
          const <VideoStabilizationMode>[VideoStabilizationMode.off],
        );
        expect(
          ProVideoHudControlRow.supportedFrameRatesFor(gatedState),
          isNot(contains(ProVideoFrameRate.fps60)),
        );
      },
    );

    testWidgets(
      'CaptureFormatSheet surfaces ProVideoHudControlRow in video mode and updates ProStudioPreferences',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        Widget buildSheet() => UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            home: Scaffold(
              body: Center(
                child: Consumer(
                  builder: (context, ref, _) {
                    final state = ref.watch(filmicStudioControllerProvider);
                    return CaptureFormatSheet(
                      studioState: state,
                      onSelectCaptureMode: controller.setCaptureMode,
                      onReturnToSinglePhoto: controller.returnToSinglePhotoMode,
                      onToggleLogRecording: controller.toggleLogRecording,
                      onSelectProVideoFrameRate:
                          controller.setProVideoFrameRate,
                      onSelectProVideoShutterAngle:
                          controller.setProVideoShutterAngle,
                      onSelectVideoStabilizationMode:
                          controller.setVideoStabilizationMode,
                      onSelectProAudioInputMode:
                          controller.setProAudioInputMode,
                    );
                  },
                ),
              ),
            ),
          ),
        );

        await tester.pumpWidget(buildSheet());
        // Photo mode must keep ProVideoHudControlRow hidden.
        expect(find.byType(ProVideoHudControlRow), findsNothing);

        // Switching to CaptureMode.video surfaces ProVideoHudControlRow inside CaptureFormatSheet.
        controller.setCaptureMode(CaptureMode.video);
        await tester.pump();
        expect(find.byType(ProVideoHudControlRow), findsOneWidget);
        expect(
          find.byKey(FilmicViewfinderKeys.proVideoFpsChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proVideoShutterAngleChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proVideoStabilizationChip),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.proAudioInputModeChip),
          findsOneWidget,
        );

        final initialPrefs = container
            .read(filmicStudioControllerProvider)
            .proStudioPrefs;

        await tester.tap(find.byKey(FilmicViewfinderKeys.proVideoFpsChip));
        await tester.pump();
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.proVideoShutterAngleChip),
        );
        await tester.pump();
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.proVideoStabilizationChip),
        );
        await tester.pump();
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.proAudioInputModeChip),
        );
        await tester.pump();

        final updatedPrefs = container
            .read(filmicStudioControllerProvider)
            .proStudioPrefs;
        expect(
          updatedPrefs.proVideoFrameRate,
          isNot(equals(initialPrefs.proVideoFrameRate)),
        );
        expect(
          updatedPrefs.proVideoShutterAngle,
          isNot(equals(initialPrefs.proVideoShutterAngle)),
        );
        expect(
          updatedPrefs.videoStabilizationMode,
          isNot(equals(initialPrefs.videoStabilizationMode)),
        );
        expect(
          updatedPrefs.proAudioInputMode,
          isNot(equals(initialPrefs.proAudioInputMode)),
        );
      },
    );

    testWidgets(
      'DarkroomOneToOneLoupeOverlay renders true 1:1 native pixel size and reachable 16:9 edges without cover cropping',
      (tester) async {
        final realBmp = _buildMinimalValid2x2Bmp();
        Future<void> pumpLoupe({
          required double dpr,
          required Offset normPos,
          required double aspectRatio,
          required int nativeW,
          required int nativeH,
        }) async {
          await tester.pumpWidget(
            MaterialApp(
              home: MediaQuery(
                data: MediaQueryData(
                  size: const Size(400, 600),
                  devicePixelRatio: dpr,
                ),
                child: Scaffold(
                  body: SizedBox(
                    width: 400,
                    height: 600,
                    child: DarkroomOneToOneLoupeOverlay(
                      normalizedPosition: normPos,
                      previewBmpBytes: realBmp,
                      frameAspectRatio: aspectRatio,
                      nativeImageWidth: nativeW,
                      nativeImageHeight: nativeH,
                    ),
                  ),
                ),
              ),
            ),
          );
        }

        // Case 1: 4000x3000 at dpr=1.0 -> exact 4000x3000 logical dp (1:1).
        await pumpLoupe(
          dpr: 1.0,
          normPos: const Offset(0.5, 0.5),
          aspectRatio: 4 / 3,
          nativeW: 4000,
          nativeH: 3000,
        );
        final bmpWidget1 = tester.widget<GaplessBmpImage>(
          find.byType(GaplessBmpImage),
        );
        expect(bmpWidget1.fit, equals(BoxFit.fill));
        final overflow1 = tester.widget<OverflowBox>(find.byType(OverflowBox));
        expect(overflow1.minWidth, closeTo(4000.0, 1e-3));
        expect(overflow1.minHeight, closeTo(3000.0, 1e-3));

        // Case 2: 4000x3000 at dpr=3.0 -> exact 1333.33x1000 logical dp (1:1).
        await pumpLoupe(
          dpr: 3.0,
          normPos: const Offset(0.5, 0.5),
          aspectRatio: 4 / 3,
          nativeW: 4000,
          nativeH: 3000,
        );
        final overflow3 = tester.widget<OverflowBox>(find.byType(OverflowBox));
        expect(overflow3.minWidth, closeTo(4000.0 / 3.0, 1e-3));
        expect(overflow3.minHeight, closeTo(1000.0, 1e-3));

        // Case 3: Wide 16:9 photo far-left & far-right edges reach loupe center.
        const innerHalf =
            (LayoutConstants.darkroomLoupeDiameter -
                2.0 * LayoutConstants.darkroomLoupeRingBorderWidth) *
            0.5;
        await pumpLoupe(
          dpr: 2.0,
          normPos: const Offset(0.0, 0.5),
          aspectRatio: 16 / 9,
          nativeW: 3840,
          nativeH: 2160,
        );
        final leftTx = tester
            .widget<Transform>(
              find.descendant(
                of: find.byType(OverflowBox),
                matching: find.byType(Transform),
              ),
            )
            .transform
            .getTranslation();
        expect(leftTx.x, closeTo(innerHalf, 1e-3));

        await pumpLoupe(
          dpr: 2.0,
          normPos: const Offset(1.0, 0.5),
          aspectRatio: 16 / 9,
          nativeW: 3840,
          nativeH: 2160,
        );
        final rightTx = tester
            .widget<Transform>(
              find.descendant(
                of: find.byType(OverflowBox),
                matching: find.byType(Transform),
              ),
            )
            .transform
            .getTranslation();
        expect(rightTx.x, closeTo(innerHalf - 1920.0, 1e-3));
      },
    );

    test(
      'Riverpod workspace selectors invalidate on savedFilmicRecipes, monoContrastFilter, framingViewMode, previewRenderMode, and inFlightCapture fields',
      () {
        final container = createTestContainer();
        final base = container.read(filmicStudioControllerProvider);
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(
                base.copyWith(monoContrastFilter: MonoContrastGlassFilter.red),
              ),
            ),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectViewfinderSlice(
                base.copyWith(
                  savedFilmicRecipes: <SavedFilmicRecipeEntry>[
                    SavedFilmicRecipeEntry(
                      filePath: '/tmp/test.filmic',
                      fileName: 'test.filmic',
                      recipe: base.activeRecipe,
                      rawFilmicContent: '{}',
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        final nextFramingMode = base.framingViewMode == FramingViewMode.cropView
            ? FramingViewMode.frameLines
            : FramingViewMode.cropView;
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(
                base.copyWith(framingViewMode: nextFramingMode),
              ),
            ),
          ),
        );
        final liveLabBase = base.copyWith(
          filmLabGradesSelectedPhoto: false,
          previewRenderMode: PreviewRenderMode.engineFrameStream,
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(liveLabBase),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectFilmLabSlice(
                liveLabBase.copyWith(
                  previewRenderMode: PreviewRenderMode.flutterTexture,
                ),
              ),
            ),
          ),
        );
        expect(
          FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(base),
          isNot(
            equals(
              FilmicStudioWorkspaceSelectorsX.selectDarkroomSlice(
                base.copyWith(inFlightCaptureFrameId: 'FRM-INFLIGHT'),
              ),
            ),
          ),
        );
      },
    );

    testWidgets(
      'FilmStockCatalogPanel surfaces FilmLabLutLibraryShelf without expanding the raw .cube text editor',
      (tester) async {
        final container = createTestContainer();
        final catalog = container
            .read(filmicStudioControllerProvider)
            .filmStockCatalog;
        const saved = SavedCubeLutEntry(
          id: 'lut-1',
          title: 'Warm Print 33',
          filePath: '/tmp/warm_print.cube',
          dimension: 33,
          savedAtEpochMs: 1700000000000,
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: FilmStockCatalogPanel(
                  catalog: catalog,
                  activeStockId: FilmStockId.standard,
                  activeRecipeExplanation: '',
                  customLutSummary: null,
                  onSelectStock: (_) {},
                  onImportCustomCubeLut: (_) {},
                  onClearCustomCubeLut: () {},
                  onImportCustomCubeLutFromFile: (_) {},
                  savedCubeLuts: const <SavedCubeLutEntry>[saved],
                  activeSavedCubeLutId: saved.id,
                  customLutMixStrength: 0.75,
                ),
              ),
            ),
          ),
        );
        expect(
          find.byKey(FilmicFilmLabKeys.cubeLutEditorClosed),
          findsOneWidget,
        );
        expect(find.byType(FilmLabLutLibraryShelf), findsOneWidget);
        expect(find.text('Warm Print 33'), findsOneWidget);
      },
    );

    test(
      'encodeStartVideoRecording preserves explicit off/optical/electronic stabilization, shutter-angle exposure, and unprocessed audio',
      () {
        final explicitOff = encodeStartVideoRecording(
          const VideoRecordingRequest(
            fps: VideoFrameRate.fps24,
            exposureTimeNsOverride: 10416667, // 90 deg at 24 fps (1/96 s)
            stabilizationMode: VideoStabilizationMode.off,
            audioInputMode: ProAudioInputMode.unprocessed,
          ),
        );
        expect(explicitOff[HardwareCameraArg.fps], 24);
        expect(explicitOff[HardwareCameraArg.exposureTimeNs], 10416667);
        expect(explicitOff[HardwareCameraArg.videoStabilizationMode], 'off');
        expect(explicitOff[HardwareCameraArg.audioInputMode], 'unprocessed');

        final defaultRequest = encodeStartVideoRecording(
          const VideoRecordingRequest(),
        );
        expect(
          defaultRequest.containsKey(HardwareCameraArg.videoStabilizationMode),
          isFalse,
        );
        expect(
          defaultRequest.containsKey(HardwareCameraArg.audioInputMode),
          isFalse,
        );

        final decoded = decodePreviewFrame(<Object?, Object?>{
          HardwareCameraKey.rgbBytes: Uint8List(4 * 4 * 3),
          HardwareCameraKey.width: 4,
          HardwareCameraKey.height: 4,
          HardwareCameraKey.audioRmsLinear: 0.25,
          HardwareCameraKey.audioPeakLinear: 0.5,
        });
        expect(decoded.audioRmsLinear, closeTo(0.25, 1e-6));
        expect(decoded.audioPeakLinear, closeTo(0.5, 1e-6));
      },
    );
  });
}

Uint8List _buildMinimalValid2x2Bmp() {
  // 54-byte BITMAPINFOHEADER + 16-byte 2x2 24-bit BGR payload (4-byte padded rows).
  final bytes = Uint8List(70);
  final bd = ByteData.sublistView(bytes);
  bytes[0] = 0x42; // 'B'
  bytes[1] = 0x4D; // 'M'
  bd.setUint32(2, 70, Endian.little);
  bd.setUint32(10, 54, Endian.little);
  bd.setUint32(14, 40, Endian.little);
  bd.setInt32(18, 2, Endian.little);
  bd.setInt32(22, 2, Endian.little);
  bd.setUint16(26, 1, Endian.little);
  bd.setUint16(28, 24, Endian.little);
  bd.setUint32(34, 16, Endian.little);
  for (var i = 54; i < 70; i++) {
    bytes[i] = 0x80;
  }
  return bytes;
}
