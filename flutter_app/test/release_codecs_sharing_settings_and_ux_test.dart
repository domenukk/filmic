import 'dart:async';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:filmic/src/services/hardware_camera_adb_tether.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _imgW = 64;
const int _imgH = 48;
const int _rgbChannels = 3;
const Size _desktopSize = Size(1440.0, 900.0);
const Duration _pumpStep = Duration(milliseconds: 120);
const double _eps = 1e-3;
const double _nostalgicSunDefaultEv = 0.34;
const double _evThirdStopDivisor = 3.0;
const double _spotMeterUnderexposedDeltaEv = 1.0;
const int _spotMeterUnderexposedU8 = 85;
const int _spotMeterZoneVPlusHomeU8 = 127;
const double _sampleGrain35mmAmount = 0.24;
const double _sampleGrain35mmRoughness = 0.55;
const double _sampleDenoiseBalancedChroma = 0.32;
const double _sampleDenoiseBalancedLuma = 0.12;
const double _sampleSubtleHeadroomStops = 0.5;

Uint8List _solidRgb(int value) {
  final out = Uint8List(_imgW * _imgH * _rgbChannels);
  out.fillRange(0, out.length, value);
  return out;
}

HardwareCameraCapabilities _uvcWebcamWithHwEvCaps() =>
    const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: 'uvc-webcam-0',
      deviceMake: 'WebRTC',
      deviceModel: 'USB UVC HD Camera',
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: 1280,
      sensorHeight: 720,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      exposureCompensationRangeStops: ExposureCompensationRange(
        minEv: -2.0,
        maxEv: 2.0,
        stepEv: 0.333333,
      ),
      physicalCameras: <PhysicalCameraSpec>[
        PhysicalCameraSpec(
          cameraId: 'uvc-webcam-0',
          lensFacing: CameraLensFacing.back,
          focalLengthMm: 5.18,
          sensorWidthMm: 6.4,
          sensorHeightMm: 4.8,
          pixelWidth: 1280,
          pixelHeight: 720,
          equivalentFocalMm: 28.0,
        ),
      ],
    );

final class _DynamicLiveCameraService extends RecordingCameraService {
  _DynamicLiveCameraService(HardwareCameraCapabilities caps) {
    capabilitiesToReturn = caps;
  }

  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  Uint8List currentRgb =
      _solidRgb(_spotMeterUnderexposedU8); // ~1 stop below Zone V (117)
  final List<Uint8List> queuedInMemoryJpegs = <Uint8List>[];

  void emitFrame() {
    if (!_frames.isClosed) {
      _frames.add(
        CapturedRgbCameraFrame(
          width: _imgW,
          height: _imgH,
          rgbBytes: currentRgb,
        ),
      );
    }
  }

  @override
  bool get isLiveCameraStreaming => true;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
        started: true,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames => _frames.stream;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      liveStreamState;

  @override
  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() => CapturedRgbCameraFrame(
        width: _imgW,
        height: _imgH,
        rgbBytes: currentRgb,
      );

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    if (queuedInMemoryJpegs.isEmpty) {
      return super.captureStillPhoto(request);
    }
    final nextBytes = queuedInMemoryJpegs.removeAt(0);
    return HardwareCameraPhotoPayload(
      tier: HardwareCameraCaptureTier.hardwareJpegFallback,
      width: _imgW,
      height: _imgH,
      deviceMake: 'WebRTC',
      deviceModel: 'USB UVC HD Camera',
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg0,
      negatives: <CapturedNegative>[
        InMemoryNegative(bytes: nextBytes, kind: NegativeKind.jpeg),
      ],
    );
  }

  @override
  void dispose() {
    unawaited(_frames.close());
    super.dispose();
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Release end-to-end codecs, sharing, Settings gating, spot-meter & UX',
      () {
    test(
      'imports JPEG, WebP & DNG, preserves WebP bundle extensions, and round-trips compact + clickable Web Film Sim URLs with grain & denoise',
      () async {
        const bridge = FilmicBridgeService();
        final container = createTestContainer();
        addTearDown(container.dispose);
        await selectCalibrationBench(container);
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        // Build real JPEG, WebP (with embedded XMP), and 16-bit Bayer DNG payloads.
        final simFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          recipe: bridge.defaultRecipe(),
          stockId: FilmStockId.standard,
          iso: 100,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.5,
          timeSec: 0.0,
          useBayerRawPipeline: false,
          width: _imgW,
          height: _imgH,
        );
        final customSim =
            bridge.presetForStock(FilmStockId.golden200).recipe.copyWith(
                  name: 'Golden Street 35',
                  grainAmount: _sampleGrain35mmAmount,
                  grainRoughness: _sampleGrain35mmRoughness,
                  denoiseChroma: _sampleDenoiseBalancedChroma,
                  denoiseLuma: _sampleDenoiseBalancedLuma,
                );
        final jpegDev = bridge.developRgbFrame(
          rgbBytes: _solidRgb(132),
          width: _imgW,
          height: _imgH,
          recipe: customSim,
          stockId: FilmStockId.golden200,
        );
        final webpDev = bridge.developEncodedPhoto(
          encodedBytes: jpegDev.jpegBytes,
          recipe: customSim,
          stockId: FilmStockId.golden200,
          format: PhotoDeliveryFormat.webp,
        );
        final dngBytes = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: _imgW,
          height: _imgH,
          iso: 200,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.5,
        );

        // Container magic sniffing detects WebP vs JPEG vs BMP accurately.
        expect(
          FilmicRecipeIoService.sniffEncodedImageContainer(webpDev.jpegBytes)
              .ext,
          equals('.webp'),
        );
        expect(
          FilmicRecipeIoService.sniffEncodedImageContainer(jpegDev.jpegBytes)
              .ext,
          equals('.jpg'),
        );
        expect(
          FilmicRecipeIoService.sniffEncodedImageContainer(
            simFrame.gradedBmpBytes,
          ).ext,
          equals('.bmp'),
        );

        // Import JPEG, WebP, and DNG into roll cleanly.
        expect(
          controller.importExternalPhotoBytes(
            bytes: jpegDev.jpegBytes,
            fileName: 'street_shot.jpg',
          ),
          isTrue,
        );
        expect(
          controller.importExternalPhotoBytes(
            bytes: webpDev.jpegBytes,
            fileName: 'street_shot.webp',
          ),
          isTrue,
        );
        expect(
          controller.importExternalPhotoBytes(
            bytes: dngBytes,
            fileName: 'sensor_negative.dng',
          ),
          isTrue,
        );
        await Future<void>.delayed(const Duration(milliseconds: 50));
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(3),
        );

        // Extract Film Sim (including grain & denoise!) directly from WebP XMP bytes.
        expect(
          controller.importRecipeFromPhotoBytes(
            webpDev.jpegBytes,
            saveToLibrary: true,
          ),
          isTrue,
        );
        final afterWebpXmp =
            container.read(filmicStudioControllerProvider).activeRecipe;
        expect(afterWebpXmp.name, equals('Golden Street 35'));
        expect(
          afterWebpXmp.denoiseChroma,
          closeTo(_sampleDenoiseBalancedChroma, _eps),
        );
        expect(
          afterWebpXmp.denoiseLuma,
          closeTo(_sampleDenoiseBalancedLuma, _eps),
        );

        // Encode clickable Web share URL and re-import it after resetting.
        final webLink = bridge.encodeWebShareUrl(
          baseUrl: 'https://filmic.example.com/studio/',
          recipe: customSim,
        );
        expect(
          webLink,
          startsWith('https://filmic.example.com/studio/?recipe='),
        );
        expect(webLink.length, lessThan(260));
        controller.selectFilmStock(FilmStockId.standard);
        expect(
          controller.importRecipeDeepLinkOrJson(
            'Try this sim: $webLink',
            saveToLibrary: true,
          ),
          isTrue,
        );
        final restored =
            container.read(filmicStudioControllerProvider).activeRecipe;
        expect(restored.name, equals('Golden Street 35'));
        expect(
          restored.grainAmount,
          closeTo(_sampleGrain35mmAmount, _eps),
        );
        expect(
          restored.denoiseChroma,
          closeTo(_sampleDenoiseBalancedChroma, _eps),
        );
      },
    );

    test(
      'PersistedStudioSettings preserves floatingHudPosition and webAutoDownloadCaptures across cold restarts',
      () async {
        final locations = createTestStorageLocations();
        final c1 = createTestContainer(locations: locations);
        await selectCalibrationBench(c1);
        c1.read(filmicStudioControllerProvider.notifier)
          ..setFloatingHudPosition((0.37, 0.64))
          ..setWebAutoDownloadCaptures(true)
          ..flushPersistedStudioSettings();
        c1.dispose();

        final c2 = createTestContainer(locations: locations);
        addTearDown(c2.dispose);
        await Future<void>.delayed(const Duration(milliseconds: 50));
        final restored = c2.read(filmicStudioControllerProvider);
        expect(restored.webAutoDownloadCaptures, isTrue);
        expect(restored.floatingHudPosition, isNotNull);
        expect(restored.floatingHudPosition!.$1, closeTo(0.37, _eps));
        expect(restored.floatingHudPosition!.$2, closeTo(0.64, _eps));
      },
    );

    testWidgets(
      'UVC webcam spot-metering converges without oscillation, Settings hides all dead/1-option rows & Log Video, in-memory 2x double exposure blends both passes, and +/-/0/Tab/FilmLab arrows work',
      (tester) async {
        tester.view.physicalSize = _desktopSize;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const bridge = FilmicBridgeService();
        final cam = _DynamicLiveCameraService(_uvcWebcamWithHwEvCaps());
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(cam),
          ],
        );
        addTearDown(container.dispose);

        await tester.runAsync(() async {
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          await ctrl.connectLiveCamera();
          ctrl.selectFilmStock(FilmStockId.nostalgicSun); // defaultEv = +0.24
          cam.emitFrame();
          await Future<void>.delayed(const Duration(milliseconds: 80));
        });

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_pumpStep);
        await tester.pumpAndSettle();

        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        // 1. 8-bit webcam must set canEnableLogRecording == false (restored when switching to bench).
        expect(
          container.read(filmicStudioControllerProvider).canEnableLogRecording,
          isFalse,
        );

        // 2. Spot-meter Tap 1: camera already has initial `homeEv` (+0.24) baked in and still reads
        //    1 stop below Zone V (u8=85 -> deltaEv=+1.0), so the unquantized Zone V + `homeEv` target
        //    is `homeEv + 1.0 + homeEv` = +1.48 EV, which `_tapSoftwareSpotMeterAt` snaps onto the
        //    nearest 1/3-stop detent: `round(1.48 * 3) / 3` = +4/3 (+1.333...) EV.
        final homeEv = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .defaultExposureEv;
        expect(homeEv, closeTo(_nostalgicSunDefaultEv, _eps));
        final expectedQuantizedTap1Ev =
            ((_spotMeterUnderexposedDeltaEv + 2.0 * homeEv) *
                        _evThirdStopDivisor)
                    .round() /
                _evThirdStopDivisor;
        await controller.tapFocusAndMeterAt(
          const Offset(0.5, 0.5),
          viewportSize: _desktopSize,
        );
        await tester.pumpAndSettle();
        final evAfterTap1 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        expect(evAfterTap1, closeTo(expectedQuantizedTap1Ev, _eps));

        // Simulate hardware UVC camera brightening the metered patch to Zone V + `homeEv`
        // (`0.18 * 2^0.24 = 0.2126` linear -> u8=127, where quantized deltaEv = -1/3 EV,
        // `rawTarget = 4/3 - 1/3 + 0.24 = 1.24`, quantized back to +4/3 EV), so Tap 2 converges
        // strictly to `evAfterTap1` (+4/3 EV) without oscillating toward 0.
        cam.currentRgb = _solidRgb(_spotMeterZoneVPlusHomeU8);
        await controller.tapFocusAndMeterAt(
          const Offset(0.5, 0.5),
          viewportSize: _desktopSize,
        );
        await tester.pumpAndSettle();
        final evAfterTap2 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        expect(
          evAfterTap2,
          closeTo(evAfterTap1, _eps),
          reason:
              'Re-tapping a hardware-brightened UVC stream must stay converged instead of oscillating toward 0',
        );

        // 3. Viewfinder keyboard shortcuts: `+` zooms in, `0` resets to 1.0x, `Tab` toggles Manual Dials.
        await tester.sendKeyEvent(LogicalKeyboardKey.equal);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          greaterThan(1.05),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.digit0);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(1.0, _eps),
        );
        expect(
          container.read(filmicStudioControllerProvider).showManualDials,
          isFalse,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).showManualDials,
          isTrue,
        );

        // 4. Web/in-memory 2x Double Exposure genuinely composites Pass 1 (dark) + Pass 2 (bright)!
        final darkJpg = bridge
            .developRgbFrame(
              rgbBytes: _solidRgb(20),
              width: _imgW,
              height: _imgH,
              recipe: bridge.defaultRecipe(),
              stockId: FilmStockId.standard,
            )
            .jpegBytes;
        final brightJpg = bridge
            .developRgbFrame(
              rgbBytes: _solidRgb(230),
              width: _imgW,
              height: _imgH,
              recipe: bridge.defaultRecipe(),
              stockId: FilmStockId.standard,
            )
            .jpegBytes;
        cam.queuedInMemoryJpegs.addAll(<Uint8List>[darkJpg, brightJpg]);
        controller
          ..selectFilmStock(FilmStockId.standard)
          ..selectCaptureMode(CaptureMode.multiExposure2x);
        await tester.runAsync(() async {
          await controller.triggerShutterCapture(); // Pass 1 (dark=20)
          await controller.triggerShutterCapture(); // Pass 2 (bright=230)
          await Future<void>.delayed(const Duration(milliseconds: 80));
        });
        await tester.pumpAndSettle();
        final blended =
            container.read(filmicStudioControllerProvider).capturedRoll.first;
        // Blended mean luma must sit strictly between dark (20 -> ~8 IRE) and bright (230 -> ~90 IRE)!
        expect(blended.developed.scopes.meanLumaIre, greaterThan(20.0));
        expect(blended.developed.scopes.meanLumaIre, lessThan(80.0));

        // 5. Film Lab exposes single-source Grain & Denoise dials (without duplicate preset rows), and ArrowRight steps Film Stock.
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        final stockBeforeArrow =
            container.read(filmicStudioControllerProvider).activeStockId;
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          isNot(equals(stockBeforeArrow)),
        );
        controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialGrainAmount),
          findsOneWidget,
        );
        controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialLumaNr),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.opticDialChromaNr),
          findsOneWidget,
        );
        // 6. Camera Settings hides unsupported rows on 8-bit 720p non-RAW non-AF webcam.
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();
        expect(
          find.byKey(
            FilmicSettingsKeys.captureFormat(CaptureMode.singleFilmJpeg.name),
          ),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.outputResolution('native')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.settingsSaveRawDngToLibraryToggle),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.aeMaxIso('iso1600')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.aeMinShutter('s1_125')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.afTrackingMode('off')),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.toggleLogRecordingButton),
          findsNothing,
        );
        expect(
          find.byKey(FilmicSettingsKeys.settingsAwbMeteringRow),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'JPEG XL end-to-end delivery, re-import, container sniffing & Film Lab optics/headroom preservation',
      (tester) async {
        const bridge = FilmicBridgeService();
        // 1. Hardware-SIMD JPEG XL round-trip, XMP recipe recovery, and container sniffing.
        final customOpticsSim = bridge.defaultRecipe().copyWith(
              name: 'Glass Mist Slide',
              defringeAmount: 0.55,
              moireSuppression: 0.35,
              diffusionAmount: 0.25,
              dehazeAmount: 0.20,
              hdrHeadroom: 0.5,
              lensCorrection: LensCorrectionMode.off,
            );
        final jpegSeed = bridge.developRgbFrame(
          rgbBytes: _solidRgb(220),
          width: _imgW,
          height: _imgH,
          recipe: customOpticsSim,
          stockId: FilmStockId.vivid400,
        );
        final jxlOut = bridge.developEncodedPhoto(
          encodedBytes: jpegSeed.jpegBytes,
          recipe: customOpticsSim,
          stockId: FilmStockId.vivid400,
          format: PhotoDeliveryFormat.jxl,
          jpegQuality: 95,
        );
        expect(jxlOut.jpegBytes, isNotEmpty);
        final sniffed =
            FilmicRecipeIoService.sniffEncodedImageContainer(jxlOut.jpegBytes);
        expect(sniffed.ext, equals('.jxl'));
        expect(sniffed.mimeType, equals('image/jxl'));

        final recoveredFromJxl =
            bridge.extractRecipeFromPhotoBytes(jxlOut.jpegBytes);
        expect(recoveredFromJxl.defringeAmount, closeTo(0.55, _eps));
        expect(recoveredFromJxl.moireSuppression, closeTo(0.35, _eps));
        expect(recoveredFromJxl.diffusionAmount, closeTo(0.25, _eps));
        expect(recoveredFromJxl.dehazeAmount, closeTo(0.20, _eps));
        expect(recoveredFromJxl.hdrHeadroom, closeTo(0.5, _eps));
        expect(recoveredFromJxl.lensCorrection, equals(LensCorrectionMode.off));

        // 2. Layer-1 per-image RAW fields (shadowLift, defringe, moire, lensCorrection) strip on extractFilmSim and preserve on apply.
        final extracted =
            customOpticsSim.copyWith(shadowLift: 0.4).extractFilmSim();
        expect(extracted.shadowLift, closeTo(0.0, _eps));
        expect(extracted.hdrHeadroom, closeTo(0.5, _eps));
        expect(extracted.defringeAmount, closeTo(0.0, _eps));
        expect(extracted.lensCorrection, equals(LensCorrectionMode.auto));
        final applied = extracted.applyFilmSimPreservingRawDevelop(
          bridge.defaultRecipe().copyWith(
                shadowLift: 0.28,
                defringeAmount: 0.55,
                lensCorrection: LensCorrectionMode.off,
              ),
        );
        expect(applied.shadowLift, closeTo(0.28, _eps));
        expect(applied.defringeAmount, closeTo(0.55, _eps));
        expect(applied.lensCorrection, equals(LensCorrectionMode.off));
        expect(applied.hdrHeadroom, closeTo(0.5, _eps));
        expect(applied.diffusionAmount, closeTo(0.25, _eps));

        // 3. UI exposes JPEG XL delivery format pill, Lens Fix toggle, optics dials & restrained Highlight Headroom presets.
        tester.view.physicalSize = _desktopSize;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });
        final locations = createTestStorageLocations();
        final container = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(locations),
            crossPlatformCameraServiceProvider.overrideWithValue(
              RecordingCameraService(),
            ),
          ],
        );
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_pumpStep);
        await tester.pumpAndSettle();

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        // Default stock starts at pure 0.0 EV Print headroom (never over-HDR by default!).
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .hdrHeadroom,
          closeTo(0.0, _eps),
        );

        controller
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pumpAndSettle();

        expect(
          find.byKey(FilmicFilmLabKeys.opticDialDiffusion),
          findsOneWidget,
        );
        expect(find.byKey(FilmicFilmLabKeys.opticDialDehaze), findsOneWidget);
        // Manual Defringe & Moire stay cleanly collapsed under Lens Geometry until tapped.
        expect(find.byKey(FilmicFilmLabKeys.opticDialDefringe), findsNothing);
        final lensGeo =
            find.byKey(S92UiPolishKeys.opticsLensGeometryDisclosure);
        await tester.ensureVisible(lensGeo);
        await tester.tap(lensGeo);
        await tester.pumpAndSettle();
        expect(find.byKey(FilmicFilmLabKeys.opticDialDefringe), findsOneWidget);
        expect(find.byKey(FilmicFilmLabKeys.opticDialMoire), findsOneWidget);
        controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
        await tester.pumpAndSettle();
        final headroomDialFinder =
            find.byKey(FilmicFilmLabKeys.opticDialHdrHeadroom);
        await tester.ensureVisible(headroomDialFinder);
        tester
            .widget<TactileDialRow>(
              find.ancestor(
                of: headroomDialFinder,
                matching: find.byType(TactileDialRow),
              ),
            )
            .onChanged(_sampleSubtleHeadroomStops);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .hdrHeadroom,
          closeTo(0.5, _eps),
        );

        // Switch Photo Format to JPEG XL in Settings and import the .jxl photo into the Roll!
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();
        final jxlPill = find.byKey(FilmicSettingsKeys.photoDeliveryFormatJxl);
        await tester.ensureVisible(jxlPill);
        await tester.tap(jxlPill);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).photoFileFormat,
          equals(PhotoFileFormat.jxl),
        );

        await tester.runAsync(() async {
          final ok = controller.importExternalPhotoBytes(
            bytes: jxlOut.jpegBytes,
            fileName: 'slide_sample.jxl',
            openInFilmLab: false,
          );
          expect(ok, isTrue);
          await Future<void>.delayed(const Duration(milliseconds: 220));
        });
        await tester.pumpAndSettle();
        final roll =
            container.read(filmicStudioControllerProvider).capturedRoll;
        expect(roll, isNotEmpty);
        expect(roll.first.photoFormat, equals(PhotoFileFormat.jxl));
      },
    );

    test(
      'ADB tether disables under FLUTTER_TEST and EV reset tooltip reflects stock homeEv',
      () async {
        expect(AdbTetherCameraBridge.isConfiguredInEnvironment, isFalse);
        expect(await AdbTetherCameraBridge.connectFromEnvironment(), isNull);
        expect(
          StringConstants.formatFocusHudEvResetTooltip('-0.3 EV'),
          equals('Tap to Reset Exposure Compensation (-0.3 EV)'),
        );
        expect(
          StringConstants.formatFocusHudEvResetTooltip('0.0 EV'),
          equals('Tap to Reset Exposure Compensation (0.0 EV)'),
        );
      },
    );
  });
}
