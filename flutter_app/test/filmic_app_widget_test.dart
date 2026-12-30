import 'dart:io';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Fake camera stack that, like the native plugins, writes each negative
/// into a capture cache directory and returns [FileNegative] paths.
class _TestHardwareCameraDriver implements HardwareCameraDriver {
  _TestHardwareCameraDriver({
    required this.supportsRawSensor,
    required this.sampleDngBytes,
    required this.sampleEncodedBytes,
    required this.sampleRgbFrame,
    required this.captureDir,
  });

  static const String _make = 'Google';
  static const String _rawModel = 'Pixel 9 Pro (Main RAW16)';
  static const String _jpegModel = 'Pixel 9 (Telephoto)';
  static const String _noRawReason =
      'Selected lens does not advertise REQUEST_AVAILABLE_CAPABILITIES_RAW; using hardware JPEG fallback';

  bool supportsRawSensor;
  final Uint8List sampleDngBytes;
  final Uint8List sampleEncodedBytes;
  final CapturedRgbCameraFrame sampleRgbFrame;
  final Directory captureDir;
  int _fileCounter = 0;

  FileNegative _writeNegative(Uint8List bytes, NegativeKind kind) {
    _fileCounter++;
    final file = File(
      '${captureDir.path}/fake_capture_$_fileCounter${kind.fileExtension}',
    )..writeAsBytesSync(bytes);
    return FileNegative(path: file.path, kind: kind);
  }

  HardwareCameraPhotoPayload _payload({
    required HardwareCameraCaptureTier tier,
    required String model,
    required List<CapturedNegative> negatives,
    String? fallbackReason,
  }) => HardwareCameraPhotoPayload(
    tier: tier,
    width: sampleRgbFrame.width,
    height: sampleRgbFrame.height,
    deviceMake: _make,
    deviceModel: model,
    negatives: negatives,
    sensorOrientation: SensorMountOrientation.deg90,
    lensFacing: CameraLensFacing.back,
    fallbackReason: fallbackReason,
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    return HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: supportsRawSensor,
      deviceMake: _make,
      deviceModel: supportsRawSensor ? _rawModel : _jpegModel,
      cfaPattern: 'RGGB',
      sensorWidth: sampleRgbFrame.width,
      sensorHeight: sampleRgbFrame.height,
      lensFacing: lensFacing,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: supportsRawSensor
          ? RawResolutionMode.standard
          : RawResolutionMode.none,
      cameraId: '0',
      fallbackReason: supportsRawSensor ? null : _noRawReason,
    );
  }

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => true;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => sampleRgbFrame;

  /// Like a live camera, the stream stays open until the listener cancels.
  @override
  Stream<CapturedRgbCameraFrame> previewFrames() =>
      Stream<CapturedRgbCameraFrame>.multi(
        (controller) => controller.add(sampleRgbFrame),
      );

  @override
  Stream<GravityVector> gravityVectors() => Stream<GravityVector>.multi(
    (controller) => controller.add(GravityVector.fixedUpright),
  );

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    if (supportsRawSensor && request.mode != CaptureMode.singleFilmJpeg) {
      if (request.mode == CaptureMode.burstStack4x ||
          request.mode == CaptureMode.bracketHdr3x) {
        return _payload(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          model: _rawModel,
          negatives: <CapturedNegative>[
            for (var frame = 0; frame < request.mode.frameCount; frame++)
              _writeNegative(sampleDngBytes, NegativeKind.dng),
          ],
        );
      }
      return _payload(
        tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
        model: _rawModel,
        negatives: <CapturedNegative>[
          _writeNegative(sampleDngBytes, NegativeKind.dng),
        ],
      );
    }
    return _payload(
      tier: HardwareCameraCaptureTier.hardwareJpegFallback,
      model: _jpegModel,
      negatives: <CapturedNegative>[
        _writeNegative(sampleEncodedBytes, NegativeKind.jpeg),
      ],
      fallbackReason: _noRawReason,
    );
  }

  @override
  void stopLiveStream() {}
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmicCameraApp Phone-First Camera & Darkroom UI', () {
    testWidgets(
      'Phone portrait camera layout renders dominant viewfinder (>70% height) and minimal controls',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        await selectCalibrationBench(container);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // ViewfinderCanvas renders full 3:4 sensor stage (430 / 0.75 = 573.3dp on 430x932 phone screen).
        final vfSize = tester.getSize(find.byType(ViewfinderCanvas));
        expect(vfSize.height, greaterThan(550.0));
        expect(vfSize.width, greaterThan(400.0));

        // Verify clean, minimal exposure pill and the Film Lab deck launcher icon.
        expect(find.textContaining('ISO 64'), findsOneWidget);
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_filmLab')),
            matching: find.byType(FilmLabVectorIcon),
          ),
          findsOneWidget,
        );

        // Switch film stock via single-row strip to Tungsten 800T.
        final cinestillQuickChip = find.byKey(
          const Key('quick_stock_tungsten-800t'),
        );
        await tester.ensureVisible(cinestillQuickChip);
        await tester.tap(cinestillQuickChip);
        await tester.pumpAndSettle();

        expect(
          find.byKey(const Key('quick_stock_tungsten-800t')),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_filmLab')),
            matching: find.byType(FilmLabVectorIcon),
          ),
          findsOneWidget,
        );
        expect(find.textContaining('ISO 800'), findsOneWidget);

        // Toggle manual dials strip via top exposure pill and verify physical shooting parameters (SS, ISO, EV, MF, WB, Tint).
        await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('dial_tab_isoSensitivity')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('dial_tab_whiteBalanceK')), findsOneWidget);
        expect(find.byKey(const Key('dial_tab_focusDistance')), findsOneWidget);

        // Select WB dial in Viewfinder and step it up via rotary dial.
        await tester.ensureVisible(
          find.byKey(const Key('dial_tab_whiteBalanceK')),
        );
        await tester.tap(find.byKey(const Key('dial_tab_whiteBalanceK')));
        await tester.pumpAndSettle();
        await tester.drag(
          find.byKey(const Key('rotary_dial_gesture_area')),
          const Offset(-64, 0),
        );
        await tester.pumpAndSettle();

        // Close manual dials strip.
        await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
        await tester.pumpAndSettle();

        // Trigger shutter release button.
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pumpAndSettle();

        // Navigate to Film Lab via the film stock strip's Film Lab button.
        await tester.tap(find.byKey(const Key('workspace_nav_filmLab')));
        await tester.pumpAndSettle();

        // Verify stock explanation header is displayed cleanly without 'EMULSIONS' bloat.
        expect(find.text('EMULSIONS'), findsNothing);
        expect(
          find.byKey(const Key('active_stock_explanation_text')),
          findsOneWidget,
        );

        // Open unified Import shelf, paste custom .cube LUT via 1-tap Paste, and validate in Rust.
        const warmAmberCube =
            'TITLE "Filmic Warm Amber 2x2x2"\n'
            'LUT_3D_SIZE 2\n'
            'DOMAIN_MIN 0.0 0.0 0.0\n'
            'DOMAIN_MAX 1.0 1.0 1.0\n'
            '0.02 0.01 0.00\n'
            '0.95 0.04 0.02\n'
            '0.02 0.92 0.03\n'
            '0.98 0.94 0.05\n'
            '0.03 0.02 0.88\n'
            '0.96 0.06 0.90\n'
            '0.04 0.94 0.92\n'
            '1.00 0.97 0.92\n';
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
              if (call.method == 'Clipboard.getData') {
                return <String, dynamic>{'text': warmAmberCube};
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });
        final customLutBtn = find.byKey(
          FilmicFilmLabKeys.stocksQuickImportButton,
        );
        await tester.ensureVisible(customLutBtn);
        await tester.tap(customLutBtn);
        await tester.pumpAndSettle();
        final pasteLutBtn = find.byKey(
          FilmicFilmLabKeys.pasteFilmicRecipeButton,
        );
        await tester.runAsync(() async {
          await tester.tap(pasteLutBtn);
          await Future<void>.delayed(const Duration(milliseconds: 120));
        });
        await tester.pumpAndSettle();
        expect(find.text('Filmic Warm Amber'), findsOneWidget);
        expect(find.textContaining('2x2x2'), findsNothing);

        // Switch through all 6 Film Lab sub-panels.
        await tester.tap(find.byKey(const Key('film_lab_section_CURVE')));
        await tester.pumpAndSettle();
        expect(find.text('Contrast'), findsOneWidget);

        await tester.tap(find.byKey(const Key('film_lab_section_HSL-8')));
        await tester.pumpAndSettle();
        expect(find.bySemanticsLabel('Master Saturation'), findsOneWidget);

        await tester.tap(find.byKey(const Key('film_lab_section_SPLIT')));
        await tester.pumpAndSettle();
        expect(find.text('Shadow Hue'), findsOneWidget);

        await tester.tap(find.byKey(const Key('film_lab_section_OPTIC')));
        await tester.pumpAndSettle();
        expect(find.text('Grain Strength'), findsOneWidget);
        final format35mmFinder = find.byKey(
          const Key('film_format_gauge_fullFrame35mm'),
        );
        await tester.ensureVisible(format35mmFinder);
        await tester.pumpAndSettle();
        await tester.tap(format35mmFinder);
        await tester.pumpAndSettle();
        expect(find.text('35mm'), findsWidgets);

        await tester.tap(find.byKey(const Key('film_lab_section_BAYER')));
        await tester.pumpAndSettle();
        final pipelineRow = find.byKey(
          const Key('s92_sensor_color_pipeline_disclosure'),
        );
        await tester.ensureVisible(pipelineRow);
        await tester.tap(pipelineRow);
        await tester.pumpAndSettle();
        expect(find.text('Tonemap'), findsOneWidget);

        // Return to Camera viewfinder and open Camera Settings via ProToolsHudBar,
        // verifying zero leaked WGSL/Vulkan details.
        await tester.tap(find.byKey(const Key('workspace_nav_viewfinder')));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();
        final settingsNav = find.byKey(
          const Key('assist_open_settings_button'),
        );
        await tester.ensureVisible(settingsNav);
        await tester.pumpAndSettle();
        await tester.tap(settingsNav);
        await tester.pumpAndSettle();
        expect(find.text(StringConstants.settingsTitle), findsOneWidget);
        expect(find.textContaining('.wgsl'), findsNothing);
        expect(find.textContaining('Vulkan'), findsNothing);

        // Return to Camera viewfinder.
        await tester.tap(find.byKey(const Key('workspace_nav_viewfinder')));
        await tester.pumpAndSettle();

        // Digital mode keeps the gallery thumbnail clean without a '31' countdown badge.
        expect(find.byKey(const Key('exp_counter_mode_toggle')), findsNothing);

        // Open Darkroom via bottom-left roll thumbnail button.
        await tester.tap(find.byKey(const Key('workspace_nav_darkroom')));
        await tester.pumpAndSettle();

        // Open Info sheet in Darkroom and verify RGGB Color Filter metadata.
        final infoBtn = find.byKey(const Key('darkroom_toggle_info_button'));
        await tester.tap(infoBtn);
        await tester.pumpAndSettle();
        expect(find.text('Bayer'), findsOneWidget);
        expect(find.text('Sensor'), findsOneWidget);

        // Verify Darkroom UI omits obsolete burst button and displays roll frame.
        expect(
          find.byKey(const Key('darkroom_burst_stack_button')),
          findsNothing,
        );
        expect(find.textContaining('FRM-0001'), findsWidgets);
        container
            .read(filmicStudioControllerProvider.notifier)
            .clearCustomCubeLut();
      },
    );

    testWidgets(
      'Snapped photo shutter animation renders curtain flash, confirmation badge, flying contact print, and roll landing bounce',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        // Load a 24-exp Film Roll and take 1 initial frame on Calibration Bench.
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.loadFilmRoll(capacity: FilmRollCapacity.exp24);
        await controller.triggerShutterCapture();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Initially 1 capture on the 24-exp roll ('1' + '/24' exposuresTaken/capacity badge).
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_remaining_counter_drum')),
              )
              .data,
          equals('1'),
        );
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );

        // Tap shutter release and step into mid-flight (t ~ 160ms < 364ms landing).
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 160));

        // Mid-flight: the flying contact print is the only shutter feedback —
        // no text confirmation pill (one motion, not two).
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('shutter_snap_confirmation_pill')),
          findsNothing,
        );

        // Advance past landing impact (t ~ 400ms >= 365ms landing).
        await tester.pump(const Duration(milliseconds: 240));
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_remaining_counter_drum')),
              )
              .data,
          equals('2'),
        );

        // Settle animation completely; the flying print disappears cleanly.
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          hasLength(2),
        );

        // Wind and snap a 3rd frame by dragging the coupled Film-Advance Ratchet Lever.
        expect(find.byKey(const Key('film_advance_lever')), findsOneWidget);
        await tester.drag(
          find.byKey(const Key('film_advance_lever')),
          const Offset(36.0, 0.0),
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          hasLength(3),
        );
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_remaining_counter_drum')),
              )
              .data,
          equals('3'),
        );
      },
    );

    test(
      'Hardware camera stack prioritizes 16-bit RAW_SENSOR DNG and automatically falls back to Hardware JPEG when RAW_SENSOR is unavailable',
      () async {
        const bridge = FilmicBridgeService();
        const w = 120;
        const h = 90;
        final sampleDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: w,
          height: h,
          iso: 400,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
        );
        final sim = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: w,
          height: h,
          recipe: bridge.presetForStock(FilmStockId.chrome64).recipe,
          stockId: FilmStockId.chrome64,
          iso: 200,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 1.2,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final rgbBytes = Uint8List.fromList(
          List<int>.generate(w * h * 3, (i) => (i * 19) & 0xFF),
        );
        final captureDir = Directory.systemTemp.createTempSync(
          'filmic_fake_capture_',
        );
        addTearDown(() => captureDir.deleteSync(recursive: true));
        final fakeDriver = _TestHardwareCameraDriver(
          supportsRawSensor: true,
          sampleDngBytes: sampleDng,
          sampleEncodedBytes: sim.ungradedBmpBytes,
          sampleRgbFrame: CapturedRgbCameraFrame(
            width: w,
            height: h,
            rgbBytes: rgbBytes,
          ),
          captureDir: captureDir,
        );

        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(createTestStorageLocations()),
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(driverOverride: fakeDriver),
            ),
          ],
        );
        addTearDown(container.dispose);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // 1. Enable live device camera when RAW_SENSOR is supported.
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.webOrDeviceCamera,
        );
        var state = container.read(filmicStudioControllerProvider);
        expect(state.liveCameraStatus, isA<LiveCameraStreaming>());
        expect(state.hardwareCapabilities.supportsRawSensor, isTrue);
        expect(
          state.hardwareCapabilities.deviceModel,
          equals('Pixel 9 Pro (Main RAW16)'),
        );

        // 2. Capture a 16-bit RAW_SENSOR DNG photo from the device stack.
        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();
        state = container.read(filmicStudioControllerProvider);
        final rawCapture = state.capturedRoll.first;
        expect(
          rawCapture.captureTier,
          equals(HardwareCameraCaptureTier.hardwareRaw16Dng),
        );
        expect(rawCapture.timestampIso, contains('HW-RAW16'));
        expect(rawCapture.rawMetadata?.cfaPattern, equals('RGGB'));
        expect(rawCapture.rawMetadata?.whiteLevels.first, equals(65535));
        expect(rawCapture.dngSizeBytes, greaterThan(0));

        // 3. Capture a 4x 16-bit RAW_SENSOR burst from the device stack.
        controller.selectCaptureMode(CaptureMode.burstStack4x);
        await controller.triggerShutterCapture();
        state = container.read(filmicStudioControllerProvider);
        final burstCapture = state.capturedRoll.first;
        expect(
          burstCapture.captureTier,
          equals(HardwareCameraCaptureTier.hardwareBayerBurst16),
        );
        expect(burstCapture.timestampIso, contains('HW-BURST16'));

        // 4. Simulate switching to a device/lens that does NOT support RAW_SENSOR:
        //    verify automatic fallback to the hardware JPEG stack.
        fakeDriver.supportsRawSensor = false;
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.webOrDeviceCamera,
        );
        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();
        state = container.read(filmicStudioControllerProvider);
        final jpegFallbackCapture = state.capturedRoll.first;
        expect(
          jpegFallbackCapture.captureTier,
          equals(HardwareCameraCaptureTier.hardwareJpegFallback),
        );
        expect(jpegFallbackCapture.timestampIso, contains('HW-JPEG'));
        expect(
          jpegFallbackCapture.fallbackReason,
          contains('REQUEST_AVAILABLE_CAPABILITIES_RAW'),
        );
        expect(jpegFallbackCapture.jpegSizeBytes, greaterThan(0));
      },
    );
  });
}
