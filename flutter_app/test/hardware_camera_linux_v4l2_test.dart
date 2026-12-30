import 'dart:io';

import 'package:filmic/src/services/hardware_camera_linux_v4l2.dart';
import 'package:flutter_test/flutter_test.dart';

/// Trimmed `v4l2-ctl --list-formats-ext` output of a UVC webcam.
const String _uvcWebcam = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'MJPG' (Motion-JPEG, compressed)
		Size: Discrete 640x480
			Interval: Discrete 0.033s (30.000 fps)
		Size: Discrete 1920x1080
			Interval: Discrete 0.033s (30.000 fps)
		Size: Discrete 1280x720
			Interval: Discrete 0.033s (30.000 fps)
	[1]: 'YUYV' (YUYV 4:2:2)
		Size: Discrete 640x480
			Interval: Discrete 0.033s (30.000 fps)
''';

/// Raw Bayer sensor (libcamera-style) listing a stepwise range plus YUYV only.
const String _bayerSensor = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'RG10' (10-bit Bayer RGRG/GBGB)
		Size: Stepwise 16x16 - 4208x3120 with step 8/8
	[1]: 'BA81' (8-bit Bayer BGBG/GRGR)
		Size: Discrete 2104x1560
	[2]: 'YUYV' (YUYV 4:2:2)
		Size: Discrete 1280x960
''';

const String _nv12Camera = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'NV12' (Y/CbCr 4:2:0)
		Size: Discrete 1280x720
			Interval: Discrete 0.017s (60.000 fps)
		Size: Discrete 1920x1080
			Interval: Discrete 0.033s (30.000 fps)
''';

const int _fullHdWidth = 1920;
const int _fullHdHeight = 1080;
const int _bayerWidth = 4208;
const int _bayerHeight = 3120;
const int _yuyvWidth = 1280;
const int _yuyvHeight = 960;
const double _expectedFps30 = 30.0;

void main() {
  test(
    'UVC webcam: largest MJPG size is the JPEG negative, no Bayer, with FPS',
    () {
      final sizes = parseV4l2FormatList(_uvcWebcam);
      expect(sizes.largestBayer, isNull);
      expect(sizes.largestJpeg!.fourcc, 'MJPG');
      expect(sizes.largestJpeg!.width, _fullHdWidth);
      expect(sizes.largestJpeg!.height, _fullHdHeight);
      expect(sizes.largestJpeg!.maxFps, _expectedFps30);
    },
  );

  test('Bayer sensor: stepwise upper bound wins; YUYV is the JPEG source', () {
    final sizes = parseV4l2FormatList(_bayerSensor);
    expect(sizes.largestBayer!.fourcc, 'RG10');
    expect(sizes.largestBayer!.width, _bayerWidth);
    expect(sizes.largestBayer!.height, _bayerHeight);
    expect(sizes.largestJpeg!.fourcc, 'YUYV');
    expect(sizes.largestJpeg!.width, _yuyvWidth);
    expect(sizes.largestJpeg!.height, _yuyvHeight);
  });

  test(
    'NV12 camera: largest NV12 is detected as JPEG source with parsed FPS',
    () {
      final sizes = parseV4l2FormatList(_nv12Camera);
      expect(sizes.largestBayer, isNull);
      expect(sizes.largestJpeg!.fourcc, 'NV12');
      expect(sizes.largestJpeg!.width, _fullHdWidth);
      expect(sizes.largestJpeg!.height, _fullHdHeight);
      expect(sizes.largestJpeg!.maxFps, _expectedFps30);
    },
  );

  test('Format priority ladder selects MJPG over YUYV and NV12 and RGB24', () {
    const multiFormatOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'RGB3' (RGB24)
		Size: Discrete 1920x1080
	[1]: 'NV12' (Y/CbCr 4:2:0)
		Size: Discrete 1920x1080
	[2]: 'YUYV' (YUYV 4:2:2)
		Size: Discrete 1280x720
	[3]: 'MJPG' (Motion-JPEG)
		Size: Discrete 1280x720
''';
    final sizes = parseV4l2FormatList(multiFormatOutput);
    expect(sizes.largestJpeg!.fourcc, 'MJPG');
    expect(sizes.largestJpeg!.width, 1280);
    expect(sizes.largestJpeg!.height, 720);
  });

  test(
    'Format priority ladder falls back to RGB24 / RGB3 when no MJPG or YUV',
    () {
      const rgbOnlyOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'BGR3' (BGR24)
		Size: Discrete 1920x1080
	[1]: 'RGB3' (RGB24)
		Size: Discrete 1920x1080
''';
      final sizes = parseV4l2FormatList(rgbOnlyOutput);
      expect(sizes.largestJpeg!.fourcc, 'RGB3');
      expect(sizes.largestJpeg!.width, 1920);
      expect(sizes.largestJpeg!.height, 1080);
    },
  );

  test('empty output lists nothing', () {
    final sizes = parseV4l2FormatList('');
    expect(sizes.largestBayer, isNull);
    expect(sizes.largestJpeg, isNull);
  });

  group('parseV4l2Info', () {
    test('parses UVC camera info with Video Capture capability', () {
      const uvcInfo = '''
Driver Info:
	Driver name   : uvcvideo
	Card type     : Integrated Camera: Integrated C
	Bus info      : usb-0000:00:14.0-8
	Driver version: 6.8.0
	Capabilities  : 0x84a00001
		Video Capture
		Metadata Capture
		Streaming
		Extended Device Caps
	Device Caps   : 0x04200001
		Video Capture
		Streaming
''';
      final info = parseV4l2Info('/dev/video0', uvcInfo);
      expect(info.devicePath, '/dev/video0');
      expect(info.driverName, 'uvcvideo');
      expect(info.cardName, 'Integrated Camera: Integrated C');
      expect(info.busInfo, 'usb-0000:00:14.0-8');
      expect(info.isCaptureDevice, isTrue);
      expect(info.displayName, 'Integrated Camera: Integrated C');
    });

    test('rejects metadata-only node', () {
      const metadataInfo = '''
Driver Info:
	Driver name   : uvcvideo
	Card type     : Integrated Camera: Metadata
	Bus info      : usb-0000:00:14.0-8
	Driver version: 6.8.0
	Capabilities  : 0x84a00001
		Metadata Capture
		Streaming
	Device Caps   : 0x04200000
		Metadata Capture
		Streaming
''';
      final info = parseV4l2Info('/dev/video1', metadataInfo);
      expect(info.devicePath, '/dev/video1');
      expect(info.driverName, 'uvcvideo');
      expect(info.cardName, 'Integrated Camera: Metadata');
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects memory-to-memory codec node', () {
      const m2mInfo = '''
Driver Info:
	Driver name   : vicodec
	Card type     : vicodec
	Bus info      : platform:vicodec
	Driver version: 6.8.0
	Capabilities  : 0x84204000
		Video Memory-to-Memory
		Streaming
''';
      final info = parseV4l2Info('/dev/video2', m2mInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('accepts Video Capture Multiplanar device', () {
      const multiplanarInfo = '''
Driver Info:
	Driver name   : rkisp1
	Card type     : rkisp1_mainpath
	Bus info      : platform:ffb00000.rkisp1
	Driver version: 6.8.0
	Capabilities  : 0x84201000
		Video Capture Multiplanar
		Streaming
''';
      final info = parseV4l2Info('/dev/video3', multiplanarInfo);
      expect(info.driverName, 'rkisp1');
      expect(info.cardName, 'rkisp1_mainpath');
      expect(info.isCaptureDevice, isTrue);
    });

    test('rejects video output node with Device Caps Video Output', () {
      const outputInfo = '''
Driver Info:
	Driver name   : v4l2loopback
	Card type     : Dummy Output
	Bus info      : platform:v4l2loopback
	Driver version: 6.8.0
	Capabilities  : 0x85200002
		Video Output
		Streaming
	Device Caps   : 0x05200002
		Video Output
		Streaming
''';
      final info = parseV4l2Info('/dev/video4', outputInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test(
      'Device Caps takes precedence over Driver Capabilities for sub-devices',
      () {
        const splitCapsInfo = '''
Driver Info:
	Driver name   : vivid
	Card type     : vivid
	Bus info      : platform:vivid-000
	Driver version: 6.8.0
	Capabilities  : 0x8522b001
		Video Capture
		Video Output
		Metadata Capture
		Streaming
	Device Caps   : 0x04200000
		Metadata Capture
		Streaming
''';
        final info = parseV4l2Info('/dev/video5', splitCapsInfo);
        expect(info.isCaptureDevice, isFalse);
      },
    );

    test(
      'accepts Video Capture when Device Caps is absent but Driver Capabilities has Video Capture and Metadata Capture',
      () {
        const unsectionedUvcInfo = '''
Driver Info:
	Driver name   : uvcvideo
	Card type     : USB Video Camera
	Bus info      : usb-0000:00:14.0-3
	Driver version: 5.15.0
	Capabilities  : 0x84a00001
		Video Capture
		Metadata Capture
		Streaming
''';
        final info = parseV4l2Info('/dev/video6', unsectionedUvcInfo);
        expect(info.isCaptureDevice, isTrue);
        expect(info.cardName, 'USB Video Camera');
      },
    );

    test('rejects M2M node when Device Caps is absent', () {
      const unsectionedM2mInfo = '''
Driver Info:
	Driver name   : s5p-mfc
	Card type     : s5p-mfc-dec
	Bus info      : platform:12340000.mfc
	Driver version: 5.15.0
	Capabilities  : 0x84204000
		Video Memory-to-Memory
		Streaming
''';
      final info = parseV4l2Info('/dev/video7', unsectionedM2mInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects Video Output Multiplanar node', () {
      const outputMplaneInfo = '''
Driver Info:
	Driver name   : vivid
	Card type     : vivid-out
	Bus info      : platform:vivid-001
	Driver version: 6.8.0
	Capabilities  : 0x85202000
		Video Output Multiplanar
		Streaming
	Device Caps   : 0x05202000
		Video Output Multiplanar
		Streaming
''';
      final info = parseV4l2Info('/dev/video8', outputMplaneInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects VBI capture device', () {
      const vbiInfo = '''
Driver Info:
	Driver name   : bttv
	Card type     : BT878 video
	Bus info      : pci:0000:04:02.0
	Driver version: 6.8.0
	Capabilities  : 0x85200010
		VBI Capture
		Streaming
''';
      final info = parseV4l2Info('/dev/video9', vbiInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects touch capture device (V4L2_CAP_TOUCH)', () {
      const touchInfo = '''
Driver Info:
	Driver name   : iptsd
	Card type     : Microsoft Surface Touch
	Bus info      : platform:iptsd
	Driver version: 6.8.0
	Capabilities  : 0x84a00400
		Touch Capture
		Streaming
	Device Caps   : 0x04200400
		Touch Capture
		Streaming
''';
      final info = parseV4l2Info('/dev/video11', touchInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects touchscreen card name even if reporting Video Capture', () {
      const touchscreenCardInfo = '''
Driver Info:
	Driver name   : elan_i2c
	Card type     : ELAN Touchscreen Digitizer
	Bus info      : i2c:elan_i2c
	Driver version: 6.8.0
	Capabilities  : 0x84200001
		Video Capture
		Streaming
	Device Caps   : 0x04200001
		Video Capture
		Streaming
''';
      final info = parseV4l2Info('/dev/video12', touchscreenCardInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects loopback video output device', () {
      const loopbackInfo = '''
Driver Info:
	Driver name   : v4l2loopback
	Card type     : OBS Virtual Camera Sink
	Bus info      : platform:v4l2loopback
	Driver version: 6.8.0
	Capabilities  : 0x85200002
		Video Output
		Streaming
	Device Caps   : 0x05200002
		Video Output
		Streaming
''';
      final info = parseV4l2Info('/dev/video13', loopbackInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects radio tuner device (V4L2_CAP_RADIO 0x00040000)', () {
      const radioInfo = '''
Driver Info:
	Driver name   : radio-si470x
	Card type     : Silicon Labs Si470x FM Radio
	Bus info      : usb-0000:00:14.0-5
	Driver version: 6.8.0
	Capabilities  : 0x85240000
		Radio
		Tuner
		Streaming
	Device Caps   : 0x05240000
		Radio
		Tuner
		Streaming
''';
      final info = parseV4l2Info('/dev/video14', radioInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test('rejects SDR capture device (V4L2_CAP_SDR_CAPTURE 0x00100000)', () {
      const sdrInfo = '''
Driver Info:
	Driver name   : rtl2832_sdr
	Card type     : Realtek RTL2832 SDR
	Bus info      : usb-0000:00:14.0-6
	Driver version: 6.8.0
	Capabilities  : 0x84300000
		SDR Capture
		Streaming
	Device Caps   : 0x04300000
		SDR Capture
		Streaming
''';
      final info = parseV4l2Info('/dev/video15', sdrInfo);
      expect(info.isCaptureDevice, isFalse);
    });

    test(
      'rejects M2M processing devices (V4L2_CAP_VIDEO_M2M 0x00008000 and M2M_MPLANE 0x00004000)',
      () {
        const m2mInfo = '''
Driver Info:
	Driver name   : v4l2-m2m
	Card type     : Hardware Video Scaler M2M
	Bus info      : platform:v4l2-m2m
	Driver version: 6.8.0
	Capabilities  : 0x84208000
		Video Capture
		Video M2M
		Streaming
	Device Caps   : 0x04208000
		Video Capture
		Video M2M
		Streaming
''';
        final info = parseV4l2Info('/dev/video16', m2mInfo);
        expect(info.isCaptureDevice, isFalse);

        const m2mMplaneInfo = '''
Driver Info:
	Driver name   : m2m-codec
	Card type     : Video Multi-Plane Decoder M2M
	Bus info      : platform:m2m-codec
	Driver version: 6.8.0
	Capabilities  : 0x84204000
		Video Capture Multiplanar
		Video M2M Multiplanar
		Streaming
	Device Caps   : 0x04204000
		Video Capture Multiplanar
		Video M2M Multiplanar
		Streaming
''';
        final mplaneInfo = parseV4l2Info('/dev/video17', m2mMplaneInfo);
        expect(mplaneInfo.isCaptureDevice, isFalse);
      },
    );

    test('rejects Meta Output (0x08000000) and SDR Output (0x00200000)', () {
      const metaOutInfo = '''
Driver Info:
	Driver name   : cam-meta
	Card type     : Camera Metadata Injector
	Bus info      : platform:cam-meta
	Driver version: 6.8.0
	Capabilities  : 0x88200000
		Metadata Output
		Streaming
	Device Caps   : 0x08200000
		Metadata Output
		Streaming
''';
      final meta = parseV4l2Info('/dev/video18', metaOutInfo);
      expect(meta.isCaptureDevice, isFalse);

      const sdrOutInfo = '''
Driver Info:
	Driver name   : sdr-tx
	Card type     : HackRF SDR Transmitter
	Bus info      : usb:1-2
	Driver version: 6.8.0
	Capabilities  : 0x84200200
		SDR Output
		Streaming
	Device Caps   : 0x04200200
		SDR Output
		Streaming
''';
      final sdr = parseV4l2Info('/dev/video19', sdrOutInfo);
      expect(sdr.isCaptureDevice, isFalse);
    });

    test('parses extended Bayer FourCC codes: BGGR, BA10, BA14, BA16', () {
      const extendedBayerOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'BGGR' (8-bit Bayer BGBG/GRGR)
		Size: Discrete 1920x1080
	[1]: 'BA10' (10-bit Bayer BG/GR)
		Size: Discrete 3840x2160
	[2]: 'BA14' (14-bit Bayer BG/GR)
		Size: Discrete 4000x3000
	[3]: 'BA16' (16-bit Bayer BG/GR)
		Size: Discrete 4096x3072
	[4]: 'MJPG' (Motion-JPEG)
		Size: Discrete 1920x1080
''';
      final sizes = parseV4l2FormatList(extendedBayerOutput);
      expect(sizes.largestBayer, isNotNull);
      expect(sizes.largestBayer!.fourcc, 'BA16');
      expect(sizes.largestBayer!.width, 4096);
      expect(sizes.largestBayer!.height, 3072);
      expect(sizes.largestJpeg!.fourcc, 'MJPG');
    });

    test('handles empty or truncated v4l2-ctl info without throwing', () {
      final info = parseV4l2Info('/dev/video10', '');
      expect(info.devicePath, '/dev/video10');
      expect(info.cardName, isEmpty);
      expect(info.isCaptureDevice, isFalse);
      expect(info.displayName, '/dev/video10');
    });
  });

  group('V4L2 Format and Interval Parsing Exhaustive Suite', () {
    test('parses UYVY 4:2:2 format with discrete FPS over NV12', () {
      const uyvyOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'UYVY' (UYVY 4:2:2)
		Size: Discrete 1280x720
			Interval: Discrete 0.017s (60.000 fps)
		Size: Discrete 1920x1080
			Interval: Discrete 0.033s (30.000 fps)
	[1]: 'NV12' (Y/CbCr 4:2:0)
		Size: Discrete 640x480
			Interval: Discrete 0.033s (30.000 fps)
''';
      final sizes = parseV4l2FormatList(uyvyOutput);
      expect(sizes.largestJpeg!.fourcc, 'UYVY');
      expect(sizes.largestJpeg!.width, 1920);
      expect(sizes.largestJpeg!.height, 1080);
      expect(sizes.largestJpeg!.maxFps, 30.0);
    });

    test('parses YVYU 4:2:2 format prioritised over UYVY in ladder', () {
      const yvyuOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'UYVY' (UYVY 4:2:2)
		Size: Discrete 1920x1080
	[1]: 'YVYU' (YVYU 4:2:2)
		Size: Discrete 1280x720
			Interval: Discrete 0.033s (30.000 fps)
''';
      final sizes = parseV4l2FormatList(yvyuOutput);
      expect(sizes.largestJpeg!.fourcc, 'YVYU');
      expect(sizes.largestJpeg!.width, 1280);
      expect(sizes.largestJpeg!.height, 720);
      expect(sizes.largestJpeg!.maxFps, 30.0);
    });

    test(
      'parses YV12 and YU12 planar formats with continuous FPS intervals',
      () {
        const planarOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'YU12' (Planar YUV 4:2:0)
		Size: Discrete 1280x720
			Interval: Continuous 0.016s - 0.033s with step 0.001s (30.000 - 60.000 fps)
	[1]: 'YV12' (Planar YVU 4:2:0)
		Size: Discrete 1920x1080
			Interval: Stepwise 0.016s - 0.033s with step 0.001s (30.000 - 60.000 fps)
''';
        final sizes = parseV4l2FormatList(planarOutput);
        expect(sizes.largestJpeg!.fourcc, 'YV12');
        expect(sizes.largestJpeg!.width, 1920);
        expect(sizes.largestJpeg!.height, 1080);
        expect(sizes.largestJpeg!.maxFps, 60.0);
      },
    );

    test('parses BGR24 / BGR3 formats when no MJPG or YUV is present', () {
      const bgrOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'BGR24' (24-bit BGR 8-8-8)
		Size: Discrete 3840x2160
			Interval: Discrete 0.033s (30.000 fps)
''';
      final sizes = parseV4l2FormatList(bgrOutput);
      expect(sizes.largestJpeg!.fourcc, 'BGR24');
      expect(sizes.largestJpeg!.width, 3840);
      expect(sizes.largestJpeg!.height, 2160);
      expect(sizes.largestJpeg!.maxFps, 30.0);
    });

    test(
      'tie-breaks identical frame dimensions by highest maxFps and picks max interval per size',
      () {
        const tieBreakOutput = '''
ioctl: VIDIOC_ENUM_FMT
	Type: Video Capture

	[0]: 'VYUY' (VYUY 4:2:2)
		Size: Discrete 1920x1080
			Interval: Discrete 0.066s (15.000 fps)
			Interval: Discrete 0.033s (30.000 fps)
		Size: Discrete 1920x1080
			Interval: Discrete 0.008s (120.000 fps)
	[1]: 'NV21' (Y/CrCb 4:2:0)
		Size: Discrete 3840x2160
''';
        final sizes = parseV4l2FormatList(tieBreakOutput);
        expect(sizes.largestJpeg!.fourcc, 'VYUY');
        expect(sizes.largestJpeg!.width, 1920);
        expect(sizes.largestJpeg!.height, 1080);
        expect(sizes.largestJpeg!.maxFps, 120.0);
        expect(v4l2ToFfmpegInputFormat['VYUY'], 'vyuy422');
        expect(v4l2ToFfmpegInputFormat['NV21'], 'nv21');
        expect(v4l2ToFfmpegInputFormat['BGR0'], 'bgr0');
        expect(v4l2ToFfmpegInputFormat['RGB0'], 'rgb0');
        expect(v4l2ToFfmpegInputFormat['GREY'], 'gray');
        expect(v4l2ToFfmpegInputFormat['Y16 '], 'gray16le');
        expect(v4l2ToFfmpegInputFormat['Y16'], 'gray16le');
      },
    );

    test(
      'parseV4l2Info supports standalone hex line and text-only capabilities when inline hex is absent',
      () {
        const standaloneHexInfo = '''
Driver Info:
	Driver name   : uvcvideo
	Card type     : Standalone Hex Cam
	Bus info      : usb-0000:00:14.0-9
	Capabilities  :
		0x84200001
		Video Capture
	Device Caps   :
		0x04200001
		Video Capture
		Streaming
Media Driver Info:
	Driver name   : uvcvideo
''';
        final hexInfo = parseV4l2Info('/dev/video20', standaloneHexInfo);
        expect(hexInfo.isCaptureDevice, isTrue);
        expect(hexInfo.cardName, 'Standalone Hex Cam');

        const textOnlyCaptureInfo = '''
Driver Info:
	Driver name   : custom_isp
	Card type     : Text Caps Camera
	Bus info      : platform:custom_isp
	Device Caps   :
		Video Capture
		Streaming
''';
        final textInfo = parseV4l2Info('/dev/video21', textOnlyCaptureInfo);
        expect(textInfo.isCaptureDevice, isTrue);
      },
    );

    test(
      'LinuxV4l2Camera.setFocusMeteringPoint hands off pinned tap to continuousTracking on same coordinates and clears pin',
      () async {
        LinuxV4l2Camera.resetGuardrailsForTesting();
        final setCtrlCalls = <String>[];
        final cam = LinuxV4l2Camera(
          '/dev/video0',
          processRunner: (executable, arguments, {required timeout}) async {
            for (final arg in arguments) {
              if (arg.startsWith('--set-ctrl=')) {
                setCtrlCalls.add(arg);
              }
            }
            return ProcessResult(1, 0, '', '');
          },
        );
        // Initial single-shot tap nudges autofocus off -> continuous (2 v4l2-ctl calls):
        final tapped = await cam.setFocusMeteringPoint(
          normX: 0.22,
          normY: 0.72,
          continuousTracking: false,
        );
        expect(tapped, isTrue);
        expect(setCtrlCalls.length, 2);

        // 1,800 ms continuousTracking handoff at the same coordinates must clear the pin
        // and dispatch continuous AF (matching Android & iOS parity):
        final handoffSame = await cam.setFocusMeteringPoint(
          normX: 0.225,
          normY: 0.715,
          continuousTracking: true,
        );
        expect(handoffSame, isTrue);
        expect(setCtrlCalls.length, 3);
        expect(setCtrlCalls.last, '--set-ctrl=focus_automatic_continuous=1');

        // Unlocking AE/AF and issuing a subsequent continuous tracking update continues cleanly:
        await cam.setAeAfLock(locked: false);
        expect(setCtrlCalls.length, 4);
        final afterUnlock = await cam.setFocusMeteringPoint(
          normX: 0.225,
          normY: 0.715,
          continuousTracking: true,
        );
        expect(afterUnlock, isTrue);
        expect(setCtrlCalls.length, 5);
      },
    );

    test(
      'LinuxV4l2Camera.prepareShutterHalfPress locks AE/AF and restorePostCaptureAeAfIfNeeded restores continuous AE/AF unless explicitly locked',
      () async {
        LinuxV4l2Camera.resetGuardrailsForTesting();
        final setCtrlCalls = <String>[];
        final cam = LinuxV4l2Camera(
          '/dev/video0',
          processRunner: (executable, arguments, {required timeout}) async {
            for (final arg in arguments) {
              if (arg.startsWith('--set-ctrl=')) {
                setCtrlCalls.add(arg);
              }
            }
            return ProcessResult(1, 0, '', '');
          },
        );

        final locked = await cam.prepareShutterHalfPress();
        expect(locked, isTrue);
        expect(cam.isHalfPressLockedForTesting, isTrue);
        expect(
          setCtrlCalls.last,
          equals('--set-ctrl=auto_exposure=1,focus_automatic_continuous=0'),
        );

        await cam.restorePostCaptureAeAfIfNeeded();
        expect(cam.isHalfPressLockedForTesting, isFalse);
        expect(
          setCtrlCalls.last,
          equals('--set-ctrl=auto_exposure=3,focus_automatic_continuous=1'),
        );

        // When user explicitly locked AE/AF, post-capture restore preserves the lock:
        setCtrlCalls.clear();
        await cam.setAeAfLock(locked: true);
        expect(setCtrlCalls.length, 1);
        await cam.prepareShutterHalfPress();
        await cam.restorePostCaptureAeAfIfNeeded();
        expect(setCtrlCalls.length, 1);
      },
    );

    test(
      'LinuxV4l2Camera.setWhiteBalanceLock toggles white_balance_automatic independently of AE/AF',
      () async {
        LinuxV4l2Camera.resetGuardrailsForTesting();
        final setCtrlCalls = <String>[];
        final cam = LinuxV4l2Camera(
          '/dev/video0',
          processRunner: (executable, arguments, {required timeout}) async {
            for (final arg in arguments) {
              if (arg.startsWith('--set-ctrl=')) {
                setCtrlCalls.add(arg);
              }
            }
            return ProcessResult(1, 0, '', '');
          },
        );

        expect(await cam.setWhiteBalanceLock(locked: true), isTrue);
        expect(
          setCtrlCalls,
          equals(<String>['--set-ctrl=white_balance_automatic=0']),
        );

        expect(await cam.setWhiteBalanceLock(locked: false), isTrue);
        expect(
          setCtrlCalls.last,
          equals('--set-ctrl=white_balance_automatic=1'),
        );
      },
    );
  });
}
