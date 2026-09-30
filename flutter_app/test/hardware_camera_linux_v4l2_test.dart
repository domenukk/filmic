import 'package:filmic_flutter/src/services/hardware_camera_linux_v4l2.dart';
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

const int _fullHdWidth = 1920;
const int _fullHdHeight = 1080;
const int _bayerWidth = 4208;
const int _bayerHeight = 3120;
const int _yuyvWidth = 1280;
const int _yuyvHeight = 960;

void main() {
  test('UVC webcam: largest MJPG size is the JPEG negative, no Bayer', () {
    final sizes = parseV4l2FormatList(_uvcWebcam);
    expect(sizes.largestBayer, isNull);
    expect(sizes.largestJpeg!.fourcc, 'MJPG');
    expect(sizes.largestJpeg!.width, _fullHdWidth);
    expect(sizes.largestJpeg!.height, _fullHdHeight);
  });

  test('Bayer sensor: stepwise upper bound wins; YUYV is the JPEG source', () {
    final sizes = parseV4l2FormatList(_bayerSensor);
    expect(sizes.largestBayer!.fourcc, 'RG10');
    expect(sizes.largestBayer!.width, _bayerWidth);
    expect(sizes.largestBayer!.height, _bayerHeight);
    expect(sizes.largestJpeg!.fourcc, 'YUYV');
    expect(sizes.largestJpeg!.width, _yuyvWidth);
    expect(sizes.largestJpeg!.height, _yuyvHeight);
  });

  test('empty output lists nothing', () {
    final sizes = parseV4l2FormatList('');
    expect(sizes.largestBayer, isNull);
    expect(sizes.largestJpeg, isNull);
  });
}
