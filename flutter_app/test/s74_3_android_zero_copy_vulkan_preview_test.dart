import 'dart:async';

import 'package:filmic/main.dart' hide GravityVector;
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace_preview.dart';
import 'package:filmic/src/features/viewfinder/live_preview_surface.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace_builders.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/io_camera/engine_frame_stream_pump.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _hardwareChannel = MethodChannel(
  HardwareCameraChannelName.methods,
);
const MethodChannel _controlChannel = MethodChannel(
  HardwareCameraChannelName.control,
);

const int _sensorWidth = 4032;
const int _sensorHeight = 3024;
const int _previewWidth = 720;
const int _previewHeight = 960;
const int _sampleRgbWidth = 32;
const int _sampleRgbHeight = 24;
const int _rgbChannels = 3;
const int _backSensorMountDegrees = 90;
const int _registeredTextureId = 77;
const int _switchedTextureId = 88;
const double _hwEvMin = -2.0;
const double _hwEvMax = 2.0;
const double _hwEvStep = 1.0 / 3.0;
const double _withinHwEv = 1.5;
const double _overflowHwEv = 3.0;
const double _expectedResidualEv = 1.0;
const double _evTolerance = 1e-5;
const double _customContrast = 1.35;
const double _customSaturation = 1.25;
const double _customTemperatureK = 6400.0;
const double _customTint = 14.0;
const double _customPeakingSensitivity = 0.65;
const double _twoXCropFactor = 2.0;
const double _canvasWidth = 400.0;
const double _canvasHeight = 720.0;
const double _faceCenterNorm = 0.5;
const double _faceSpanNorm = 0.25;
const double _faceConfidence = 0.92;
const int _rgbStrideR = 5;
const int _rgbStrideG = 9;
const int _rgbStrideB = 13;
const int _rgbByteMask = 0xFF;
const int _initialFrameSeedOffset = 7;
const int _fallbackFrameSeedOffset = 19;
const int _throttleTestWindowMs = 260;
const int _throttleWakeWindowMs = 60;
const int _maxThrottledPollsInWindow = 4;
const int _minFullRatePollsAfterWake = 2;
const int _minTextureScopeIntervalMs = 80;
const int _maxTextureScopeIntervalMs = 100;
const String _backCameraId = '0';
const String _teleCameraId = '2';
const String _deviceMake = 'Google';
const String _deviceModel = 'Pixel Fold';
const String _cfaRggb = 'RGGB';

Map<String, Object?> _androidCapabilitiesMap({
  String cameraId = _backCameraId,
  CameraLensFacing lensFacing = CameraLensFacing.back,
  PreviewRenderMode? previewRenderMode,
  int? previewTextureId,
}) => <String, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.cameraId: cameraId,
  HardwareCameraKey.deviceMake: _deviceMake,
  HardwareCameraKey.deviceModel: _deviceModel,
  HardwareCameraKey.cfaPattern: _cfaRggb,
  HardwareCameraKey.sensorWidth: _sensorWidth,
  HardwareCameraKey.sensorHeight: _sensorHeight,
  HardwareCameraKey.lensFacing: lensFacing.wire,
  HardwareCameraKey.sensorOrientationDegrees: _backSensorMountDegrees,
  HardwareCameraKey.rawResolutionMode: RawResolutionMode.maximumResolution.wire,
  HardwareCameraKey.fallbackReason: null,
  if (previewRenderMode != null)
    HardwareCameraKey.previewRenderMode: previewRenderMode.wire,
  if (previewRenderMode != null)
    HardwareCameraKey.previewTextureId: previewTextureId,
};

Uint8List _buildPatternRgbBytes({
  int width = _sampleRgbWidth,
  int height = _sampleRgbHeight,
  int seedOffset = 0,
}) {
  final bytes = Uint8List(width * height * _rgbChannels);
  for (var y = 0; y < height; y++) {
    for (var x = 0; x < width; x++) {
      final idx = (y * width + x) * _rgbChannels;
      bytes[idx] = ((x * _rgbStrideR) + seedOffset) & _rgbByteMask;
      bytes[idx + 1] = ((y * _rgbStrideG) + seedOffset) & _rgbByteMask;
      bytes[idx + 2] = (((x + y) * _rgbStrideB) + seedOffset) & _rgbByteMask;
    }
  }
  return bytes;
}

CapturedRgbCameraFrame _buildSampleCameraFrame({
  double cropFactor = LayoutConstants.unscaledCropFactor,
  int seedOffset = 0,
  List<HardwareFaceRect> detectedFaces = const <HardwareFaceRect>[],
}) => CapturedRgbCameraFrame(
  width: _sampleRgbWidth,
  height: _sampleRgbHeight,
  rgbBytes: _buildPatternRgbBytes(seedOffset: seedOffset),
  cropFactor: cropFactor,
  cameraId: _backCameraId,
  detectedFaces: detectedFaces,
);

final class _AndroidVulkanTextureDriver implements ZslTextureCameraDriver {
  _AndroidVulkanTextureDriver({
    int? initialTextureId = _registeredTextureId,
    PreviewRenderMode initialRenderMode = PreviewRenderMode.flutterTexture,
  }) : _previewTextureId = initialTextureId,
       _previewRenderMode = initialRenderMode;

  int? _previewTextureId;
  PreviewRenderMode _previewRenderMode;
  CapturedRgbCameraFrame? _latestFrame;
  final StreamController<CapturedRgbCameraFrame> _frames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  final StreamController<GravityVector> _gravity =
      StreamController<GravityVector>.broadcast();

  static const HardwareCameraCapabilities _caps = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: _backCameraId,
    deviceMake: _deviceMake,
    deviceModel: _deviceModel,
    cfaPattern: _cfaRggb,
    sensorWidth: _sensorWidth,
    sensorHeight: _sensorHeight,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
    supportsFaceDetection: true,
    exposureCompensationRangeStops: ExposureCompensationRange(
      minEv: _hwEvMin,
      maxEv: _hwEvMax,
      stepEv: _hwEvStep,
    ),
  );

  @override
  int? get previewTextureId => _previewTextureId;

  @override
  PreviewRenderMode get previewRenderMode => _previewRenderMode;

  void emitFrame(CapturedRgbCameraFrame frame) {
    _latestFrame = frame;
    if (!_frames.isClosed) {
      _frames.add(frame);
    }
  }

  void simulateFallbackToEngineFrameStream() {
    _previewRenderMode = PreviewRenderMode.engineFrameStream;
    _previewTextureId = null;
  }

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => _caps;

  @override
  Future<bool> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    _latestFrame ??= _buildSampleCameraFrame();
    return true;
  }

  @override
  Stream<CapturedRgbCameraFrame> previewFrames() => _frames.stream;

  @override
  Stream<GravityVector> gravityVectors() => _gravity.stream;

  @override
  CapturedRgbCameraFrame? grabCurrentRgbFrame() => _latestFrame;

  @override
  Future<HardwareCameraPhotoPayload> captureStillPhoto(
    HardwareCaptureRequest request,
  ) => throw UnimplementedError();

  @override
  Future<bool> prepareShutterHalfPress() async => true;

  @override
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) => throw UnimplementedError();

  @override
  void stopLiveStream() {}

  void dispose() {
    unawaited(_frames.close());
    unawaited(_gravity.close());
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  tearDown(() {
    messenger.setMockMethodCallHandler(_hardwareChannel, null);
    messenger.setMockMethodCallHandler(_controlChannel, null);
    EngineFrameStreamPump.setPausedOffscreen(false);
    EngineFrameStreamPump.setPreferFullRatePolling(false);
  });

  group('Track S74.3 Part A — Android FlutterTexture Request & Honest Fallback', () {
    test(
      'Android requests flutterTexture while iOS/macOS request engineFrameStream, with honest pre-API-29 and mid-stream fallbacks',
      () async {
        final recordedStartArgs = <HostCameraPlatform, Map<Object?, Object?>>{};
        var fallbackOnNextPoll = false;
        var pollCount = 0;

        messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _androidCapabilitiesMap();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            final args = call.arguments as Map<Object?, Object?>;
            final requestedMode =
                args[HardwareCameraKey.previewRenderMode] as String?;
            final grantTexture =
                requestedMode == PreviewRenderMode.flutterTexture.wire;
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: grantTexture
                  ? _registeredTextureId
                  : null,
              HardwareCameraKey.previewRenderMode: grantTexture
                  ? PreviewRenderMode.flutterTexture.wire
                  : PreviewRenderMode.engineFrameStream.wire,
            };
          }
          if (call.method == HardwareCameraMethod.selectPhysicalCamera.wire) {
            return _androidCapabilitiesMap(
              cameraId: _teleCameraId,
              previewRenderMode: PreviewRenderMode.flutterTexture,
              previewTextureId: _switchedTextureId,
            );
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            pollCount += 1;
            final mode = fallbackOnNextPoll
                ? PreviewRenderMode.engineFrameStream
                : PreviewRenderMode.flutterTexture;
            final tid = fallbackOnNextPoll ? null : _switchedTextureId;
            return <String, Object?>{
              HardwareCameraKey.width: _sampleRgbWidth,
              HardwareCameraKey.height: _sampleRgbHeight,
              HardwareCameraKey.rgbBytes: _buildPatternRgbBytes(),
              HardwareCameraKey.cropFactor: LayoutConstants.unscaledCropFactor,
              HardwareCameraKey.cameraId: _teleCameraId,
              HardwareCameraKey.previewRenderMode: mode.wire,
              HardwareCameraKey.previewTextureId: tid,
            };
          }
          if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
            return true;
          }
          return null;
        });

        for (final platform in <HostCameraPlatform>[
          HostCameraPlatform.android,
          HostCameraPlatform.ios,
          HostCameraPlatform.macos,
        ]) {
          Map<Object?, Object?>? capturedArgs;
          messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
            if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
              return _androidCapabilitiesMap();
            }
            if (call.method == HardwareCameraMethod.startLiveStream.wire) {
              capturedArgs = call.arguments as Map<Object?, Object?>;
              final requestedMode =
                  capturedArgs![HardwareCameraKey.previewRenderMode] as String?;
              final grantTexture =
                  requestedMode == PreviewRenderMode.flutterTexture.wire;
              return <String, Object?>{
                HardwareCameraKey.started: true,
                HardwareCameraKey.previewTextureId: grantTexture
                    ? _registeredTextureId
                    : null,
                HardwareCameraKey.previewRenderMode: grantTexture
                    ? PreviewRenderMode.flutterTexture.wire
                    : PreviewRenderMode.engineFrameStream.wire,
              };
            }
            if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
              return true;
            }
            return null;
          });

          final controller = PlatformWebCameraController(
            platformOverride: platform,
          );
          final state = await controller.startLiveStream(
            targetWidth: _previewWidth,
            targetHeight: _previewHeight,
          );
          recordedStartArgs[platform] = capturedArgs!;
          if (platform == HostCameraPlatform.android) {
            expect(state.usesFlutterTexture, isTrue);
            expect(state.previewTextureId, _registeredTextureId);
            expect(state.previewRenderMode, PreviewRenderMode.flutterTexture);
          } else {
            expect(state.usesFlutterTexture, isFalse);
            expect(state.previewTextureId, isNull);
            expect(
              state.previewRenderMode,
              PreviewRenderMode.engineFrameStream,
            );
          }
          controller.dispose();
        }

        expect(
          recordedStartArgs[HostCameraPlatform.android]![HardwareCameraKey
              .previewRenderMode],
          PreviewRenderMode.flutterTexture.wire,
        );
        expect(
          recordedStartArgs[HostCameraPlatform.ios]![HardwareCameraKey
              .previewRenderMode],
          PreviewRenderMode.engineFrameStream.wire,
        );
        expect(
          recordedStartArgs[HostCameraPlatform.macos]![HardwareCameraKey
              .previewRenderMode],
          PreviewRenderMode.engineFrameStream.wire,
        );

        // Honest fallback when Android native plugin rejects Vulkan (API < 29 or init failure).
        messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _androidCapabilitiesMap();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: null,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.engineFrameStream.wire,
            };
          }
          if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
            return true;
          }
          return null;
        });
        final preApi29Controller = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        final fallbackState = await preApi29Controller.startLiveStream(
          targetWidth: _previewWidth,
          targetHeight: _previewHeight,
        );
        expect(fallbackState.started, isTrue);
        expect(fallbackState.usesFlutterTexture, isFalse);
        expect(fallbackState.previewTextureId, isNull);
        expect(
          fallbackState.previewRenderMode,
          PreviewRenderMode.engineFrameStream,
        );
        preApi29Controller.dispose();

        // Physical lens switch preserves texture & runtime poll fallback updates liveStreamState.
        messenger.setMockMethodCallHandler(_hardwareChannel, (call) async {
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            return _androidCapabilitiesMap();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewTextureId: _registeredTextureId,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.flutterTexture.wire,
            };
          }
          if (call.method == HardwareCameraMethod.selectPhysicalCamera.wire) {
            return _androidCapabilitiesMap(
              cameraId: _teleCameraId,
              previewRenderMode: PreviewRenderMode.flutterTexture,
              previewTextureId: _switchedTextureId,
            );
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            pollCount += 1;
            return <String, Object?>{
              HardwareCameraKey.width: _sampleRgbWidth,
              HardwareCameraKey.height: _sampleRgbHeight,
              HardwareCameraKey.rgbBytes: _buildPatternRgbBytes(),
              HardwareCameraKey.cropFactor: LayoutConstants.unscaledCropFactor,
              HardwareCameraKey.cameraId: _teleCameraId,
              HardwareCameraKey.previewRenderMode: fallbackOnNextPoll
                  ? PreviewRenderMode.engineFrameStream.wire
                  : PreviewRenderMode.flutterTexture.wire,
              HardwareCameraKey.previewTextureId: fallbackOnNextPoll
                  ? null
                  : _switchedTextureId,
            };
          }
          if (call.method == HardwareCameraMethod.stopLiveStream.wire) {
            return true;
          }
          return null;
        });

        final switchController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(switchController.dispose);
        final emittedTextureIds = <int?>[];
        final tidSub = switchController.previewTextureIds.listen(
          emittedTextureIds.add,
        );
        addTearDown(tidSub.cancel);

        await switchController.startLiveStream(
          targetWidth: _previewWidth,
          targetHeight: _previewHeight,
        );
        expect(switchController.previewTextureId, _registeredTextureId);

        final switched = await switchController.selectPhysicalCamera(
          _teleCameraId,
        );
        expect(switched, isTrue);
        expect(
          switchController.previewRenderMode,
          PreviewRenderMode.flutterTexture,
        );
        expect(switchController.previewTextureId, _switchedTextureId);

        fallbackOnNextPoll = true;
        final frameReceived = Completer<CapturedRgbCameraFrame>();
        final frameSub = switchController.previewFrames.listen((frame) {
          if (!frameReceived.isCompleted) {
            frameReceived.complete(frame);
          }
        });
        addTearDown(frameSub.cancel);
        await frameReceived.future;
        expect(pollCount, greaterThanOrEqualTo(1));
        expect(
          switchController.previewRenderMode,
          PreviewRenderMode.engineFrameStream,
        );
        expect(switchController.previewTextureId, isNull);
        expect(
          emittedTextureIds,
          containsAllInOrder(<int?>[
            _registeredTextureId,
            _switchedTextureId,
            null,
          ]),
        );
      },
    );

    testWidgets(
      'EngineFrameStreamPump throttles to ~10-12 Hz textureScopePollInterval when Vulkan texture is active and wakes immediately for full-rate compare',
      (tester) async {
        expect(
          EngineFrameStreamPump.textureScopePollInterval.inMilliseconds,
          inInclusiveRange(
            _minTextureScopeIntervalMs,
            _maxTextureScopeIntervalMs,
          ),
        );
        EngineFrameStreamPump.setPausedOffscreen(false);
        EngineFrameStreamPump.setPreferFullRatePolling(false);

        final sink = StreamController<CapturedRgbCameraFrame>.broadcast();
        final sub = sink.stream.listen((_) {});
        addTearDown(sub.cancel);
        addTearDown(sink.close);
        var pollCount = 0;
        var streaming = true;

        final pump = EngineFrameStreamPump(
          channel: _hardwareChannel,
          previewFramesSink: sink,
          pollInterval: livePreviewPollInterval,
          pollIntervalResolver: () =>
              EngineFrameStreamPump.preferFullRatePolling
              ? livePreviewPollInterval
              : EngineFrameStreamPump.textureScopePollInterval,
          decodeFrame: (_) => _buildSampleCameraFrame(),
          onFramePolled: (_) {},
          pollDesktopFrame: () async {
            pollCount += 1;
            return _buildSampleCameraFrame();
          },
        );

        pump.schedulePump(
          usesNativeChannel: false,
          isStreaming: () => streaming,
        );
        await tester.pump(const Duration(milliseconds: _throttleTestWindowMs));
        final throttledPolls = pollCount;
        expect(throttledPolls, greaterThanOrEqualTo(2));
        expect(
          throttledPolls,
          lessThanOrEqualTo(_maxThrottledPollsInWindow),
          reason:
              'Throttled Vulkan texture scope cadence must stay ~10-12 Hz instead of 60-100 Hz',
        );

        // Entering Split/Hold Compare switches to full-rate and immediately wakes the timer.
        EngineFrameStreamPump.setPreferFullRatePolling(true);
        await tester.pump(const Duration(milliseconds: _throttleWakeWindowMs));
        final fullRateDelta = pollCount - throttledPolls;
        expect(fullRateDelta, greaterThanOrEqualTo(_minFullRatePollsAfterWake));

        streaming = false;
        pump.stop();
        await tester.pump();
      },
    );
  });

  group('Track S74.3 Part B — Live FilmRecipe Sync to Rust get_active_recipe()', () {
    test(
      'syncs film stock, hardware-adjusted EV, WB/sliders, overlays, and linear logMode to Rust active recipe whenever flutterTexture is active',
      () async {
        final driver = _AndroidVulkanTextureDriver();
        addTearDown(driver.dispose);
        final service = CrossPlatformCameraService(driverOverride: driver);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(service),
          ],
        );
        addTearDown(container.dispose);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        const bridge = FilmicBridgeService();
        await controller.connectLiveCamera();

        final connected = container.read(filmicStudioControllerProvider);
        expect(connected.livePreviewSurface, LivePreviewSurface.flutterTexture);
        expect(connected.previewTextureId, _registeredTextureId);
        expect(connected.previewRenderMode, PreviewRenderMode.flutterTexture);
        expect(
          EngineFrameStreamPump.preferFullRatePolling,
          isFalse,
          reason: 'Resting flutterTexture viewfinder runs throttled scope pump',
        );

        // Stock switch updates Rust active recipe filmStock + parameters immediately.
        controller.selectFilmStock(FilmStockId.golden200);
        final afterGolden = bridge.activeRecipe();
        expect(afterGolden.filmStock, FilmStockId.golden200);
        expect(afterGolden.logMode, SensorLogMode.linearScene.toRust());
        expect(afterGolden.time, 0.0);

        // Hardware EV (+1.5 EV within [-2, +2]) is NOT double-applied in Rust Vulkan recipe.
        controller.setExposureCompensation(_withinHwEv);
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(0.0, _evTolerance),
        );

        // Overflow EV (+3.0 EV beyond +2.0 ceiling) pushes exact +1.0 residual EV to Rust.
        controller.setExposureCompensation(_overflowHwEv);
        expect(
          bridge.activeRecipe().exposureCompensation,
          closeTo(_expectedResidualEv, _evTolerance),
        );

        // Slider + WB + monitoring overlays sync immediately into Rust active recipe.
        final curRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        controller.updateRecipe(
          curRecipe.copyWith(
            contrast: _customContrast,
            saturation: _customSaturation,
            smartAwb: false,
            temperature: _customTemperatureK,
            tint: _customTint,
          ),
        );
        controller.toggleFalseColor();
        controller.toggleZebraStripes();
        controller.setFocusPeakingSensitivity(_customPeakingSensitivity);

        final synced = bridge.activeRecipe();
        expect(synced.contrast, closeTo(_customContrast, _evTolerance));
        expect(synced.saturation, closeTo(_customSaturation, _evTolerance));
        expect(synced.smartAwb, isFalse);
        expect(synced.temperature, closeTo(_customTemperatureK, _evTolerance));
        expect(synced.tint, closeTo(_customTint, _evTolerance));
        expect(synced.overlays.falseColorEnabled, isTrue);
        expect(synced.overlays.zebraStripesEnabled, isTrue);
        expect(
          synced.peakingSensitivity,
          closeTo(_customPeakingSensitivity, _evTolerance),
        );
        expect(synced.time, 0.0);
      },
    );
  });

  group(
    'Track S74.3 Part C — Split/Hold/LogFlat Bitmap Fallback, Zero Double-Crop & Live Scope/AF Updates',
    () {
      testWidgets(
        'ViewfinderWorkspaceBuilders mounts Texture in normal flutterTexture mode without double-crop, yields cleanly on Split Compare / Hold Original / Log Flat View, and keeps scopes + AF flowing',
        (tester) async {
          final driver = _AndroidVulkanTextureDriver();
          addTearDown(driver.dispose);
          final service = CrossPlatformCameraService(driverOverride: driver);
          final container = createTestContainer(
            installCameraMock: false,
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWithValue(service),
            ],
          );
          addTearDown(container.dispose);

          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          await controller.connectLiveCamera();

          // Emit a camera frame with 2x baked Vulkan crop and a detected face.
          driver.emitFrame(
            _buildSampleCameraFrame(
              cropFactor: _twoXCropFactor,
              seedOffset: _initialFrameSeedOffset,
              detectedFaces: const <HardwareFaceRect>[
                HardwareFaceRect(
                  centerXNorm: _faceCenterNorm,
                  centerYNorm: _faceCenterNorm,
                  widthNorm: _faceSpanNorm,
                  heightNorm: _faceSpanNorm,
                  confidence: _faceConfidence,
                ),
              ],
            ),
          );
          await tester.pump();

          final liveState = container.read(filmicStudioControllerProvider);
          expect(liveState.liveFrame, isNotNull);
          expect(liveState.liveFrame!.scopes.lumaHistogram, isNotEmpty);
          expect(
            liveState.liveFrame!.scopes.focusSharpnessScore,
            greaterThanOrEqualTo(0.0),
          );
          expect(liveState.liveFrameCropFactor, _twoXCropFactor);

          final boxKey = GlobalKey();
          Future<void> pumpViewfinderState(FilmicStudioState s) async {
            await tester.pumpWidget(
              UncontrolledProviderScope(
                container: container,
                child: MaterialApp(
                  home: Scaffold(
                    body: SizedBox(
                      width: _canvasWidth,
                      height: _canvasHeight,
                      child: ViewfinderWorkspaceBuilders.buildLiveCanvas(
                        studioState: s,
                        controller: controller,
                        frame: s.liveFrame!,
                        viewfinderBoxKey: boxKey,
                        showMiniHistogram: false,
                        showLiveScopes: false,
                        dofBadge: null,
                      ),
                    ),
                  ),
                ),
              ),
            );
          }

          // 1. Normal live Viewfinder mounts zero-copy Texture(77) and avoids ViewfinderBmpFrame.
          await pumpViewfinderState(liveState);
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsOneWidget,
          );
          expect(
            tester
                .widget<Texture>(
                  find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
                )
                .textureId,
            _registeredTextureId,
          );
          expect(find.byType(ViewfinderBmpFrame), findsNothing);

          // Verify zero double-crop when Vulkan already baked 2.0x crop into the texture.
          final textureCropWidget = livePreviewSurfaceWidget(
            LivePreviewSurface.flutterTexture,
            previewTextureId: _registeredTextureId,
            renderMode: PreviewRenderMode.flutterTexture,
            cropScale: _twoXCropFactor,
            frameCropFactor: _twoXCropFactor,
          );
          expect(textureCropWidget, isNotNull);
          await tester.pumpWidget(
            MaterialApp(home: Scaffold(body: textureCropWidget!)),
          );
          final transform = tester.widget<Transform>(
            find.descendant(
              of: find.byKey(FilmicViewfinderKeys.viewfinderTextureCropTween),
              matching: find.byType(Transform),
            ),
          );
          expect(
            transform.transform.getMaxScaleOnAxis(),
            closeTo(LayoutConstants.unscaledCropFactor, _evTolerance),
          );

          // 2. Enabling Split Compare drops Texture overlay, populates ungraded BMP, and restores full-rate pump.
          controller.toggleSplitCompare();
          await tester.pump();
          final splitState = container.read(filmicStudioControllerProvider);
          expect(splitState.splitCompareEnabled, isTrue);
          expect(EngineFrameStreamPump.preferFullRatePolling, isTrue);
          expect(splitState.liveFrame!.ungradedBmpBytes, isNotEmpty);
          await pumpViewfinderState(splitState);
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsNothing,
          );
          expect(find.byType(ViewfinderBmpFrame), findsNWidgets(2));

          // Disabling Split Compare restores Texture(77) and throttled scope polling.
          controller.toggleSplitCompare();
          await tester.pump();
          final afterSplit = container.read(filmicStudioControllerProvider);
          expect(afterSplit.splitCompareEnabled, isFalse);
          expect(EngineFrameStreamPump.preferFullRatePolling, isFalse);
          expect(
            FilmicStudioControllerLivePipelineX.needsLiveBitmapOverlay(
              afterSplit.copyWith(inFlightCaptureFrameId: 'FRM-0001'),
            ),
            isFalse,
            reason:
                'Background RAW capture must not downgrade zero-copy FlutterTexture into 60 Hz bitmap polling',
          );
          await pumpViewfinderState(afterSplit);
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsOneWidget,
          );

          // 3. Enabling Hold Original bypasses Texture so ungraded bitmap renders cleanly.
          controller.setHoldingOriginalCompare(true);
          await tester.pump();
          final holdState = container.read(filmicStudioControllerProvider);
          expect(holdState.holdingOriginalCompare, isTrue);
          expect(EngineFrameStreamPump.preferFullRatePolling, isTrue);
          await pumpViewfinderState(holdState);
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsNothing,
          );
          expect(find.byType(ViewfinderBmpFrame), findsWidgets);
          controller.setHoldingOriginalCompare(false);
          await tester.pump();

          // 4. Video Log Flat View bypasses Texture so ungraded flat bitmap renders cleanly.
          final logFlatVideoState = container
              .read(filmicStudioControllerProvider)
              .copyWith(
                captureMode: CaptureMode.video,
                logFlatViewEnabled: true,
              );
          await pumpViewfinderState(logFlatVideoState);
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsNothing,
          );
          expect(find.byType(ViewfinderBmpFrame), findsOneWidget);

          // 5. FilmLabWorkspacePreviewStack mounts Texture in live mode when Split/Hold/LogFlat are OFF
          //    and yields cleanly to bitmaps when Split Compare is enabled.
          final labLiveState = container
              .read(filmicStudioControllerProvider)
              .copyWith(
                activeWorkspace: WorkspaceTab.filmLab,
                filmLabGradesSelectedPhoto: false,
                splitCompareEnabled: false,
                holdingOriginalCompare: false,
                logFlatViewEnabled: false,
              );
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                home: Scaffold(
                  body: SizedBox(
                    width: _canvasWidth,
                    height: _canvasHeight,
                    child: FilmLabWorkspacePreviewStack(
                      studioState: labLiveState,
                      controller: controller,
                      photoViewerKey:
                          GlobalKey<DarkroomInteractiveViewerState>(),
                      loadedUngradedFrameId: null,
                      loadedUngradedBmpBytes: null,
                      stockBannerLabel: null,
                      onStepFilmStock: (_) {},
                    ),
                  ),
                ),
              ),
            ),
          );
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsOneWidget,
          );

          final labSplitState = labLiveState.copyWith(
            splitCompareEnabled: true,
          );
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                home: Scaffold(
                  body: SizedBox(
                    width: _canvasWidth,
                    height: _canvasHeight,
                    child: FilmLabWorkspacePreviewStack(
                      studioState: labSplitState,
                      controller: controller,
                      photoViewerKey:
                          GlobalKey<DarkroomInteractiveViewerState>(),
                      loadedUngradedFrameId: null,
                      loadedUngradedBmpBytes: null,
                      stockBannerLabel: null,
                      onStepFilmStock: (_) {},
                    ),
                  ),
                ),
              ),
            ),
          );
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsNothing,
          );
          expect(find.byType(ViewfinderBmpFrame), findsNWidgets(2));

          // 5b. FilmLabWorkspacePreviewStack matches Viewfinder logFlatViewEnabled parity:
          //     photo mode keeps Texture mounted when logFlatViewEnabled is true, while
          //     video mode yields to bitmap and displays ungradedBmpBytes.
          final labPhotoLogFlatState = labLiveState.copyWith(
            captureMode: CaptureMode.photo,
            logFlatViewEnabled: true,
          );
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                home: Scaffold(
                  body: SizedBox(
                    width: _canvasWidth,
                    height: _canvasHeight,
                    child: FilmLabWorkspacePreviewStack(
                      studioState: labPhotoLogFlatState,
                      controller: controller,
                      photoViewerKey:
                          GlobalKey<DarkroomInteractiveViewerState>(),
                      loadedUngradedFrameId: null,
                      loadedUngradedBmpBytes: null,
                      stockBannerLabel: null,
                      onStepFilmStock: (_) {},
                    ),
                  ),
                ),
              ),
            ),
          );
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsOneWidget,
            reason:
                'Photo-mode Film Lab must keep zero-copy Texture mounted even when logFlatViewEnabled is true',
          );

          final labVideoLogFlatState = labLiveState.copyWith(
            captureMode: CaptureMode.video,
            logFlatViewEnabled: true,
          );
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                home: Scaffold(
                  body: SizedBox(
                    width: _canvasWidth,
                    height: _canvasHeight,
                    child: FilmLabWorkspacePreviewStack(
                      studioState: labVideoLogFlatState,
                      controller: controller,
                      photoViewerKey:
                          GlobalKey<DarkroomInteractiveViewerState>(),
                      loadedUngradedFrameId: null,
                      loadedUngradedBmpBytes: null,
                      stockBannerLabel: null,
                      onStepFilmStock: (_) {},
                    ),
                  ),
                ),
              ),
            ),
          );
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsNothing,
            reason:
                'Video-mode Film Lab Log Flat View must yield from Texture to ungraded bitmap',
          );
          final labVideoCanvas = tester.widget<ViewfinderCanvas>(
            find.byType(ViewfinderCanvas),
          );
          expect(
            labVideoCanvas.gradedBmpBytes,
            same(labVideoLogFlatState.liveFrame!.ungradedBmpBytes),
          );

          // 6. Mid-stream driver fallback from flutterTexture to engineFrameStream switches state
          //    honestly to bitmapFrames and unmounts the Texture widget.
          driver.simulateFallbackToEngineFrameStream();
          driver.emitFrame(
            _buildSampleCameraFrame(seedOffset: _fallbackFrameSeedOffset),
          );
          await tester.pump();
          final afterFallback = container.read(filmicStudioControllerProvider);
          expect(
            afterFallback.livePreviewSurface,
            LivePreviewSurface.bitmapFrames,
          );
          expect(afterFallback.previewTextureId, isNull);
          expect(
            afterFallback.previewRenderMode,
            PreviewRenderMode.engineFrameStream,
          );
          expect(EngineFrameStreamPump.preferFullRatePolling, isTrue);
          await pumpViewfinderState(afterFallback);
          expect(
            find.byKey(FilmicViewfinderKeys.viewfinderFlutterTexture),
            findsNothing,
          );
          expect(find.byType(ViewfinderBmpFrame), findsOneWidget);
        },
      );
    },
  );
}
