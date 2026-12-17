// On-device checks of three viewfinder behaviours on the real camera: the
// single EV readout (transient drag-only pill, inline reset in the top
// readout), Film Lab sheet scrolling (section scroll, stable stock grid, tone
// dials that do not hijack a vertical scroll, no controls rebuild per live
// frame), and the Film Lab sheet drag handle (tap, short drag, long drag).
//
// Film Lab is only ever opened on the live camera look, never on a captured
// photo, so nothing here edits the roll. Every section restores the workspace,
// EV, dials strip, film stock and simulated orientation it found.

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/dials/vernier_track_painter.dart'
    show isDialScrubbingNotifier;
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart'
    show FilmLabLivePreviewConsumer, FilmLabWorkspace;
import 'package:flutter/foundation.dart' show kDebugMode;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'device_harness.dart';

const Duration _settle = Duration(milliseconds: 500);
const Duration _workspaceSettle = Duration(milliseconds: 900);
const Duration _stockSettle = Duration(milliseconds: 300);
const Duration _stateTimeout = Duration(seconds: 5);

/// Idle time in Film Lab over which widget rebuilds are counted.
const Duration _rebuildWindow = Duration(seconds: 2);

/// Finger rest at the end of a drag, before sampling and lifting: longer than
/// the velocity tracker's "pointer stopped" window, so a release never flings.
const Duration _fingerRest = Duration(milliseconds: 150);

/// Clearance past a recognizer's slop.
const double _slopMarginPx = 2.0;

/// Number of moves a drag's travel is split into.
const int _dragSteps = 8;

/// Third-stop steps of upright travel past the zero detent of the EV swipe.
const double _evDragStepsPastDetent = 1.5;

/// Upright travel of the EV swipe: enough to lock the vertical axis and to
/// leave `0 EV` whatever part of the pan slop the recognizer reports.
const double _evDragTravelPx = LayoutConstants.focusReticleEvThirdStopStep *
    (LayoutConstants.focusReticleEvZeroDetentStepMultiplier +
        _evDragStepsPastDetent);

/// Manual EV applied directly when the swipe did not leave the stock default.
const double _fallbackManualEvDelta = 1.0;
const double _evTolerance = 0.01;

/// Finger travel of a scroll drag and the smallest offset change that counts.
const double _scrollDragPx = 96.0;
const double _minScrollPx = 1.0;

/// Largest layout movement (logical pixels) still counted as "did not move".
const double _maxLayoutShiftPx = 0.5;

/// Handle drags as fractions of the sheet's dismiss distance.
const double _shortHandleDragRatio = 0.5;
const double _longHandleDragRatio = 2.0;
const double _shortHandleDragPx =
    LayoutConstants.deckPanelDismissDistance * _shortHandleDragRatio;
const double _longHandleDragPx =
    LayoutConstants.deckPanelDismissDistance * _longHandleDragRatio;

const Offset _screenUp = Offset(0.0, -1.0);
const Offset _screenDown = Offset(0.0, 1.0);

int _count(Finder finder) => finder.evaluate().length;

bool _present(Finder finder) => finder.evaluate().isNotEmpty;

String _px(double value) => value.toStringAsFixed(1);

String _evLabel(DeviceSession s) =>
    AppConstants.formatSignedEv(s.state.activeRecipe.exposureCompensation);

double _touchSlop(WidgetTester tester, Finder target) => computeHitSlop(
      PointerDeviceKind.touch,
      MediaQuery.maybeGestureSettingsOf(tester.element(target)),
    );

/// One-finger straight drag from [start] along the unit vector [direction].
///
/// The first move crosses [acceptSlopPx] before any frame is pumped, so a slow
/// frame never lets a tap or long-press win; a drag recognizer with
/// `DragStartBehavior.start` (scroll views, the sheet handle) accepts on that
/// move and swallows it, so it then reports exactly [travelPx]. The finger
/// rests before [whileHeld] runs with it still down, then lifts.
Future<void> _dragFrom(
  WidgetTester tester,
  Offset start, {
  required Offset direction,
  required double acceptSlopPx,
  required double travelPx,
  void Function()? whileHeld,
}) async {
  final gesture = await tester.startGesture(start);
  var position = start + direction * (acceptSlopPx + _slopMarginPx);
  await gesture.moveTo(position);
  await tester.pump(gestureStep);
  final stepDelta = direction * (travelPx / _dragSteps);
  for (var i = 0; i < _dragSteps; i++) {
    position += stepDelta;
    await gesture.moveTo(position);
    await tester.pump(gestureStep);
  }
  await pumpFor(tester, _fingerRest);
  whileHeld?.call();
  await gesture.up();
  await tester.pump(gestureStep);
}

/// Scroll position of [section]'s Film Lab scroll view, when it is mounted.
ScrollPosition? _sectionScrollPosition(
  WidgetTester tester,
  FilmLabSection section,
) {
  final scrollable = find.descendant(
    of: find.byKey(FilmicFilmLabKeys.filmLabSectionScroll(section.code)),
    matching: find.byType(Scrollable),
  );
  if (!_present(scrollable)) {
    return null;
  }
  return tester.state<ScrollableState>(scrollable.first).position;
}

/// Opens Film Lab on the live camera look; `false` when it did not open or
/// would grade a captured photo.
Future<bool> _openFilmLab(DeviceSession s) async {
  s.controller.selectWorkspace(WorkspaceTab.filmLab);
  final opened = await waitUntil(
    s.tester,
    () =>
        s.state.activeWorkspace == WorkspaceTab.filmLab &&
        _present(find.byType(FilmLabWorkspace)),
    timeout: _stateTimeout,
  );
  await pumpFor(s.tester, _workspaceSettle);
  return opened && !s.state.filmLabGradesSelectedPhoto;
}

/// Returns to the viewfinder, discarding (never committing) a photo edit
/// should one have been opened.
void _returnToViewfinder(DeviceSession s) {
  if (s.state.filmLabGradesSelectedPhoto) {
    s.controller.finishPhotoEdit(
      keepChanges: false,
      returnTo: WorkspaceTab.viewfinder,
    );
  }
  if (s.state.activeWorkspace != WorkspaceTab.viewfinder) {
    s.controller.selectWorkspace(WorkspaceTab.viewfinder);
  }
}

/// Single EV readout: no resting pill, a pill only while swiping, the EV value
/// once in the top readout with an inline reset, hidden while the dials are open.
Future<void> runSingleEvReadoutChecks(DeviceSession s, DeviceReport r) async {
  const section = 'ev-readout';
  final entryEv = s.state.activeRecipe.exposureCompensation;
  s.cameraService.simulateOrientation(CaptureOrientation.deg0);
  try {
    await _checkSingleEvReadout(s, r, section);
  } finally {
    s.controller.setShowManualDials(false);
    s.controller.setExposureCompensation(entryEv);
    s.cameraService.releaseOrientation();
    await pumpFor(s.tester, _settle);
  }
}

Future<void> _checkSingleEvReadout(
  DeviceSession s,
  DeviceReport r,
  String section,
) async {
  final tester = s.tester;
  final pill = find.byKey(FilmicViewfinderKeys.viewfinderEvBiasLabel);
  final reset = find.byKey(FilmicViewfinderKeys.resetExposureBiasBadgeButton);
  final readout = find.byKey(FilmicViewfinderKeys.topExposureReadoutText);
  final dialsToggle = find.byKey(FilmicViewfinderKeys.toggleManualDialsButton);
  final area = find.byKey(FilmicViewfinderKeys.focusExposureHudGestureArea);
  String readoutText() =>
      _count(readout) == 1 ? tester.widget<Text>(readout).data ?? '' : '';

  _returnToViewfinder(s);
  s.controller.setShowManualDials(false);
  s.controller.resetEvToFilmSimDefault();
  await pumpFor(tester, _settle);
  r.check(
    !s.state.hasManualEvOverride && !_present(pill) && !_present(reset),
    section,
    'at the stock default (${_evLabel(s)}) there is no floating EV pill and '
    'no reset button (pills=${_count(pill)}, reset=${_count(reset)})',
  );

  if (_count(area) != 1) {
    r.check(false, section, 'viewfinder gesture area is on screen');
    return;
  }
  final gestureSettings = MediaQuery.maybeGestureSettingsOf(
    tester.element(area),
  );
  final hitSlop = computeHitSlop(PointerDeviceKind.touch, gestureSettings);
  final panSlop = computePanSlop(PointerDeviceKind.touch, gestureSettings);
  var pillsWhileHeld = 0;
  await _dragFrom(
    tester,
    tester.getCenter(area),
    direction: screenDirectionForWorldUp(CaptureOrientation.deg0),
    acceptSlopPx: hitSlop,
    travelPx: (panSlop - hitSlop) + _evDragTravelPx,
    whileHeld: () => pillsWhileHeld = _count(pill),
  );
  r.check(
    pillsWhileHeld == 1,
    section,
    'a vertical drag shows one floating EV pill while the finger is down '
    '(pills=$pillsWhileHeld)',
  );
  await pumpFor(tester, _settle);
  r.check(
    !_present(pill),
    section,
    'the floating EV pill is gone after release (pills=${_count(pill)})',
  );
  final dragOverrode = await waitUntil(
    tester,
    () => s.state.hasManualEvOverride,
    timeout: _stateTimeout,
  );
  if (!r.check(
    dragOverrode,
    section,
    'the swipe moved EV off the stock default (now ${_evLabel(s)})',
  )) {
    s.controller.setExposureCompensation(
      s.state.activeRecipe.exposureCompensation + _fallbackManualEvDelta,
    );
    await pumpFor(tester, _settle);
  }

  final evLabel = _evLabel(s);
  final manualReadout = readoutText();
  final inReadout = evLabel.allMatches(manualReadout).length;
  final onScreen = _count(find.textContaining(evLabel, findRichText: true));
  r.check(
    inReadout == 1 && onScreen == 1 && !_present(pill),
    section,
    'after a manual EV change the top readout "$manualReadout" is the only '
    'text on screen showing $evLabel (in readout=$inReadout, on '
    'screen=$onScreen, pills=${_count(pill)})',
  );
  r.check(
    _count(reset) == 1,
    section,
    'the inline EV reset button appears (found ${_count(reset)})',
  );

  if (_count(dialsToggle) == 1) {
    await tester.tap(dialsToggle);
  }
  final opened = await waitUntil(
    tester,
    () => s.state.showManualDials,
    timeout: _stateTimeout,
  );
  await pumpFor(tester, _settle);
  final openReadout = readoutText();
  r.check(
    opened &&
        !_present(reset) &&
        !_present(pill) &&
        !openReadout.contains(evLabel),
    section,
    'with the manual dials strip open the reset button is hidden and the top '
    'readout "$openReadout" drops the EV (opened=$opened, '
    'reset=${_count(reset)}, pills=${_count(pill)})',
  );
  if (s.state.showManualDials && _count(dialsToggle) == 1) {
    await tester.tap(dialsToggle);
  }
  final closed = await waitUntil(
    tester,
    () => !s.state.showManualDials,
    timeout: _stateTimeout,
  );
  if (!closed) {
    s.controller.setShowManualDials(false);
  }
  await pumpFor(tester, _settle);
  r.check(
    closed && _count(reset) == 1,
    section,
    'closing the dials strip brings the inline reset button back '
    '(closed by tap=$closed, reset=${_count(reset)})',
  );

  if (_count(reset) == 1) {
    await tester.tap(reset);
  }
  final resetDone = await waitUntil(
    tester,
    () => !s.state.hasManualEvOverride,
    timeout: _stateTimeout,
  );
  await pumpFor(tester, _settle);
  r.check(
    resetDone && !_present(reset) && !_present(pill),
    section,
    'tapping the inline reset returns EV to the stock default '
    '(${_evLabel(s)}) and hides the button (reset=${_count(reset)}, '
    'pills=${_count(pill)})',
  );
}

/// Film Lab sheet on the live camera: no controls rebuild per live frame, a
/// stock grid that does not jump, a section scroll that scrolls, and tone
/// dials that let a vertical drag scroll.
Future<void> runFilmLabSheetScrollChecks(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
) async {
  const section = 'film-lab-scroll';
  final entryStock = s.state.activeStockId;
  final entryEv = s.state.activeRecipe.exposureCompensation;
  final entrySection = s.state.activeFilmLabSection;
  s.cameraService.simulateOrientation(CaptureOrientation.deg0);
  try {
    _returnToViewfinder(s);
    await pumpFor(s.tester, _settle);
    if (!r.check(
      await _openFilmLab(s),
      section,
      'Film Lab opens on the live camera look',
    )) {
      return;
    }
    await _checkLiveFramesKeepControlsStill(s, r, meter, section);
    await _checkStockSelectionKeepsGridStill(s, r, section, entryStock);
    await _checkSectionScrolls(s, r, section);
    await _checkToneDialVerticalDragScrolls(s, r, section);
  } finally {
    for (final scrolled in <FilmLabSection>[
      FilmLabSection.filmStocks,
      FilmLabSection.toneCurves,
    ]) {
      if (s.state.activeWorkspace == WorkspaceTab.filmLab) {
        s.controller.selectFilmLabSection(scrolled);
        await s.tester.pump(pumpStep);
        _sectionScrollPosition(s.tester, scrolled)?.jumpTo(0.0);
      }
    }
    s.controller.selectFilmLabSection(entrySection);
    _returnToViewfinder(s);
    s.controller.selectFilmStock(entryStock);
    s.controller.setExposureCompensation(entryEv);
    s.cameraService.releaseOrientation();
    await pumpFor(s.tester, _workspaceSettle);
  }
}

/// Counts rebuilds while live frames arrive. The controls sheet may only
/// rebuild when the recipe itself changed (auto-exposure telemetry writes the
/// metered shutter/ISO into it), never once per frame.
Future<void> _checkLiveFramesKeepControlsStill(
  DeviceSession s,
  DeviceReport r,
  LiveFrameMeter meter,
  String section,
) async {
  if (!kDebugMode) {
    r.info(
      section,
      'skipped the FilmLabWorkspace rebuild count: debugOnRebuildDirtyWidget '
      'only fires in debug builds',
    );
    return;
  }
  var workspaceRebuilds = 0;
  var previewRebuilds = 0;
  var recipeChanges = 0;
  final recipeSubscription = s.container.listen<FilmRecipe>(
    filmicStudioControllerProvider.select((state) => state.activeRecipe),
    (previous, next) => recipeChanges += 1,
  );
  final previousHook = debugOnRebuildDirtyWidget;
  debugOnRebuildDirtyWidget = (element, builtOnce) {
    previousHook?.call(element, builtOnce);
    final widget = element.widget;
    if (widget is FilmLabWorkspace) {
      workspaceRebuilds += 1;
    } else if (widget is FilmLabLivePreviewConsumer) {
      previewRebuilds += 1;
    }
  };
  try {
    meter.reset();
    await pumpFor(s.tester, _rebuildWindow);
  } finally {
    debugOnRebuildDirtyWidget = previousHook;
    recipeSubscription.close();
  }
  final frames = meter.frames;
  r.check(
    frames > 0 && previewRebuilds > 0 && workspaceRebuilds <= recipeChanges,
    section,
    'live frames rebuild the preview, not the Film Lab controls '
    '(frames=$frames, preview rebuilds=$previewRebuilds, FilmLabWorkspace '
    'rebuilds=$workspaceRebuilds, recipe changes=$recipeChanges)',
  );
}

/// Selecting each stock must leave the first stock card where it was.
Future<void> _checkStockSelectionKeepsGridStill(
  DeviceSession s,
  DeviceReport r,
  String section,
  FilmStockId entryStock,
) async {
  final tester = s.tester;
  s.controller.selectFilmLabSection(FilmLabSection.filmStocks);
  await pumpFor(tester, _settle);
  final catalog = s.state.filmStockCatalog;
  if (s.state.filmRollSession.isStockLocked || catalog.length < 2) {
    r.info(
      section,
      'skipped the stock-selection layout check: the loaded roll locks the '
      'stock (locked=${s.state.filmRollSession.isStockLocked}, '
      'stocks=${catalog.length})',
    );
    return;
  }
  final firstSlug = catalog.first.slug;
  final firstCard = find.byKey(FilmicFilmLabKeys.filmStockCard(firstSlug));
  if (_count(firstCard) != 1) {
    r.check(false, section, 'first stock card ($firstSlug) is in the sheet');
    return;
  }
  final baselineY = tester.getTopLeft(firstCard).dy;
  var selected = 0;
  var maxShiftPx = 0.0;
  var worstStock = firstSlug;
  for (final preset in catalog) {
    s.controller.selectFilmStock(preset.id);
    await pumpFor(tester, _stockSettle);
    if (s.state.activeStockId != preset.id) {
      continue;
    }
    selected += 1;
    final shiftPx = _count(firstCard) == 1
        ? (tester.getTopLeft(firstCard).dy - baselineY).abs()
        : double.infinity;
    if (shiftPx > maxShiftPx) {
      maxShiftPx = shiftPx;
      worstStock = preset.slug;
    }
  }
  s.controller.selectFilmStock(entryStock);
  await pumpFor(tester, _stockSettle);
  r.check(
    selected >= 2 && maxShiftPx <= _maxLayoutShiftPx,
    section,
    'selecting $selected of ${catalog.length} stocks never moves the first '
    'stock card vertically (max shift ${_px(maxShiftPx)}px at $worstStock)',
  );
}

/// A vertical drag on the Stocks section scrolls its scroll view.
Future<void> _checkSectionScrolls(
  DeviceSession s,
  DeviceReport r,
  String section,
) async {
  final tester = s.tester;
  s.controller.selectFilmLabSection(FilmLabSection.filmStocks);
  await pumpFor(tester, _settle);
  final scroll = find.byKey(
    FilmicFilmLabKeys.filmLabSectionScroll(FilmLabSection.filmStocks.code),
  );
  final position = _sectionScrollPosition(tester, FilmLabSection.filmStocks);
  if (position == null || _count(scroll) != 1) {
    r.check(false, section, 'the Stocks section scroll view is in the sheet');
    return;
  }
  position.jumpTo(0.0);
  await tester.pump(pumpStep);
  final before = position.pixels;
  var held = before;
  await _dragFrom(
    tester,
    tester.getCenter(scroll),
    direction: _screenUp,
    acceptSlopPx: _touchSlop(tester, scroll),
    travelPx: _scrollDragPx,
    whileHeld: () => held = position.pixels,
  );
  await pumpFor(tester, _settle);
  r.check(
    held - before >= _minScrollPx,
    section,
    'dragging the Stocks section scrolls it (offset ${_px(before)} -> '
    '${_px(held)} held -> ${_px(position.pixels)} settled, scrollable '
    'extent ${_px(position.maxScrollExtent)}px)',
  );
  position.jumpTo(0.0);
  await tester.pump(pumpStep);
}

/// A vertical drag that starts on the Tone exposure dial scrolls the section
/// and neither scrubs the dial nor changes the exposure.
Future<void> _checkToneDialVerticalDragScrolls(
  DeviceSession s,
  DeviceReport r,
  String section,
) async {
  final tester = s.tester;
  s.controller.selectFilmLabSection(FilmLabSection.toneCurves);
  await pumpFor(tester, _settle);
  final dial = find.byKey(FilmicFilmLabKeys.toneDialExposure);
  final position = _sectionScrollPosition(tester, FilmLabSection.toneCurves);
  if (position == null || _count(dial) != 1) {
    r.check(false, section, 'the Tone exposure dial is in the sheet');
    return;
  }
  position.jumpTo(0.0);
  await tester.pump(pumpStep);
  final evBefore = s.state.activeRecipe.exposureCompensation;
  final before = position.pixels;
  var held = before;
  var scrubStarts = 0;
  void recordScrub() {
    if (isDialScrubbingNotifier.value) {
      scrubStarts += 1;
    }
  }

  isDialScrubbingNotifier.addListener(recordScrub);
  try {
    await _dragFrom(
      tester,
      tester.getCenter(dial),
      direction: _screenUp,
      acceptSlopPx: _touchSlop(tester, dial),
      travelPx: _scrollDragPx,
      whileHeld: () => held = position.pixels,
    );
    await pumpFor(tester, _settle);
  } finally {
    isDialScrubbingNotifier.removeListener(recordScrub);
  }
  final evAfter = s.state.activeRecipe.exposureCompensation;
  r.check(
    held - before >= _minScrollPx &&
        scrubStarts == 0 &&
        (evAfter - evBefore).abs() < _evTolerance,
    section,
    'a vertical drag starting on the Tone exposure dial scrolls instead of '
    'changing exposure (offset ${_px(before)} -> ${_px(held)} held, '
    'scrollable extent ${_px(position.maxScrollExtent)}px, dial scrubs='
    '$scrubStarts, EV ${AppConstants.formatSignedEv(evBefore)} -> '
    '${AppConstants.formatSignedEv(evAfter)})',
  );
  position.jumpTo(0.0);
  await tester.pump(pumpStep);
}

/// Film Lab sheet drag handle: a tap closes, a short drag snaps back, a long
/// downward drag closes.
Future<void> runFilmLabDragHandleChecks(DeviceSession s, DeviceReport r) async {
  const section = 'film-lab-handle';
  s.cameraService.simulateOrientation(CaptureOrientation.deg0);
  try {
    _returnToViewfinder(s);
    await pumpFor(s.tester, _settle);
    await _checkFilmLabDragHandle(s, r, section);
  } finally {
    _returnToViewfinder(s);
    s.cameraService.releaseOrientation();
    await pumpFor(s.tester, _workspaceSettle);
  }
}

Future<void> _checkFilmLabDragHandle(
  DeviceSession s,
  DeviceReport r,
  String section,
) async {
  final tester = s.tester;
  final handle = find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle);
  Future<bool> backOnViewfinder() => waitUntil(
        tester,
        () => s.state.activeWorkspace == WorkspaceTab.viewfinder,
        timeout: _stateTimeout,
      );

  if (!await _openFilmLab(s) || _count(handle) != 1) {
    r.check(
      false,
      section,
      'Film Lab opens on the live camera look with its drag handle '
      '(workspace=${s.state.activeWorkspace.name}, handles=${_count(handle)})',
    );
    return;
  }
  await tester.tap(handle);
  r.check(
    await backOnViewfinder(),
    section,
    'tapping the drag handle closes Film Lab back to the viewfinder '
    '(workspace=${s.state.activeWorkspace.name})',
  );

  if (!await _openFilmLab(s) || _count(handle) != 1) {
    r.check(false, section, 'Film Lab reopens for the handle drags');
    return;
  }
  final restingTop = tester.getRect(handle).top;
  var heldTop = restingTop;
  await _dragFrom(
    tester,
    tester.getCenter(handle),
    direction: _screenDown,
    acceptSlopPx: _touchSlop(tester, handle),
    travelPx: _shortHandleDragPx,
    whileHeld: () => heldTop = tester.getRect(handle).top,
  );
  await pumpFor(tester, _settle);
  final stayedOpen =
      s.state.activeWorkspace == WorkspaceTab.filmLab && _count(handle) == 1;
  final settledTop = stayedOpen ? tester.getRect(handle).top : double.nan;
  final followedPx = heldTop - restingTop;
  r.check(
    stayedOpen &&
        followedPx >= _minScrollPx &&
        followedPx < LayoutConstants.deckPanelDismissDistance &&
        (settledTop - restingTop).abs() <= _maxLayoutShiftPx,
    section,
    'a short drag (${_px(_shortHandleDragPx)}px) moves the sheet '
    '${_px(followedPx)}px, then it snaps back and stays open '
    '(workspace=${s.state.activeWorkspace.name}, handle top '
    '${_px(restingTop)} -> ${_px(heldTop)} held -> ${_px(settledTop)})',
  );

  if (!stayedOpen && (!await _openFilmLab(s) || _count(handle) != 1)) {
    r.check(false, section, 'Film Lab reopens for the long handle drag');
    return;
  }
  await _dragFrom(
    tester,
    tester.getCenter(handle),
    direction: _screenDown,
    acceptSlopPx: _touchSlop(tester, handle),
    travelPx: _longHandleDragPx,
  );
  r.check(
    await backOnViewfinder(),
    section,
    'a long downward drag (${_px(_longHandleDragPx)}px) closes Film Lab back '
    'to the viewfinder (workspace=${s.state.activeWorkspace.name})',
  );
}
