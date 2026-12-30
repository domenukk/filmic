import 'package:filmic/src/core/device_orientation_policy.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const allOrientations = <DeviceOrientation>[
    DeviceOrientation.portraitUp,
    DeviceOrientation.landscapeLeft,
    DeviceOrientation.landscapeRight,
    DeviceOrientation.portraitDown,
  ];

  test(
    'Android leaves orientation to MainActivity, even when the size is unknown',
    () {
      // A Dart request here would race the native portrait lock and could replace it with
      // SCREEN_ORIENTATION_FULL_USER on phones.
      for (final size in <double?>[null, 0.0, 411.0, 427.0, 800.0]) {
        expect(
          preferredDeviceOrientationsFor(
            platform: TargetPlatform.android,
            isWeb: false,
            displayShortestSideDp: size,
          ),
          isNull,
        );
      }
    },
  );

  test('iOS phones lock to portrait; tablets rotate freely', () {
    expect(
      preferredDeviceOrientationsFor(
        platform: TargetPlatform.iOS,
        isWeb: false,
        displayShortestSideDp: 393.0,
      ),
      const <DeviceOrientation>[DeviceOrientation.portraitUp],
    );
    expect(
      preferredDeviceOrientationsFor(
        platform: TargetPlatform.iOS,
        isWeb: false,
        displayShortestSideDp: 820.0,
      ),
      allOrientations,
    );
  });

  test('unknown display size never locks orientation on non-Android hosts', () {
    expect(
      preferredDeviceOrientationsFor(
        platform: TargetPlatform.iOS,
        isWeb: false,
        displayShortestSideDp: null,
      ),
      allOrientations,
    );
    expect(
      preferredDeviceOrientationsFor(
        platform: TargetPlatform.android,
        isWeb: true,
        displayShortestSideDp: 0.0,
      ),
      allOrientations,
    );
  });
}
