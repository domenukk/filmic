// Full on-device check of Filmic on real camera hardware (iOS or Android):
//   flutter test integration_test/device_full_flow_test.dart \
//     -d <device-id> --no-pub --no-uninstall
//
// Always pass `--no-uninstall`: uninstalling deletes the user's roll and
// camera/microphone permissions. The run itself is sandboxed (temporary roll,
// settings, and photo library), drives the real UI with synthetic gestures
// (real touches are ignored while it runs), and prints one `DEVICE_E2E` line
// per check plus a summary. Point the phone at a lit, static scene and keep it
// unlocked; the whole flow takes a few minutes.

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'device_harness.dart';
import 'device_sections_capture.dart';
import 'device_sections_controls.dart';
import 'device_sections_film_sim_and_ev.dart';
import 'device_sections_optics.dart';
import 'device_sections_state.dart';
import 'device_sections_video.dart';

const Timeout _flowTimeout = Timeout(Duration(minutes: 30));
const String _sectionsEnvKey = 'FILMIC_E2E_SECTIONS';
const String _sectionsSeparator = ',';
const String _sectionFilterRaw = String.fromEnvironment(_sectionsEnvKey);

bool _shouldRunSection(String name) {
  if (_sectionFilterRaw.isEmpty) {
    return true;
  }
  return _sectionFilterRaw
      .split(_sectionsSeparator)
      .map((entry) => entry.trim())
      .contains(name);
}

/// Runs one section; an unexpected exception becomes a failed check so the
/// remaining sections still run.
Future<void> _section(
  DeviceReport report,
  String name,
  Future<void> Function() body,
) async {
  if (!_shouldRunSection(name)) {
    return;
  }
  report.info(name, 'start');
  try {
    await body();
  } on Object catch (error, stack) {
    report.check(false, name, 'threw $error\n$stack');
  }
}

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  testWidgets(
    'device: optics, brightness, capture, video, persistence, lifecycle',
    (tester) async {
      await FilmicBridgeService.ensureInitialized();
      final report = DeviceReport();
      final sandbox = DeviceSandbox.create();
      try {
        var session = await DeviceSession.mount(tester, sandbox);
        var meter = LiveFrameMeter(session.container);
        if (await runBootChecks(session, report, meter)) {
          await _section(
            report,
            'deck',
            () => runDeckLayoutChecks(session, report),
          );
          await _section(
            report,
            'lens-stops',
            () => runLensStopChecks(session, report, meter),
          );
          await _section(
            report,
            'pinch',
            () => runContinuousPinchChecks(session, report, meter),
          );
          await _section(
            report,
            'brightness',
            () => runBrightnessChecks(session, report, meter),
          );
          await _section(
            report,
            'controls',
            () => runManualControlChecks(session, report, meter),
          );
          await _section(
            report,
            'ev-readout',
            () => runSingleEvReadoutChecks(session, report),
          );
          await _section(
            report,
            'film-lab-scroll',
            () => runFilmLabSheetScrollChecks(session, report, meter),
          );
          await _section(
            report,
            'film-lab-handle',
            () => runFilmLabDragHandleChecks(session, report),
          );
          await _section(
            report,
            'photo',
            () => runPhotoCaptureChecks(session, report, sandbox, meter),
          );
          await _section(
            report,
            'max-res-raw',
            () => runMaxResolutionProRawChecks(session, report, sandbox, meter),
          );
          await _section(
            report,
            'self-timer',
            () => runSelfTimerChecks(session, report, sandbox),
          );
          await _section(
            report,
            'flip',
            () => runFlipChecks(session, report, sandbox, meter),
          );
          await _section(
            report,
            'video',
            () => runVideoChecks(session, report, sandbox, meter),
          );
          await _section(
            report,
            'video-log',
            () => runLogVideoModeChecks(session, report, sandbox, meter),
          );
          await _section(
            report,
            'persist-live',
            () => runPersistenceWhileStreamingChecks(session, report, sandbox),
          );
          await _section(report, 'restart', () async {
            meter.close();
            session = await runRestartChecks(session, report, sandbox);
            meter = LiveFrameMeter(session.container);
          });
          await _section(
            report,
            'lifecycle',
            () => runLifecycleChecks(session, report, meter),
          );
          await _section(
            report,
            'darkroom',
            () => runDarkroomEditChecks(session, report, meter),
          );
        }
        meter.close();
        await session.unmount();
      } finally {
        report.summarize();
        sandbox.dispose();
      }
      expect(report.failures, isEmpty, reason: report.failures.join('\n'));
    },
    timeout: _flowTimeout,
  );
}
