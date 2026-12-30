// Walks the main Filmic screens on real camera hardware and holds each one
// still so the host can photograph it:
//   python3 scripts/device_screenshot_tour.py <device-id> <output-dir>
//
// Each stop prints `DEVICE_E2E INFO [shot] <name>` and then stays unchanged for
// [_holdDuration]; the host script captures a device screenshot for every such
// line. The run is sandboxed (temporary roll, settings, and photo library), so
// no existing photo appears in a screenshot and nothing of the user's changes.

import 'dart:async';
import 'dart:io' show stderr;
import 'dart:math' as math;
import 'dart:ui' show FramePhase, FrameTiming;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace_preview.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/foundation.dart' show kProfileMode;
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

import 'device_harness.dart';
import 'device_sections_optics.dart';

const Timeout _tourTimeout = Timeout(Duration(minutes: 15));
const String _section = 'shot';
const String _uiSection = 'film-lab-ui';
const Duration _holdDuration = Duration(seconds: 5);
const Duration _settleDuration = Duration(milliseconds: 900);
const Duration _stateTimeout = Duration(seconds: 12);
const Duration _recordingLeadIn = Duration(seconds: 2);
const Duration _frameTimingFlush = Duration(milliseconds: 1500);
const Key _shutterKey = Key('shutter_release_button');
const Offset _tapFocusPoint = Offset(0.5, 0.4);
const Offset _screenUp = Offset(0.0, -1.0);
const Offset _screenDown = Offset(0.0, 1.0);
const double _evOverrideStops = 1.0;
const double _doubleMainZoom = 2.0;
const double _mainZoom = 1.0;
const int _turnsPerRevolution = 4;
const Duration _cameraSwitchWarmup = Duration(seconds: 3);

/// Finger travel that takes the Film Lab sheet from resting to fully expanded
/// (and back) on any phone.
const double _sheetDragDistancePx = 460.0;

/// Finger travel used to widen the sideways side dock.
const double _dockResizeDragPx = 70.0;
const double _geometryTolerancePx = 1.0;
const double _microsPerMilli = 1000.0;
const double _medianQuantile = 0.5;
const double _p90Quantile = 0.9;

/// Whole-frame budgets (build + raster) at 60 Hz and at 120 Hz ProMotion.
const double _frameBudget60HzMs = 1000.0 / 60.0;
const double _frameBudget120HzMs = 1000.0 / 120.0;

/// Holds the current screen still under the name [name] for the host capture.
Future<void> _shot(DeviceSession s, DeviceReport r, String name) async {
  await pumpFor(s.tester, _settleDuration);
  r.info(_section, name);
  await pumpFor(s.tester, _holdDuration);
}

Future<void> _tap(DeviceSession s, Key key) async {
  await s.tester.tap(find.byKey(key).first);
  await pumpFor(s.tester, _settleDuration);
}

Future<void> _viewfinderStops(DeviceSession s, DeviceReport r) async {
  await _shot(s, r, '01_viewfinder_rest');

  await _tap(s, FilmicViewfinderKeys.toggleManualDialsButton);
  await _shot(s, r, '02_manual_controls_open');
  await _tap(s, FilmicViewfinderKeys.toggleManualDialsButton);

  await _tap(s, FilmicViewfinderKeys.toggleViewfinderToolsButton);
  await _shot(s, r, '03_camera_tools_open');
  await _tap(s, FilmicViewfinderKeys.toggleViewfinderToolsButton);

  await _tap(s, FilmicViewfinderKeys.topAspectSelectorButton);
  await _shot(s, r, '04_aspect_ratio_open');
  await _tap(s, FilmicViewfinderKeys.topAspectSelectorButton);

  s.controller.setExposureCompensation(_evOverrideStops);
  await _shot(s, r, '05_ev_override_with_reset');
  s.controller.resetEvToFilmSimDefault();

  final gestureArea = find.byKey(
    FilmicViewfinderKeys.focusExposureHudGestureArea,
  );
  await s.controller.tapFocusAndMeterAt(
    _tapFocusPoint,
    viewportSize: s.tester.getSize(gestureArea.first),
  );
  await _shot(s, r, '06_tap_focus_reticle');
  await s.controller.clearTapFocusReticle();

  await s.controller.applyCameraControlZoom(_doubleMainZoom);
  await _shot(s, r, '07_zoom_2x_main');
  await s.controller.applyCameraControlZoom(_mainZoom);
  await pumpFor(s.tester, _settleDuration);
}

Future<void> _videoStops(DeviceSession s, DeviceReport r) async {
  if (s.state.logRecordingEnabled) {
    s.controller.toggleLogRecording();
  }
  s.controller.setCaptureMode(CaptureMode.video);
  await _shot(s, r, '08_video_mode_idle');

  await s.tester.tap(find.byKey(_shutterKey).first);
  final recording = await waitUntil(
    s.tester,
    () => s.state.recordingState is RecordingActive,
    timeout: _stateTimeout,
  );
  if (recording) {
    await pumpFor(s.tester, _recordingLeadIn);
    await _shot(s, r, '09_video_recording_sdr');
    await s.tester.tap(find.byKey(_shutterKey).first);
    await waitUntil(
      s.tester,
      () => !s.state.isRecordingVideo,
      timeout: _stateTimeout,
    );
  } else {
    r.info(
      _section,
      'skipped 09_video_recording_sdr (recording did not start)',
    );
  }
  s.controller.setCaptureMode(CaptureMode.photo);
  await pumpFor(s.tester, _settleDuration);
}

Future<void> _filmLabStops(DeviceSession s, DeviceReport r) async {
  // The phone may be resting in any posture; the portrait stops need the
  // portrait layout.
  s.cameraService.simulateOrientation(CaptureOrientation.deg0);
  await pumpFor(s.tester, _settleDuration);
  s.controller
    ..selectFilmLabSection(FilmLabSection.filmStocks)
    ..selectWorkspace(WorkspaceTab.filmLab);
  await _shot(s, r, '10_film_lab_stocks');
  for (final (section, name) in <(FilmLabSection, String)>[
    (FilmLabSection.toneCurves, '11_film_lab_tone'),
    (FilmLabSection.hslColorMixer, '12_film_lab_color'),
    (FilmLabSection.grainAndOptics, '13_film_lab_grain'),
  ]) {
    s.controller.selectFilmLabSection(section);
    await _shot(s, r, name);
  }
  s.controller.selectFilmLabSection(FilmLabSection.rawSensorPreDemosaic);
  await _shot(s, r, '17_film_lab_sensor');
  await _guideSheetStop(s, r);
  s.controller.selectFilmLabSection(FilmLabSection.splitToning);
  await _shot(s, r, '16_film_lab_chemistry');
  _checkPreviewClearOfSheet(s, r, 'live resting sheet');
  await _expandedSheetStops(
    s,
    r,
    label: 'live',
    shotName: '18_film_lab_expanded',
  );
  s.controller
    ..selectFilmLabSection(FilmLabSection.filmStocks)
    ..selectWorkspace(WorkspaceTab.viewfinder);
  await pumpFor(s.tester, _settleDuration);
}

Rect? _rectOf(DeviceSession s, Finder finder) =>
    finder.evaluate().isEmpty ? null : s.tester.getRect(finder.first);

String _fmtRect(Rect rect) =>
    '${rect.left.toStringAsFixed(0)},'
    '${rect.top.toStringAsFixed(0)} '
    '${rect.width.toStringAsFixed(0)}x${rect.height.toStringAsFixed(0)}';

/// The photo or live preview must end where the Film Lab sheet begins.
void _checkPreviewClearOfSheet(DeviceSession s, DeviceReport r, String label) {
  final sheet = _rectOf(s, find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet));
  final preview = _rectOf(s, find.byType(FilmLabWorkspacePreviewStack));
  if (sheet == null || preview == null) {
    r.check(false, _uiSection, '$label: sheet and preview are on screen');
    return;
  }
  r.check(
    preview.bottom <= sheet.top + _geometryTolerancePx && preview.height > 0.0,
    _uiSection,
    '$label: preview (${_fmtRect(preview)}) ends above the sheet '
    '(${_fmtRect(sheet)})',
  );
}

/// Expanded sheet: geometry, a screenshot, an opened disclosure, and frame
/// times while the sheet moves.
Future<void> _expandedSheetStops(
  DeviceSession s,
  DeviceReport r, {
  required String label,
  required String shotName,
}) async {
  final handle = find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle);
  if (handle.evaluate().isEmpty) {
    r.check(false, _uiSection, '$label: sheet drag handle is on screen');
    return;
  }
  final restingSheet = _rectOf(
    s,
    find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
  );
  await _reportFrameTimes(
    s,
    r,
    '$label sheet expand',
    () => dragAcross(
      s.tester,
      handle,
      direction: _screenUp,
      distancePx: _sheetDragDistancePx,
    ),
  );
  await pumpFor(s.tester, _settleDuration);

  final view = s.tester.view;
  final screenHeight = view.physicalSize.height / view.devicePixelRatio;
  final safeTop = view.padding.top / view.devicePixelRatio;
  final safeBottom = view.padding.bottom / view.devicePixelRatio;
  final sheet = _rectOf(s, find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet));
  if (sheet != null && restingSheet != null) {
    final minPreviewBand = math.max(
      LayoutConstants.filmLabPortraitExpandedMinPreviewHeight,
      screenHeight * LayoutConstants.filmLabPortraitExpandedMinPreviewFraction,
    );
    r.info(
      _uiSection,
      '$label: screen height ${screenHeight.toStringAsFixed(0)} safe top '
      '${safeTop.toStringAsFixed(0)} bottom ${safeBottom.toStringAsFixed(0)}; '
      'sheet resting ${_fmtRect(restingSheet)} expanded ${_fmtRect(sheet)}',
    );
    r.check(
      sheet.height > restingSheet.height + _geometryTolerancePx,
      _uiSection,
      '$label: dragging the handle up expands the sheet '
      '(${restingSheet.height.toStringAsFixed(0)} -> '
      '${sheet.height.toStringAsFixed(0)})',
    );
    r.check(
      sheet.top >= minPreviewBand - _geometryTolerancePx,
      _uiSection,
      '$label: expanded sheet leaves a preview band of '
      '${sheet.top.toStringAsFixed(0)} (min '
      '${minPreviewBand.toStringAsFixed(0)}), '
      '${(sheet.top - safeTop).toStringAsFixed(0)} of it below the safe area',
    );
  }
  _checkPreviewClearOfSheet(s, r, '$label expanded sheet');
  await _shot(s, r, shotName);

  if (s.state.activeFilmLabSection == FilmLabSection.splitToning) {
    final filterStack = find.byKey(
      S92UiPolishKeys.chemistryFilterStackDisclosure,
    );
    if (filterStack.evaluate().isNotEmpty) {
      await s.tester.ensureVisible(filterStack.first);
      await pumpFor(s.tester, _settleDuration);
      await s.tester.tap(filterStack.first, warnIfMissed: false);
      await _shot(s, r, '19_film_lab_filter_stack_open');
      await s.tester.tap(filterStack.first, warnIfMissed: false);
      await pumpFor(s.tester, _settleDuration);
    } else {
      r.info(_uiSection, '$label: Filter Stack disclosure is not built');
    }
  }

  await _reportFrameTimes(
    s,
    r,
    '$label sheet collapse',
    () => dragAcross(
      s.tester,
      handle,
      direction: _screenDown,
      distancePx: _sheetDragDistancePx,
    ),
  );
  await pumpFor(s.tester, _settleDuration);
  final collapsed = _rectOf(
    s,
    find.byKey(FilmicFilmLabKeys.filmLabOverlaySheet),
  );
  if (collapsed != null && restingSheet != null) {
    r.check(
      (collapsed.height - restingSheet.height).abs() <= _geometryTolerancePx &&
          s.state.activeWorkspace == WorkspaceTab.filmLab,
      _uiSection,
      '$label: dragging back down returns to the resting sheet without '
      'leaving Film Lab (${collapsed.height.toStringAsFixed(0)} vs '
      '${restingSheet.height.toStringAsFixed(0)})',
    );
  }
}

/// Opens the Sensor tab's tonemap `(?)` guide sheet and closes it again.
Future<void> _guideSheetStop(DeviceSession s, DeviceReport r) async {
  final guideButton = find.byKey(S92UiPolishKeys.tonemapGuideButton);
  if (guideButton.evaluate().isEmpty) {
    r.info(_uiSection, 'tonemap guide button is not built');
    return;
  }
  await s.tester.ensureVisible(guideButton.first);
  await pumpFor(s.tester, _settleDuration);
  final size = s.tester.getSize(guideButton.first);
  r.check(
    size.width >= LayoutConstants.minTouchTargetSize &&
        size.height >= LayoutConstants.minTouchTargetSize,
    _uiSection,
    'guide (?) button touch target '
    '${size.width.toStringAsFixed(0)}x${size.height.toStringAsFixed(0)} '
    '(min ${LayoutConstants.minTouchTargetSize.toStringAsFixed(0)})',
  );
  await s.tester.tap(guideButton.first, warnIfMissed: false);
  final opened = await waitUntil(
    s.tester,
    () => find.byKey(S92UiPolishKeys.conceptGuideSheet).evaluate().isNotEmpty,
    timeout: _stateTimeout,
  );
  r.check(opened, _uiSection, 'guide (?) button opens the guide sheet');
  if (!opened) {
    return;
  }
  // Give the off-thread preview thumbnails time to render.
  await pumpFor(s.tester, _recordingLeadIn);
  await _shot(s, r, '20_film_lab_guide_sheet');
  await s.tester.binding.handlePopRoute();
  final closed = await waitUntil(
    s.tester,
    () => find.byKey(S92UiPolishKeys.conceptGuideSheet).evaluate().isEmpty,
    timeout: _stateTimeout,
  );
  r.check(closed, _uiSection, 'system back closes the guide sheet');
}

/// Logs build and raster times of the frames drawn while [action] runs.
Future<void> _reportFrameTimes(
  DeviceSession s,
  DeviceReport r,
  String label,
  Future<void> Function() action,
) async {
  final timings = <FrameTiming>[];
  void collect(List<FrameTiming> batch) => timings.addAll(batch);
  SchedulerBinding.instance.addTimingsCallback(collect);
  final startMicros = DateTime.now().microsecondsSinceEpoch;
  int endMicros;
  try {
    await action();
    endMicros = DateTime.now().microsecondsSinceEpoch;
    // Timings arrive in batches; wait for the last batch before detaching.
    await pumpFor(s.tester, _frameTimingFlush);
  } finally {
    SchedulerBinding.instance.removeTimingsCallback(collect);
  }
  final during = <FrameTiming>[
    for (final timing in timings)
      if (timing.timestampInMicroseconds(FramePhase.rasterFinishWallTime)
          case final int finished
          when finished >= startMicros && finished <= endMicros)
        timing,
  ];
  if (during.isEmpty) {
    r.info(_uiSection, '$label: no frame timings were reported');
    return;
  }
  double millis(Duration duration) => duration.inMicroseconds / _microsPerMilli;
  double quantile(List<double> sorted, double q) =>
      sorted[((sorted.length - 1) * q).round()];
  final build = <double>[for (final t in during) millis(t.buildDuration)]
    ..sort();
  final raster = <double>[for (final t in during) millis(t.rasterDuration)]
    ..sort();
  final whole = <double>[
    for (final t in during) millis(t.buildDuration) + millis(t.rasterDuration),
  ];
  final over120 = whole.where((ms) => ms > _frameBudget120HzMs).length;
  final over60 = whole.where((ms) => ms > _frameBudget60HzMs).length;
  final seconds = (endMicros - startMicros) / Duration.microsecondsPerSecond;
  r.info(
    _uiSection,
    '$label: ${during.length} frames in ${seconds.toStringAsFixed(2)}s '
    '(${(during.length / seconds).toStringAsFixed(0)} fps), build ms '
    'p50 ${quantile(build, _medianQuantile).toStringAsFixed(1)} '
    'p90 ${quantile(build, _p90Quantile).toStringAsFixed(1)} '
    'max ${build.last.toStringAsFixed(1)}, raster ms '
    'p50 ${quantile(raster, _medianQuantile).toStringAsFixed(1)} '
    'p90 ${quantile(raster, _p90Quantile).toStringAsFixed(1)} '
    'max ${raster.last.toStringAsFixed(1)}, over 8.3ms $over120, '
    'over 16.7ms $over60',
  );
}

Future<void> _photoEditStops(DeviceSession s, DeviceReport r) async {
  PhotoRollItem? photoItem;
  for (final item in s.state.unifiedRollItems) {
    if (item is PhotoRollItem && !item.photo.isDeveloping) {
      photoItem = item;
      break;
    }
  }
  if (photoItem == null) {
    r.info(_uiSection, 'skipped photo edit stops (no developed photo)');
    return;
  }
  s.controller.selectRollItem(photoItem);
  await pumpFor(s.tester, _settleDuration);
  s.controller.openSelectedPhotoInFilmLab();
  final opened = await waitUntil(
    s.tester,
    () =>
        s.state.activeWorkspace == WorkspaceTab.filmLab &&
        s.state.filmLabGradesSelectedPhoto,
    timeout: _stateTimeout,
  );
  if (!r.check(opened, _uiSection, 'photo opens in Film Lab')) {
    return;
  }
  s.controller.selectFilmLabSection(FilmLabSection.toneCurves);
  await _shot(s, r, '21_photo_edit_rest');
  _checkPreviewClearOfSheet(s, r, 'photo resting sheet');
  await _expandedSheetStops(
    s,
    r,
    label: 'photo',
    shotName: '22_photo_edit_expanded',
  );
  s.controller.finishPhotoEdit(keepChanges: false);
  await pumpFor(s.tester, _settleDuration);
  await _sidewaysStops(s, r, photoItem);
}

/// Phone held sideways: Film Lab turns into a side dock beside the photo, with
/// a resize handle on the seam and an overlay toggle in the header.
Future<void> _sidewaysStops(
  DeviceSession s,
  DeviceReport r,
  PhotoRollItem photoItem,
) async {
  s.cameraService.simulateOrientation(CaptureOrientation.deg90);
  await pumpFor(s.tester, _settleDuration);
  s.controller.selectRollItem(photoItem);
  await pumpFor(s.tester, _settleDuration);
  s.controller.openSelectedPhotoInFilmLab();
  final opened = await waitUntil(
    s.tester,
    () =>
        s.state.activeWorkspace == WorkspaceTab.filmLab &&
        s.state.filmLabGradesSelectedPhoto,
    timeout: _stateTimeout,
  );
  if (r.check(opened, _uiSection, 'sideways: photo opens in Film Lab')) {
    s.controller.selectFilmLabSection(FilmLabSection.toneCurves);
    await _shot(s, r, '23_sideways_photo_edit');
    await _sideDockStops(s, r);
    s.controller.finishPhotoEdit(keepChanges: false);
    await pumpFor(s.tester, _settleDuration);
  }
  await _sidewaysLiveStops(s, r, 'rear', '27');
  await s.controller.flipCameraLensFacing();
  final front = await waitUntil(
    s.tester,
    () => s.state.hardwareCapabilities.lensFacing == CameraLensFacing.front,
    timeout: _stateTimeout,
  );
  if (r.check(front, _uiSection, 'sideways: front camera opens')) {
    await pumpFor(s.tester, _cameraSwitchWarmup);
    await _sidewaysLiveStops(s, r, 'front', '28');
    await s.controller.flipCameraLensFacing();
    final back = await waitUntil(
      s.tester,
      () => s.state.hardwareCapabilities.lensFacing == CameraLensFacing.back,
      timeout: _stateTimeout,
    );
    r.check(back, _uiSection, 'sideways: rear camera returns');
    await pumpFor(s.tester, _cameraSwitchWarmup);
  }
  s.controller.selectFilmLabSection(FilmLabSection.filmStocks);
  s.cameraService.simulateOrientation(CaptureOrientation.deg0);
  await pumpFor(s.tester, _settleDuration);
}

/// The live camera image in sideways Film Lab must keep the on-screen
/// orientation it has in the viewfinder (the scene stays registered with the
/// real world while the controls turn). Shoots a viewfinder reference and the
/// live Film Lab for both sideways postures of the [camera] in use.
Future<void> _sidewaysLiveStops(
  DeviceSession s,
  DeviceReport r,
  String camera,
  String prefix,
) async {
  const postures = <(CaptureOrientation, String)>[
    (CaptureOrientation.deg90, 'deg90'),
    (CaptureOrientation.deg270, 'deg270'),
  ];
  for (final (orientation, label) in postures) {
    s.cameraService.simulateOrientation(orientation);
    s.controller.selectWorkspace(WorkspaceTab.viewfinder);
    await _shot(s, r, '${prefix}_sideways_${camera}_${label}_a_viewfinder');
    final viewfinderRect = _rectOf(
      s,
      find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
    );
    s.controller
      ..selectFilmLabSection(FilmLabSection.splitToning)
      ..selectWorkspace(WorkspaceTab.filmLab);
    await pumpFor(s.tester, _settleDuration);
    final stageTurns = s.state.captureOrientation.sidewaysGalleryQuarterTurns;
    final orientBoxes = s.tester
        .widgetList<RotatedBox>(
          find.byKey(FilmicViewfinderKeys.viewfinderImageOrientationBox),
        )
        .toList(growable: false);
    r.check(
      stageTurns.isOdd &&
          orientBoxes.isNotEmpty &&
          orientBoxes.every(
            (box) => (box.quarterTurns + stageTurns) % _turnsPerRevolution == 0,
          ),
      _uiSection,
      'sideways $camera $label: live image layers are turned back '
      '(stage $stageTurns, image '
      '${orientBoxes.map((box) => box.quarterTurns).join(',')})',
    );
    final labRect = _rectOf(
      s,
      find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
    );
    r.check(
      viewfinderRect != null &&
          labRect != null &&
          (viewfinderRect.width > viewfinderRect.height) ==
              (labRect.width > labRect.height),
      _uiSection,
      'sideways $camera $label: live image keeps its viewfinder shape on '
      'screen (${viewfinderRect == null ? 'none' : _fmtRect(viewfinderRect)} '
      '-> ${labRect == null ? 'none' : _fmtRect(labRect)})',
    );
    final view = s.tester.view;
    final safeTop = view.padding.top / view.devicePixelRatio;
    r.check(
      labRect != null && labRect.top >= safeTop - _geometryTolerancePx,
      _uiSection,
      'sideways $camera $label: docked live image stays clear of the '
      'Dynamic Island (top ${labRect?.top.toStringAsFixed(0)}, safe top '
      '${safeTop.toStringAsFixed(0)})',
    );
    await _shot(s, r, '${prefix}_sideways_${camera}_${label}_b_film_lab');
    if (orientation == CaptureOrientation.deg90) {
      s.controller.toggleSplitCompare();
      await _shot(s, r, '${prefix}_sideways_${camera}_${label}_c_split');
      s.controller.toggleSplitCompare();
    }
  }
  s.controller.selectWorkspace(WorkspaceTab.viewfinder);
  await pumpFor(s.tester, _settleDuration);
}

/// Side dock geometry, the overlay toggle, and drag-to-resize on the seam.
Future<void> _sideDockStops(DeviceSession s, DeviceReport r) async {
  final split = _rectOf(
    s,
    find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
  );
  final dockedPreview = _rectOf(s, find.byType(FilmLabWorkspacePreviewStack));
  if (!r.check(
    split != null && dockedPreview != null,
    _uiSection,
    'sideways: side-dock layout and preview are on screen',
  )) {
    return;
  }
  r.info(
    _uiSection,
    'sideways: stage ${_fmtRect(split!)} preview ${_fmtRect(dockedPreview!)}',
  );

  final overlayToggle = find.byKey(
    S92UiPolishKeys.filmLabSideDockOverlayToggle,
  );
  if (r.check(
    overlayToggle.evaluate().isNotEmpty,
    _uiSection,
    'sideways: overlay toggle is in the header',
  )) {
    final toggleSize = s.tester.getSize(overlayToggle.first);
    r.info(
      _uiSection,
      'sideways: overlay toggle touch target '
      '${toggleSize.width.toStringAsFixed(0)}x'
      '${toggleSize.height.toStringAsFixed(0)}',
    );
    await s.tester.tap(overlayToggle.first, warnIfMissed: false);
    await pumpFor(s.tester, _settleDuration);
    final overlayPreview = _rectOf(
      s,
      find.byType(FilmLabWorkspacePreviewStack),
    );
    r.check(
      overlayPreview != null &&
          overlayPreview.width * overlayPreview.height >
              dockedPreview.width * dockedPreview.height + _geometryTolerancePx,
      _uiSection,
      'sideways: overlay mode gives the photo the whole stage '
      '(${_fmtRect(dockedPreview)} -> '
      '${overlayPreview == null ? 'none' : _fmtRect(overlayPreview)})',
    );
    await _shot(s, r, '24_sideways_overlay');
    await s.tester.tap(overlayToggle.first, warnIfMissed: false);
    await pumpFor(s.tester, _settleDuration);
    final restored = _rectOf(s, find.byType(FilmLabWorkspacePreviewStack));
    r.check(
      restored != null &&
          (restored.width - dockedPreview.width).abs() <=
              _geometryTolerancePx &&
          (restored.height - dockedPreview.height).abs() <=
              _geometryTolerancePx,
      _uiSection,
      'sideways: toggling back docks the panel beside the photo again',
    );
  }

  final handle = find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle);
  if (!r.check(
    handle.evaluate().isNotEmpty,
    _uiSection,
    'sideways: resize handle is on the seam',
  )) {
    return;
  }
  // The seam sits between the dock and the photo; dragging it toward the
  // photo widens the dock.
  final towardPhoto = dockedPreview.center - s.tester.getCenter(handle.first);
  if (towardPhoto.distance <= _geometryTolerancePx) {
    r.info(_uiSection, 'sideways: seam is at the photo centre; resize skipped');
    return;
  }
  await _reportFrameTimes(
    s,
    r,
    'sideways dock resize',
    () => dragAcross(
      s.tester,
      handle,
      direction: towardPhoto,
      distancePx: _dockResizeDragPx,
    ),
  );
  await pumpFor(s.tester, _settleDuration);
  final widened = _rectOf(s, find.byType(FilmLabWorkspacePreviewStack));
  r.check(
    widened != null &&
        widened.width * widened.height <
            dockedPreview.width * dockedPreview.height - _geometryTolerancePx,
    _uiSection,
    'sideways: dragging the seam toward the photo widens the dock '
    '(preview ${_fmtRect(dockedPreview)} -> '
    '${widened == null ? 'none' : _fmtRect(widened)})',
  );
  await _shot(s, r, '25_sideways_dock_widened');
  await s.tester.longPress(handle.first, warnIfMissed: false);
  await pumpFor(s.tester, _settleDuration);
  final reset = _rectOf(s, find.byType(FilmLabWorkspacePreviewStack));
  r.check(
    reset != null &&
        (reset.width - dockedPreview.width).abs() <= _geometryTolerancePx &&
        (reset.height - dockedPreview.height).abs() <= _geometryTolerancePx &&
        s.state.activeWorkspace == WorkspaceTab.filmLab,
    _uiSection,
    'sideways: long-press on the seam resets the dock width',
  );
}

Future<void> _darkroomAndSettingsStops(DeviceSession s, DeviceReport r) async {
  final photosBefore = s.state.capturedRoll.length;
  unawaited(s.controller.triggerShutterCapture());
  final captured = await waitUntil(
    s.tester,
    () => s.state.capturedRoll.length > photosBefore,
    timeout: _stateTimeout,
  );
  if (captured) {
    await s.tester.runAsync(s.controller.waitForPendingCaptureFlushes);
    s.controller.selectWorkspace(WorkspaceTab.darkroom);
    await _shot(s, r, '14_darkroom_photo');
    await _photoEditStops(s, r);
  } else {
    r.info(_section, 'skipped 14_darkroom_photo (no photo was captured)');
  }
  s.controller.selectWorkspace(WorkspaceTab.diagnostics);
  await _shot(s, r, '15_settings');
  s.controller.selectWorkspace(WorkspaceTab.viewfinder);
  await pumpFor(s.tester, _settleDuration);
}

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;
  if (kProfileMode) {
    // A profile build launched with `devicectl ... --console` (for real frame
    // times) only bridges stderr to the host, so report lines go there.
    debugPrint = (String? message, {int? wrapWidth}) {
      if (message != null) {
        stderr.writeln(message);
      }
    };
  }

  testWidgets(
    'device screenshot tour: viewfinder, video, Film Lab, darkroom, settings',
    (tester) async {
      await FilmicBridgeService.ensureInitialized();
      final report = DeviceReport();
      final sandbox = DeviceSandbox.create();
      try {
        final session = await DeviceSession.mount(tester, sandbox);
        final meter = LiveFrameMeter(session.container);
        if (await runBootChecks(session, report, meter)) {
          await _viewfinderStops(session, report);
          await _videoStops(session, report);
          await _filmLabStops(session, report);
          await _darkroomAndSettingsStops(session, report);
          session.cameraService.releaseOrientation();
        }
        meter.close();
        await session.unmount();
      } finally {
        report.summarize();
        sandbox.dispose();
      }
    },
    timeout: _tourTimeout,
  );
}
