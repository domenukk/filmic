import 'package:filmic/main.dart';
import 'package:filmic/src/core/utils/error_sanitizer.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';
import 'ui_audit_viewfinder_test.dart' hide main;

const double _exposureCompEv = 0.7;

const int _iso = 400;

const String _distinctFailureDetail = 'Camera HAL error 7: device busy';

const String _webRawFallbackReason =
    'Browsers expose no Bayer RAW; stills are ImageCapture JPEGs at 1920x1080';

const String _macRawFallbackReason =
    'macOS AVFoundation has no RAW photo capture; hardware JPEG tier';

const String _noCameraDeviceReason =
    'No physical camera hardware connected to device';

const String _usbUnpluggedReason = 'USB camera unplugged';

const String _verboseWebGpuProbeError =
    'WebGPU unavailable in this browser. (Error: no WebGPU adapter: '
    'No suitable graphics adapter found; noop not requested, vulkan not '
    'requested, metal not requested, dx12 not requested, gl not requested, '
    'webgpu found no adapters)';

const String _rawWgpuProbeError =
    'Error: no WebGPU adapter: No suitable graphics adapter found; '
    'noop not requested';

const String _leakedNoopText = 'noop not requested';

const String _leakedNoAdapterText = 'no WebGPU adapter';

const Key _quickVideoKey = Key('quick_video_record_button');

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('V5 exposure pill typography', () {
    testWidgets('EV fragment shares the readout text style', (tester) async {
      final container = createTestContainer();
      await selectCalibrationBench(container);
      container.read(filmicStudioControllerProvider.notifier)
        ..setIso(_iso)
        ..setExposureCompensation(_exposureCompEv);

      await vfAuditPumpInScaffold(
        tester,
        TopTelemetryPlate(
          studioState: container.read(filmicStudioControllerProvider),
          showManualDials: false,
          showToolsBar: false,
          showLiveScopes: false,
          onToggleManualDials: () {},
          onToggleToolsBar: () {},
          onToggleLiveScopes: () {},
          onToggleZebra: () {},
          onToggleFocusPeaking: () {},
          onCycleCaptureMode: () {},
        ),
      );

      final pillTexts = tester.widgetList<Text>(
        find.descendant(
          of: find.byKey(vfAuditToggleDialsPillKey),
          matching: find.byType(Text),
        ),
      );
      expect(pillTexts, hasLength(1));
      expect(
        pillTexts.single.data,
        endsWith(AppConstants.formatSignedEv(_exposureCompEv)),
      );
    });
  });

  group('V6 dial tab labels', () {
    testWidgets('read <LABEL> <value> without a repeated unit', (tester) async {
      final container = createTestContainer();
      await selectCalibrationBench(container);
      container.read(filmicStudioControllerProvider.notifier)
        ..setIso(_iso)
        ..setExposureCompensation(_exposureCompEv);

      await vfAuditPumpInScaffold(
        tester,
        ManualDialsStrip(
          studioState: container.read(filmicStudioControllerProvider),
          onSelectDial: (_) {},
          onStepDial: (_) {},
          onResetActiveDial: () {},
        ),
      );

      String tabText(ManualDialParameter dial) => tester
          .widget<Text>(
            find.descendant(
              of: find.byKey(Key('dial_tab_${dial.name}')),
              matching: find.byType(Text),
            ),
          )
          .data!;
      expect(tabText(ManualDialParameter.isoSensitivity), 'ISO $_iso');
      expect(tabText(ManualDialParameter.exposureComp), '+0.7');
    });
  });

  group('V7 hidden quick-video slot blocks stray taps', () {
    testWidgets('QuickVideoRecordButton ignores pointer hits when hidden', (
      tester,
    ) async {
      var tapCount = 0;
      await vfAuditPumpInScaffold(
        tester,
        QuickVideoRecordButton(
          isRecording: false,
          isVideoMode: true,
          onTap: () => tapCount += 1,
        ),
      );
      await tester.tap(find.byKey(_quickVideoKey), warnIfMissed: false);
      await tester.pump();
      expect(tapCount, 0);
    });
  });

  group('V8 no-camera plate', () {
    testWidgets('drops a subtitle that only restates the title', (
      tester,
    ) async {
      final defaultReason =
          const HardwareCameraCapabilities.noHardware().fallbackReason!;
      await vfAuditPumpInScaffold(
        tester,
        ViewfinderPlate(
          kind: ViewfinderPlateKind.noCamera,
          detail: defaultReason,
        ),
      );
      expect(find.text(StringConstants.plateNoCameraTitle), findsOneWidget);
      expect(find.text(defaultReason), findsNothing);

      await vfAuditPumpInScaffold(
        tester,
        const ViewfinderPlate(
          kind: ViewfinderPlateKind.noCamera,
          detail: _distinctFailureDetail,
        ),
      );
      expect(find.text(_distinctFailureDetail), findsOneWidget);
    });

    testWidgets(
      'ViewfinderPlate.forLiveState suppresses capability fallbackReason jargon while keeping explicit errors',
      (tester) async {
        final container = createTestContainer();
        final baseState = container.read(filmicStudioControllerProvider);
        for (final suppressedReason in const <String>[
          _webRawFallbackReason,
          _macRawFallbackReason,
          _noCameraDeviceReason,
        ]) {
          final stateWithFallback = baseState.copyWith(
            hardwareCapabilities: HardwareCameraCapabilities.noHardware(
              reason: suppressedReason,
            ),
            liveCameraStatus: LiveCameraUnavailable(reason: suppressedReason),
            clearLiveFrame: true,
          );
          final plate = ViewfinderPlate.forLiveState(
            stateWithFallback,
            onRetry: () {},
          );
          expect(plate.detail, isNull);
          await vfAuditPumpInScaffold(tester, plate);
          expect(find.text(StringConstants.plateNoCameraTitle), findsOneWidget);
          expect(find.text(suppressedReason), findsNothing);
        }

        final stateWithExplicitError = baseState.copyWith(
          hardwareCapabilities: const HardwareCameraCapabilities.noHardware(),
          liveCameraStatus: const LiveCameraUnavailable(
            reason: _distinctFailureDetail,
          ),
          clearLiveFrame: true,
        );
        final errorPlate = ViewfinderPlate.forLiveState(
          stateWithExplicitError,
          onRetry: () {},
        );
        expect(errorPlate.detail, equals(_distinctFailureDetail));
        await vfAuditPumpInScaffold(tester, errorPlate);
        expect(find.text(_distinctFailureDetail), findsOneWidget);
      },
    );

    testWidgets(
      'sanitizes verbose wgpu WebGPU probe errors while preserving clean copy',
      (tester) async {
        for (final rawProbe in const <String>[
          _verboseWebGpuProbeError,
          _rawWgpuProbeError,
        ]) {
          expect(
            FilmicErrorSanitizer.sanitize(rawProbe),
            equals(StringConstants.webGpuViewfinderUnavailableReason),
          );
          await vfAuditPumpInScaffold(
            tester,
            ViewfinderPlate(
              kind: ViewfinderPlateKind.noCamera,
              detail: rawProbe,
            ),
          );
          expect(
            find.text(ViewfinderPlate.webGpuUnavailablePlateTitle),
            findsOneWidget,
          );
          expect(
            find.text(StringConstants.webGpuViewfinderUnavailableReason),
            findsNothing,
          );
          expect(find.textContaining(_leakedNoopText), findsNothing);
          expect(find.textContaining(_leakedNoAdapterText), findsNothing);
        }
        await vfAuditPumpInScaffold(
          tester,
          const ViewfinderPlate(
            kind: ViewfinderPlateKind.noCamera,
            detail: _usbUnpluggedReason,
          ),
        );
        expect(find.text(_usbUnpluggedReason), findsOneWidget);
        await vfAuditPumpInScaffold(
          tester,
          const ViewfinderPlate(
            kind: ViewfinderPlateKind.noCamera,
            detail: StringConstants.webGpuViewfinderUnavailableReason,
          ),
        );
        expect(
          find.text(ViewfinderPlate.webGpuUnavailablePlateTitle),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.webGpuViewfinderUnavailableReason),
          findsNothing,
        );
      },
    );
  });
}
