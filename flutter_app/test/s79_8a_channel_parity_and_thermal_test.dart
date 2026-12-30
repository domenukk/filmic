import 'dart:async';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const CameraControlsConfig _sampleControlsConfig = CameraControlsConfig(
  zoomMin: 0.5,
  zoomMax: 10.0,
  zoomStops: <double>[0.5, 1.0, 5.0],
  zoomValue: 2.0,
  evMin: -3.0,
  evMax: 3.0,
  evValue: 0.3,
  filmStockNames: <String>['Standard', 'Chrome 64'],
  filmStockIndex: 1,
);

const String _sampleClipPath = 'clips/sample_clip.mp4';
const int _sampleScrubFrameCount = 6;
const int _sampleScrubMaxEdge = 320;
const int _sampleExactTimeMs = 1250;
const int _sampleExactMaxEdge = 480;
const double _sampleManualEvOverride = -0.7;
const Size _phoneViewport = Size(430.0, 932.0);
const Duration _settleDuration = Duration(milliseconds: 200);
const String _shutdownPressureWire = 'shutdown';
const String _unknownThermalWire = 'volcanic';
const String _unknownFactorWire = 'unknownSensor';

final Uint8List _sampleBmpA = Uint8List.fromList(<int>[0x42, 0x4D, 0x10, 0x01]);
final Uint8List _sampleBmpB = Uint8List.fromList(<int>[0x42, 0x4D, 0x20, 0x02]);

const StandardMethodCodec _standardCodec = StandardMethodCodec();

Future<Object?> _simulateNativeControlCallback(
  String method,
  Object? arguments,
) async {
  final completer = Completer<ByteData?>();
  TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .handlePlatformMessage(
        HardwareCameraChannelName.control,
        _standardCodec.encodeMethodCall(MethodCall(method, arguments)),
        completer.complete,
      );
  final reply = await completer.future;
  if (reply == null) {
    return null;
  }
  return _standardCodec.decodeEnvelope(reply);
}

Future<void> _simulateNativeTelemetryEvent(Object? event) async {
  final completer = Completer<ByteData?>();
  TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .handlePlatformMessage(
        HardwareCameraChannelName.telemetry,
        _standardCodec.encodeSuccessEnvelope(event),
        completer.complete,
      );
  await completer.future;
}

bool _hasAnyBorder(Decoration? decoration) => switch (decoration) {
  final BoxDecoration box => box.border != null,
  _ => false,
};

class _TrackedThermalCameraService extends CrossPlatformCameraService {
  _TrackedThermalCameraService() : super(driverOverride: null);

  int listenCount = 0;
  int cancelCount = 0;
  CameraThermalPressure _latest = CameraThermalPressure.nominal;

  late final StreamController<CameraThermalPressure> _controller =
      StreamController<CameraThermalPressure>.broadcast(
        onListen: () => listenCount += 1,
        onCancel: () => cancelCount += 1,
      );

  @override
  Stream<CameraThermalPressure> get thermalPressureStream => _controller.stream;

  @override
  CameraThermalPressure get latestThermalPressure => _latest;

  void emitPressure(CameraThermalPressure pressure) {
    _latest = pressure;
    if (!_controller.isClosed) {
      _controller.add(pressure);
    }
  }

  @override
  void dispose() {
    if (!_controller.isClosed) {
      unawaited(_controller.close());
    }
    super.dispose();
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S79.8a — syncCameraControls iOS-only platform guard', () {
    test(
      'skips platform IPC on Android, macOS, Linux, and Windows with zero control-channel calls',
      () async {
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const controlChannel = MethodChannel(HardwareCameraChannelName.control);
        final recordedCalls = <MethodCall>[];
        messenger.setMockMethodCallHandler(controlChannel, (call) async {
          recordedCalls.add(call);
          return true;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(controlChannel, null);
        });

        for (final host in const <HostCameraPlatform>[
          HostCameraPlatform.android,
          HostCameraPlatform.macos,
          HostCameraPlatform.linux,
          HostCameraPlatform.windows,
        ]) {
          final controller = PlatformWebCameraController(
            platformOverride: host,
          );
          final synced = await controller.syncCameraControls(
            _sampleControlsConfig,
          );
          expect(
            synced,
            isFalse,
            reason: '$host must skip iOS-only syncCameraControls',
          );
          controller.dispose();
        }

        expect(
          recordedCalls,
          isEmpty,
          reason:
              'Non-iOS hosts must never trigger MissingPluginException IPC round-trips',
        );
      },
    );

    test(
      'invokes syncCameraControls on iOS via platformOverride and injectable isIosOverride',
      () async {
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const controlChannel = MethodChannel(HardwareCameraChannelName.control);
        final recordedCalls = <MethodCall>[];
        messenger.setMockMethodCallHandler(controlChannel, (call) async {
          recordedCalls.add(call);
          return true;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(controlChannel, null);
        });

        final iosController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.ios,
        );
        expect(
          await iosController.syncCameraControls(_sampleControlsConfig),
          isTrue,
        );
        iosController.dispose();

        final predicateController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
          isIosOverride: () => true,
        );
        expect(
          await predicateController.syncCameraControls(_sampleControlsConfig),
          isTrue,
        );
        predicateController.dispose();

        expect(recordedCalls, hasLength(2));
        for (final call in recordedCalls) {
          expect(
            call.method,
            equals(HardwareCameraMethod.syncCameraControls.wire),
          );
          expect(
            call.arguments,
            equals(encodeCameraControls(_sampleControlsConfig)),
          );
        }
      },
    );

    test(
      'returns false cleanly when iOS host throws MissingPluginException',
      () async {
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const controlChannel = MethodChannel(HardwareCameraChannelName.control);
        messenger.setMockMethodCallHandler(controlChannel, null);

        final iosController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.ios,
        );
        addTearDown(iosController.dispose);

        expect(
          await iosController.syncCameraControls(_sampleControlsConfig),
          isFalse,
        );
      },
    );
  });

  group(
    'Track S79.8a — extractVideoScrubFrames & extractVideoFrameAtMs wire parity',
    () {
      test(
        'dispatches exact wire args and decodes BMP lists/frames on iOS and macOS',
        () async {
          final messenger =
              TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
          const methodsChannel = MethodChannel(
            HardwareCameraChannelName.methods,
          );
          final recordedCalls = <MethodCall>[];
          messenger.setMockMethodCallHandler(methodsChannel, (call) async {
            recordedCalls.add(call);
            if (call.method ==
                HardwareCameraMethod.extractVideoScrubFrames.wire) {
              return <String, Object?>{
                HardwareCameraKey.scrubFrameBmps: <Object?>[
                  _sampleBmpA,
                  Uint8List(0),
                  _sampleBmpB,
                ],
              };
            }
            if (call.method ==
                HardwareCameraMethod.extractVideoFrameAtMs.wire) {
              return <String, Object?>{
                HardwareCameraKey.frameBmpBytes: _sampleBmpB,
              };
            }
            return true;
          });
          addTearDown(() {
            messenger.setMockMethodCallHandler(methodsChannel, null);
          });

          for (final host in const <HostCameraPlatform>[
            HostCameraPlatform.ios,
            HostCameraPlatform.macos,
          ]) {
            final controller = PlatformWebCameraController(
              platformOverride: host,
            );
            final scrubFrames = await controller.extractVideoScrubFrames(
              videoPath: _sampleClipPath,
              frameCount: _sampleScrubFrameCount,
              maxEdge: _sampleScrubMaxEdge,
            );
            expect(scrubFrames, hasLength(2));
            expect(scrubFrames.first, equals(_sampleBmpA));
            expect(scrubFrames.last, equals(_sampleBmpB));

            final singleFrame = await controller.extractVideoFrameAtMs(
              videoPath: _sampleClipPath,
              timeMs: _sampleExactTimeMs,
              maxEdge: _sampleExactMaxEdge,
            );
            expect(singleFrame, equals(_sampleBmpB));
            controller.dispose();
          }

          final scrubCalls = recordedCalls
              .where(
                (c) => c.method != HardwareCameraMethod.stopLiveStream.wire,
              )
              .toList(growable: false);
          expect(scrubCalls, hasLength(4));
          expect(
            scrubCalls[0].method,
            equals(HardwareCameraMethod.extractVideoScrubFrames.wire),
          );
          expect(
            scrubCalls[0].arguments,
            equals(<String, Object?>{
              HardwareCameraArg.videoPath: _sampleClipPath,
              HardwareCameraArg.frameCount: _sampleScrubFrameCount,
              HardwareCameraArg.maxEdge: _sampleScrubMaxEdge,
            }),
          );
          expect(
            scrubCalls[1].method,
            equals(HardwareCameraMethod.extractVideoFrameAtMs.wire),
          );
          expect(
            scrubCalls[1].arguments,
            equals(<String, Object?>{
              HardwareCameraArg.videoPath: _sampleClipPath,
              HardwareCameraArg.timeMs: _sampleExactTimeMs,
              HardwareCameraArg.maxEdge: _sampleExactMaxEdge,
              HardwareCameraArg.exactFrame: true,
            }),
          );
          expect(
            scrubCalls[2].method,
            equals(HardwareCameraMethod.extractVideoScrubFrames.wire),
          );
          expect(
            scrubCalls[3].method,
            equals(HardwareCameraMethod.extractVideoFrameAtMs.wire),
          );
        },
      );
    },
  );

  group('Track S79.8a — ThermalPressure parsing, deduplication & corrupt payloads', () {
    test(
      'decodeThermalPressure parses all severities, shutdown, factors & rejects corrupt maps',
      () {
        final serious = decodeThermalPressure(<Object?, Object?>{
          HardwareCameraKey.thermalState: ThermalPressureLevel.fair.wire,
          HardwareCameraKey.systemPressureLevel:
              ThermalPressureLevel.serious.wire,
          HardwareCameraKey.systemPressureFactors: <Object?>[
            ThermalPressureFactor.cameraTemperature.wire,
            ThermalPressureFactor.peakPower.wire,
            _unknownFactorWire,
            ThermalPressureFactor.cameraTemperature.wire,
          ],
        });
        expect(serious, isNotNull);
        expect(serious!.level, equals(ThermalPressureLevel.serious));
        expect(serious.thermalState, equals(ThermalPressureLevel.fair));
        expect(
          serious.systemPressureLevel,
          equals(ThermalPressureLevel.serious),
        );
        expect(
          serious.factors,
          equals(<ThermalPressureFactor>[
            ThermalPressureFactor.cameraTemperature,
            ThermalPressureFactor.peakPower,
          ]),
        );
        expect(serious.isElevated, isTrue);

        final shutdown = decodeThermalPressure(<Object?, Object?>{
          HardwareCameraKey.thermalState: ThermalPressureLevel.nominal.wire,
          HardwareCameraKey.systemPressureLevel: _shutdownPressureWire,
        });
        expect(shutdown, isNotNull);
        expect(shutdown!.level, equals(ThermalPressureLevel.critical));
        expect(shutdown.isElevated, isTrue);

        final fairOnly = decodeThermalPressure(<Object?, Object?>{
          HardwareCameraKey.thermalState: ThermalPressureLevel.fair.wire,
        });
        expect(fairOnly, isNotNull);
        expect(fairOnly!.level, equals(ThermalPressureLevel.fair));
        expect(fairOnly.isElevated, isFalse);

        expect(decodeThermalPressure(null), isNull);
        expect(decodeThermalPressure('serious'), isNull);
        expect(decodeThermalPressure(const <Object?, Object?>{}), isNull);
        expect(
          decodeThermalPressure(<Object?, Object?>{
            HardwareCameraKey.thermalState: _unknownThermalWire,
            HardwareCameraKey.systemPressureLevel: 99,
          }),
          isNull,
        );
      },
    );

    test(
      'deduplicates simultaneous EventChannel and onThermalPressureChanged control callbacks and ignores corrupt payloads',
      () async {
        installDefaultMockCameraChannel();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const telemetryMethodChannel = MethodChannel(
          HardwareCameraChannelName.telemetry,
        );
        var telemetryListenCalls = 0;
        var telemetryCancelCalls = 0;
        messenger.setMockMethodCallHandler(telemetryMethodChannel, (
          call,
        ) async {
          if (call.method == 'listen') {
            telemetryListenCalls += 1;
            return null;
          }
          if (call.method == 'cancel') {
            telemetryCancelCalls += 1;
            return null;
          }
          return null;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(telemetryMethodChannel, null);
        });

        final controller = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.ios,
        );
        final received = <CameraThermalPressure>[];
        final sub = controller.thermalPressureStream.listen(received.add);
        await pumpEventQueue();
        expect(telemetryListenCalls, equals(1));

        final seriousPayload = <String, Object?>{
          HardwareCameraKey.thermalState: ThermalPressureLevel.serious.wire,
          HardwareCameraKey.systemPressureLevel:
              ThermalPressureLevel.serious.wire,
          HardwareCameraKey.systemPressureFactors: <String>[
            ThermalPressureFactor.systemTemperature.wire,
          ],
        };

        // Native iOS monitor emits on BOTH EventChannel and control MethodChannel.
        await _simulateNativeTelemetryEvent(seriousPayload);
        final ack = await _simulateNativeControlCallback(
          HardwareCameraMethod.onThermalPressureChanged.wire,
          seriousPayload,
        );
        await pumpEventQueue();
        expect(ack, isTrue);
        expect(
          received,
          hasLength(1),
          reason: 'Identical EventChannel + control callback must deduplicate',
        );
        expect(received.single.level, equals(ThermalPressureLevel.serious));
        expect(
          controller.latestThermalPressure.level,
          equals(ThermalPressureLevel.serious),
        );

        // Corrupt payloads on either channel are rejected and preserve prior valid state.
        await _simulateNativeTelemetryEvent(null);
        await _simulateNativeTelemetryEvent(<String, Object?>{'bad': true});
        final corruptAck = await _simulateNativeControlCallback(
          HardwareCameraMethod.onThermalPressureChanged.wire,
          <String, Object?>{
            HardwareCameraKey.thermalState: _unknownThermalWire,
          },
        );
        await pumpEventQueue();
        expect(corruptAck, isFalse);
        expect(received, hasLength(1));
        expect(
          controller.latestThermalPressure.level,
          equals(ThermalPressureLevel.serious),
        );

        // Distinct transitions propagate cleanly (serious -> critical -> nominal).
        await _simulateNativeControlCallback(
          HardwareCameraMethod.onThermalPressureChanged.wire,
          <String, Object?>{
            HardwareCameraKey.thermalState: ThermalPressureLevel.critical.wire,
            HardwareCameraKey.systemPressureLevel:
                ThermalPressureLevel.critical.wire,
          },
        );
        await _simulateNativeTelemetryEvent(<String, Object?>{
          HardwareCameraKey.thermalState: ThermalPressureLevel.nominal.wire,
          HardwareCameraKey.systemPressureLevel:
              ThermalPressureLevel.nominal.wire,
        });
        await pumpEventQueue();
        expect(
          received.map((p) => p.level).toList(),
          equals(<ThermalPressureLevel>[
            ThermalPressureLevel.serious,
            ThermalPressureLevel.critical,
            ThermalPressureLevel.nominal,
          ]),
        );

        await sub.cancel();
        await pumpEventQueue();
        expect(telemetryCancelCalls, equals(1));
        controller.dispose();
      },
    );

    test(
      'Android host skips iOS telemetry EventChannel subscription completely',
      () async {
        installDefaultMockCameraChannel();
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const telemetryMethodChannel = MethodChannel(
          HardwareCameraChannelName.telemetry,
        );
        var telemetryListenCalls = 0;
        messenger.setMockMethodCallHandler(telemetryMethodChannel, (
          call,
        ) async {
          telemetryListenCalls += 1;
          return null;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(telemetryMethodChannel, null);
        });

        final androidController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        final sub = androidController.thermalPressureStream.listen((_) {});
        await pumpEventQueue();
        expect(telemetryListenCalls, equals(0));
        await sub.cancel();
        androidController.dispose();
      },
    );
  });

  group(
    'Track S79.8a — FilmicController thermal lifecycle & TopTelemetryPlate indicator',
    () {
      test(
        'FilmicStudioController subscribes, retains thermal state across studio edits, and cancels cleanly on dispose',
        () async {
          final trackedCamera = _TrackedThermalCameraService();
          final locations = createTestStorageLocations();
          final container = ProviderContainer(
            overrides: <Override>[
              storageOverride(locations),
              systemPhotoLibraryOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                trackedCamera,
              ),
            ],
          );
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          await selectCalibrationBench(container);
          await pumpEventQueue();

          expect(trackedCamera.listenCount, greaterThanOrEqualTo(1));
          expect(
            container.read(cameraThermalPressureProvider),
            equals(CameraThermalPressure.nominal),
          );

          const serious = CameraThermalPressure(
            level: ThermalPressureLevel.serious,
            thermalState: ThermalPressureLevel.serious,
            systemPressureLevel: ThermalPressureLevel.serious,
          );
          trackedCamera.emitPressure(serious);
          await pumpEventQueue();
          expect(
            container.read(cameraThermalPressureProvider),
            equals(serious),
          );
          expect(controller.thermalPressure, equals(serious));

          // Subsequent FilmicStudioState mutations must never wipe thermal state.
          controller
            ..selectFilmStock(FilmStockId.standard)
            ..setExposureCompensation(_sampleManualEvOverride);
          await pumpEventQueue();
          expect(
            container.read(cameraThermalPressureProvider),
            equals(serious),
          );

          // Backgrounding cancels thermal telemetry; resuming in Calibration Bench
          // re-subscribes so subsequent thermal escalations propagate cleanly.
          final cancelsBeforePause = trackedCamera.cancelCount;
          final listensBeforeResume = trackedCamera.listenCount;
          controller.handleAppLifecycleStateChanged(AppLifecycleState.paused);
          await pumpEventQueue();
          expect(trackedCamera.cancelCount, greaterThan(cancelsBeforePause));

          controller.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
          await pumpEventQueue();
          expect(trackedCamera.listenCount, greaterThan(listensBeforeResume));

          const resumedCritical = CameraThermalPressure(
            level: ThermalPressureLevel.critical,
            thermalState: ThermalPressureLevel.critical,
            systemPressureLevel: ThermalPressureLevel.critical,
          );
          trackedCamera.emitPressure(resumedCritical);
          await pumpEventQueue();
          expect(
            container.read(cameraThermalPressureProvider),
            equals(resumedCritical),
          );

          final cancelsBeforeDispose = trackedCamera.cancelCount;
          container.dispose();
          await pumpEventQueue();
          expect(trackedCamera.cancelCount, greaterThan(cancelsBeforeDispose));

          // Late thermal emissions after dispose must not throw.
          expect(
            () => trackedCamera.emitPressure(
              const CameraThermalPressure(
                level: ThermalPressureLevel.critical,
                thermalState: ThermalPressureLevel.critical,
              ),
            ),
            returnsNormally,
          );
          trackedCamera.dispose();
        },
      );

      testWidgets(
        'TopTelemetryPlate stays completely hidden at nominal/fair and shows borderless monochrome indicator at serious/critical',
        (tester) async {
          tester.view.physicalSize = _phoneViewport;
          tester.view.devicePixelRatio = 1.0;
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
          });

          final trackedCamera = _TrackedThermalCameraService();
          addTearDown(trackedCamera.dispose);
          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer(
              extraOverrides: <Override>[
                crossPlatformCameraServiceProvider.overrideWithValue(
                  trackedCamera,
                ),
              ],
            );
            await selectCalibrationBench(container);
          });

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pump(_settleDuration);

          // Nominal & fair: indicator completely absent (resting daylight viewfinder unchanged).
          expect(find.byType(TopThermalPressureIndicator), findsNothing);
          trackedCamera.emitPressure(
            const CameraThermalPressure(
              level: ThermalPressureLevel.fair,
              thermalState: ThermalPressureLevel.fair,
            ),
          );
          await tester.pump(_settleDuration);
          expect(find.byType(TopThermalPressureIndicator), findsNothing);

          // Serious: subtle borderless monochrome WARM indicator appears.
          trackedCamera.emitPressure(
            const CameraThermalPressure(
              level: ThermalPressureLevel.serious,
              thermalState: ThermalPressureLevel.serious,
            ),
          );
          await tester.pump(_settleDuration);
          final seriousFinder = find.byType(TopThermalPressureIndicator);
          expect(seriousFinder, findsOneWidget);
          final seriousText = tester.widget<Text>(
            find.descendant(of: seriousFinder, matching: find.byType(Text)),
          );
          expect(
            seriousText.data,
            equals(ThermalPressureLevel.serious.shortLabel),
          );
          expect(
            seriousText.style?.color,
            equals(FilmicColors.seleniumSecondary),
          );
          for (final el
              in find
                  .descendant(
                    of: seriousFinder,
                    matching: find.byType(Container),
                  )
                  .evaluate()) {
            final c = el.widget as Container;
            expect(_hasAnyBorder(c.decoration), isFalse);
            expect(_hasAnyBorder(c.foregroundDecoration), isFalse);
          }

          // Critical: borderless high-contrast monochrome HOT indicator appears.
          trackedCamera.emitPressure(
            const CameraThermalPressure(
              level: ThermalPressureLevel.critical,
              thermalState: ThermalPressureLevel.critical,
            ),
          );
          await tester.pump(_settleDuration);
          final criticalText = tester.widget<Text>(
            find.descendant(of: seriousFinder, matching: find.byType(Text)),
          );
          expect(
            criticalText.data,
            equals(ThermalPressureLevel.critical.shortLabel),
          );
          expect(
            criticalText.style?.color,
            equals(FilmicColors.silverHalidePrimary),
          );

          // Return to nominal: indicator hides completely again.
          trackedCamera.emitPressure(CameraThermalPressure.nominal);
          await tester.pump(_settleDuration);
          expect(find.byType(TopThermalPressureIndicator), findsNothing);
        },
      );
    },
  );
}
