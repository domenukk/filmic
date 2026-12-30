import 'dart:io';

import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_setting_toast.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/services/camera_feed_io.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/io_camera/io_video_recorder_service.dart';
import 'package:filmic/src/services/system_settings_launcher.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart'
    show debugDefaultTargetPlatformOverride;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _methods = MethodChannel(HardwareCameraChannelName.methods);
const int _streamWidth = 640;
const int _streamHeight = 480;
const String _deniedMessage = 'Camera permission not granted';
const String _sessionFailedCode = 'CAMERA_SESSION_FAILED';

Widget _host(Widget child) => MaterialApp(home: Scaffold(body: child));

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  tearDown(() => messenger.setMockMethodCallHandler(_methods, null));

  group('native camera start failures', () {
    Future<PlatformWebCameraController> startWithError(String code) async {
      messenger.setMockMethodCallHandler(_methods, (call) async {
        throw PlatformException(code: code, message: _deniedMessage);
      });
      final controller = PlatformWebCameraController(
        platformOverride: HostCameraPlatform.ios,
      );
      final started = await controller.startVideoStream(
        targetWidth: _streamWidth,
        targetHeight: _streamHeight,
      );
      expect(started, isFalse);
      return controller;
    }

    test(
      'a denied permission is reported as actionable, not raw text',
      () async {
        final controller = await startWithError(
          HardwareCameraErrorCode.permissionRequired,
        );

        final caps = controller.capabilities;
        expect(caps.hasCameraHardware, isFalse);
        expect(caps.cameraPermissionDenied, isTrue);
        expect(
          caps.fallbackReason,
          StringConstants.cameraPermissionDeniedDetail,
        );
        expect(caps.fallbackReason, isNot(contains('PlatformException')));
      },
    );

    test('other start failures keep their diagnostic reason', () async {
      final controller = await startWithError(_sessionFailedCode);

      final caps = controller.capabilities;
      expect(caps.cameraPermissionDenied, isFalse);
      expect(caps.fallbackReason, contains(_sessionFailedCode));
    });
  });

  group('SystemSettingsLauncher', () {
    test(
      'deep-links to the camera permission page on Apple platforms only',
      () {
        for (final platform in TargetPlatform.values) {
          final uri = SystemSettingsLauncher.cameraPermissionSettingsUri(
            platform: platform,
            isWeb: false,
          );
          switch (platform) {
            case TargetPlatform.iOS:
              expect(uri, Uri.parse('app-settings:'));
            case TargetPlatform.macOS:
              expect(uri?.scheme, 'x-apple.systempreferences');
              expect(uri?.query, contains('Privacy_Camera'));
            case TargetPlatform.android ||
                TargetPlatform.fuchsia ||
                TargetPlatform.linux ||
                TargetPlatform.windows:
              expect(
                uri,
                isNull,
                reason: '$platform has no settings deep link',
              );
          }
        }
        expect(
          SystemSettingsLauncher.cameraPermissionSettingsUri(
            platform: TargetPlatform.iOS,
            isWeb: true,
          ),
          isNull,
        );
      },
    );

    test(
      'deep-links to the location permission page on Apple platforms only',
      () {
        for (final platform in TargetPlatform.values) {
          final uri = SystemSettingsLauncher.locationPermissionSettingsUri(
            platform: platform,
            isWeb: false,
          );
          switch (platform) {
            case TargetPlatform.iOS:
              expect(uri, Uri.parse('app-settings:'));
            case TargetPlatform.macOS:
              expect(uri?.scheme, 'x-apple.systempreferences');
              expect(uri?.query, contains('Privacy_LocationServices'));
            case TargetPlatform.android ||
                TargetPlatform.fuchsia ||
                TargetPlatform.linux ||
                TargetPlatform.windows:
              expect(
                uri,
                isNull,
                reason: '$platform has no settings deep link',
              );
          }
        }
        expect(
          SystemSettingsLauncher.locationPermissionSettingsUri(
            platform: TargetPlatform.iOS,
            isWeb: true,
          ),
          isNull,
        );
      },
    );

    test('opens Android app settings via the camera MethodChannel', () async {
      final calls = <String>[];
      debugDefaultTargetPlatformOverride = TargetPlatform.android;
      try {
        expect(SystemSettingsLauncher.canOpenCameraPermissionSettings, isTrue);
        expect(
          SystemSettingsLauncher.canOpenLocationPermissionSettings,
          isTrue,
        );

        messenger.setMockMethodCallHandler(_methods, (call) async {
          calls.add(call.method);
          return call.method == HardwareCameraMethod.openAppSettings.wire;
        });
        expect(
          await SystemSettingsLauncher.openCameraPermissionSettings(),
          isTrue,
        );
        expect(
          await SystemSettingsLauncher.openLocationPermissionSettings(),
          isTrue,
        );
        expect(calls, <String>[
          HardwareCameraMethod.openAppSettings.wire,
          HardwareCameraMethod.openAppSettings.wire,
        ]);

        messenger.setMockMethodCallHandler(_methods, (call) async {
          throw PlatformException(code: 'UNAVAILABLE');
        });
        expect(
          await SystemSettingsLauncher.openCameraPermissionSettings(),
          isFalse,
        );

        messenger.setMockMethodCallHandler(_methods, null);
        expect(
          await SystemSettingsLauncher.openLocationPermissionSettings(),
          isFalse,
        );
      } finally {
        debugDefaultTargetPlatformOverride = null;
        messenger.setMockMethodCallHandler(_methods, null);
      }
    });
  });

  group('access-denied viewfinder plate', () {
    testWidgets('offers Open Settings next to Retry and calls it on tap', (
      tester,
    ) async {
      var settingsOpened = 0;
      var retried = 0;
      await tester.pumpWidget(
        _host(
          ViewfinderPlate(
            kind: ViewfinderPlateKind.noCamera,
            detail: StringConstants.cameraPermissionDeniedDetail,
            cameraAccessDenied: true,
            onRetry: () => retried++,
            onOpenSystemSettings: () => settingsOpened++,
          ),
        ),
      );

      expect(find.text(StringConstants.plateCameraAccessOffTitle), findsOne);
      expect(find.text(StringConstants.plateNoCameraTitle), findsNothing);
      expect(find.text(StringConstants.cameraPermissionDeniedDetail), findsOne);
      expect(find.byKey(const Key('live_camera_retry_button')), findsOne);

      await tester.tap(
        find.byKey(const Key('live_camera_open_system_settings_button')),
      );
      expect(settingsOpened, 1);
      expect(retried, 0);
    });

    testWidgets('a missing camera never shows Open Settings', (tester) async {
      await tester.pumpWidget(
        _host(
          ViewfinderPlate(
            kind: ViewfinderPlateKind.noCamera,
            onRetry: () {},
            onOpenSystemSettings: () {},
          ),
        ),
      );

      expect(find.text(StringConstants.plateNoCameraTitle), findsOne);
      expect(
        find.byKey(const Key('live_camera_open_system_settings_button')),
        findsNothing,
      );
    });

    test('LiveCameraUnavailable defaults to not permission-denied', () {
      const status = LiveCameraUnavailable(reason: 'no hardware');
      expect(status.permissionDenied, isFalse);
    });
  });

  group('microphone-denied silent recording hint', () {
    test(
      'IoVideoRecorderService decodes map audioPermissionDenied and legacy bool',
      () async {
        Object? mockReply = <Object?, Object?>{
          HardwareCameraKey.started: true,
          HardwareCameraKey.audioPermissionDenied: true,
        };
        final recorder = IoVideoRecorderService(
          invokeRaw: (_, _) async => mockReply,
          invokeMap: (_, _) async => const <Object?, Object?>{},
          resolveCaptureCacheDir: () async => Directory.systemTemp,
          grabCurrentRgbFrame: () => null,
        );
        const req = VideoRecordingRequest(
          resolution: VideoResolutionPreset.hd720p,
          fps: VideoFrameRate.fps30,
          orientationDegrees: 0,
          record10BitLog: false,
          recipeJson: '{}',
        );
        const caps = HardwareCameraCapabilities(
          hasCameraHardware: true,
          supportsRawSensor: false,
          deviceMake: 'Apple',
          deviceModel: 'iPhone',
          cfaPattern: 'RGGB',
          lensFacing: CameraLensFacing.back,
          sensorOrientation: SensorMountOrientation.deg90,
          rawResolutionMode: RawResolutionMode.none,
        );

        expect(
          await recorder.startVideoRecording(
            request: req,
            isStreaming: true,
            capabilities: caps,
            platform: HostCameraPlatform.ios,
            driverOverride: null,
          ),
          isTrue,
        );
        expect(recorder.lastRecordingAudioPermissionDenied, isTrue);

        mockReply = true;
        expect(
          await recorder.startVideoRecording(
            request: req,
            isStreaming: true,
            capabilities: caps,
            platform: HostCameraPlatform.android,
            driverOverride: null,
          ),
          isTrue,
        );
        expect(recorder.lastRecordingAudioPermissionDenied, isFalse);
      },
    );

    test(
      'ViewfinderSettingToast announces silent recording once on start',
      () async {
        await FilmicBridgeService.ensureInitialized();
        final container = createTestContainer();
        final base = container.read(filmicStudioControllerProvider);
        final arming = base.copyWith(recordingState: const RecordingArming());
        final mutedActive = base.copyWith(
          recordingState: const RecordingActive(
            elapsed: Duration.zero,
            droppedFrames: 0,
            audioMutedByPermission: true,
          ),
        );
        final nextTick = base.copyWith(
          recordingState: const RecordingActive(
            elapsed: Duration(seconds: 1),
            droppedFrames: 0,
            audioMutedByPermission: true,
          ),
        );
        final normalActive = base.copyWith(
          recordingState: const RecordingActive(
            elapsed: Duration.zero,
            droppedFrames: 0,
            audioMutedByPermission: false,
          ),
        );

        expect(
          ViewfinderSettingToast.describeBadgeChange(arming, mutedActive),
          StringConstants.settingToastMicOffRecordingSilent,
        );
        expect(
          ViewfinderSettingToast.describeBadgeChange(mutedActive, nextTick),
          isNull,
        );
        expect(
          ViewfinderSettingToast.describeBadgeChange(arming, normalActive),
          isNull,
        );
      },
    );

    testWidgets(
      'ViewfinderPlate sanitizes raw NO_CAMERA PlatformException and forwards safeInsets',
      (WidgetTester tester) async {
        const rawNoCameraReason =
            'Camera start failed: PlatformException(NO_CAMERA, No back camera on this device, null, null)';
        const iPadStatusInsets = EdgeInsets.only(top: 24.0);
        const testViewport = Size(430.0, 932.0);
        final container = createTestContainer();
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final noCameraState = container
            .read(filmicStudioControllerProvider)
            .copyWith(
              clearLiveFrame: true,
              liveCameraStatus: const LiveCameraUnavailable(
                reason: rawNoCameraReason,
              ),
              hardwareCapabilities:
                  const HardwareCameraCapabilities.noHardware(),
            );
        final boxKey = GlobalKey();
        await tester.pumpWidget(
          _host(
            SizedBox.fromSize(
              size: testViewport,
              child: ViewfinderWorkspaceBuilders.buildExpandedViewfinder(
                studioState: noCameraState,
                controller: controller,
                liveFrame: null,
                viewfinderBoxKey: boxKey,
                showManualDials: false,
                showMiniHistogram: false,
                showLiveScopes: false,
                stockBannerLabel: null,
                dofBadge: null,
                overlaySafeInsets: iPadStatusInsets,
              ),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 50));

        expect(find.text(StringConstants.plateNoCameraTitle), findsOneWidget);
        expect(find.textContaining('PlatformException'), findsNothing);
        expect(find.textContaining('NO_CAMERA'), findsNothing);
        final plate = tester.widget<ViewfinderPlate>(
          find.byType(ViewfinderPlate),
        );
        expect(plate.safeInsets, equals(iPadStatusInsets));
        expect(tester.takeException(), isNull);
      },
    );
  });
}
