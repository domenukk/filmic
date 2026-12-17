import 'dart:async';
import 'dart:io';

import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/utils/bmp_rgb_decoder.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/features/darkroom/darkroom_export_menu.dart';
import 'package:filmic/src/features/darkroom/darkroom_stack_switcher.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/rust/api.dart' as rust_api;
import 'package:filmic/src/rust/api/dng_preview_session.dart'
    show DngPreviewSessionInfo;
import 'package:filmic/src/rust/api/loupe_roi.dart' show LoupeRoiCropResult;
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/camera_feed_io.dart'
    show PlatformWebCameraController;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CrossPlatformCameraService;
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/services/host_camera_platform.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(430.0, 932.0);
const Duration _animSettle = Duration(milliseconds: 260);
const int _sampleW = 48;
const int _sampleH = 36;
const String _legacyVideoCardKeyName = 'darkroom_video_clip_card';

Uint8List _makeSampleLogBmp() {
  final pixels = Uint8List(_sampleW * _sampleH * BmpRgbDecoder.rgbChannels);
  for (var i = 0; i < pixels.length; i += BmpRgbDecoder.rgbChannels) {
    pixels[i] = 118;
    pixels[i + 1] = 112;
    pixels[i + 2] = 104;
  }
  return BmpRgbDecoder.encodeRgb8ToBmp(
    pixels,
    width: _sampleW,
    height: _sampleH,
  );
}

final class _PendingLogJob {
  _PendingLogJob({
    required this.sourceBmp,
    required this.recipe,
    required this.stockId,
    required this.includeNeutral,
    required this.completer,
  });

  final Uint8List sourceBmp;
  final FilmRecipe recipe;
  final FilmStockId? stockId;
  final bool includeNeutral;
  final Completer<LogVideoPreviewOutput> completer;
}

/// Controllable async worker gating [developLogVideoPreview] on manual
/// completers to prove Film Lab sliders update immediately without blocking
/// and coalesce rapid slider updates to latest-wins.
final class _GatedAsyncLogPreviewWorker
    implements AuxiliaryOffThreadCaptureWorker {
  _GatedAsyncLogPreviewWorker(this._bridge)
      : _delegate = FilmicCaptureWorker(bridge: _bridge);

  final FilmicBridgeService _bridge;
  final FilmicCaptureWorker _delegate;
  final List<_PendingLogJob> pendingLogJobs = <_PendingLogJob>[];
  int totalLogPreviewDispatches = 0;

  void completeNextLogJob([Uint8List? overrideBmp]) {
    final job = pendingLogJobs.removeAt(0);
    final result = _bridge.developLogVideoPreviewSync(
      sourcePosterBmp: overrideBmp ?? job.sourceBmp,
      recipe: job.recipe,
      source: rust_api.HardwareLogSource.hlg10,
      stockId: job.stockId,
      awbAlgorithm: AwbAlgorithm.grayWorld,
      includeNeutralBaseline: job.includeNeutral,
    );
    job.completer.complete(result);
  }

  @override
  bool get runsSynchronouslyInTests => false;

  @override
  Future<void> warmUp() => SynchronousFuture<void>(null);

  @override
  Future<LogVideoPreviewOutput> developLogVideoPreview({
    required Uint8List sourcePosterBmp,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
    required FilmStockId? stockId,
    required AwbAlgorithm awbAlgorithm,
    bool includeNeutralBaseline = false,
  }) {
    totalLogPreviewDispatches += 1;
    final completer = Completer<LogVideoPreviewOutput>();
    pendingLogJobs.add(
      _PendingLogJob(
        sourceBmp: sourcePosterBmp,
        recipe: recipe,
        stockId: stockId,
        includeNeutral: includeNeutralBaseline,
        completer: completer,
      ),
    );
    return completer.future;
  }

  @override
  Future<FrameScopes?> computePreviewScopes({
    required Uint8List encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  }) =>
      SynchronousFuture<FrameScopes?>(
        _bridge.computeScopesFromBmpBytes(
          encodedBytes,
          awbAlgorithm: awbAlgorithm,
        ),
      );

  @override
  Future<Uint8List> renderFramedPhoto({
    required Uint8List photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) =>
      SynchronousFuture<Uint8List>(
        _bridge.renderFramedPhoto(
          photoBytes: photoBytes,
          spec: spec,
          recipe: recipe,
          stockId: stockId,
          format: format,
          quality: quality,
        ),
      );

  @override
  Future<CustomLutSummary> parseCustomCubeLut(String cubeText) =>
      SynchronousFuture<CustomLutSummary>(_bridge.parseCustomCubeLut(cubeText));

  @override
  Future<AfTrackingUpdate> evaluateAfSubjectTracking({
    required Uint8List rgbBytes,
    required AfTrackingRequest request,
  }) =>
      SynchronousFuture<AfTrackingUpdate>(
        _bridge.evaluateAfSubjectTracking(rgbBytes: rgbBytes, request: request),
      );

  @override
  Future<DngPreviewSessionInfo> openDngPreviewSession({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    int maxLongEdge = AppConstants.dngPreviewSessionMaxLongEdgePx,
  }) =>
      SynchronousFuture<DngPreviewSessionInfo>(
        _bridge.openDngPreviewSession(
          dngBytes: dngBytes,
          recipe: recipe,
          maxLongEdge: maxLongEdge,
        ),
      );

  @override
  Future<rust_api.DevelopedPhotoResult> gradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.livePreviewGradedOnlyQuality,
    double cropFactor = 1.0,
    int scrubMaxLongEdge = 0,
  }) =>
      SynchronousFuture<rust_api.DevelopedPhotoResult>(
        _bridge.gradeDngPreviewSessionWithLod(
          sessionId: sessionId,
          recipe: recipe,
          stockId: stockId,
          jpegQuality: jpegQuality,
          cropFactor: cropFactor,
          scrubMaxLongEdge: scrubMaxLongEdge,
        ),
      );

  @override
  Future<bool> closeDngPreviewSession(BigInt sessionId) =>
      SynchronousFuture<bool>(_bridge.closeDngPreviewSession(sessionId));

  @override
  Future<LoupeRoiCropResult> renderEncodedPhotoRoiCropBmp({
    required Uint8List encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      SynchronousFuture<LoupeRoiCropResult>(
        _bridge.renderEncodedPhotoRoiCropBmp(
          encodedBytes: encodedBytes,
          normX: normX,
          normY: normY,
          outWidth: outWidth,
          outHeight: outHeight,
        ),
      );

  @override
  Future<LoupeRoiCropResult> renderDngFullResRoiCropBmp({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) =>
      SynchronousFuture<LoupeRoiCropResult>(
        _bridge.renderDngFullResRoiCropBmp(
          dngBytes: dngBytes,
          recipe: recipe,
          stockId: stockId,
          normX: normX,
          normY: normY,
          outWidth: outWidth,
          outHeight: outHeight,
        ),
      );

  @override
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  }) =>
      _delegate.developLiveViewfinderFrame(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        computeRangefinder: computeRangefinder,
        prevPeakSharpness: prevPeakSharpness,
        prevSharpness: prevSharpness,
        dialDeltaM: dialDeltaM,
      );

  @override
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticRawDng(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<rust_api.DevelopedPhotoResult> captureSyntheticFilmJpeg({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticFilmJpeg(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStack({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticBurstStack(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdr({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticBracketHdr(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: baseShutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticMultiExposurePass2({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int pass1Iso,
    required double pass1ShutterSpeedS,
    required int pass2Iso,
    required double pass2ShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe compositeRecipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticMultiExposurePass2(
        scene: scene,
        width: width,
        height: height,
        pass1Iso: pass1Iso,
        pass1ShutterSpeedS: pass1ShutterSpeedS,
        pass2Iso: pass2Iso,
        pass2ShutterSpeedS: pass2ShutterSpeedS,
        focusDistanceM: focusDistanceM,
        compositeRecipe: compositeRecipe,
        stockId: stockId,
      );

  @override
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDng({
    required Uint8List bytes,
    required bool isTiff,
    required int sensorWidth,
    required int sensorHeight,
    required String deviceMake,
    required String deviceModel,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
  }) =>
      _delegate.developInMemoryRawOrDng(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        deviceMake: deviceMake,
        deviceModel: deviceModel,
        recipe: recipe,
        stockId: stockId,
        includeDng: includeDng,
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _delegate.developEncodedPhoto(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  @override
  Future<rust_api.DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _delegate.developDngFileBytes(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Full-screen video, async sliders & non-destructive Log/RAW UX', () {
    testWidgets(
      '1. Tapping a video toggles full-screen edge-to-edge playback hiding all overlays, with zero duplicate video gallery row',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const bridge = FilmicBridgeService();
        final posterBmp = _makeSampleLogBmp();
        final clipA = VideoRollItem(
          id: 'VID-0001',
          capturedAt: DateTime.utc(2026, 11, 25, 1, 0),
          videoFilePath: '/tmp/vid_0001.mp4',
          fileStatus: VideoClipFileStatus.placeholder,
          posterBmpBytes: posterBmp,
          recordedFrameBmps: <Uint8List>[posterBmp, posterBmp],
          width: 1080,
          height: 1920,
          fps: 30,
          duration: const Duration(seconds: 6),
          droppedFrames: 0,
          is10BitLog: false,
          logSourceLabel: 'Rec.709',
          stockId: FilmStockId.golden200,
          recipeSnapshot: bridge.presetForStock(FilmStockId.golden200).recipe,
        );
        final clipB = clipA.copyWith(
          id: 'VID-0002',
          capturedAt: DateTime.utc(2026, 11, 25, 1, 2),
        );

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              ...testStorageOverrides(locations),
              crossPlatformCameraServiceProvider.overrideWith(
                (ref) => CrossPlatformCameraService(
                  controllerOverride: PlatformWebCameraController(
                    platformOverride: HostCameraPlatform.android,
                  ),
                ),
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();
        final scope = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller = scope.read(filmicStudioControllerProvider.notifier);
        controller
          ..seedVideoRollItemsForTest(
            <VideoRollItem>[clipB, clipA],
            selectedClipId: 'VID-0002',
          )
          ..selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump(_animSettle);

        // Zero legacy second row above the gallery even when multiple videos exist.
        expect(find.byKey(const Key(_legacyVideoCardKeyName)), findsNothing);

        // Video preview fills 100% of the full-bleed viewport edge to edge.
        final previewSize = tester.getSize(find.byType(DarkroomVideoPreview));
        expect(previewSize, equals(_phoneViewport));

        // Center play button toggles playback without hiding chrome.
        await tester.tap(find.byKey(DarkroomVideoPreview.centerPlayKey));
        await tester.pump(_animSettle);
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isTrue,
        );

        // Single tap on the video hides ALL overlays with zero floating [⛶] circle.
        final beforePreviewRect =
            tester.getRect(find.byType(DarkroomVideoPreview));
        await tester.tapAt(const Offset(215.0, 300.0));
        await tester.pump(_animSettle);
        final hiddenChrome = tester
            .widgetList<FilmicAnimatedStudioChrome>(
              find.byType(FilmicAnimatedStudioChrome),
            )
            .toList();
        expect(hiddenChrome, isNotEmpty);
        for (final wrapper in hiddenChrome) {
          expect(wrapper.isHidden, isTrue);
        }
        expect(
          tester.getRect(find.byType(DarkroomVideoPreview)),
          equals(beforePreviewRect),
          reason: 'Single-tap immersive video toggle has 0px jump',
        );
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isPlayingInline,
          isTrue,
          reason:
              'Tapping video toggles full-screen chrome without interrupting playback',
        );

        // Tapping the video again brings all controls right back.
        await tester.tapAt(const Offset(215.0, 300.0));
        await tester.pump(_animSettle);
        final restoredChrome = tester
            .widgetList<FilmicAnimatedStudioChrome>(
              find.byType(FilmicAnimatedStudioChrome),
            )
            .toList();
        for (final wrapper in restoredChrome) {
          expect(wrapper.isHidden, isFalse);
        }
      },
    );

    test(
      '2. 10-bit Log video sliders update immediately without blocking and coalesce to latest-wins',
      () async {
        const bridge = FilmicBridgeService();
        final gatedWorker = _GatedAsyncLogPreviewWorker(bridge);
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            filmicCaptureWorkerProvider.overrideWithValue(gatedWorker),
          ],
        );
        addTearDown(() {
          for (final job in gatedWorker.pendingLogJobs) {
            if (!job.completer.isCompleted) {
              job.completer.complete((
                gradedBmpBytes: Uint8List(0),
                neutralBmpBytes: null,
                scopes: null,
              ));
            }
          }
          container.dispose();
        });

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final logBmp = _makeSampleLogBmp();
        final secondFrameBmp = Uint8List.fromList(logBmp);
        final initialPoster = Uint8List.fromList(logBmp);
        final clip = VideoRollItem(
          id: 'VID-0010',
          capturedAt: DateTime.utc(2026, 11, 25, 1, 10),
          videoFilePath: '/tmp/vid_0010_log.mp4',
          fileStatus: VideoClipFileStatus.placeholder,
          posterBmpBytes: initialPoster,
          rawLogPosterBmpBytes: logBmp,
          recordedFrameBmps: <Uint8List>[logBmp, secondFrameBmp],
          width: _sampleW,
          height: _sampleH,
          fps: 24,
          duration: const Duration(seconds: 5),
          droppedFrames: 0,
          is10BitLog: true,
          logSource: rust_api.HardwareLogSource.hlg10,
          logSourceLabel: 'HLG10',
          stockId: FilmStockId.golden200,
          recipeSnapshot: bridge.presetForStock(FilmStockId.golden200).recipe,
        );
        controller
          ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
          ..openSelectedPhotoInFilmLab();

        // Opening schedules job #1 off-thread without blocking.
        expect(gatedWorker.totalLogPreviewDispatches, equals(1));
        expect(gatedWorker.pendingLogJobs.single.includeNeutral, isTrue);

        // Rapidly slide exposure across 5 positions while job #1 is still in flight.
        for (final ev in <double>[0.2, 0.5, 0.9, 1.3, 1.7]) {
          controller.updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(exposureCompensation: ev),
          );
        }

        // Slider value updated immediately to +1.7 EV; previous preview kept intact;
        // zero extra jobs queued while job #1 is still running!
        final midState = container.read(filmicStudioControllerProvider);
        expect(midState.activeRecipe.exposureCompensation, closeTo(1.7, 1e-4));
        expect(gatedWorker.totalLogPreviewDispatches, equals(1));
        expect(
          midState.selectedVideoClip!.posterBmpBytes,
          same(initialPoster),
        );

        // Complete job #1 -> coalescer dispatches strictly ONE job (#2) for the final +1.7 EV,
        // reusing the cached neutral Log baseline (`includeNeutral == false`).
        gatedWorker.completeNextLogJob(logBmp);
        await Future<void>.delayed(Duration.zero);
        expect(gatedWorker.totalLogPreviewDispatches, equals(2));
        expect(gatedWorker.pendingLogJobs, hasLength(1));
        expect(
          gatedWorker.pendingLogJobs.single.recipe.exposureCompensation,
          closeTo(1.7, 1e-4),
        );
        expect(gatedWorker.pendingLogJobs.single.includeNeutral, isFalse);

        // Complete job #2 -> preview and scopes land cleanly with zero further jobs.
        gatedWorker.completeNextLogJob(logBmp);
        await Future<void>.delayed(Duration.zero);
        expect(gatedWorker.totalLogPreviewDispatches, equals(2));
        final settledClip =
            container.read(filmicStudioControllerProvider).selectedVideoClip!;
        expect(
          settledClip.recipeSnapshot.exposureCompensation,
          closeTo(1.7, 1e-4),
        );
        expect(settledClip.ungradedPosterBmpBytes, isNotNull);
        expect(settledClip.scopes, isNotNull);

        // Scrubbing to frame #2 while a frame #1 slider job is in flight must
        // preserve selectedPreviewFrameIndex == 1 and re-grade frame #2 (not #1).
        controller
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: 1.25),
          )
          ..selectVideoEditPreviewFrame(1);
        expect(gatedWorker.totalLogPreviewDispatches, equals(3));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .selectedPreviewFrameIndex,
          equals(1),
        );
        gatedWorker.completeNextLogJob();
        await Future<void>.delayed(Duration.zero);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .selectedPreviewFrameIndex,
          equals(1),
        );
        expect(gatedWorker.totalLogPreviewDispatches, equals(4));
        expect(
            gatedWorker.pendingLogJobs.single.sourceBmp, same(secondFrameBmp));
        gatedWorker.completeNextLogJob();
        await Future<void>.delayed(Duration.zero);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .selectedPreviewFrameIndex,
          equals(1),
        );

        // Cold-restart still extraction (`recordedFrameBmps` empty) grades the
        // preserved `rawLogPosterBmpBytes` instead of double-grading `posterBmpBytes`.
        controller.finishPhotoEdit(keepChanges: false);
        final bakedPoster = Uint8List.fromList(logBmp);
        final coldClip = clip.copyWith(
          id: 'VID-0011',
          developedVideoPath: '/tmp/vid_0011_dev.mp4',
          posterBmpBytes: bakedPoster,
          rawLogPosterBmpBytes: logBmp,
          recordedFrameBmps: const <Uint8List>[],
        );
        controller.seedVideoRollItemsForTest(<VideoRollItem>[coldClip]);
        final extractFuture = controller.extractStillFromSelectedVideoClip();
        expect(gatedWorker.pendingLogJobs.single.sourceBmp, same(logBmp));
        expect(
          identical(gatedWorker.pendingLogJobs.single.sourceBmp, bakedPoster),
          isFalse,
        );
        gatedWorker.completeNextLogJob();
        final extracted = await extractFuture;
        expect(extracted, isNotNull);
      },
    );

    testWidgets(
      '3. Video Save-as-Copy stacking, Overwrite Quick Undo, safe Back discard sheet, Reset menu & Original Log export/keep-Log',
      (tester) async {
        tester.view.physicalSize = const Size(520.0, 932.0);
        tester.view.devicePixelRatio = 1.0;
        const orientationChannel = MethodChannel(
          'co.dmnk.filmic.camera/orientation',
        );
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(orientationChannel, (_) async => null);
        final tempDir = Directory.systemTemp.createTempSync('filmic_vid_ux_');
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(orientationChannel, null);
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
          if (tempDir.existsSync()) {
            tempDir.deleteSync(recursive: true);
          }
        });

        final logFile = File('${tempDir.path}/FMC_20261125_010000.mp4')
          ..writeAsBytesSync(<int>[1, 2, 3, 4]);
        final v1DevFile = File('${tempDir.path}/FMC_20261125_010000_dev_1.mp4')
          ..writeAsBytesSync(<int>[5, 6, 7, 8]);
        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final logBmp = _makeSampleLogBmp();

        final v1Clip = VideoRollItem(
          id: 'VID-0001',
          capturedAt: DateTime.utc(2026, 11, 25, 1, 0),
          videoFilePath: logFile.path,
          developedVideoPath: v1DevFile.path,
          fileStatus: VideoClipFileStatus.recorded,
          posterBmpBytes: logBmp,
          rawLogPosterBmpBytes: logBmp,
          recordedFrameBmps: <Uint8List>[logBmp],
          width: _sampleW,
          height: _sampleH,
          fps: 24,
          duration: const Duration(seconds: 4),
          droppedFrames: 0,
          is10BitLog: true,
          logSource: rust_api.HardwareLogSource.hlg10,
          logSourceLabel: 'HLG10',
          stockId: FilmStockId.golden200,
          recipeSnapshot: bridge.presetForStock(FilmStockId.golden200).recipe,
          exportBasename: 'FMC_20261125_010000',
        );

        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              ...testStorageOverrides(locations),
              crossPlatformCameraServiceProvider.overrideWith(
                (ref) => CrossPlatformCameraService(
                  controllerOverride: PlatformWebCameraController(
                    platformOverride: HostCameraPlatform.android,
                  ),
                ),
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();
        final scope = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller = scope.read(filmicStudioControllerProvider.notifier);
        controller
          ..seedVideoRollItemsForTest(<VideoRollItem>[v1Clip])
          ..openSelectedPhotoInFilmLab();
        await tester.pump(_animSettle);

        // Undo, Redo, Copy, Save, and Reset menu are immediately visible when editing video.
        expect(find.byKey(FilmicFilmLabKeys.filmLabUndoButton), findsOneWidget);
        expect(find.byKey(FilmicFilmLabKeys.filmLabRedoButton), findsOneWidget);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabSaveNewRenderButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabPhotoDoneButton),
          findsOneWidget,
        );

        // Reset menu switches cleanly to Neutral Log (Ungraded) and Undo steps back.
        controller.selectFilmStock(FilmStockId.classicBw);
        await tester.pump();
        final revertFinder =
            find.byKey(FilmicFilmLabKeys.filmLabPhotoRevertButton);
        await tester.ensureVisible(revertFinder);
        await tester.pump();
        await tester.tap(revertFinder);
        await tester.pump(_animSettle);
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabResetToNeutralItem),
        );
        await tester.pump(_animSettle);
        expect(
          scope.read(filmicStudioControllerProvider).activeStockId,
          equals(FilmStockId.standard),
        );
        final undoFinder = find.byKey(FilmicFilmLabKeys.filmLabUndoButton);
        await tester.ensureVisible(undoFinder);
        await tester.pump();
        await tester.tap(undoFinder);
        await tester.pump();
        expect(
          scope.read(filmicStudioControllerProvider).activeStockId,
          equals(FilmStockId.classicBw),
        );

        // Tapping `<` Back with unsaved edits prompts Save as Copy / Overwrite / Discard.
        await tester.tap(find.byKey(FilmicWidgetKeys.workspaceNavViewfinder));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabExitEditSheet),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabExitDiscardButton),
        );
        await tester.pumpAndSettle();
        expect(
          scope.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );
        expect(
          scope.read(filmicStudioControllerProvider).selectedVideoClip!.stockId,
          equals(FilmStockId.golden200),
          reason: 'Discard must leave video recipe untouched',
        );

        // Re-open, select Tungsten 800T, tap Copy -> creates stacked VID-0001_r2 keeping VID-0001 intact!
        controller
          ..openSelectedPhotoInFilmLab()
          ..selectFilmStock(FilmStockId.tungsten800T);
        await tester.pump();
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.filmLabSaveNewRenderButton),
        );
        await tester.pump(_animSettle);

        final stackedState = scope.read(filmicStudioControllerProvider);
        expect(stackedState.capturedVideoClips, hasLength(2));
        expect(stackedState.unifiedRollItems, hasLength(1));
        final activeStackClip = stackedState.selectedVideoClip!;
        expect(activeStackClip.id, equals('VID-0001_r2'));
        expect(activeStackClip.isStacked, isTrue);
        expect(activeStackClip.renderCount, equals(2));
        expect(activeStackClip.videoFilePath, equals(logFile.path));
        expect(
          stackedState.capturedVideoClips.first.stockId,
          equals(FilmStockId.golden200),
        );
        expect(find.byKey(DarkroomStackSwitcherPill.pillKey), findsOneWidget);

        // Undo new copy rolls back cleanly to single VID-0001 while keeping shared Log file on disk!
        await controller.undoLastQuickAction();
        await tester.pump(_animSettle);
        expect(
          scope.read(filmicStudioControllerProvider).capturedVideoClips,
          hasLength(1),
        );
        expect(logFile.existsSync(), isTrue);

        // Overwrite via Save -> pushes Quick Undo that restores Golden 200 & v1DevFile immediately!
        controller
          ..openSelectedPhotoInFilmLab()
          ..selectFilmStock(FilmStockId.chrome64);
        await tester.pump();
        await tester.tap(find.byKey(FilmicFilmLabKeys.filmLabPhotoDoneButton));
        await tester.pump(_animSettle);
        expect(
          scope.read(filmicStudioControllerProvider).selectedVideoClip!.stockId,
          equals(FilmStockId.chrome64),
        );
        expect(scope.read(filmicStudioControllerProvider).canQuickUndo, isTrue);
        await controller.undoLastQuickAction();
        await tester.pump(_animSettle);
        final undoneClip =
            scope.read(filmicStudioControllerProvider).selectedVideoClip!;
        expect(undoneClip.stockId, equals(FilmStockId.golden200));
        expect(undoneClip.developedVideoPath, equals(v1DevFile.path));

        // Original 10-bit Log save & Remove Grade (Keep Log) + Undo round-trip cleanly.
        final savedLogPath = await tester.runAsync(
          () => controller.exportSelectedVideoLogMaster(),
        );
        expect(savedLogPath, isNotNull);
        expect(savedLogPath, endsWith('FMC_20261125_010000_LOG.mp4'));
        expect(
            File(savedLogPath!).readAsBytesSync(), equals(<int>[1, 2, 3, 4]));

        final secondaryActions = DarkroomExportAction.secondaryVideoActionsFor(
          hasSavedExport: false,
          isRecorded: true,
          hasLogMaster: true,
          hasDevelopedPositive: true,
        );
        expect(
          secondaryActions,
          containsAll(<DarkroomExportAction>[
            DarkroomExportAction.saveCopy,
            DarkroomExportAction.duplicateNewRender,
            DarkroomExportAction.exportLogVideo,
            DarkroomExportAction.shareLogVideo,
            DarkroomExportAction.removeRender,
          ]),
        );

        final stripped = await controller.removeVideoClipRenderById('VID-0001');
        await tester.pump(_animSettle);
        expect(stripped, isTrue);
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isLogOnly,
          isTrue,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomLogOnlyDevelopPill),
          findsOneWidget,
        );
        expect(v1DevFile.existsSync(), isTrue);

        // Long-press hold-to-compare on a 10-bit Log clip peeks Original Log
        // and cleanly releases on finger-up without unmounting the GestureDetector.
        final holdGesture =
            await tester.startGesture(const Offset(260.0, 260.0));
        await tester.pump(const Duration(milliseconds: 650));
        expect(
          scope.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isTrue,
        );
        await holdGesture.up();
        await tester.pump(_animSettle);
        expect(
          scope.read(filmicStudioControllerProvider).holdingOriginalCompare,
          isFalse,
        );

        // Undo restores the previous graded positive immediately.
        await controller.undoLastQuickAction();
        await tester.pump(_animSettle);
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .developedVideoPath,
          equals(v1DevFile.path),
        );

        // Opening an undeveloped `isLogOnly` clip and tapping Save without slider
        // tweaks still triggers background development (`originalClip.isLogOnly`).
        await controller.removeVideoClipRenderById('VID-0001');
        await tester.pump(_animSettle);
        expect(
          scope
              .read(filmicStudioControllerProvider)
              .selectedVideoClip!
              .isLogOnly,
          isTrue,
        );
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomLogOnlyDevelopPill),
        );
        await tester.pump(_animSettle);
        await tester.runAsync(() async {
          controller.finishPhotoEdit(keepChanges: true);
          await Future<void>.delayed(const Duration(milliseconds: 120));
        });
        await tester.pump(_animSettle);
        final redevelopedFromLog =
            scope.read(filmicStudioControllerProvider).selectedVideoClip!;
        expect(
          redevelopedFromLog.developedVideoPath,
          isNotNull,
          reason: 'Saving a Log-only clip without slider edits must develop it',
        );
        expect(
          File(redevelopedFromLog.developedVideoPath!).existsSync(),
          isTrue,
        );
        // Multi-version stack switches cleanly via pill chips, survives cold
        // reload with shared Log file ref-counting, and exposes Info Source Master.
        await controller.duplicateVideoClipAsNewRender(
          sourceClipId: 'VID-0001',
          stockOverride: FilmStockId.classicBw,
        );
        await tester.pump(_animSettle);
        await tester.tap(
          find.byKey(DarkroomStackSwitcherPill.renderChipKey('VID-0001')),
        );
        await tester.pump(_animSettle);
        expect(
          scope.read(filmicStudioControllerProvider).selectedVideoClip!.id,
          equals('VID-0001'),
        );
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomToggleInfoButton),
        );
        await tester.pump(_animSettle);
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomInfoSourceMasterSection),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomInfoSaveOriginalButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomInfoNewCopyButton),
          findsOneWidget,
        );
        // Cancelling Film Lab edit on a stacked video then trashing its sibling
        // clears stale stackRenders so the lone survivor reports isStacked == false.
        controller
          ..openSelectedPhotoInFilmLab()
          ..finishPhotoEdit(keepChanges: false);
        await controller.trashVideoClipById('VID-0001_r2');
        await tester.pump(_animSettle);
        final loneSurvivor =
            scope.read(filmicStudioControllerProvider).selectedVideoClip!;
        expect(loneSurvivor.isStacked, isFalse);
        expect(loneSurvivor.renderCount, equals(1));
        await tester.runAsync(
          () => controller.permanentlyDeleteTrashedItem('VID-0001_r2'),
        );
        expect(
          logFile.existsSync(),
          isTrue,
          reason: 'Deleting one stacked version must keep shared Log master',
        );
      },
    );
  });
}
