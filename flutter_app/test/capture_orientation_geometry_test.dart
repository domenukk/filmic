import 'package:filmic/src/core/utils/capture_orientation_geometry.dart';
import 'package:filmic/src/rust/capture/orientation.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter_test/flutter_test.dart';

const int _landscapeFrameW = 1920;
const int _landscapeFrameH = 1080;
const int _portraitFrameW = 1080;
const int _portraitFrameH = 1920;
const int _sensorLongSide = 4032;
const int _sensorShortSide = 3024;

void main() {
  group('expectUprightCaptureIsPortrait', () {
    test('prefers upright liveFrame dimensions whenever present', () {
      // Unfolded foldable inner-front cameraId=6 (0° mount, device 180°, 1920×1080).
      expect(
        expectUprightCaptureIsPortrait(
          liveFrameWidth: _landscapeFrameW,
          liveFrameHeight: _landscapeFrameH,
          sensorOrientation: SensorMountOrientation.deg0,
          lensFacing: CameraLensFacing.front,
          captureOrientation: CaptureOrientation.deg180,
        ),
        isFalse,
      );
      // Upright portrait liveFrame overrides sensor fallback.
      expect(
        expectUprightCaptureIsPortrait(
          liveFrameWidth: _portraitFrameW,
          liveFrameHeight: _portraitFrameH,
          sensorOrientation: SensorMountOrientation.deg0,
          lensFacing: CameraLensFacing.back,
          captureOrientation: CaptureOrientation.deg0,
        ),
        isTrue,
      );
      // Portrait-locked phone held sideways (deg90 / deg270, displayRotation=0):
      // liveFrame remains portrait on screen while saved upright captures are landscape.
      expect(
        expectUprightCaptureIsPortrait(
          liveFrameWidth: _portraitFrameW,
          liveFrameHeight: _portraitFrameH,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          captureOrientation: CaptureOrientation.deg90,
        ),
        isFalse,
      );
      expect(
        expectUprightCaptureIsPortrait(
          liveFrameWidth: _portraitFrameW,
          liveFrameHeight: _portraitFrameH,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          captureOrientation: CaptureOrientation.deg270,
        ),
        isFalse,
      );
      // Rotated tablet/foldable window (displayRotation=270 CCW == 90 CW) whose
      // liveFrame already swapped to landscape must not double-swap at deg90.
      expect(
        expectUprightCaptureIsPortrait(
          liveFrameWidth: _landscapeFrameW,
          liveFrameHeight: _landscapeFrameH,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          captureOrientation: CaptureOrientation.deg90,
          displayRotationDegrees: 270,
        ),
        isFalse,
      );
      // External webcam never rotates with device gravity.
      expect(
        expectUprightCaptureIsPortrait(
          liveFrameWidth: _landscapeFrameW,
          liveFrameHeight: _landscapeFrameH,
          sensorOrientation: SensorMountOrientation.deg0,
          lensFacing: CameraLensFacing.external,
          captureOrientation: CaptureOrientation.deg90,
        ),
        isFalse,
      );
    });

    test(
      'falls back to physical sensor geometry when liveFrame is null across foldable, phone, and external mounts',
      () {
        // Unfolded foldable inner-front (sensorOrientation=0°, device=180°) -> landscape 1920×1080.
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg0,
            lensFacing: CameraLensFacing.front,
            captureOrientation: CaptureOrientation.deg180,
            sensorWidth: _sensorLongSide,
            sensorHeight: _sensorShortSide,
          ),
          isFalse,
        );
        // Same inner-front camera rotated 90° sideways -> portrait.
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg0,
            lensFacing: CameraLensFacing.front,
            captureOrientation: CaptureOrientation.deg90,
            sensorWidth: _sensorLongSide,
            sensorHeight: _sensorShortSide,
          ),
          isTrue,
        );
        // Standard phone rear (90° mount): deg0/deg180 -> portrait, deg90/deg270 -> landscape.
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg90,
            lensFacing: CameraLensFacing.back,
            captureOrientation: CaptureOrientation.deg0,
            sensorWidth: _sensorLongSide,
            sensorHeight: _sensorShortSide,
          ),
          isTrue,
        );
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg90,
            lensFacing: CameraLensFacing.back,
            captureOrientation: CaptureOrientation.deg90,
            sensorWidth: _sensorLongSide,
            sensorHeight: _sensorShortSide,
          ),
          isFalse,
        );
        // Standard phone front (270° mount): deg0 -> portrait, deg270 -> landscape.
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg270,
            lensFacing: CameraLensFacing.front,
            captureOrientation: CaptureOrientation.deg0,
          ),
          isTrue,
        );
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg270,
            lensFacing: CameraLensFacing.front,
            captureOrientation: CaptureOrientation.deg270,
          ),
          isFalse,
        );
        // External webcam (0° mount) ignores device rotation and stays landscape.
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg0,
            lensFacing: CameraLensFacing.external,
            captureOrientation: CaptureOrientation.deg90,
            sensorWidth: _sensorLongSide,
            sensorHeight: _sensorShortSide,
          ),
          isFalse,
        );
        // Native portrait sensor array (height > width) at 0° stays portrait.
        expect(
          expectUprightCaptureIsPortrait(
            sensorOrientation: SensorMountOrientation.deg0,
            lensFacing: CameraLensFacing.back,
            captureOrientation: CaptureOrientation.deg0,
            sensorWidth: _sensorShortSide,
            sensorHeight: _sensorLongSide,
          ),
          isTrue,
        );
      },
    );
  });
}
