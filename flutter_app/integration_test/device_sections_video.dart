// On-device Log-first video checks: video mode arms the camera's Log format
// ahead of the record press, records untouched Log into the persistent roll,
// grades it in post, and hands the camera back to photo mode intact.

import 'dart:async';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/hardware_camera_models.dart'
    show CameraLensFacing;
import 'package:filmic/src/services/host_camera_platform.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'device_harness.dart';

const String _section = 'video-log';
const Duration _armTimeout = Duration(seconds: 8);
const Duration _recordStartLimit = Duration(milliseconds: 1500);
const Duration _activeTimeout = Duration(seconds: 20);
const Duration _recordSegment = Duration(seconds: 3);
const Duration _clipTimeout = Duration(seconds: 30);
const Duration _gradedClipTimeout = Duration(minutes: 3);
const Duration _developTimeout = Duration(seconds: 90);
const Duration _flowWindow = Duration(milliseconds: 1500);
const Duration _restoreTimeout = Duration(seconds: 8);
const Duration _maxDurationShortfall = Duration(milliseconds: 900);
const double _minImageLuma = 8.0;
const Key _shutterKey = Key('shutter_release_button');
const String _videosFolderSegment =
    '/${StorageConstants.videoNegativesSubdir}/';

bool _logArmed(DeviceSession s) =>
    !s.state.hardwareCapabilities.supportsCameraSwitchWhileRecording;

/// Video mode with Apple Log: armed format, high-resolution viewfinder, fast
/// record start, untouched Log clip in the roll, grading in post, and photo
/// mode afterwards.
Future<void> runLogVideoModeChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
  LiveFrameMeter meter,
) async {
  final caps = s.state.hardwareCapabilities;
  if (caps.supportedLogSource != HardwareLogSource.appleLog ||
      caps.lensFacing != CameraLensFacing.back) {
    r.info(
      _section,
      'camera reports no Apple Log (${caps.supportedLogSource})',
    );
    return;
  }
  final frame = s.state.liveFrame;
  final expectedSize = HostCameraPlatform.current.liveStreamSize(
    isLandscape: s.state.isLandscape,
  );
  // Under thermal pressure (fair / serious), bitmap preview steps down smoothly
  // (e.g. 720×960 -> 576×768 -> 480×640) while preserving exact aspect ratio.
  final minThermalWidth =
      HostCameraPlatform.current.usesZeroCopyGradedPreviewTexture
      ? expectedSize.width
      : (expectedSize.width * 2) ~/ 3;
  final minThermalHeight =
      HostCameraPlatform.current.usesZeroCopyGradedPreviewTexture
      ? expectedSize.height
      : (expectedSize.height * 2) ~/ 3;
  final aspectMatches =
      frame != null &&
      frame.height > 0 &&
      ((frame.width / frame.height) -
                  (expectedSize.width / expectedSize.height))
              .abs() <=
          0.02;
  r.check(
    frame != null &&
        aspectMatches &&
        frame.width >= minThermalWidth &&
        frame.width <= expectedSize.width &&
        frame.height >= minThermalHeight &&
        frame.height <= expectedSize.height,
    _section,
    'viewfinder streams the high-resolution preview '
    '(${frame?.width}x${frame?.height}, nominal '
    '${expectedSize.width}x${expectedSize.height})',
  );
  if (!s.state.logRecordingEnabled) {
    s.controller.toggleLogRecording();
  }
  final armWatch = Stopwatch()..start();
  s.controller.setCaptureMode(CaptureMode.video);
  final armed = await waitUntil(
    s.tester,
    () => _logArmed(s),
    timeout: _armTimeout,
  );
  r.check(
    armed,
    _section,
    'video mode arms Apple Log ahead of the record press '
    '(${armWatch.elapsedMilliseconds}ms)',
  );
  final flow = await meter.measure(s.tester, _flowWindow);
  r.check(
    flow.fps >= s.computeTier.minFlowViewfinderFps &&
        (flow.meanLumaIre ?? 0.0) > _minImageLuma,
    _section,
    'Log preview keeps streaming a display-mapped image '
    '(${flow.fps.toStringAsFixed(1)} fps, luma '
    '${flow.meanLumaIre?.toStringAsFixed(1)} IRE)',
  );

  final clipsBefore = s.state.capturedVideoClips.length;
  final startWatch = Stopwatch()..start();
  await s.tester.tap(find.byKey(_shutterKey).first);
  final active = await waitUntil(
    s.tester,
    () => s.state.recordingState is RecordingActive,
    timeout: _activeTimeout,
  );
  final startMs = startWatch.elapsedMilliseconds;
  if (!r.check(active, _section, 'record press starts a Log clip')) {
    return;
  }
  r.check(
    startWatch.elapsed <= _recordStartLimit,
    _section,
    'pre-armed Log recording starts promptly (${startMs}ms)',
  );
  final recordWatch = Stopwatch()..start();
  await pumpFor(s.tester, _recordSegment);
  final logPhotosBefore = s.state.capturedRoll.length;
  final tookStillWhileRecording = s.state.canShootStillWhileRecording;
  if (tookStillWhileRecording) {
    unawaited(s.controller.triggerStillCapture());
    await waitUntil(
      s.tester,
      () => s.state.capturedRoll.length > logPhotosBefore,
      timeout: _developTimeout,
    );
  }
  await s.tester.tap(find.byKey(_shutterKey).first);
  final recordedFor = recordWatch.elapsed;
  final saved = await waitUntil(
    s.tester,
    () => s.state.capturedVideoClips.length > clipsBefore,
    timeout: _clipTimeout,
  );
  if (!r.check(saved, _section, 'Log clip saved')) {
    return;
  }
  if (tookStillWhileRecording) {
    final still = await waitUntil(
      s.tester,
      () =>
          s.state.capturedRoll.length > logPhotosBefore &&
          !s.state.capturedRoll.first.isDeveloping,
      timeout: _developTimeout,
    );
    final stats = still
        ? await decodeImageStats(
            s.tester,
            s.state.capturedRoll.first.developed.previewBmpBytes,
          )
        : null;
    r.check(
      stats != null && stats.meanLuma > _minImageLuma,
      _section,
      'still from a Log frame develops (luma ${stats?.meanLuma.toStringAsFixed(1)})',
    );
  }
  final clip = s.state.capturedVideoClips.first;
  sandbox.nativeFilesToDelete.add(clip.videoFilePath);
  r.info(
    _section,
    'clip ${clip.width}x${clip.height}@${clip.fps} '
    '${clip.duration.inMilliseconds}ms dropped=${clip.droppedFrames} '
    'path=${clip.videoFilePath}',
  );
  r.check(
    clip.is10BitLog && clip.logSource == HardwareLogSource.appleLog,
    _section,
    'clip is real Apple Log (log=${clip.is10BitLog} ${clip.logSource.wire})',
  );
  r.check(
    clip.videoFilePath.startsWith(sandbox.locations.rollDir) &&
        clip.videoFilePath.contains(_videosFolderSegment),
    _section,
    'Log original is kept in the persistent roll folder',
  );
  r.check(
    clip.duration >= recordedFor - _maxDurationShortfall,
    _section,
    'Log clip lasts as long as the recording '
    '(${clip.duration.inMilliseconds} vs ${recordedFor.inMilliseconds}ms)',
  );
  final poster = await decodeImageStats(s.tester, clip.posterBmpBytes);
  r.check(
    poster != null && poster.meanLuma > _minImageLuma,
    _section,
    'Log poster is a display-mapped image '
    '(${poster?.width}x${poster?.height} luma ${poster?.meanLuma.toStringAsFixed(1)})',
  );
  // Background video development yields to the live viewfinder, so wait for it
  // in the Darkroom (where the viewfinder is idle) and return afterwards.
  s.controller.selectWorkspace(WorkspaceTab.darkroom);
  final graded = await waitUntil(s.tester, () {
    final current = s.state.capturedVideoClips.firstWhere(
      (c) => c.id == clip.id,
    );
    return current.developedVideoPath != null &&
        current.developProgress == null;
  }, timeout: _gradedClipTimeout);
  s.controller.selectWorkspace(WorkspaceTab.viewfinder);
  await pumpFor(s.tester, const Duration(milliseconds: 900));
  final developed = s.state.capturedVideoClips.firstWhere(
    (c) => c.id == clip.id,
  );
  final developedPath = developed.developedVideoPath;
  if (developedPath != null) {
    sandbox.nativeFilesToDelete.add(developedPath);
  }
  final gradedPoster = await decodeImageStats(
    s.tester,
    developed.posterBmpBytes,
  );
  r.check(
    graded &&
        developedPath != null &&
        developedPath.contains(_videosFolderSegment) &&
        gradedPoster != null &&
        gradedPoster.meanLuma > _minImageLuma,
    _section,
    'Log clip graded in post next to its original '
    '(${developed.developError ?? 'ok'}, luma '
    '${gradedPoster?.meanLuma.toStringAsFixed(1)})',
  );

  s.controller.setCaptureMode(CaptureMode.photo);
  final restored = await waitUntil(
    s.tester,
    () => !_logArmed(s),
    timeout: _restoreTimeout,
  );
  r.check(restored, _section, 'photo mode restores the photo configuration');
  final photosBefore = s.state.capturedRoll.length;
  await s.tester.tap(find.byKey(_shutterKey).first);
  final photo = await waitUntil(
    s.tester,
    () =>
        s.state.capturedRoll.length > photosBefore &&
        !s.state.capturedRoll.first.isDeveloping,
    timeout: _developTimeout,
  );
  final photoStats = photo
      ? await decodeImageStats(
          s.tester,
          s.state.capturedRoll.first.developed.previewBmpBytes,
        )
      : null;
  r.check(
    photoStats != null && photoStats.meanLuma > _minImageLuma,
    _section,
    'photos work again after Log video '
    '(${photoStats?.width}x${photoStats?.height} '
    'luma ${photoStats?.meanLuma.toStringAsFixed(1)})',
  );
}
