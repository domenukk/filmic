import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../core/constants/layout_constants.dart';
import '../../core/models/camera_enums.dart';
import '../../core/models/camera_state.dart';
import '../../state/filmic_controller.dart';
import '../darkroom/selective_paste_look_dialog.dart';
import '../film_lab/film_lab_canvas_tool_overlay.dart';
import 'filmic_shortcuts_overlay.dart';
import 'speed_key_scrub_controller.dart';
import 'speed_key_target.dart';

const double _keyboardZoomWheelStepDy = 120.0;

/// Builds the complete `CallbackShortcuts` map for [FilmicStudioShell].
///
/// In Speed Key workspaces (`FilmLab` and `Viewfinder`), the 12 bare Speed Keys
/// (`1–4`, `Q W E R`, `A S D F`) are omitted here so [SpeedKeyScrubController]
/// owns both Hold-Scrub and unscrubbed Tap-Release without `KeyDown` conflicts,
/// while `Ctrl`/`Meta`/`Shift` chords and `Numpad 1–5` stay immediately active.
Map<ShortcutActivator, VoidCallback> buildFilmicShellShortcutBindings({
  required BuildContext context,
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required WorkspaceTab activeWorkspace,
  required bool Function() isTextInputActive,
  required void Function(WorkspaceTab target) onNavigateWorkspace,
  required bool canControlAnyFocus,
  required bool canUseHorizonLevel,
  required bool canUseRawCaptureModes,
  required bool canToggleBayerRawBench,
  VoidCallback? onBeforeOpenModal,
}) {
  VoidCallback guarded(VoidCallback action) {
    return () {
      if (isTextInputActive()) {
        return;
      }
      action();
    };
  }

  final isSpeedKeyWorkspace = SpeedKeyScrubController.isSpeedKeyWorkspace(
    activeWorkspace,
  );
  final isRecipeWorkspace =
      activeWorkspace == WorkspaceTab.viewfinder ||
      activeWorkspace == WorkspaceTab.filmLab;
  final isVisualWorkspace = activeWorkspace != WorkspaceTab.diagnostics;
  final isLookTransferWorkspace =
      activeWorkspace == WorkspaceTab.darkroom ||
      activeWorkspace == WorkspaceTab.filmLab;

  return <ShortcutActivator, VoidCallback>{
    ..._buildWorkspaceNavigationShortcuts(
      context: context,
      controller: controller,
      readStudioState: readStudioState,
      onNavigateWorkspace: onNavigateWorkspace,
      guarded: guarded,
      isSpeedKeyWorkspace: isSpeedKeyWorkspace,
      onBeforeOpenModal: onBeforeOpenModal,
    ),
    if (activeWorkspace == WorkspaceTab.viewfinder)
      ..._buildCaptureAndDriveShortcuts(
        controller: controller,
        canUseRawCaptureModes: canUseRawCaptureModes,
        isSpeedKeyWorkspace: isSpeedKeyWorkspace,
        guarded: guarded,
      ),
    if (isVisualWorkspace)
      ..._buildVisualWorkspaceShortcuts(
        controller: controller,
        guarded: guarded,
      ),
    if (isLookTransferWorkspace)
      ..._buildLookTransferShortcuts(
        context: context,
        controller: controller,
        readStudioState: readStudioState,
        guarded: guarded,
        onBeforeOpenModal: onBeforeOpenModal,
      ),
    if (isRecipeWorkspace)
      ..._buildRecipeEditShortcuts(controller: controller, guarded: guarded),
    if (activeWorkspace == WorkspaceTab.viewfinder)
      ..._buildViewfinderExclusiveShortcuts(
        controller: controller,
        readStudioState: readStudioState,
        canUseHorizonLevel: canUseHorizonLevel,
        guarded: guarded,
      ),
    if (activeWorkspace == WorkspaceTab.filmLab)
      ..._buildFilmLabExclusiveShortcuts(
        controller: controller,
        readStudioState: readStudioState,
        guarded: guarded,
      ),
    if (activeWorkspace == WorkspaceTab.darkroom)
      ..._buildDarkroomExclusiveShortcuts(
        controller: controller,
        readStudioState: readStudioState,
        guarded: guarded,
      ),
  };
}

Map<ShortcutActivator, VoidCallback> _ctrlAndMetaShortcut(
  LogicalKeyboardKey key,
  VoidCallback action,
  VoidCallback Function(VoidCallback) guarded, {
  bool shift = false,
  bool alt = false,
}) {
  final wrapped = guarded(action);
  return <ShortcutActivator, VoidCallback>{
    SingleActivator(key, control: true, shift: shift, alt: alt): wrapped,
    SingleActivator(key, meta: true, shift: shift, alt: alt): wrapped,
  };
}

Map<ShortcutActivator, VoidCallback> _buildWorkspaceNavigationShortcuts({
  required BuildContext context,
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required void Function(WorkspaceTab target) onNavigateWorkspace,
  required VoidCallback Function(VoidCallback) guarded,
  required bool isSpeedKeyWorkspace,
  VoidCallback? onBeforeOpenModal,
}) {
  final openShortcutsModal = guarded(() {
    onBeforeOpenModal?.call();
    unawaited(showFilmicShortcutsOverlay(context));
  });
  return <ShortcutActivator, VoidCallback>{
    const SingleActivator(LogicalKeyboardKey.keyC): guarded(
      () => onNavigateWorkspace(WorkspaceTab.viewfinder),
    ),
    const SingleActivator(LogicalKeyboardKey.keyV): guarded(
      () => onNavigateWorkspace(WorkspaceTab.viewfinder),
    ),
    const SingleActivator(LogicalKeyboardKey.keyL): guarded(
      () => controller.selectWorkspace(WorkspaceTab.filmLab),
    ),
    if (!isSpeedKeyWorkspace)
      const SingleActivator(LogicalKeyboardKey.keyD): guarded(
        () => onNavigateWorkspace(WorkspaceTab.darkroom),
      ),
    if (!isSpeedKeyWorkspace)
      const SingleActivator(LogicalKeyboardKey.keyS): guarded(
        () => onNavigateWorkspace(WorkspaceTab.diagnostics),
      ),
    const SingleActivator(LogicalKeyboardKey.escape): guarded(() {
      if (Navigator.of(context).canPop()) {
        unawaited(Navigator.maybePop(context));
        return;
      }
      if (filmLabCanvasToolNotifier.value.isActive) {
        clearFilmLabCanvasTool();
        return;
      }
      if (readStudioState().activeWorkspace == WorkspaceTab.viewfinder) {
        viewfinderDismissPanelSignal.value += 1;
        return;
      }
      unawaited(Navigator.maybePop(context));
    }),
    const SingleActivator(LogicalKeyboardKey.f1, includeRepeats: false):
        openShortcutsModal,
    const SingleActivator(
      LogicalKeyboardKey.slash,
      shift: true,
      includeRepeats: false,
    ): openShortcutsModal,
    const SingleActivator(LogicalKeyboardKey.question, includeRepeats: false):
        openShortcutsModal,
    const SingleActivator(
      LogicalKeyboardKey.question,
      shift: true,
      includeRepeats: false,
    ): openShortcutsModal,
  };
}

Map<ShortcutActivator, VoidCallback> _buildCaptureAndDriveShortcuts({
  required FilmicStudioController controller,
  required bool canUseRawCaptureModes,
  required bool isSpeedKeyWorkspace,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  final shutterAction = guarded(controller.triggerShutterCapture);
  final driveShortcuts =
      <(LogicalKeyboardKey, LogicalKeyboardKey, CaptureMode)>[
        if (canUseRawCaptureModes)
          (
            LogicalKeyboardKey.digit1,
            LogicalKeyboardKey.numpad1,
            CaptureMode.singleRawDng,
          ),
        (
          LogicalKeyboardKey.digit2,
          LogicalKeyboardKey.numpad2,
          CaptureMode.singleFilmJpeg,
        ),
        if (canUseRawCaptureModes)
          (
            LogicalKeyboardKey.digit3,
            LogicalKeyboardKey.numpad3,
            CaptureMode.burstStack4x,
          ),
        if (canUseRawCaptureModes)
          (
            LogicalKeyboardKey.digit4,
            LogicalKeyboardKey.numpad4,
            CaptureMode.bracketHdr3x,
          ),
        (
          LogicalKeyboardKey.digit5,
          LogicalKeyboardKey.numpad5,
          CaptureMode.multiExposure2x,
        ),
      ];
  return <ShortcutActivator, VoidCallback>{
    const SingleActivator(LogicalKeyboardKey.space): shutterAction,
    for (final (digitKey, numpadKey, mode)
        in driveShortcuts) ...<ShortcutActivator, VoidCallback>{
      if (!isSpeedKeyWorkspace ||
          SpeedKeyTarget.fromLogicalKey(digitKey) == null)
        SingleActivator(digitKey): guarded(
          () => controller.selectCaptureMode(mode),
        ),
      SingleActivator(numpadKey): guarded(
        () => controller.selectCaptureMode(mode),
      ),
    },
  };
}

Map<ShortcutActivator, VoidCallback> _buildVisualWorkspaceShortcuts({
  required FilmicStudioController controller,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  return <ShortcutActivator, VoidCallback>{
    const SingleActivator(LogicalKeyboardKey.keyB): guarded(
      controller.toggleSplitCompare,
    ),
    const SingleActivator(LogicalKeyboardKey.keyB, shift: true): guarded(
      controller.toggleSplitCompareBaseline,
    ),
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyE,
      () => unawaited(controller.exportSelectedCaptureBundle()),
      guarded,
    ),
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyZ,
      controller.undoInActiveWorkspace,
      guarded,
    ),
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyZ,
      controller.redoEdit,
      guarded,
      shift: true,
    ),
    const SingleActivator(LogicalKeyboardKey.keyY, control: true): guarded(
      controller.redoEdit,
    ),
  };
}

Map<ShortcutActivator, VoidCallback> _buildLookTransferShortcuts({
  required BuildContext context,
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required VoidCallback Function(VoidCallback) guarded,
  VoidCallback? onBeforeOpenModal,
}) {
  void openSelectivePaste() {
    final copied = readStudioState().copiedDarkroomLook;
    if (copied == null) {
      return;
    }
    onBeforeOpenModal?.call();
    unawaited(() async {
      final categories = await showSelectivePasteLookDialog(
        context,
        sourceLabel: copied.label,
        hasSpotHeals: copied.recipe.spotHeals.isNotEmpty,
        hasLocalMasks: copied.recipe.localLayers.isNotEmpty,
      );
      if (categories != null && categories.isNotEmpty) {
        await controller.pasteLookToSelectedCapture(categories: categories);
      }
    }());
  }

  return <ShortcutActivator, VoidCallback>{
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyC,
      controller.copySelectedCaptureLook,
      guarded,
      shift: true,
    ),
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyV,
      () => unawaited(controller.pasteLookToSelectedCapture()),
      guarded,
      shift: true,
    ),
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyV,
      openSelectivePaste,
      guarded,
      alt: true,
    ),
  };
}

Map<ShortcutActivator, VoidCallback> _buildRecipeEditShortcuts({
  required FilmicStudioController controller,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  return <ShortcutActivator, VoidCallback>{
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyR,
      controller.resetRecipeToActiveStockDefault,
      guarded,
    ),
    ..._ctrlAndMetaShortcut(
      LogicalKeyboardKey.keyS,
      controller.saveActiveRecipeAsFilmicFile,
      guarded,
    ),
    const SingleActivator(LogicalKeyboardKey.keyX): guarded(
      controller.cycleAnamorphicDesqueeze,
    ),
    const SingleActivator(LogicalKeyboardKey.keyT): guarded(
      controller.cycleChemicalToner,
    ),
    const SingleActivator(LogicalKeyboardKey.bracketLeft): guarded(
      controller.selectPreviousFilmStock,
    ),
    const SingleActivator(LogicalKeyboardKey.bracketRight): guarded(
      controller.selectNextFilmStock,
    ),
    const SingleActivator(LogicalKeyboardKey.keyZ): guarded(
      controller.toggleZebraStripes,
    ),
    const SingleActivator(LogicalKeyboardKey.keyI): guarded(
      controller.cycleInfraredMode,
    ),
  };
}

Map<ShortcutActivator, VoidCallback> _buildDialResetShortcuts({
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  final resetActiveDial = guarded(
    () => controller.resetManualDial(readStudioState().activeDial),
  );
  return <ShortcutActivator, VoidCallback>{
    const SingleActivator(LogicalKeyboardKey.backspace): resetActiveDial,
    const SingleActivator(LogicalKeyboardKey.delete): resetActiveDial,
  };
}

Map<ShortcutActivator, VoidCallback> _buildDarkroomExclusiveShortcuts({
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  final trashSelected = guarded(
    () => unawaited(controller.trashSelectedRollItem()),
  );
  final editSelectedInFilmLab = guarded(() {
    final state = readStudioState();
    final selectedVideo = state.selectedVideoClip;
    final hasEditableVideo =
        selectedVideo != null && !selectedVideo.isDeveloping;
    final selectedPhoto = state.selectedCapture;
    final hasEditablePhoto =
        selectedPhoto != null && !selectedPhoto.isDeveloping;
    if (!hasEditableVideo && !hasEditablePhoto) {
      return;
    }
    controller.openSelectedPhotoInFilmLab();
  });
  return <ShortcutActivator, VoidCallback>{
    const SingleActivator(LogicalKeyboardKey.enter): editSelectedInFilmLab,
    const SingleActivator(LogicalKeyboardKey.numpadEnter):
        editSelectedInFilmLab,
    const SingleActivator(LogicalKeyboardKey.keyE): editSelectedInFilmLab,
    const SingleActivator(LogicalKeyboardKey.backspace): trashSelected,
    const SingleActivator(LogicalKeyboardKey.delete): trashSelected,
    const SingleActivator(LogicalKeyboardKey.arrowLeft): guarded(
      controller.selectPreviousRollItem,
    ),
    const SingleActivator(LogicalKeyboardKey.arrowRight): guarded(
      controller.selectNextRollItem,
    ),
  };
}

Map<ShortcutActivator, VoidCallback> _buildFilmLabExclusiveShortcuts({
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  return <ShortcutActivator, VoidCallback>{
    ..._buildDialResetShortcuts(
      controller: controller,
      readStudioState: readStudioState,
      guarded: guarded,
    ),
    const SingleActivator(LogicalKeyboardKey.arrowLeft): guarded(
      () => controller.stepFilmStock(LayoutConstants.dialStepDecrement),
    ),
    const SingleActivator(LogicalKeyboardKey.arrowRight): guarded(
      () => controller.stepFilmStock(LayoutConstants.dialStepIncrement),
    ),
  };
}

Map<ShortcutActivator, VoidCallback> _buildViewfinderExclusiveShortcuts({
  required FilmicStudioController controller,
  required FilmicStudioState Function() readStudioState,
  required bool canUseHorizonLevel,
  required VoidCallback Function(VoidCallback) guarded,
}) {
  final zoomIn = guarded(
    () => unawaited(controller.scrollViewfinderZoom(-_keyboardZoomWheelStepDy)),
  );
  final zoomOut = guarded(
    () => unawaited(controller.scrollViewfinderZoom(_keyboardZoomWheelStepDy)),
  );
  final resetZoom = guarded(() {
    final home = controller.sessionDefaultFocalStop;
    if (home != null) {
      unawaited(controller.routeLensLatestWins(home));
    }
  });
  return <ShortcutActivator, VoidCallback>{
    ..._buildDialResetShortcuts(
      controller: controller,
      readStudioState: readStudioState,
      guarded: guarded,
    ),
    const SingleActivator(LogicalKeyboardKey.keyG): guarded(
      controller.toggleMultiExposureGhostOverlay,
    ),
    const SingleActivator(LogicalKeyboardKey.keyM): guarded(
      controller.cycleMultiExposureBlendMode,
    ),
    const SingleActivator(LogicalKeyboardKey.keyH, shift: true): guarded(
      controller.toggleMiniHistogram,
    ),
    if (canUseHorizonLevel)
      const SingleActivator(LogicalKeyboardKey.keyH): guarded(
        controller.toggleHorizonLevelIndicator,
      ),
    const SingleActivator(LogicalKeyboardKey.keyP): guarded(
      controller.cycleFocusPeaking,
    ),
    const SingleActivator(LogicalKeyboardKey.equal): zoomIn,
    const SingleActivator(LogicalKeyboardKey.equal, shift: true): zoomIn,
    const SingleActivator(LogicalKeyboardKey.add): zoomIn,
    const SingleActivator(LogicalKeyboardKey.add, shift: true): zoomIn,
    const SingleActivator(LogicalKeyboardKey.numpadAdd): zoomIn,
    const SingleActivator(LogicalKeyboardKey.minus): zoomOut,
    const SingleActivator(LogicalKeyboardKey.numpadSubtract): zoomOut,
    const SingleActivator(LogicalKeyboardKey.digit0): resetZoom,
    const SingleActivator(LogicalKeyboardKey.numpad0): resetZoom,
    const SingleActivator(LogicalKeyboardKey.arrowUp): guarded(
      () => controller.stepActiveManualDial(LayoutConstants.dialStepIncrement),
    ),
    const SingleActivator(LogicalKeyboardKey.arrowRight): guarded(() {
      if (readStudioState().showManualDials) {
        controller.stepActiveManualDial(LayoutConstants.dialStepIncrement);
      } else {
        controller.stepFilmStock(LayoutConstants.dialStepIncrement);
      }
    }),
    const SingleActivator(LogicalKeyboardKey.arrowDown): guarded(
      () => controller.stepActiveManualDial(LayoutConstants.dialStepDecrement),
    ),
    const SingleActivator(LogicalKeyboardKey.arrowLeft): guarded(() {
      if (readStudioState().showManualDials) {
        controller.stepActiveManualDial(LayoutConstants.dialStepDecrement);
      } else {
        controller.stepFilmStock(LayoutConstants.dialStepDecrement);
      }
    }),
  };
}
