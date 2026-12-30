import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:filmic/src/services/web_camera/web_stream_constraints.dart';
import 'package:flutter_test/flutter_test.dart';

const int _width = 640;
const int _height = 480;
const double _fallbackAspect = 4.0 / 3.0;
const String _deviceId = 'cam-usb-2';

Map<String, Object?> _video(WebCameraSelector selector) =>
    WebStreamConstraints.video(
      selector,
      targetWidth: _width,
      targetHeight: _height,
      fallbackAspectRatio: _fallbackAspect,
    );

void main() {
  group('WebStreamConstraints', () {
    test(
      'device selection requires the exact deviceId and drops facingMode',
      () {
        final video = _video(const WebCameraByDeviceId(_deviceId));
        expect(
          video[WebStreamConstraints.keyDeviceId],
          equals(<String, String>{WebStreamConstraints.keyExact: _deviceId}),
        );
        expect(video.containsKey(WebStreamConstraints.keyFacingMode), isFalse);
      },
    );

    test('facing selection maps front to user and back to environment', () {
      expect(
        _video(
          const WebCameraByFacing(CameraLensFacing.front),
        )[WebStreamConstraints.keyFacingMode],
        equals(WebStreamConstraints.facingUser),
      );
      expect(
        _video(
          const WebCameraByFacing(CameraLensFacing.back),
        )[WebStreamConstraints.keyFacingMode],
        equals(WebStreamConstraints.facingEnvironment),
      );
    });

    test('explicit device requests never fall back to the default camera', () {
      expect(
        WebStreamConstraints.allowsRelaxedRetry(
          const WebCameraByDeviceId(_deviceId),
        ),
        isFalse,
      );
      expect(
        WebStreamConstraints.allowsRelaxedRetry(
          const WebCameraByFacing(CameraLensFacing.back),
        ),
        isTrue,
      );
    });

    test(
      'portrait target dimensions normalize to landscape so webcams are not cropped',
      () {
        final video = WebStreamConstraints.video(
          const WebCameraByFacing(CameraLensFacing.back),
          targetWidth: 360,
          targetHeight: 480,
          fallbackAspectRatio: _fallbackAspect,
        );
        expect(
          video[WebStreamConstraints.keyWidth],
          equals(<String, int>{WebStreamConstraints.keyIdeal: 480}),
        );
        expect(
          video[WebStreamConstraints.keyHeight],
          equals(<String, int>{WebStreamConstraints.keyIdeal: 360}),
        );
        expect(
          video[WebStreamConstraints.keyAspectRatio],
          equals(<String, double>{WebStreamConstraints.keyIdeal: 480 / 360}),
        );
      },
    );

    test(
      'pinned tap AF lock preserves single-shot mode across 1800ms continuousTracking handoff',
      () {
        const bothModes = <String>{
          WebCameraConstraintConstants.modeSingleShot,
          WebCameraConstraintConstants.modeContinuous,
        };
        expect(
          WebStreamConstraints.resolveFocusModeForTap(
            supportedModes: bothModes,
            continuousTracking: false,
            keepPinnedSingleShot: false,
          ),
          equals(WebCameraConstraintConstants.modeSingleShot),
        );
        expect(
          WebStreamConstraints.resolveFocusModeForTap(
            supportedModes: bothModes,
            continuousTracking: true,
            keepPinnedSingleShot: true,
          ),
          equals(WebCameraConstraintConstants.modeSingleShot),
        );
        expect(
          WebStreamConstraints.resolveFocusModeForTap(
            supportedModes: bothModes,
            continuousTracking: true,
            keepPinnedSingleShot: false,
          ),
          equals(WebCameraConstraintConstants.modeContinuous),
        );
        expect(
          WebStreamConstraints.resolveExposureModeForTap(
            supportedModes: bothModes,
            continuousTracking: false,
            keepPinnedSingleShot: false,
            preserveManualExposure: false,
          ),
          equals(WebCameraConstraintConstants.modeSingleShot),
        );
        expect(
          WebStreamConstraints.resolveExposureModeForTap(
            supportedModes: bothModes,
            continuousTracking: false,
            keepPinnedSingleShot: false,
            preserveManualExposure: true,
          ),
          isNull,
        );
        expect(
          WebStreamConstraints.resolveExposureModeForTap(
            supportedModes: bothModes,
            continuousTracking: true,
            keepPinnedSingleShot: false,
            preserveManualExposure: false,
          ),
          equals(WebCameraConstraintConstants.modeContinuous),
        );

        final unlockConstraint = WebStreamConstraints.buildAeAfLockConstraint(
          locked: false,
          hasFocusControl: true,
          hasExposureControl: true,
        );
        expect(
          unlockConstraint[WebCameraConstraintConstants.keyPointsOfInterest],
          equals(<Map<String, double>>[
            <String, double>{
              WebCameraConstraintConstants.keyCoordX: 0.5,
              WebCameraConstraintConstants.keyCoordY: 0.5,
            },
          ]),
        );
        expect(
          unlockConstraint[WebCameraConstraintConstants.keyFocusMode],
          equals(WebCameraConstraintConstants.modeContinuous),
        );
        expect(
          unlockConstraint[WebCameraConstraintConstants.keyExposureMode],
          equals(WebCameraConstraintConstants.modeContinuous),
        );

        final lockConstraint = WebStreamConstraints.buildAeAfLockConstraint(
          locked: true,
          hasFocusControl: true,
          hasExposureControl: true,
          hasWhiteBalanceControl: true,
        );
        expect(
          lockConstraint.containsKey(
            WebCameraConstraintConstants.keyPointsOfInterest,
          ),
          isFalse,
        );
        expect(
          lockConstraint[WebCameraConstraintConstants.keyFocusMode],
          equals(WebCameraConstraintConstants.modeManual),
        );
        expect(
          lockConstraint[WebCameraConstraintConstants.keyExposureMode],
          equals(WebCameraConstraintConstants.modeManual),
        );
        expect(
          lockConstraint[WebCameraConstraintConstants.keyWhiteBalanceMode],
          equals(WebCameraConstraintConstants.modeManual),
        );

        // Unlocking AE·AF L while manual exposure is active (`hasExposureControl: false`)
        // must NOT emit `exposureMode: 'continuous'`.
        final unlockPreservingManualExp =
            WebStreamConstraints.buildAeAfLockConstraint(
              locked: false,
              hasFocusControl: true,
              hasExposureControl: false,
              hasWhiteBalanceControl: true,
            );
        expect(
          unlockPreservingManualExp.containsKey(
            WebCameraConstraintConstants.keyExposureMode,
          ),
          isFalse,
        );
        expect(
          unlockPreservingManualExp[WebCameraConstraintConstants.keyFocusMode],
          equals(WebCameraConstraintConstants.modeContinuous),
        );
        expect(
          unlockPreservingManualExp[WebCameraConstraintConstants
              .keyWhiteBalanceMode],
          equals(WebCameraConstraintConstants.modeContinuous),
        );

        final unlockPreservingManualWb =
            WebStreamConstraints.buildAeAfLockConstraint(
              locked: false,
              hasFocusControl: true,
              hasExposureControl: true,
              hasWhiteBalanceControl: false,
            );
        expect(
          unlockPreservingManualWb.containsKey(
            WebCameraConstraintConstants.keyWhiteBalanceMode,
          ),
          isFalse,
        );
      },
    );

    test(
      'buildWhiteBalanceLockConstraint emits manual/continuous only when supported without touching AF/AE',
      () {
        const bothModes = <String>{
          WebCameraConstraintConstants.modeManual,
          WebCameraConstraintConstants.modeContinuous,
        };
        expect(
          WebStreamConstraints.buildWhiteBalanceLockConstraint(
            locked: true,
            supportedModes: bothModes,
          ),
          equals(<String, Object?>{
            WebCameraConstraintConstants.keyWhiteBalanceMode:
                WebCameraConstraintConstants.modeManual,
          }),
        );
        expect(
          WebStreamConstraints.buildWhiteBalanceLockConstraint(
            locked: false,
            supportedModes: bothModes,
          ),
          equals(<String, Object?>{
            WebCameraConstraintConstants.keyWhiteBalanceMode:
                WebCameraConstraintConstants.modeContinuous,
          }),
        );
        expect(
          WebStreamConstraints.buildWhiteBalanceLockConstraint(
            locked: true,
            supportedModes: null,
          ),
          isEmpty,
        );
        expect(
          WebStreamConstraints.buildWhiteBalanceLockConstraint(
            locked: true,
            supportedModes: const <String>{
              WebCameraConstraintConstants.modeContinuous,
            },
          ),
          isEmpty,
        );
        expect(
          WebStreamConstraints.buildWhiteBalanceLockConstraint(
            locked: false,
            supportedModes: const <String>{
              WebCameraConstraintConstants.modeManual,
            },
          ),
          isEmpty,
        );
      },
    );

    test(
      'splitAdvancedConstraintEntries isolates every W3C key and survives per-key rejections',
      () async {
        final combined = <String, Object?>{
          WebCameraConstraintConstants.keyFocusDistance: 1.25,
          WebCameraConstraintConstants.keyIso: 400,
          WebCameraConstraintConstants.keyFocusMode:
              WebCameraConstraintConstants.modeManual,
          WebCameraConstraintConstants.keyExposureTime: 80.0,
          WebCameraConstraintConstants.keyExposureMode:
              WebCameraConstraintConstants.modeManual,
          WebCameraConstraintConstants.keyWhiteBalanceMode:
              WebCameraConstraintConstants.modeManual,
        };
        final split = WebStreamConstraints.splitAdvancedConstraintEntries(
          combined,
        );
        expect(split, hasLength(6));
        for (final single in split) {
          expect(single.keys, hasLength(1));
        }
        // Mode switches run ahead of value keys so the track enters manual mode first:
        expect(
          split.take(3).map((m) => m.keys.single).toList(),
          equals(<String>[
            WebCameraConstraintConstants.keyFocusMode,
            WebCameraConstraintConstants.keyExposureMode,
            WebCameraConstraintConstants.keyWhiteBalanceMode,
          ]),
        );

        final acceptedKeys = <String>[];
        final rejectedKeys = <String>[];
        final anyApplied =
            await WebStreamConstraints.applySplitEntriesIndependently(
              combined,
              (single) async {
                final key = single.keys.single;
                if (key == WebCameraConstraintConstants.keyIso ||
                    key == WebCameraConstraintConstants.keyWhiteBalanceMode) {
                  throw StateError('OverconstrainedError: $key unsupported');
                }
                acceptedKeys.add(key);
              },
              onRejected: (key, _, _) => rejectedKeys.add(key),
            );
        expect(anyApplied, isTrue);
        expect(
          acceptedKeys,
          equals(<String>[
            WebCameraConstraintConstants.keyFocusMode,
            WebCameraConstraintConstants.keyExposureMode,
            WebCameraConstraintConstants.keyFocusDistance,
            WebCameraConstraintConstants.keyExposureTime,
          ]),
        );
        expect(
          rejectedKeys,
          equals(<String>[
            WebCameraConstraintConstants.keyWhiteBalanceMode,
            WebCameraConstraintConstants.keyIso,
          ]),
        );
      },
    );

    test(
      'focusDistanceMetersToDiopters converts live W3C focusDistance settings accurately',
      () {
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(null),
          isNull,
        );
        expect(WebStreamConstraints.focusDistanceMetersToDiopters(0.0), isNull);
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(-1.0),
          isNull,
        );
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(double.nan),
          isNull,
        );
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(0.5),
          closeTo(2.0, 1e-6),
        );
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(1.25),
          closeTo(0.8, 1e-6),
        );
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(100.0),
          equals(0.0),
        );
        // Android Camera2 fixed-focus infinity sentinel (Long.MAX_VALUE ~ 9.22e18) must return null.
        expect(
          WebStreamConstraints.focusDistanceMetersToDiopters(9.223372e18),
          isNull,
        );
      },
    );

    test(
      'evaluateTrackFocusAndRegionSupport distinguishes macOS browser, Android rear AF, and Android fixed-focus front cameras',
      () {
        // 1. macOS browser (Chrome / Safari / Firefox): no focusMode, no focusDistance, no exposureMode.
        final macWeb = WebStreamConstraints.evaluateTrackFocusAndRegionSupport(
          browserSupportsPointsOfInterest: true,
          focusModes: null,
          exposureModes: null,
          focusDistanceMin: null,
          focusDistanceMax: null,
          hasManualExposureRange: false,
        );
        expect(macWeb.supportsFocusRegions, isFalse);
        expect(macWeb.supportsExposureRegions, isFalse);
        expect(macWeb.supportsManualFocus, isFalse);
        expect(macWeb.supportsAeLock, isFalse);
        expect(macWeb.supportsAfLock, isFalse);
        expect(macWeb.minFocusDistanceDiopters, equals(0.0));

        // 2. Android Chrome rear AF camera: pointsOfInterest + single-shot/continuous/manual + 0.098..3.96m.
        const androidMinFocusM = 0.10;
        const androidMaxFocusM = 3.96;
        const expectedMaxDiopters = 10.0;
        final androidRear =
            WebStreamConstraints.evaluateTrackFocusAndRegionSupport(
              browserSupportsPointsOfInterest: true,
              focusModes: const <String>{
                WebCameraConstraintConstants.modeManual,
                WebCameraConstraintConstants.modeSingleShot,
                WebCameraConstraintConstants.modeContinuous,
              },
              exposureModes: const <String>{
                WebCameraConstraintConstants.modeContinuous,
                WebCameraConstraintConstants.modeManual,
              },
              focusDistanceMin: androidMinFocusM,
              focusDistanceMax: androidMaxFocusM,
              hasManualExposureRange: true,
            );
        expect(androidRear.supportsFocusRegions, isTrue);
        expect(androidRear.supportsExposureRegions, isTrue);
        expect(androidRear.supportsManualFocus, isTrue);
        expect(androidRear.supportsAeLock, isTrue);
        expect(androidRear.supportsAfLock, isTrue);
        expect(
          androidRear.minFocusDistanceDiopters,
          closeTo(expectedMaxDiopters, 1e-4),
        );

        // 3. Android Chrome fixed-focus front camera: focusMode=['manual'] + Long.MAX_VALUE sentinel,
        // while exposureMode=['continuous','manual'] supports spot-AE metering only.
        const fixedFocusJavaLongMaxM = 9223372036854776000.0;
        final androidFrontFixed =
            WebStreamConstraints.evaluateTrackFocusAndRegionSupport(
              browserSupportsPointsOfInterest: true,
              focusModes: const <String>{
                WebCameraConstraintConstants.modeManual,
              },
              exposureModes: const <String>{
                WebCameraConstraintConstants.modeContinuous,
                WebCameraConstraintConstants.modeManual,
              },
              focusDistanceMin: 0.0,
              focusDistanceMax: fixedFocusJavaLongMaxM,
              hasManualExposureRange: true,
            );
        expect(androidFrontFixed.supportsFocusRegions, isFalse);
        expect(androidFrontFixed.supportsExposureRegions, isTrue);
        expect(androidFrontFixed.supportsManualFocus, isFalse);
        expect(androidFrontFixed.supportsAfLock, isFalse);
        expect(androidFrontFixed.supportsAeLock, isTrue);
        expect(androidFrontFixed.minFocusDistanceDiopters, equals(0.0));
      },
    );
  });
}
