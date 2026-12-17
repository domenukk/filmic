// On-device state checks: studio settings persisted while the camera streams,
// a cold restart restoring them, background/foreground camera recovery, and a
// Darkroom -> Film Lab photo edit that leaves the live camera untouched.

import 'dart:convert';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'device_harness.dart';

const Duration _persistTimeout = Duration(seconds: 4);
const Duration _restartTimeout = Duration(minutes: 1);
const Duration _routeTimeout = Duration(seconds: 6);
const Duration _backgroundHold = Duration(seconds: 1);
const Duration _resumeTimeout = Duration(seconds: 15);
const Duration _flowWindow = Duration(milliseconds: 1500);
const Duration _workspaceSettle = Duration(milliseconds: 900);
const Duration _editTimeout = Duration(seconds: 90);
const Duration _shortSettle = Duration(milliseconds: 400);

const double _evTolerance = 0.01;
const double _focalTolerance = 0.03;

/// EV used to check persistence (two thirds of a stop).
const double _persistedEv = 2.0 / 3.0;

/// EV added to a photo while editing it in Film Lab.
const double _photoEditEvDelta = 1.0;

const Key _rollThumbKey = Key('workspace_nav_darkroom');

Map<String, Object?>? _readSettings(DeviceSandbox sandbox) {
  final file = sandbox.studioSettingsFile;
  if (!file.existsSync()) {
    return null;
  }
  final decoded = jsonDecode(file.readAsStringSync());
  return decoded is Map<String, Object?> ? decoded : null;
}

double? _settingsDouble(Map<String, Object?>? settings, String key) {
  final value = settings?[key];
  return value is num ? value.toDouble() : null;
}

Future<bool> _framesFlow(DeviceSession s, LiveFrameMeter meter) async {
  final measured = await meter.measure(s.tester, _flowWindow);
  return measured.fps >= s.computeTier.minFlowViewfinderFps;
}

/// Settings written to disk within seconds while the live camera streams (no
/// app backgrounding needed), so a crash or force-quit never loses them.
Future<void> runPersistenceWhileStreamingChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
) async {
  const section = 'persist-live';
  s.controller.setExposureCompensation(_persistedEv);
  final evWritten = await waitUntil(
    s.tester,
    () {
      final ev = _settingsDouble(
        _readSettings(sandbox),
        StorageConstants.exposureBiasEvKey,
      );
      return ev != null && (ev - _persistedEv).abs() < _evTolerance;
    },
    timeout: _persistTimeout,
  );
  r.check(
    evWritten,
    section,
    'EV change reaches studio_settings.json while streaming '
    '(file EV=${_settingsDouble(_readSettings(sandbox), StorageConstants.exposureBiasEvKey)})',
  );
  final nextGrid = ViewfinderGridMode
      .values[(s.state.gridMode.index + 1) % ViewfinderGridMode.values.length];
  s.controller.selectGridMode(nextGrid);
  final gridWritten = await waitUntil(
    s.tester,
    () =>
        _readSettings(sandbox)?[StorageConstants.gridModeKey] == nextGrid.name,
    timeout: _persistTimeout,
  );
  r.check(
    gridWritten,
    section,
    'grid change reaches studio_settings.json while streaming '
    '(${_readSettings(sandbox)?[StorageConstants.gridModeKey]})',
  );
  s.controller.setExposureCompensation(0.0);
}

/// Configures a distinctive camera, quits the app cold, relaunches it on the
/// same storage, and checks everything comes back. Returns the new session.
Future<DeviceSession> runRestartChecks(
  DeviceSession s,
  DeviceReport r,
  DeviceSandbox sandbox,
) async {
  const section = 'restart';
  final catalog = s.state.filmStockCatalog;
  final currentIdx = catalog.indexWhere((p) => p.id == s.state.activeStockId);
  final targetStock = s.state.filmRollSession.isStockLocked || catalog.isEmpty
      ? s.state.activeStockId
      : catalog[(currentIdx + 1) % catalog.length].id;
  s.controller.selectFilmStock(targetStock);
  s.controller.setExposureCompensation(_persistedEv);
  LensRoute? targetStop;
  for (final stop in s.state.focalStops) {
    if (!stop.isNativeStop) {
      targetStop = stop;
      break;
    }
  }
  targetStop ??= s.state.focalStops.lastOrNull;
  if (targetStop != null) {
    await s.tester.runAsync(
      () => s.controller.selectFocalStopWithRouting(targetStop!),
    );
  }
  s.controller.setPinchZoomMode(PinchZoomMode.steppedStops);
  final grid = s.state.gridMode;
  await pumpFor(s.tester, _shortSettle);
  final expectedFocal = s.state.effectiveLensFocalMm;
  final expectedEv = s.state.focusExposureHud.exposureBiasEv;
  r.info(
    section,
    'before quit: stock=${s.state.activeStockId.name} ev=$expectedEv '
    'focal=${expectedFocal.toStringAsFixed(1)} pinch=${s.state.pinchZoomMode.name} '
    'grid=${grid.name}',
  );

  await s.unmount();
  final restarted = await DeviceSession.mount(s.tester, sandbox);
  final streaming = await waitUntil(
    restarted.tester,
    () =>
        restarted.state.liveFrame != null &&
        restarted.state.liveCameraStatus is LiveCameraStreaming,
    timeout: _restartTimeout,
  );
  r.check(streaming, section, 'camera streams again after a cold relaunch');
  await waitUntil(
    restarted.tester,
    () =>
        (restarted.state.effectiveLensFocalMm - expectedFocal).abs() <=
        expectedFocal * _focalTolerance,
    timeout: _routeTimeout,
  );
  final state = restarted.state;
  r.check(
    state.activeStockId == targetStock,
    section,
    'film stock restored (${state.activeStockId.name})',
  );
  r.check(
    (state.focusExposureHud.exposureBiasEv - expectedEv).abs() < _evTolerance,
    section,
    'EV restored (${state.focusExposureHud.exposureBiasEv})',
  );
  r.check(
    (state.effectiveLensFocalMm - expectedFocal).abs() <=
            expectedFocal * _focalTolerance &&
        state.focusExposureHud.activePhysicalCameraId ==
            state.activeLensRoute?.physicalCameraId,
    section,
    'focal length restored (${state.effectiveLensFocalMm.toStringAsFixed(1)}mm '
    'on ${state.focusExposureHud.activePhysicalCameraId})',
  );
  r.check(
    state.pinchZoomMode == PinchZoomMode.continuous,
    section,
    'pinch zoom mode normalizes and restores cleanly (${state.pinchZoomMode.name})',
  );
  r.check(state.gridMode == grid, section,
      'grid restored (${state.gridMode.name})');
  r.check(
    state.effectiveLiveOrCaptureRecipe.exposureCompensation.abs() <
            _evTolerance ||
        !state.hardwareCapabilities.exposureCompensationRangeStops.isSupported,
    section,
    'restored EV is applied by the hardware, not doubled in the grade',
  );
  restarted.controller.setPinchZoomMode(PinchZoomMode.continuous);
  restarted.controller.setExposureCompensation(0.0);
  final home = restarted.state.defaultFocalStop;
  if (home != null) {
    await restarted.tester.runAsync(
      () => restarted.controller.selectFocalStopWithRouting(home),
    );
  }
  await pumpFor(restarted.tester, _shortSettle);
  return restarted;
}

/// Backgrounding releases the camera; returning brings the stream back.
///
/// Frames are disabled while the app is hidden/paused, so this section only
/// idles (never pumps) until it has resumed.
Future<void> runLifecycleChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'lifecycle';
  final binding = s.tester.binding;
  for (final next in <AppLifecycleState>[
    AppLifecycleState.inactive,
    AppLifecycleState.hidden,
    AppLifecycleState.paused,
  ]) {
    binding.handleAppLifecycleStateChanged(next);
    await idleFor(s.tester, _shortSettle);
  }
  await idleFor(s.tester, _backgroundHold);
  r.check(
    !s.cameraService.isLiveCameraStreaming,
    section,
    'camera released while in the background',
  );
  for (final next in <AppLifecycleState>[
    AppLifecycleState.hidden,
    AppLifecycleState.inactive,
    AppLifecycleState.resumed,
  ]) {
    binding.handleAppLifecycleStateChanged(next);
    await idleFor(s.tester, _shortSettle);
  }
  final resumed = await waitUntil(
    s.tester,
    () => s.state.liveCameraStatus is LiveCameraStreaming,
    timeout: _resumeTimeout,
  );
  r.check(resumed, section, 'camera reconnects on resume');
  r.check(await _framesFlow(s, meter), section, 'frames flow after resume');
}

/// Darkroom -> Film Lab photo edit: the photo changes, the camera does not.
Future<void> runDarkroomEditChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'darkroom';
  final liveEv = s.state.focusExposureHud.exposureBiasEv;
  final liveStock = s.state.activeStockId;
  final liveRecipeEv = s.state.activeRecipe.exposureCompensation;
  await s.tester.tap(find.byKey(_rollThumbKey).first);
  await pumpFor(s.tester, _workspaceSettle);
  r.check(
    s.state.activeWorkspace == WorkspaceTab.darkroom,
    section,
    'roll thumbnail opens the Darkroom',
  );
  PhotoRollItem? photoItem;
  for (final item in s.state.unifiedRollItems) {
    if (item is PhotoRollItem && !item.photo.isDeveloping) {
      photoItem = item;
      break;
    }
  }
  if (photoItem == null) {
    r.check(false, section, 'a developed photo is in the roll');
    return;
  }
  final photoId = photoItem.photo.id;
  final photoEvBefore = photoItem.photo.recipeSnapshot.exposureCompensation;
  s.controller.selectRollItem(photoItem);
  await s.tester.pump(_shortSettle);
  s.controller.openSelectedPhotoInFilmLab();
  await pumpFor(s.tester, _workspaceSettle);
  r.check(
    s.state.activeWorkspace == WorkspaceTab.filmLab &&
        s.state.filmLabGradesSelectedPhoto,
    section,
    'photo opens in Film Lab',
  );
  s.controller.setExposureCompensation(photoEvBefore + _photoEditEvDelta);
  const double editedCropFactor = 1.5;
  final initialPhotoCrop = photoItem.photo.cropFactor;
  s.controller.setFramingCropFactor(editedCropFactor);
  await pumpFor(s.tester, _workspaceSettle);
  r.check(
    s.controller.undoEdit() &&
        ((s.state.selectedCapture?.cropFactor ?? 0.0) - initialPhotoCrop)
                .abs() <
            _evTolerance &&
        s.controller.redoEdit() &&
        ((s.state.selectedCapture?.cropFactor ?? 0.0) - editedCropFactor)
                .abs() <
            _evTolerance,
    section,
    'Film Lab non-destructive crop edit supports Undo/Redo (${initialPhotoCrop.toStringAsFixed(2)}x <-> ${editedCropFactor.toStringAsFixed(2)}x)',
  );
  r.check(
    (s.state.focusExposureHud.exposureBiasEv - liveEv).abs() < _evTolerance,
    section,
    'editing the photo EV and crop leaves the live camera EV alone',
  );
  s.controller.finishPhotoEdit(keepChanges: true);
  final committed = await waitUntil(
    s.tester,
    () {
      final record =
          s.state.capturedRoll.where((p) => p.id == photoId).firstOrNull;
      return record != null &&
          !record.isDeveloping &&
          (record.cropFactor - editedCropFactor).abs() < _evTolerance &&
          (record.recipeSnapshot.exposureCompensation -
                      (photoEvBefore + _photoEditEvDelta))
                  .abs() <
              _evTolerance;
    },
    timeout: _editTimeout,
  );
  r.check(
    committed,
    section,
    'Done commits the photo edit (+1 EV & 1.50x non-destructive crop)',
  );
  r.check(
    s.state.activeStockId == liveStock &&
        (s.state.activeRecipe.exposureCompensation - liveRecipeEv).abs() <
            _evTolerance &&
        (s.state.focusExposureHud.exposureBiasEv - liveEv).abs() < _evTolerance,
    section,
    'camera look restored after the edit (stock ${s.state.activeStockId.name}, '
    'EV ${s.state.focusExposureHud.exposureBiasEv})',
  );
  s.controller.selectWorkspace(WorkspaceTab.viewfinder);
  await pumpFor(s.tester, _workspaceSettle);
  r.check(
      await _framesFlow(s, meter), section, 'viewfinder resumes after editing');
}
