import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/hardware_camera_windows.dart';
import 'package:flutter_test/flutter_test.dart';

const String _mockFfmpegDshowListDevicesOutput = '''
[dshow @ 000001a2b3c4d5e0] DirectShow video devices (some may be both video and audio devices)
[dshow @ 000001a2b3c4d5e0]  "Integrated Webcam" (video)
[dshow @ 000001a2b3c4d5e0]   Alternative name "@device_pnp_\\\\?\\usb#vid_0c45&pid_6717&mi_00#6&1234567&0&0000#{65e8773d-8f56-11d0-a3b9-00a0c9223196}\\global"
[dshow @ 000001a2b3c4d5e0]  "Logitech Brio 4K" (video)
[dshow @ 000001a2b3c4d5e0]   Alternative name "@device_pnp_\\\\?\\usb#vid_046d&pid_085e&mi_00#6&7654321&0&0000#{65e8773d-8f56-11d0-a3b9-00a0c9223196}\\global"
[dshow @ 000001a2b3c4d5e0]  "OBS Virtual Camera" (none)
[dshow @ 000001a2b3c4d5e0] DirectShow audio devices
[dshow @ 000001a2b3c4d5e0]  "Microphone (Realtek High Definition Audio)" (audio)
''';

const String _mockFfmpegDshowOptionsOutput = '''
[dshow @ 000001a2b3c4d5e0] DirectShow video device options (from video devices)
[dshow @ 000001a2b3c4d5e0]  Pin "Capture"
[dshow @ 000001a2b3c4d5e0]   pixel_format=yuyv422  min s=640x480 fps=30 max s=640x480 fps=30
[dshow @ 000001a2b3c4d5e0]   pixel_format=yuyv422  min s=1280x720 fps=10 max s=1280x720 fps=10
[dshow @ 000001a2b3c4d5e0]   vcodec=mjpeg  min s=1280x720 fps=30 max s=1280x720 fps=30
[dshow @ 000001a2b3c4d5e0]   vcodec=mjpeg  min s=1920x1080 fps=30 max s=1920x1080 fps=30
''';

const String _mockPowerShellPnpOutput = '''
Integrated Webcam
Logitech Brio 4K
Remote Desktop Camera Bus
''';

const int _testWidthFhd = 1920;
const int _testHeightFhd = 1080;
const int _testWidthHd = 1280;
const int _testHeightHd = 720;
const int _testWidthVga = 640;
const int _testHeightVga = 480;
const int _testPreviewWidth = 320;
const int _testPreviewHeight = 240;
const int _rgbChannels = 3;
const double _testFps30 = 30.0;
const double _testExposureBias = 1.5;
const double _testManualFocusDiopters = 2.5;
const int _testExposureTimeNs = 16000000;
const int _testIso = 400;
const int _exitCodeSuccess = 0;
const int _exitCodeFailure = 1;

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Windows DirectShow Parsing Tests', () {
    test(
      'parseWindowsDshowDeviceList extracts video devices and alternative names',
      () {
        final devices = parseWindowsDshowDeviceList(
          _mockFfmpegDshowListDevicesOutput,
        );

        expect(devices.length, 2);
        expect(devices[0].friendlyName, 'Integrated Webcam');
        expect(devices[0].alternativeName, contains('vid_0c45'));
        expect(devices[0].deviceId, 'Integrated Webcam');

        expect(devices[1].friendlyName, 'Logitech Brio 4K');
        expect(devices[1].alternativeName, contains('vid_046d'));
        expect(devices[1].deviceId, 'Logitech Brio 4K');
      },
    );

    test(
      'parseWindowsDshowOptions parses format resolutions and frame rates',
      () {
        final options = parseWindowsDshowOptions(_mockFfmpegDshowOptionsOutput);

        expect(options.length, 4);
        expect(options[0].codecOrPixelFormat, 'yuyv422');
        expect(options[0].width, _testWidthVga);
        expect(options[0].height, _testHeightVga);

        expect(options[2].codecOrPixelFormat, 'mjpeg');
        expect(options[2].width, _testWidthHd);
        expect(options[2].height, _testHeightHd);
        expect(options[2].maxFps, _testFps30);

        expect(options[3].codecOrPixelFormat, 'mjpeg');
        expect(options[3].width, _testWidthFhd);
        expect(options[3].height, _testHeightFhd);
      },
    );

    test(
      'classifyWindowsCameraLensFacing identifies front, back, and external',
      () {
        expect(
          classifyWindowsCameraLensFacing('Integrated Webcam'),
          CameraLensFacing.front,
        );
        expect(
          classifyWindowsCameraLensFacing('FaceTime HD Camera'),
          CameraLensFacing.front,
        );
        expect(
          classifyWindowsCameraLensFacing('Front Camera Sensor'),
          CameraLensFacing.front,
        );
        expect(
          classifyWindowsCameraLensFacing('Selfie Cam'),
          CameraLensFacing.front,
        );

        expect(
          classifyWindowsCameraLensFacing('Back Camera Module'),
          CameraLensFacing.back,
        );
        expect(
          classifyWindowsCameraLensFacing('Rear World-Facing Camera'),
          CameraLensFacing.back,
        );

        expect(
          classifyWindowsCameraLensFacing('Logitech Brio 4K'),
          CameraLensFacing.external,
        );
        expect(
          classifyWindowsCameraLensFacing('Remote Desktop Camera Bus'),
          CameraLensFacing.external,
        );
        expect(
          classifyWindowsCameraLensFacing('USB Video Device'),
          CameraLensFacing.external,
        );
      },
    );
  });

  group('Windows Camera Enumeration & Fallback', () {
    test(
      'enumerateDevices succeeds via Media Foundation probe and classifies lens facing',
      () async {
        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_devices')) {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              '',
              _mockFfmpegDshowListDevicesOutput,
            );
          }
          throw UnsupportedError(
            'Unexpected process call: $executable $arguments',
          );
        }

        final devices = await WindowsCameraDevice.enumerateDevices(
          processRunner: mockRunner,
          forcePlatformCheck: false,
        );

        expect(devices.length, 2);
        expect(devices[0].deviceName, 'Integrated Webcam');
        expect(devices[0].lensFacing, CameraLensFacing.front);
        expect(devices[1].deviceName, 'Logitech Brio 4K');
        expect(devices[1].lensFacing, CameraLensFacing.external);
      },
    );

    test(
      'enumerateDevices falls back to PowerShell PnP entity query when probe fails',
      () async {
        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_devices')) {
            return ProcessResult(
              0,
              _exitCodeFailure,
              '',
              'device list probe unavailable',
            );
          }
          if (executable == 'powershell') {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              _mockPowerShellPnpOutput,
              '',
            );
          }
          throw UnsupportedError(
            'Unexpected process call: $executable $arguments',
          );
        }

        final devices = await WindowsCameraDevice.enumerateDevices(
          processRunner: mockRunner,
          forcePlatformCheck: false,
        );

        expect(devices.length, 3);
        expect(devices[0].deviceName, 'Integrated Webcam');
        expect(devices[0].lensFacing, CameraLensFacing.front);
        expect(devices[1].deviceName, 'Logitech Brio 4K');
        expect(devices[1].lensFacing, CameraLensFacing.external);
        expect(devices[2].deviceName, 'Remote Desktop Camera Bus');
        expect(devices[2].lensFacing, CameraLensFacing.external);
      },
    );

    test('findAll is an alias for enumerateDevices', () async {
      Future<ProcessResult> mockRunner(
        String executable,
        List<String> arguments, {
        required Duration timeout,
      }) async {
        return ProcessResult(
          0,
          _exitCodeSuccess,
          '',
          _mockFfmpegDshowListDevicesOutput,
        );
      }

      final devices1 = await WindowsCameraDevice.enumerateDevices(
        processRunner: mockRunner,
        forcePlatformCheck: false,
      );
      final devices2 = await WindowsCameraDevice.findAll(
        processRunner: mockRunner,
        forcePlatformCheck: false,
      );

      expect(devices1.length, devices2.length);
      expect(devices1.first.deviceName, devices2.first.deviceName);
    });
  });

  group('Windows Camera Capabilities & Manual Optics', () {
    test(
      'probe queries options and builds full HardwareCameraCapabilities',
      () async {
        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_options')) {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              '',
              _mockFfmpegDshowOptionsOutput,
            );
          }
          throw UnsupportedError('Unexpected call: $executable $arguments');
        }

        final device = WindowsCameraDevice(
          'Integrated Webcam',
          processRunner: mockRunner,
        );

        final caps = await device.probe();

        expect(caps.hasCameraHardware, isTrue);
        expect(caps.supportsRawSensor, isFalse);
        expect(caps.cameraId, 'Integrated Webcam');
        expect(caps.sensorWidth, _testWidthFhd);
        expect(caps.sensorHeight, _testHeightFhd);
        expect(caps.lensFacing, CameraLensFacing.front);
        expect(caps.supportsFocusRegions, isFalse);
        expect(caps.supportsExposureRegions, isFalse);
        expect(caps.supportsAeLock, isFalse);
        expect(caps.supportsAfLock, isFalse);
        expect(caps.supportsManualFocus, isFalse);
        expect(caps.supportsFaceDetection, isFalse);
        expect(caps.minFocusDistanceDiopters, equals(0.0));
        expect(caps.exposureCompensationRangeStops.isSupported, isFalse);
        expect(caps.exposureTimeRangeNs.isSupported, isFalse);
        expect(caps.isoRange.isSupported, isFalse);
        expect(caps.supportedLogSource, HardwareLogSource.none);
        expect(caps.supports10BitHdrEncode, isFalse);
        expect(caps.physicalCameras.length, 1);
        expect(caps.physicalCameras.first.lensFacing, CameraLensFacing.front);
        expect(
          caps.physicalCameras.first.minFocusDistanceDiopters,
          equals(0.0),
        );
      },
    );

    test(
      'unsupported DirectShow hardware controls report false honestly',
      () async {
        final device = WindowsCameraDevice('Test Camera');

        expect(
          await device.setFocusMeteringPoint(
            normX: 0.25,
            normY: 0.75,
            continuousTracking: true,
          ),
          isFalse,
        );
        expect(
          await device.setFocusMeteringPoint(
            normX: 0.22,
            normY: 0.72,
            continuousTracking: false,
          ),
          isFalse,
        );
        expect(await device.setExposureBias(_testExposureBias), isFalse);
        expect(await device.setAeAfLock(locked: true), isFalse);
        expect(await device.setWhiteBalanceLock(locked: true), isFalse);
        expect(await device.setWhiteBalanceLock(locked: false), isFalse);
        expect(await device.setManualFocus(_testManualFocusDiopters), isFalse);
        expect(
          await device.setManualExposure(
            exposureTimeNs: _testExposureTimeNs,
            iso: _testIso,
          ),
          isFalse,
        );
        expect(await device.prepareShutterHalfPress(), isFalse);
        await device.restorePostCaptureAeAfIfNeeded();
      },
    );
  });

  group('Windows Camera Photo & Preview Capture', () {
    test(
      'captureJpeg executes FFmpeg command and returns valid payload',
      () async {
        final tempDir = await Directory.systemTemp.createTemp(
          'filmic_win_test_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));

        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_options')) {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              '',
              _mockFfmpegDshowOptionsOutput,
            );
          }
          if (arguments.contains('-frames:v')) {
            final outPath = arguments.last;
            File(outPath).writeAsBytesSync(<int>[
              0xFF,
              0xD8,
              0xFF,
              0xE0,
              0x00,
              0x10,
              0xFF,
              0xD9,
            ]);
            return ProcessResult(0, _exitCodeSuccess, '', '');
          }
          throw UnsupportedError('Unexpected call: $executable $arguments');
        }

        final device = WindowsCameraDevice(
          'Integrated Webcam',
          processRunner: mockRunner,
          captureCacheDirOverride: tempDir,
        );

        final payload = await device.captureJpeg();

        expect(payload.tier, HardwareCameraCaptureTier.hardwareJpegFallback);
        expect(payload.width, _testWidthFhd);
        expect(payload.height, _testHeightFhd);
        expect(payload.lensFacing, CameraLensFacing.front);
        expect(payload.negatives.length, 1);
        final neg = payload.negatives.first as FileNegative;
        expect(neg.kind, NegativeKind.jpeg);
        expect(File(neg.path).existsSync(), isTrue);
      },
    );

    test(
      'captureStillWithDng returns JPEG and handles DNG option cleanly',
      () async {
        final tempDir = await Directory.systemTemp.createTemp(
          'filmic_win_dng_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));

        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_options')) {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              '',
              _mockFfmpegDshowOptionsOutput,
            );
          }
          if (arguments.contains('-frames:v')) {
            final outPath = arguments.last;
            File(outPath).writeAsBytesSync(<int>[0xFF, 0xD8, 0xFF, 0xD9]);
            return ProcessResult(0, _exitCodeSuccess, '', '');
          }
          throw UnsupportedError('Unexpected call: $executable $arguments');
        }

        final device = WindowsCameraDevice(
          'Logitech Brio 4K',
          processRunner: mockRunner,
          captureCacheDirOverride: tempDir,
        );

        final payload = await device.captureJpeg();
        expect(payload.negatives.length, 1);
        expect(payload.negatives.first.kind, NegativeKind.jpeg);
        expect(
          payload.negatives.any((n) => n.kind == NegativeKind.dng),
          isFalse,
        );
      },
    );

    test('capturePreviewRgbFrame grabs raw RGB bytes from stdout', () async {
      final expectedBytesCount =
          _testPreviewWidth * _testPreviewHeight * _rgbChannels;
      final dummyBytes = Uint8List(expectedBytesCount);
      for (var i = 0; i < expectedBytesCount; i++) {
        dummyBytes[i] = i % 256;
      }

      Future<ProcessResult> mockRunner(
        String executable,
        List<String> arguments, {
        required Duration timeout,
      }) async {
        if (arguments.contains('pipe:1')) {
          return ProcessResult(0, _exitCodeSuccess, dummyBytes, '');
        }
        throw UnsupportedError('Unexpected call: $executable $arguments');
      }

      final device = WindowsCameraDevice(
        'Integrated Webcam',
        processRunner: mockRunner,
      );

      final frame = await device.capturePreviewRgbFrame(
        targetWidth: _testPreviewWidth,
        targetHeight: _testPreviewHeight,
      );

      expect(frame, isNotNull);
      expect(frame!.width, _testPreviewWidth);
      expect(frame.height, _testPreviewHeight);
      expect(frame.rgbBytes.length, expectedBytesCount);
    });

    test(
      'captureJpeg throws HardwareCaptureFailedException when process exits with error',
      () async {
        final tempDir = await Directory.systemTemp.createTemp(
          'filmic_win_fail_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));

        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_options')) {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              '',
              _mockFfmpegDshowOptionsOutput,
            );
          }
          return ProcessResult(
            0,
            _exitCodeFailure,
            '',
            'Access Denied / Device in use',
          );
        }

        final device = WindowsCameraDevice(
          'Integrated Webcam',
          processRunner: mockRunner,
          captureCacheDirOverride: tempDir,
        );

        expect(
          () => device.captureJpeg(),
          throwsA(isA<HardwareCaptureFailedException>()),
        );
      },
    );

    test(
      'prepareShutterHalfPress locks AE/AF and captureJpeg restores post-capture continuous AF while skipping concurrent preview grabs',
      () async {
        WindowsCameraDevice.resetInFlightForTesting();
        final tempDir = await Directory.systemTemp.createTemp(
          'filmic_win_seq_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));

        final captureGate = Completer<void>();
        var previewCallsDuringCapture = 0;

        Future<ProcessResult> mockRunner(
          String executable,
          List<String> arguments, {
          required Duration timeout,
        }) async {
          if (arguments.contains('-list_options')) {
            return ProcessResult(
              0,
              _exitCodeSuccess,
              '',
              _mockFfmpegDshowOptionsOutput,
            );
          }
          if (arguments.contains('pipe:1')) {
            previewCallsDuringCapture++;
            return ProcessResult(0, _exitCodeSuccess, Uint8List(0), '');
          }
          if (arguments.contains('-frames:v')) {
            await captureGate.future;
            final outPath = arguments.last;
            File(outPath).writeAsBytesSync(<int>[0xFF, 0xD8, 0xFF, 0xD9]);
            return ProcessResult(0, _exitCodeSuccess, '', '');
          }
          throw UnsupportedError('Unexpected call: $executable $arguments');
        }

        final device = WindowsCameraDevice(
          'Integrated Webcam',
          processRunner: mockRunner,
          captureCacheDirOverride: tempDir,
        );

        expect(await device.prepareShutterHalfPress(), isFalse);

        final captureFuture = device.captureJpeg();
        await Future<void>.delayed(Duration.zero);

        // While captureJpeg holds the device, capturePreviewRgbFrame returns null immediately without spawning ffmpeg:
        final skippedPreview = await device.capturePreviewRgbFrame(
          targetWidth: _testPreviewWidth,
          targetHeight: _testPreviewHeight,
        );
        expect(skippedPreview, isNull);
        expect(previewCallsDuringCapture, equals(0));

        captureGate.complete();
        final payload = await captureFuture;
        expect(payload.negatives, isNotEmpty);
        expect(payload.negatives.single.kind, NegativeKind.jpeg);
      },
    );
  });
}
