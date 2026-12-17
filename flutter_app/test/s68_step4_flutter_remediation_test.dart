import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/utils/bmp_rgb_decoder.dart';
import 'package:filmic/src/core/utils/photo_metadata_stripper.dart';
import 'package:filmic/src/features/darkroom/darkroom_loupe_overlay.dart';
import 'package:filmic/src/rust/api/capture.dart' as rust_capture;
import 'package:filmic/src/rust/capture/transform.dart' as rust_transform;
import 'package:filmic/src/services/capture_queue_service.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _totalStressTickets = 100;
const int _heavyPayloadByteLength = 32768;
const double _floatEpsilon = 1e-5;

String _buildLutA() => '''
TITLE "LUT Alpha"
LUT_3D_SIZE 2
0.000000 0.000000 0.000000
1.000000 0.200000 0.000000
0.000000 0.800000 0.000000
1.000000 0.800000 0.000000
0.000000 0.000000 0.900000
1.000000 0.200000 0.900000
0.000000 0.800000 0.900000
1.000000 1.000000 0.900000
''';

String _buildLutB() => '''
TITLE "LUT Bravo"
LUT_3D_SIZE 2
0.050000 0.000000 0.100000
0.800000 0.000000 0.100000
0.050000 1.000000 0.100000
0.800000 1.000000 0.100000
0.050000 0.000000 1.000000
0.800000 0.000000 1.000000
0.050000 1.000000 1.000000
0.900000 1.000000 1.000000
''';

rust_capture.DevelopedCaptureFile _buildHeavyDevelopedFile({
  required FilmicBridgeService bridge,
  required String outputPath,
}) {
  final scopes = bridge.computeScopes(
    rgbBytes: Uint8List(3),
    width: 1,
    height: 1,
    awbAlgorithm: AwbAlgorithm.weightedGrayWorld,
  );
  final finishing = CaptureFinishing(
    framing: const FramingSpec(cropFactor: 1.0, aspect: AspectFrame.native),
    orientation: rust_transform.TiffOrientation.topLeft,
    output: OutputResolution.native,
  );
  final plan = bridge.planCaptureFraming(
    sensorWidth: 64,
    sensorHeight: 48,
    finishing: finishing,
  );
  return rust_capture.DevelopedCaptureFile(
    outputJpegPath: outputPath,
    previewJpegBytes: Uint8List(_heavyPayloadByteLength),
    ungradedPreviewJpegBytes: Uint8List(_heavyPayloadByteLength),
    tier: rust_capture.CaptureTier.values.first,
    plan: plan,
    manifest: buildDevelopedFrameManifest(
      width: 64,
      height: 48,
      executionBackend: 'CPU-Test',
      processingTimeMs: 4.2,
      scopes: scopes,
    ),
    exposureMatchEv: 0.0,
    contrastMatchDelta: 0.0,
  );
}

double _meanBmpLuma(Uint8List bmpBytes, int width, int height) {
  final decoded = BmpRgbDecoder.extractRgb8Frame(
    bmpBytes,
    width: width,
    height: height,
  );
  if (decoded == null || decoded.rgbBytes.isEmpty) {
    return 0.0;
  }
  var sum = 0;
  for (final byte in decoded.rgbBytes) {
    sum += byte;
  }
  return sum / decoded.rgbBytes.length;
}

final class _GateableMultiCameraService extends CrossPlatformCameraService {
  final List<String> selectedCameraIds = <String>[];
  final Map<String, Completer<bool>> switchGatesByCameraId =
      <String, Completer<bool>>{};
  final StreamController<CapturedRgbCameraFrame> previewFramesController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  bool streaming = true;
  String activeCameraId = 'cam_main';

  static const List<PhysicalCameraSpec> _physicalSpecs = <PhysicalCameraSpec>[
    PhysicalCameraSpec(
      cameraId: 'cam_main',
      lensFacing: CameraLensFacing.back,
      focalLengthMm: 6.8,
      sensorWidthMm: 9.8,
      sensorHeightMm: 7.35,
      pixelWidth: 8000,
      pixelHeight: 6000,
      equivalentFocalMm: 24.0,
      apertureFNumber: 1.78,
    ),
    PhysicalCameraSpec(
      cameraId: 'cam_tele3x',
      lensFacing: CameraLensFacing.back,
      focalLengthMm: 12.5,
      sensorWidthMm: 5.6,
      sensorHeightMm: 4.2,
      pixelWidth: 4000,
      pixelHeight: 3000,
      equivalentFocalMm: 77.3,
      apertureFNumber: 2.8,
    ),
  ];

  @override
  HardwareCameraCapabilities get capabilities => HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        cameraId: activeCameraId,
        activePhysicalCameraId: activeCameraId,
        deviceMake: 'Generic',
        deviceModel: 'DualLensTestRig',
        cfaPattern: 'RGGB',
        sensorWidth: 8000,
        sensorHeight: 6000,
        lensFacing: CameraLensFacing.back,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.maximumResolution,
        physicalCameras: _physicalSpecs,
      );

  @override
  bool get isLiveCameraStreaming => streaming;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
        started: streaming,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      previewFramesController.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      streaming;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedCameraIds.add(cameraId);
    final gate = switchGatesByCameraId[cameraId];
    final ok = gate != null ? await gate.future : true;
    if (ok) {
      activeCameraId = cameraId;
    }
    return ok;
  }

  @override
  Future<bool> setZoomFactor(double zoomFactor) async => true;

  @override
  void dispose() {
    unawaited(previewFramesController.close());
    super.dispose();
  }
}

void main() {
  const bridge = FilmicBridgeService();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel();
  });

  group('1. [P0] CaptureQueueService bounded tickets & payload stripping', () {
    test(
      'delivers full payloads to callers while stripping _ticketsById, bounding to <= 64, and clearing on dispose',
      () async {
        final queue = CaptureQueueService();
        final ticketIds = <String>[];
        for (var i = 0; i < _totalStressTickets; i++) {
          final frameId = 'FRM-${(i + 1).toString().padLeft(4, '0')}';
          if (i.isEven) {
            final ticket = queue.enqueueCaptureDevelopment(
              job: CaptureDevelopmentJob(
                frameId: frameId,
                inputPath: '/tmp/in_$i.dng',
                outputJpegPath: '/tmp/out_$i.jpg',
              ),
              developTask: () async => _buildHeavyDevelopedFile(
                bridge: bridge,
                outputPath: '/tmp/out_$i.jpg',
              ),
            );
            ticketIds.add(ticket.ticketId);
            final completed =
                (await ticket.whenCompleted).state as QueuedCompleted;
            expect(
              completed.developedFile?.previewJpegBytes.length,
              equals(_heavyPayloadByteLength),
            );
          } else {
            final customBytes = await queue.enqueueCustomTask<Uint8List>(
              frameId: frameId,
              task: () async => Uint8List(_heavyPayloadByteLength)..[0] = 0x5A,
            );
            expect(customBytes?.first, equals(0x5A));
            ticketIds.add(queue.tickets.last.ticketId);
          }
        }

        expect(
          queue.tickets.length,
          equals(CaptureQueueService.maxRetainedTerminalTickets),
        );
        const evicted = _totalStressTickets -
            CaptureQueueService.maxRetainedTerminalTickets;
        for (var i = 0; i < evicted; i++) {
          expect(queue.ticketFor(ticketIds[i]), isNull);
        }
        for (var i = evicted; i < _totalStressTickets; i++) {
          final retained = queue.ticketFor(ticketIds[i])!;
          final state = retained.state as QueuedCompleted;
          expect(state.developedFile, isNull);
          expect(state.customResult, isNull);
          final detached =
              (await retained.whenCompleted).state as QueuedCompleted;
          expect(detached.developedFile, isNull);
          expect(detached.customResult, isNull);
        }

        await queue.dispose();
        expect(queue.tickets, isEmpty);
        expect(queue.ticketFor(ticketIds.last), isNull);
      },
    );

    test(
      'completes in-flight active completers on dispose and never re-populates tickets on late task completion',
      () async {
        final queue = CaptureQueueService();
        final startedGate = Completer<void>();
        final finishGate = Completer<rust_capture.DevelopedCaptureFile>();

        final inFlightTicket = queue.enqueueCaptureDevelopment(
          job: const CaptureDevelopmentJob(
            frameId: 'FRM-0901',
            inputPath: '/tmp/inflight.dng',
            outputJpegPath: '/tmp/inflight.jpg',
          ),
          developTask: () {
            startedGate.complete();
            return finishGate.future;
          },
        );
        final queuedCustomFuture = queue.enqueueCustomTask<int>(
          frameId: 'FRM-0902',
          task: () async => 42,
        );

        await startedGate.future;
        expect(queue.activeAndQueuedPaths, contains('/tmp/inflight.dng'));

        await queue.dispose();
        expect(queue.tickets, isEmpty);
        expect(queue.activeAndQueuedPaths, isEmpty);

        final cancelledActive = await inFlightTicket.whenCompleted;
        expect(cancelledActive.state, isA<QueuedCancelled>());
        expect(await queuedCustomFuture, isNull);

        finishGate.complete(
          _buildHeavyDevelopedFile(
            bridge: bridge,
            outputPath: '/tmp/inflight.jpg',
          ),
        );
        await Future<void>.delayed(Duration.zero);

        expect(queue.tickets, isEmpty);
        expect(queue.ticketFor(inFlightTicket.ticketId), isNull);
        expect(queue.activeAndQueuedPaths, isEmpty);
      },
    );
  });

  group('2. [P1] .cube LUT Mix Strength & _activeCustomCubeLutRawText', () {
    test(
      'strips inline # comments and blends DOMAIN_MIN/MAX, LUT_3D_INPUT_RANGE, and 1D+3D shapers toward exact domain identity',
      () {
        const domain3dCube = '''
# LUT_SPACE: SceneLinearRec2020
TITLE "Cinema #7" # inline header comment
LUT_3D_SIZE 2 # lattice edge
DOMAIN_MIN -0.200000 0.100000 -0.500000 # min bounds
DOMAIN_MAX 1.400000 1.100000 1.500000 # max bounds
# pure comment row inside file
0.100000 0.250000 0.000000 # r0 g0 b0
1.200000 0.250000 0.000000 # r1 g0 b0
0.100000 0.950000 0.000000
1.200000 0.950000 0.000000
0.100000 0.250000 1.100000
1.200000 0.250000 1.100000
0.100000 0.950000 1.100000
1.200000 0.950000 1.100000
''';
        final identity3d = blendCubeLutTextStrength(domain3dCube, 0.0);
        expect(identity3d, contains('# LUT_SPACE: SceneLinearRec2020'));
        expect(identity3d, contains('TITLE "Cinema #7"'));
        expect(identity3d, isNot(contains('# inline header comment')));
        expect(identity3d, contains('-0.200000 0.100000 -0.500000'));
        expect(identity3d, contains('1.400000 0.100000 -0.500000'));
        expect(identity3d, contains('-0.200000 1.100000 -0.500000'));
        expect(identity3d, contains('1.400000 1.100000 1.500000'));
        final parsedDomain = bridge.parseCustomCubeLut(identity3d);
        expect(parsedDomain.title, equals('Cinema #7'));
        expect(parsedDomain.dimension, equals(2));

        const range3dCube = '''
LUT_3D_SIZE 2
LUT_3D_INPUT_RANGE -0.5 1.5
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
''';
        final identityRange = blendCubeLutTextStrength(range3dCube, 0.0);
        expect(identityRange, contains('-0.500000 -0.500000 -0.500000'));
        expect(identityRange, contains('1.500000 1.500000 1.500000'));
        expect(bridge.parseCustomCubeLut(identityRange).latticePoints, 8);

        const standalone1dCube = '''
TITLE "Shaper1D"
LUT_1D_SIZE 3
DOMAIN_MIN -0.100000 0.000000 0.200000
DOMAIN_MAX 1.100000 2.000000 1.200000
0.000000 0.100000 0.300000
0.800000 1.400000 0.900000
1.000000 1.800000 1.100000
''';
        final identity1d = blendCubeLutTextStrength(standalone1dCube, 0.0);
        expect(identity1d, contains('-0.100000 0.000000 0.200000'));
        expect(identity1d, contains('0.500000 1.000000 0.700000'));
        expect(identity1d, contains('1.100000 2.000000 1.200000'));
        expect(
          bridge.parseCustomCubeLut(identity1d).latticePoints,
          greaterThan(0),
        );

        const combined1d3dCube = '''
TITLE "Combined1D3D"
LUT_1D_SIZE 3
LUT_3D_SIZE 2
0.100000 0.100000 0.100000
0.700000 0.600000 0.400000
0.950000 0.950000 0.950000
0.050000 0.020000 0.010000
0.900000 0.020000 0.010000
0.050000 0.920000 0.010000
0.900000 0.920000 0.010000
0.050000 0.020000 0.880000
0.900000 0.020000 0.880000
0.050000 0.920000 0.880000
0.900000 0.920000 0.880000
''';
        final halfCombined = blendCubeLutTextStrength(combined1d3dCube, 0.5);
        expect(halfCombined, contains('0.050000 0.050000 0.050000'));
        expect(halfCombined, contains('0.600000 0.550000 0.450000'));
        expect(halfCombined, contains('0.950000 0.960000 0.940000'));
        expect(bridge.parseCustomCubeLut(halfCombined).dimension, equals(2));
      },
    );

    test(
      'direct LUT imports always replace _activeCustomCubeLutRawText and apply customLutMixStrength',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        final lutA = _buildLutA();
        final lutB = _buildLutB();
        final fileA = File(joinStoragePath(locations.exportsDir, 'alpha.cube'))
          ..createSync(recursive: true)
          ..writeAsStringSync(lutA);
        final fileB = File(joinStoragePath(locations.exportsDir, 'bravo.cube'))
          ..writeAsStringSync(lutB);

        await ctrl.setCustomLutMixStrength(0.5);
        expect(ctrl.importCustomCubeLut(lutA)?.title, equals('LUT Alpha'));
        expect(ctrl.debugActiveCustomCubeLutRawText, equals(lutA));

        expect(ctrl.importCustomCubeLut(lutB)?.title, equals('LUT Bravo'));
        expect(ctrl.debugActiveCustomCubeLutRawText, equals(lutB));

        await ctrl.setCustomLutMixStrength(0.25);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .customLutSummary
              ?.title,
          equals('LUT Bravo'),
        );

        expect(
          (await ctrl.importCustomCubeLutAsync(lutA))?.title,
          equals('LUT Alpha'),
        );
        expect(ctrl.debugActiveCustomCubeLutRawText, equals(lutA));

        expect(
          ctrl.importCustomCubeLutFromFile(fileB.path)?.title,
          equals('LUT Bravo'),
        );
        expect(ctrl.debugActiveCustomCubeLutRawText, equals(lutB));

        expect(ctrl.importRecipeDeepLinkOrJson(fileA.path), isTrue);
        expect(ctrl.debugActiveCustomCubeLutRawText, equals(lutA));
      },
    );
  });

  group('3. [P1] _dngDecodeSignature & trashed/pruned DNG session eviction',
      () {
    test(
      'scrubbing captureSharpening or chromaticAberrationAmount reopens DNG session and trash/prune closes it',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        ctrl.selectCaptureMode(CaptureMode.singleRawDng);
        await ctrl.triggerShutterCapture();
        await Future<void>.delayed(Duration.zero);

        ctrl.openSelectedPhotoInFilmLab();
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(exposureCompensation: 0.4),
        );
        await Future<void>.delayed(const Duration(milliseconds: 30));
        final session1 = ctrl.debugActiveDngPreviewSessionId;
        expect(session1, isNotNull);

        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(captureSharpening: 0.68),
        );
        await Future<void>.delayed(const Duration(milliseconds: 30));
        final session2 = ctrl.debugActiveDngPreviewSessionId;
        expect(session2, isNotNull);
        expect(session2, isNot(equals(session1)));

        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(chromaticAberrationAmount: 0.72),
        );
        await Future<void>.delayed(const Duration(milliseconds: 30));
        final session3 = ctrl.debugActiveDngPreviewSessionId;
        expect(session3, isNotNull);
        expect(session3, isNot(equals(session2)));

        final photoId =
            container.read(filmicStudioControllerProvider).selectedCapture!.id;
        await ctrl.trashPhotoById(photoId);
        expect(ctrl.debugActiveDngPreviewSessionId, isNull);

        await ctrl.restoreTrashedItem(photoId);
        ctrl.openSelectedPhotoInFilmLab();
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(exposureCompensation: 0.6),
        );
        await Future<void>.delayed(const Duration(milliseconds: 30));
        expect(ctrl.debugActiveDngPreviewSessionId, isNotNull);

        expect(await ctrl.pruneCaptureRawNegativeById(photoId), isTrue);
        expect(ctrl.debugActiveDngPreviewSessionId, isNull);
      },
    );
  });

  group('4. [P1] Film Lab 1:1 Loupe live ROI & Hold-Compare sizing', () {
    testWidgets(
      'Film Lab 1:1 Loupe renders live edited ROI instead of stale disk JPEG and gates native size on holdingOriginalCompare',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(1280, 900));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final container = createTestContainer();
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        ctrl.selectFilmStock(FilmStockId.chrome64);
        ctrl.selectCaptureMode(CaptureMode.singleRawDng);
        await ctrl.triggerShutterCapture();

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(const Duration(milliseconds: 50));

        final uneditedCapture =
            container.read(filmicStudioControllerProvider).selectedCapture!;
        final staleDiskRoi = (await ctrl.renderCaptureOneToOneLoupeRoi(
          capture: uneditedCapture,
          normX: 0.5,
          normY: 0.5,
          outWidth: 96,
          outHeight: 96,
        ))!;
        final staleMeanLuma = _meanBmpLuma(
          staleDiskRoi.bmpBytes,
          staleDiskRoi.width,
          staleDiskRoi.height,
        );

        ctrl.openSelectedPhotoInFilmLab();
        await tester.pump(const Duration(milliseconds: 30));
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(exposureCompensation: 2.5),
        );
        await tester.pump(const Duration(milliseconds: 50));

        ctrl.setDarkroomOneToOneLoupe(
          active: true,
          normalizedPosition: const Offset(0.5, 0.5),
        );
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 80));

        final filmLabLoupe = tester.widget<DarkroomOneToOneLoupeOverlay>(
          find.byType(DarkroomOneToOneLoupeOverlay),
        );
        expect(filmLabLoupe.fullResRoiCrop, isNotNull);
        final liveMeanLuma = _meanBmpLuma(
          filmLabLoupe.fullResRoiCrop!.bmpBytes,
          filmLabLoupe.fullResRoiCrop!.width,
          filmLabLoupe.fullResRoiCrop!.height,
        );
        expect(liveMeanLuma, greaterThan(staleMeanLuma + 15.0));

        ctrl.setHoldingOriginalCompare(true);
        await tester.pump(const Duration(milliseconds: 30));
        final filmLabHoldLoupe = tester.widget<DarkroomOneToOneLoupeOverlay>(
          find.byType(DarkroomOneToOneLoupeOverlay),
        );
        expect(filmLabHoldLoupe.fullResRoiCrop, isNull);
        expect(filmLabHoldLoupe.nativeImageWidth, equals(0));
        expect(filmLabHoldLoupe.nativeImageHeight, equals(0));
        ctrl.setHoldingOriginalCompare(false);
        ctrl.setDarkroomOneToOneLoupe(active: false);

        ctrl.finishPhotoEdit(
          keepChanges: false,
          returnTo: WorkspaceTab.darkroom,
        );
        await tester.pump(const Duration(milliseconds: 50));
        ctrl.setDarkroomOneToOneLoupe(
          active: true,
          normalizedPosition: const Offset(0.5, 0.5),
        );
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 80));
        ctrl.setHoldingOriginalCompare(true);
        await tester.pump(const Duration(milliseconds: 30));

        final darkroomHoldLoupe = tester.widget<DarkroomOneToOneLoupeOverlay>(
          find.byType(DarkroomOneToOneLoupeOverlay),
        );
        expect(darkroomHoldLoupe.fullResRoiCrop, isNull);
        expect(darkroomHoldLoupe.nativeImageWidth, equals(0));
        expect(darkroomHoldLoupe.nativeImageHeight, equals(0));
      },
    );
  });

  group('5. [P1] selectFocalStopWithRouting A -> B -> A reversal safety', () {
    test(
      'serializes rapid A -> B -> A lens switches and awaits drain completion before resolving coalesced caller',
      () async {
        final mockCam = _GateableMultiCameraService();
        final gateB = Completer<bool>();
        mockCam.switchGatesByCameraId['cam_tele3x'] = gateB;

        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.connectLiveCamera();

        final stops = container.read(filmicStudioControllerProvider).focalStops;
        final stopMain =
            stops.firstWhere((s) => s.physicalCameraId == 'cam_main');
        final stopTele =
            stops.firstWhere((s) => s.physicalCameraId == 'cam_tele3x');

        mockCam.selectedCameraIds.clear();
        final routeToB = ctrl.selectFocalStopWithRouting(stopTele);
        await Future<void>.delayed(Duration.zero);
        expect(mockCam.selectedCameraIds, equals(<String>['cam_tele3x']));

        var routeBackToACompleted = false;
        final routeBackToA =
            ctrl.selectFocalStopWithRouting(stopMain).then((_) {
          routeBackToACompleted = true;
        });
        await Future<void>.delayed(Duration.zero);
        expect(routeBackToACompleted, isFalse);
        expect(mockCam.selectedCameraIds, equals(<String>['cam_tele3x']));

        gateB.complete(true);
        await routeBackToA;

        expect(routeBackToACompleted, isTrue);
        expect(
          mockCam.selectedCameraIds,
          equals(<String>['cam_tele3x', 'cam_main']),
        );
        expect(mockCam.activeCameraId, equals('cam_main'));
        expect(ctrl.debugHardwareActivePhysicalCameraId, equals('cam_main'));
        final settled = container.read(filmicStudioControllerProvider);
        expect(
          settled.focusExposureHud.activePhysicalCameraId,
          equals('cam_main'),
        );
        expect(settled.activeLensRoute?.physicalCameraId, equals('cam_main'));
        expect(
          settled.effectiveLensFocalMm,
          closeTo(stopMain.framedFocalMm, _floatEpsilon),
        );
        await routeToB;
      },
    );
  });
}
