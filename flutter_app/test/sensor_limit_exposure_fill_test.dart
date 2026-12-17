// At the sensor limit (longest shutter and highest ISO already in use) the
// camera cannot deliver a positive exposure compensation. The grade then makes
// up the missing part, and nothing else changes.

import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _window = Size(430.0, 932.0);
const double _evTol = 1e-6;
const double _oneStop = 1.0;
const double _deepShortfallEv = 2.5;
const double _partialShortfallEv = 0.4;
const double _hardwareRangeEv = 2.0;
const double _beyondHardwareEv = 3.0;
const int _frameEdgePx = 4, _rgbChannels = 3;

const HardwareCameraCapabilities _phoneCaps = HardwareCameraCapabilities(
  hasCameraHardware: true,
  supportsRawSensor: true,
  deviceMake: 'Test',
  deviceModel: 'ProPhone',
  cfaPattern: 'RGGB',
  sensorWidth: 4032,
  sensorHeight: 3024,
  lensFacing: CameraLensFacing.back,
  sensorOrientation: SensorMountOrientation.deg90,
  rawResolutionMode: RawResolutionMode.standard,
  exposureCompensationRangeStops: ExposureCompensationRange(
    minEv: -_hardwareRangeEv,
    maxEv: _hardwareRangeEv,
    stepEv: 1.0 / 3.0,
  ),
);

void main() {
  setUpAll(() async => FilmicBridgeService.ensureInitialized());

  testWidgets(
    'positive EV at the sensor limit is made up in the grade, capped at the request',
    (tester) async {
      tester.view.physicalSize = _window;
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[storageOverride(createTestStorageLocations())],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();
      final container = ProviderScope.containerOf(
        tester.element(find.byType(FilmicCameraApp)),
      );
      final base = container.read(filmicStudioControllerProvider).copyWith(
            feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
            hardwareCapabilities: _phoneCaps,
            isAutoExposure: true,
          );
      double softwareEv(double requestedEv, double shortfallEv) => base
          .copyWith(
            activeRecipe:
                base.activeRecipe.copyWith(exposureCompensation: requestedEv),
            autoExposureShortfallEv: shortfallEv,
          )
          .effectiveLiveOrCaptureRecipe
          .exposureCompensation;

      // The sensor reaches its target: hardware does all of it.
      expect(softwareEv(_oneStop, 0.0), closeTo(0.0, _evTol));
      // Far below target: the whole request moves to the grade, no more.
      expect(softwareEv(_oneStop, _deepShortfallEv), closeTo(_oneStop, _evTol));
      // Partly short: only the missing part.
      expect(
        softwareEv(_oneStop, _partialShortfallEv),
        closeTo(_partialShortfallEv, _evTol),
      );
      // No request, or a darker one: a dark scene is left as the sensor sees it.
      expect(softwareEv(0.0, _deepShortfallEv), closeTo(0.0, _evTol));
      expect(softwareEv(-_oneStop, _deepShortfallEv), closeTo(0.0, _evTol));
      // Beyond the hardware range the existing overflow still adds on top.
      expect(
        softwareEv(_beyondHardwareEv, _deepShortfallEv),
        closeTo(_beyondHardwareEv, _evTol),
      );
    },
  );

  test('preview frames carry the shortfall and default to none', () {
    Map<Object?, Object?> frame([double? shortfallEv]) => <Object?, Object?>{
          HardwareCameraKey.width: _frameEdgePx,
          HardwareCameraKey.height: _frameEdgePx,
          HardwareCameraKey.rgbBytes:
              Uint8List(_frameEdgePx * _frameEdgePx * _rgbChannels),
          if (shortfallEv != null)
            HardwareCameraKey.exposureShortfallEv: shortfallEv,
        };
    expect(decodePreviewFrame(frame()).sensorExposureShortfallEv, isZero);
    expect(
      decodePreviewFrame(frame(_deepShortfallEv)).sensorExposureShortfallEv,
      closeTo(_deepShortfallEv, _evTol),
    );
  });
}
