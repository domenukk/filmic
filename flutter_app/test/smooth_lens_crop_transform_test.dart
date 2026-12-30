import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/viewfinder/live_preview_surface.dart';
import 'package:filmic/src/features/viewfinder/smooth_lens_crop_transform.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

const List<PhysicalCamera> _flagshipThreeCameras = <PhysicalCamera>[
  // ~13.6 mm equivalent ultrawide
  PhysicalCamera(
    cameraId: 'cam_uw',
    focalLengthMm: 2.2,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
  // ~24.0 mm equivalent main wide
  PhysicalCamera(
    cameraId: 'cam_main',
    focalLengthMm: 6.8,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    pixelWidth: 8000,
    pixelHeight: 6000,
  ),
  // ~77.3 mm equivalent 3x telephoto
  PhysicalCamera(
    cameraId: 'cam_tele3x',
    focalLengthMm: 12.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
];

const List<PhysicalCamera> _flagshipFourCameras = <PhysicalCamera>[
  ..._flagshipThreeCameras,
  // ~120.5 mm equivalent 5x periscope telephoto
  PhysicalCamera(
    cameraId: 'cam_tele5x',
    focalLengthMm: 19.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
];

double _currentRenderedScale(WidgetTester tester, Key rootKey) {
  final transforms = tester.widgetList<Transform>(
    find.descendant(of: find.byKey(rootKey), matching: find.byType(Transform)),
  );
  if (transforms.isEmpty) {
    return 1.0;
  }
  return transforms.first.transform.getMaxScaleOnAxis();
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Exhaustive Multi-Lens Optical + Digital Smooth Zoom Suite', () {
    test(
      '1. All ordered lens stop pairs across 3-camera flagship maintain strict per-sensor zoom direction without ever inverting',
      () {
        final plannedStops = planFocalStops(cameras: _flagshipThreeCameras);
        for (final fromRoute in plannedStops) {
          for (final toRoute in plannedStops) {
            if (fromRoute == toRoute) {
              continue;
            }
            final f0 = fromRoute.framedFocalMm;
            final f1 = toRoute.framedFocalMm;
            final e0 = fromRoute.equivalentFocalMm;
            final e1 = toRoute.equivalentFocalMm;
            final isZoomIn = f1 > f0;

            const steps = 25;
            double? prevScaleInSamePhase;
            bool? prevPhaseIsOuter;

            for (var s = 0; s <= steps; s++) {
              final u = s / steps;
              final fU = f0 + (f1 - f0) * u;
              final scale = evaluateSmoothLensCropScale(
                startFocalMm: f0,
                endFocalMm: f1,
                startSensorEquivalentFocalMm: e0,
                endSensorEquivalentFocalMm: e1,
                startCropFactor: fromRoute.cropFactor,
                endCropFactor: toRoute.cropFactor,
                u: u,
              );
              expect(
                scale,
                greaterThanOrEqualTo(LayoutConstants.unscaledCropFactor),
                reason:
                    '${fromRoute.focalLabel} -> ${toRoute.focalLabel} at u=$u',
              );
              expect(
                scale,
                lessThanOrEqualTo(LayoutConstants.maxViewfinderCropScale),
                reason:
                    '${fromRoute.focalLabel} -> ${toRoute.focalLabel} at u=$u',
              );

              final bool currentPhaseIsOuter;
              if ((e1 - e0).abs() <= 0.5) {
                currentPhaseIsOuter = true;
              } else if (isZoomIn) {
                currentPhaseIsOuter =
                    fU < e1 - 1e-3 || (f1 <= e1 + 1e-3 && u < 1.0);
              } else {
                currentPhaseIsOuter = fU <= e0 + 1e-3;
              }

              if (prevPhaseIsOuter == currentPhaseIsOuter &&
                  prevScaleInSamePhase != null) {
                if (isZoomIn) {
                  expect(
                    scale,
                    greaterThanOrEqualTo(prevScaleInSamePhase - 1e-5),
                    reason:
                        'Zoom IN ${fromRoute.focalLabel} -> ${toRoute.focalLabel} must never zoom out within sensor phase (u=$u, prev=$prevScaleInSamePhase, curr=$scale)',
                  );
                } else {
                  expect(
                    scale,
                    lessThanOrEqualTo(prevScaleInSamePhase + 1e-5),
                    reason:
                        'Zoom OUT ${fromRoute.focalLabel} -> ${toRoute.focalLabel} must never zoom in within sensor phase (u=$u, prev=$prevScaleInSamePhase, curr=$scale)',
                  );
                }
              }
              prevPhaseIsOuter = currentPhaseIsOuter;
              prevScaleInSamePhase = scale;
            }
          }
        }
      },
    );

    test(
      '2. 4-camera flagship (13mm UW, 24mm Wide, 77mm 3x Tele, 120mm 5x Periscope) extreme 14mm <-> 135mm transitions',
      () {
        final route14 = routeLens(
          targetFocalMm: 14.0,
          cameras: _flagshipFourCameras,
        )!;
        final route135 = routeLens(
          targetFocalMm: 135.0,
          cameras: _flagshipFourCameras,
        )!;
        expect(route14.physicalCamera, equals('cam_uw'));
        expect(route135.physicalCamera, equals('cam_tele5x'));

        // Zoom IN 14mm -> 135mm: outer lens zooms IN up to maxViewfinderCropScale, then hands off to 5x periscope.
        final zoomInStart = evaluateSmoothLensCropScale(
          startFocalMm: 14.0,
          endFocalMm: 135.0,
          startSensorEquivalentFocalMm: route14.equivalentFocalMm,
          endSensorEquivalentFocalMm: route135.equivalentFocalMm,
          startCropFactor: route14.cropFactor,
          endCropFactor: route135.cropFactor,
          u: 0.0,
        );
        final zoomInMid = evaluateSmoothLensCropScale(
          startFocalMm: 14.0,
          endFocalMm: 135.0,
          startSensorEquivalentFocalMm: route14.equivalentFocalMm,
          endSensorEquivalentFocalMm: route135.equivalentFocalMm,
          startCropFactor: route14.cropFactor,
          endCropFactor: route135.cropFactor,
          u: 0.25,
        );
        final zoomInEnd = evaluateSmoothLensCropScale(
          startFocalMm: 14.0,
          endFocalMm: 135.0,
          startSensorEquivalentFocalMm: route14.equivalentFocalMm,
          endSensorEquivalentFocalMm: route135.equivalentFocalMm,
          startCropFactor: route14.cropFactor,
          endCropFactor: route135.cropFactor,
          u: 1.0,
        );
        expect(zoomInStart, closeTo(route14.cropFactor, 1e-4));
        expect(zoomInMid, greaterThan(zoomInStart));
        expect(zoomInEnd, closeTo(route135.cropFactor, 1e-4));

        // Zoom OUT 135mm -> 14mm: inner periscope zooms out to 1.0x (135->120.5mm), then outer lens zooms out to route14.cropFactor.
        final zoomOutStart = evaluateSmoothLensCropScale(
          startFocalMm: 135.0,
          endFocalMm: 14.0,
          startSensorEquivalentFocalMm: route135.equivalentFocalMm,
          endSensorEquivalentFocalMm: route14.equivalentFocalMm,
          startCropFactor: route135.cropFactor,
          endCropFactor: route14.cropFactor,
          u: 0.0,
        );
        final zoomOutInner = evaluateSmoothLensCropScale(
          startFocalMm: 135.0,
          endFocalMm: 14.0,
          startSensorEquivalentFocalMm: route135.equivalentFocalMm,
          endSensorEquivalentFocalMm: route14.equivalentFocalMm,
          startCropFactor: route135.cropFactor,
          endCropFactor: route14.cropFactor,
          u: 0.08,
        );
        final zoomOutEnd = evaluateSmoothLensCropScale(
          startFocalMm: 135.0,
          endFocalMm: 14.0,
          startSensorEquivalentFocalMm: route135.equivalentFocalMm,
          endSensorEquivalentFocalMm: route14.equivalentFocalMm,
          startCropFactor: route135.cropFactor,
          endCropFactor: route14.cropFactor,
          u: 1.0,
        );
        expect(zoomOutStart, closeTo(route135.cropFactor, 1e-4));
        expect(zoomOutInner, lessThan(zoomOutStart));
        expect(zoomOutInner, greaterThanOrEqualTo(1.0));
        expect(zoomOutEnd, closeTo(route14.cropFactor, 1e-4));
      },
    );

    testWidgets(
      '3. SmoothLensCropTransform widget frame-by-frame pump: 50mm (24mm wide) -> 85mm (77mm tele) zooms IN on outer lens then hands off to inner lens',
      (tester) async {
        const key = Key('test_smooth_crop');
        var targetFocal = 50.0;
        var targetCrop = 50.0 / 24.0;
        var sensorEquiv = 24.0;

        Widget buildSubject() {
          return Directionality(
            textDirection: TextDirection.ltr,
            child: SmoothLensCropTransform(
              key: key,
              targetFocalMm: targetFocal,
              targetCropFactor: targetCrop,
              streamingSensorEquivalentFocalMm: sensorEquiv,
              duration: const Duration(milliseconds: 200),
              curve: Curves.linear,
              child: const SizedBox(width: 100, height: 100),
            ),
          );
        }

        await tester.pumpWidget(buildSubject());
        expect(_currentRenderedScale(tester, key), closeTo(50.0 / 24.0, 1e-3));

        // Trigger switch to 85mm on 77mm tele lens:
        targetFocal = 85.0;
        targetCrop = 85.0 / 77.0;
        sensorEquiv = 77.0;
        await tester.pumpWidget(buildSubject());

        // Sample frames during outer-lens zoom-in phase (0ms..140ms of 200ms linear animation: 50mm -> 74.5mm < 77mm):
        final outerPhaseScales = <double>[_currentRenderedScale(tester, key)];
        for (var i = 0; i < 4; i++) {
          await tester.pump(const Duration(milliseconds: 30));
          outerPhaseScales.add(_currentRenderedScale(tester, key));
        }
        for (var i = 1; i < outerPhaseScales.length; i++) {
          expect(
            outerPhaseScales[i],
            greaterThan(outerPhaseScales[i - 1]),
            reason:
                'Outer lens scale must climb on frame $i: $outerPhaseScales',
          );
        }
        expect(outerPhaseScales.last, greaterThan(2.9));

        // Pump to completion (200ms): hands off to 77mm tele at 85/77 = 1.1039x.
        await tester.pumpAndSettle();
        expect(_currentRenderedScale(tester, key), closeTo(85.0 / 77.0, 1e-3));
      },
    );

    testWidgets(
      '4. SmoothLensCropTransform widget frame-by-frame pump: 85mm (85mm tele, 1.0x) -> 50mm (24mm wide, 2.083x) zooms OUT monotonically',
      (tester) async {
        const key = Key('test_smooth_zoom_out');
        var targetFocal = 85.0;
        var targetCrop = 1.0;
        var sensorEquiv = 85.0;

        Widget buildSubject() {
          return Directionality(
            textDirection: TextDirection.ltr,
            child: SmoothLensCropTransform(
              key: key,
              targetFocalMm: targetFocal,
              targetCropFactor: targetCrop,
              streamingSensorEquivalentFocalMm: sensorEquiv,
              duration: const Duration(milliseconds: 200),
              curve: Curves.linear,
              child: const SizedBox(width: 100, height: 100),
            ),
          );
        }

        await tester.pumpWidget(buildSubject());
        expect(_currentRenderedScale(tester, key), closeTo(1.0, 1e-3));

        // Switch from 85mm (85mm tele) -> 50mm (24mm wide):
        targetFocal = 50.0;
        targetCrop = 50.0 / 24.0;
        sensorEquiv = 24.0;
        await tester.pumpWidget(buildSubject());

        final scales = <double>[];
        for (var i = 0; i < 5; i++) {
          await tester.pump(const Duration(milliseconds: 40));
          scales.add(_currentRenderedScale(tester, key));
        }
        // Every frame must be strictly decreasing from ~3.54x down to 2.083x!
        expect(scales.first, greaterThan(3.0));
        for (var i = 1; i < scales.length; i++) {
          expect(
            scales[i],
            lessThan(scales[i - 1]),
            reason: 'Zoom-out scale must decrease on frame $i: $scales',
          );
        }
        expect(scales.last, closeTo(50.0 / 24.0, 1e-3));
      },
    );

    testWidgets(
      '5. Asynchronous hardware camera handoff rebases sensor denominator mid-flight without reverse tweening (Zoom IN & Zoom OUT)',
      (tester) async {
        const key = Key('test_async_handoff');
        var targetFocal = 50.0;
        var targetCrop = 50.0 / 24.0;
        var streamingSensorEquiv = 24.0;

        Widget buildSubject() {
          return Directionality(
            textDirection: TextDirection.ltr,
            child: SmoothLensCropTransform(
              key: key,
              targetFocalMm: targetFocal,
              targetCropFactor: targetCrop,
              streamingSensorEquivalentFocalMm: streamingSensorEquiv,
              duration: const Duration(milliseconds: 200),
              curve: Curves.linear,
              child: const SizedBox(width: 100, height: 100),
            ),
          );
        }

        await tester.pumpWidget(buildSubject());

        // Step A (Zoom IN, t=0ms): User taps 85mm, but hardware camera is still streaming 24mm wide!
        targetFocal = 85.0;
        targetCrop = 85.0 / 24.0;
        streamingSensorEquiv = 24.0;
        await tester.pumpWidget(buildSubject());
        await tester.pump(const Duration(milliseconds: 100));
        final midZoomInScale = _currentRenderedScale(tester, key);
        expect(midZoomInScale, closeTo(67.5 / 24.0, 0.05));

        // Step B (t=100ms): Hardware camera finishes switching to 77mm tele!
        // targetFocal is unchanged (85.0), only streamingSensorEquiv changes 24.0 -> 77.0.
        targetCrop = 85.0 / 77.0;
        streamingSensorEquiv = 77.0;
        await tester.pumpWidget(buildSubject());
        await tester.pump();
        final postHandoffScale = _currentRenderedScale(tester, key);
        // Must immediately rebase to >= 1.0x on the 77mm sensor (never tweening 2.81x -> 1.104x)!
        expect(postHandoffScale, greaterThanOrEqualTo(1.0));
        expect(postHandoffScale, lessThanOrEqualTo(85.0 / 77.0 + 1e-3));

        await tester.pumpAndSettle();
        expect(_currentRenderedScale(tester, key), closeTo(85.0 / 77.0, 1e-3));

        // Step C (Zoom OUT, t=0ms): User taps 50mm, while 77mm tele is still streaming!
        targetFocal = 50.0;
        targetCrop = 1.0;
        streamingSensorEquiv = 77.0;
        await tester.pumpWidget(buildSubject());
        await tester.pump(const Duration(milliseconds: 80));
        expect(_currentRenderedScale(tester, key), closeTo(1.0, 0.05));

        // Step D (t=80ms): Hardware camera finishes switching to 24mm wide!
        // Must start on 24mm wide at 77/24 = 3.208x and smoothly zoom OUT to 50/24 = 2.083x!
        targetCrop = 50.0 / 24.0;
        streamingSensorEquiv = 24.0;
        await tester.pumpWidget(buildSubject());
        await tester.pump(const Duration(milliseconds: 20));
        final zoomOutAfterSwap = _currentRenderedScale(tester, key);
        expect(zoomOutAfterSwap, greaterThan(2.8));
        await tester.pumpAndSettle();
        expect(_currentRenderedScale(tester, key), closeTo(50.0 / 24.0, 1e-3));
      },
    );

    testWidgets(
      '6. Mid-animation interruption (28mm -> 85mm interrupted at 80ms by -> 35mm) reverses smoothly without jump',
      (tester) async {
        const key = Key('test_interrupt');
        var targetFocal = 28.0;
        var targetCrop = 28.0 / 24.0;
        var sensorEquiv = 24.0;

        Widget buildSubject() {
          return Directionality(
            textDirection: TextDirection.ltr,
            child: SmoothLensCropTransform(
              key: key,
              targetFocalMm: targetFocal,
              targetCropFactor: targetCrop,
              streamingSensorEquivalentFocalMm: sensorEquiv,
              duration: const Duration(milliseconds: 200),
              curve: Curves.linear,
              child: const SizedBox(width: 100, height: 100),
            ),
          );
        }

        await tester.pumpWidget(buildSubject());
        expect(_currentRenderedScale(tester, key), closeTo(28.0 / 24.0, 1e-3));

        // Start zooming 28mm -> 85mm
        targetFocal = 85.0;
        targetCrop = 85.0 / 77.0;
        sensorEquiv = 77.0;
        await tester.pumpWidget(buildSubject());
        await tester.pump(const Duration(milliseconds: 80));
        final scaleAtInterruption = _currentRenderedScale(tester, key);
        expect(scaleAtInterruption, greaterThan(1.8));

        // Interrupt mid-flight back to 35mm on 24mm wide:
        targetFocal = 35.0;
        targetCrop = 35.0 / 24.0;
        sensorEquiv = 24.0;
        await tester.pumpWidget(buildSubject());
        await tester.pump();
        final scaleImmediatelyAfterInterrupt = _currentRenderedScale(
          tester,
          key,
        );
        expect(
          scaleImmediatelyAfterInterrupt,
          closeTo(scaleAtInterruption, 0.05),
        );

        await tester.pump(const Duration(milliseconds: 100));
        final scaleMidReturn = _currentRenderedScale(tester, key);
        expect(scaleMidReturn, lessThan(scaleImmediatelyAfterInterrupt));
        expect(scaleMidReturn, greaterThan(35.0 / 24.0));

        await tester.pumpAndSettle();
        expect(_currentRenderedScale(tester, key), closeTo(35.0 / 24.0, 1e-3));
      },
    );

    testWidgets(
      '7. livePreviewSurfaceWidget (FlutterTexture) and FramingViewMode.frameLines animate and toggle cleanly',
      (tester) async {
        const textureTweenKey = Key('viewfinder_texture_crop_tween');
        await tester.pumpWidget(
          Directionality(
            textDirection: TextDirection.ltr,
            child: SizedBox(
              width: 300,
              height: 400,
              child: livePreviewSurfaceWidget(
                LivePreviewSurface.flutterTexture,
                previewTextureId: 42,
                renderMode: PreviewRenderMode.flutterTexture,
                cropScale: 1.0,
                targetFocalMm: 28.0,
                streamingSensorEquivalentFocalMm: 28.0,
              ),
            ),
          ),
        );
        // SmoothLensCropTransform stays mounted even at 1.0x cropScale!
        expect(find.byKey(textureTweenKey), findsOneWidget);
        expect(
          _currentRenderedScale(tester, textureTweenKey),
          closeTo(1.0, 1e-4),
        );

        // Animate from 1.0x (28mm) -> 1.786x (50mm on 28mm sensor):
        await tester.pumpWidget(
          Directionality(
            textDirection: TextDirection.ltr,
            child: SizedBox(
              width: 300,
              height: 400,
              child: livePreviewSurfaceWidget(
                LivePreviewSurface.flutterTexture,
                previewTextureId: 42,
                renderMode: PreviewRenderMode.flutterTexture,
                cropScale: 50.0 / 28.0,
                targetFocalMm: 50.0,
                streamingSensorEquivalentFocalMm: 28.0,
              ),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 80));
        final midScale = _currentRenderedScale(tester, textureTweenKey);
        expect(midScale, greaterThan(1.1));
        expect(midScale, lessThan(50.0 / 28.0));

        await tester.pumpAndSettle();
        expect(
          _currentRenderedScale(tester, textureTweenKey),
          closeTo(50.0 / 28.0, 1e-3),
        );

        // Verify FramingViewMode.frameLines always evaluates to 1.0x:
        expect(
          evaluateSmoothLensCropScale(
            startFocalMm: 28.0,
            endFocalMm: 85.0,
            startSensorEquivalentFocalMm: 24.0,
            endSensorEquivalentFocalMm: 77.0,
            startCropFactor: 28.0 / 24.0,
            endCropFactor: 85.0 / 77.0,
            u: 0.5,
            framingViewMode: FramingViewMode.frameLines,
          ),
          equals(LayoutConstants.unscaledCropFactor),
        );
      },
    );
  });
}
