import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'core/constants/app_constants.dart';
import 'core/constants/layout_constants.dart';
import 'core/device_orientation_policy.dart';
import 'core/models/camera_enums.dart';
import 'core/models/camera_state.dart';
import 'core/theme/filmic_colors.dart';
import 'core/theme/filmic_theme.dart';
import 'features/darkroom/darkroom_workspace.dart';
import 'features/film_lab/film_lab_exit_edit_sheet.dart';
import 'features/film_lab/film_lab_workspace.dart';
import 'features/settings/diagnostics_workspace.dart';
import 'features/shortcuts/filmic_shell_shortcuts.dart';
import 'features/shortcuts/speed_key_hud_badge.dart';
import 'features/shortcuts/speed_key_scrub_controller.dart';
import 'features/viewfinder/viewfinder_workspace.dart';
import 'services/file_drop_service.dart';
import 'services/host_camera_platform.dart';
import 'services/photo_import_service.dart';
import 'state/filmic_controller.dart';

/// Root Flutter widget for the Filmic phone camera application.
class FilmicCameraApp extends StatelessWidget {
  const FilmicCameraApp({super.key});

  /// Canonical edge-to-edge overlay style with transparent system bars,
  /// disabled platform contrast scrims, and light foreground icons.
  static const SystemUiOverlayStyle edgeToEdgeSystemUiOverlayStyle =
      SystemUiOverlayStyle(
        statusBarColor: Colors.transparent,
        statusBarIconBrightness: Brightness.light,
        statusBarBrightness: Brightness.dark,
        systemNavigationBarColor: Colors.transparent,
        systemNavigationBarDividerColor: Colors.transparent,
        systemNavigationBarIconBrightness: Brightness.light,
        systemNavigationBarContrastEnforced: false,
        systemStatusBarContrastEnforced: false,
      );

  /// Returns true if an editable text input widget currently has focus.
  static bool isTextInputActive() => FilmicStudioShell.isTextInputActive();

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: AppConstants.appTitle,
      debugShowCheckedModeBanner: false,
      supportedLocales: const <Locale>[Locale('en')],
      theme: FilmicTheme.buildDarkTheme(),
      home: const FilmicStudioShell(),
    );
  }
}

/// Phone-first camera shell where the viewfinder dominates the viewport and
/// secondary views (Film Lab, Darkroom, Engine Info) open as full-screen sheets.
class FilmicStudioShell extends ConsumerStatefulWidget {
  const FilmicStudioShell({super.key});

  /// Optional test override for verifying native mobile hardware key guards on desktop hosts.
  @visibleForTesting
  static HostCameraPlatform? debugHostPlatformOverride;

  /// Returns true if an editable text input widget currently has focus.
  static bool isTextInputActive() =>
      _FilmicStudioShellState.isTextInputActive();

  @override
  ConsumerState<FilmicStudioShell> createState() => _FilmicStudioShellState();
}

class _FilmicStudioShellState extends ConsumerState<FilmicStudioShell>
    with WidgetsBindingObserver, SingleTickerProviderStateMixin {
  static const Duration _workspaceTransitionDuration = Duration(
    milliseconds: 185,
  );

  late final AnimationController _workspaceTransitionController;
  late final CurvedAnimation _workspaceTransitionCurve;
  late final Animation<double> _workspaceOpacityAnimation;
  late final Animation<double> _workspaceScaleAnimation;
  late final SpeedKeyScrubController _speedKeyController;
  WorkspaceTab? _lastActiveWorkspace;
  VoidCallback? _disposeFileDropListener;
  bool _isTextInputFocused = false;
  bool _isExitEditSheetOpen = false;
  bool? _lastOrientationShortestSideWasTablet;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.highlightStrategy = FocusHighlightStrategy.automatic;
    WidgetsBinding.instance.addObserver(this);
    _speedKeyController = SpeedKeyScrubController(
      readStudioState: () => ref.read(filmicStudioControllerProvider),
      readController: () => ref.read(filmicStudioControllerProvider.notifier),
      isEligibleContext: () =>
          mounted &&
          !isTextInputActive() &&
          (ModalRoute.of(context)?.isCurrent ?? true),
      onNavigateWorkspace: (target) {
        if (!mounted) {
          return;
        }
        unawaited(
          _navigateToWorkspaceFromShortcut(
            context,
            ref.read(filmicStudioControllerProvider.notifier),
            target,
          ),
        );
      },
    )..attach();
    _workspaceTransitionController = AnimationController(
      vsync: this,
      duration: _workspaceTransitionDuration,
      value: 1.0,
    );
    _workspaceTransitionCurve = CurvedAnimation(
      parent: _workspaceTransitionController,
      curve: Curves.easeOutCubic,
    );
    _workspaceOpacityAnimation = Tween<double>(
      begin: 0.84,
      end: 1.0,
    ).animate(_workspaceTransitionCurve);
    _workspaceScaleAnimation = Tween<double>(
      begin: 0.988,
      end: 1.0,
    ).animate(_workspaceTransitionCurve);
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      SchedulerBinding.instance.addPostFrameCallback((_) {
        if (!mounted) {
          return;
        }
        final postFrameActive = isTextInputActive();
        if (postFrameActive != _isTextInputFocused) {
          setState(() => _isTextInputFocused = postFrameActive);
        }
      });
    } else {
      _isTextInputFocused = isTextInputActive();
    }
    FocusManager.instance.addListener(_handleFocusManagerChanged);
    _disposeFileDropListener = registerFileDropListener(
      _handleFileDrop,
      onVideoFilePathDropped: _handleVideoFilePathDrop,
    );
    HardwareKeyboard.instance.addHandler(_handleHardwareKeyEvent);
    _scheduleInitialUrlRecipeImport();
  }

  void _scheduleInitialUrlRecipeImport() {
    final uri = Uri.base;
    if (!uri.queryParameters.containsKey('recipe') &&
        !uri.queryParameters.containsKey('json')) {
      return;
    }
    final rawUrl = uri.toString();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      ref
          .read(filmicStudioControllerProvider.notifier)
          .importRecipeDeepLinkOrJson(rawUrl, saveToLibrary: true);
    });
  }

  Future<bool> _handleVideoFilePathDrop(
    String filePath,
    String fileName,
  ) async {
    if (!mounted) {
      return false;
    }
    final studioState = ref.read(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final openInFilmLab = studioState.activeWorkspace == WorkspaceTab.filmLab;
    final imported = await controller.importExternalVideoFile(
      filePath,
      fileName: fileName,
      openInFilmLab: openInFilmLab,
    );
    if (imported &&
        mounted &&
        !openInFilmLab &&
        ref.read(filmicStudioControllerProvider).activeWorkspace !=
            WorkspaceTab.darkroom) {
      controller.selectWorkspace(WorkspaceTab.darkroom);
    }
    return imported;
  }

  void _handleFileDrop(Uint8List bytes, String fileName) {
    if (!mounted) {
      return;
    }
    final studioState = ref.read(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);
    final lower = fileName.toLowerCase();
    if (lower.endsWith(AppConstants.filmicFileExtension) ||
        (lower.endsWith('.json') && !lower.endsWith('roll_index.json'))) {
      try {
        final jsonText = utf8.decode(bytes);
        final success = controller.importRecipeDeepLinkOrJson(
          jsonText,
          saveToLibrary: true,
        );
        if (success) {
          controller.selectWorkspace(WorkspaceTab.filmLab);
          return;
        }
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioShell: dropped recipe import fallback for $fileName: $err',
        );
      }
    } else if (lower.endsWith('.cube')) {
      try {
        final cubeText = utf8.decode(bytes);
        unawaited(
          controller.saveAndApplyCustomCubeLut(cubeText).then((summary) {
            if (mounted && summary != null) {
              controller.selectWorkspace(WorkspaceTab.filmLab);
            }
          }),
        );
        return;
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioShell: dropped .cube LUT decode fallback for $fileName: $err',
        );
      }
    }
    final openInFilmLab = studioState.activeWorkspace == WorkspaceTab.filmLab;
    if (PhotoImportService.isVideoFileName(fileName)) {
      unawaited(
        controller
            .importExternalVideoBytes(
              bytes: bytes,
              fileName: fileName,
              openInFilmLab: openInFilmLab,
            )
            .then((imported) {
              if (imported &&
                  mounted &&
                  !openInFilmLab &&
                  ref.read(filmicStudioControllerProvider).activeWorkspace !=
                      WorkspaceTab.darkroom) {
                controller.selectWorkspace(WorkspaceTab.darkroom);
              }
            }),
      );
      return;
    }
    final imported = controller.importExternalPhotoBytes(
      bytes: bytes,
      fileName: fileName,
      openInFilmLab: openInFilmLab,
    );
    if (imported &&
        !openInFilmLab &&
        studioState.activeWorkspace != WorkspaceTab.darkroom) {
      controller.selectWorkspace(WorkspaceTab.darkroom);
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!(ModalRoute.of(context)?.isCurrent ?? true) &&
        _speedKeyController.isHoldingKey) {
      SchedulerBinding.instance.addPostFrameCallback((_) {
        if (mounted && !(ModalRoute.of(context)?.isCurrent ?? true)) {
          _speedKeyController.cancelActiveHold();
        }
      });
    }
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_handleHardwareKeyEvent);
    _speedKeyController.dispose();
    FocusManager.instance.removeListener(_handleFocusManagerChanged);
    _disposeFileDropListener?.call();
    _disposeFileDropListener = null;
    _workspaceTransitionCurve.dispose();
    _workspaceTransitionController.dispose();
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  void _handleFocusManagerChanged() {
    if (!mounted) {
      return;
    }
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      SchedulerBinding.instance.addPostFrameCallback((_) {
        if (!mounted) {
          return;
        }
        final postFrameActive = isTextInputActive();
        final isRouteCurrent = ModalRoute.of(context)?.isCurrent ?? true;
        if (postFrameActive || !isRouteCurrent) {
          _speedKeyController.cancelActiveHold();
        }
        if (postFrameActive != _isTextInputFocused) {
          setState(() => _isTextInputFocused = postFrameActive);
        }
      });
      return;
    }
    final active = isTextInputActive();
    final isRouteCurrent = ModalRoute.of(context)?.isCurrent ?? true;
    if (active || !isRouteCurrent) {
      _speedKeyController.cancelActiveHold();
    }
    if (active == _isTextInputFocused) {
      return;
    }
    setState(() => _isTextInputFocused = active);
  }

  bool _handleHardwareKeyEvent(KeyEvent event) {
    if (!mounted) {
      return false;
    }
    if (_speedKeyController.handleKeyEvent(event)) {
      return true;
    }
    if (isTextInputActive()) {
      return false;
    }
    final studioState = ref.read(filmicStudioControllerProvider);
    if (studioState.activeWorkspace != WorkspaceTab.viewfinder) {
      return false;
    }
    final key = event.logicalKey;
    final hostPlatform = kIsWeb
        ? HostCameraPlatform.other
        : (FilmicStudioShell.debugHostPlatformOverride ??
              HostCameraPlatform.current);
    final isNativeMobileVolumeHandledByChannel =
        hostPlatform == HostCameraPlatform.android ||
        hostPlatform == HostCameraPlatform.ios;
    if ((key == LogicalKeyboardKey.audioVolumeUp ||
            key == LogicalKeyboardKey.audioVolumeDown) &&
        isNativeMobileVolumeHandledByChannel) {
      return false;
    }
    if (key == LogicalKeyboardKey.audioVolumeUp ||
        key == LogicalKeyboardKey.audioVolumeDown ||
        key == LogicalKeyboardKey.camera) {
      if (event is KeyDownEvent) {
        unawaited(
          ref
              .read(filmicStudioControllerProvider.notifier)
              .triggerShutterCapture(),
        );
      }
      return true;
    }
    if (key == LogicalKeyboardKey.tab &&
        !HardwareKeyboard.instance.isControlPressed &&
        !HardwareKeyboard.instance.isAltPressed &&
        !HardwareKeyboard.instance.isMetaPressed &&
        (ModalRoute.of(context)?.isCurrent ?? true)) {
      if (event is KeyDownEvent) {
        ref.read(filmicStudioControllerProvider.notifier).toggleManualDials();
      }
      return true;
    }
    if (key == LogicalKeyboardKey.cameraFocus) {
      if (event is KeyDownEvent) {
        unawaited(
          ref
              .read(filmicStudioControllerProvider.notifier)
              .triggerHardwareShutterHalfPress(),
        );
      }
      return true;
    }
    return false;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) {
      _speedKeyController.cancelActiveHold();
    }
    ref
        .read(filmicStudioControllerProvider.notifier)
        .handleAppLifecycleStateChanged(state);
  }

  @override
  void didChangeMetrics() {
    super.didChangeMetrics();
    _syncDynamicFoldableOrientationPolicy();
  }

  /// Keeps preferred device orientations synchronized when a dual-screen
  /// foldable transitions live between its compact outer display (`< 600 dp`,
  /// portrait-locked) and unfolded inner display (`>= 600 dp`, free rotation).
  void _syncDynamicFoldableOrientationPolicy() {
    final display =
        WidgetsBinding.instance.platformDispatcher.displays.firstOrNull;
    if (display == null || display.devicePixelRatio <= 0.0) {
      return;
    }
    final shortestSideDp = display.size.shortestSide / display.devicePixelRatio;
    final isTabletSized =
        shortestSideDp >= LayoutConstants.tabletViewportBreakpoint;
    if (_lastOrientationShortestSideWasTablet == isTabletSized) {
      return;
    }
    _lastOrientationShortestSideWasTablet = isTabletSized;
    final orientations = preferredDeviceOrientationsFor(
      platform: defaultTargetPlatform,
      isWeb: kIsWeb,
      displayShortestSideDp: shortestSideDp,
    );
    if (orientations != null) {
      unawaited(SystemChrome.setPreferredOrientations(orientations));
    }
  }

  @override
  Widget build(BuildContext context) {
    final (
      activeWorkspace,
      canControlAnyFocus,
      canUseHorizonLevel,
      canUseRawCaptureModes,
      canToggleBayerRawBench,
    ) = ref.watch(
      filmicStudioControllerProvider.select(
        (s) => (
          s.activeWorkspace,
          s.canControlAnyFocus,
          s.canUseHorizonLevel,
          s.canUseRawCaptureModes,
          s.canToggleBayerRawBench,
        ),
      ),
    );
    final controller = ref.read(filmicStudioControllerProvider.notifier);

    if (_lastActiveWorkspace == null) {
      _lastActiveWorkspace = activeWorkspace;
    } else if (_lastActiveWorkspace != activeWorkspace) {
      _lastActiveWorkspace = activeWorkspace;
      if (_speedKeyController.isHoldingKey) {
        SchedulerBinding.instance.addPostFrameCallback((_) {
          if (mounted) {
            _speedKeyController.syncActiveWorkspace(
              ref.read(filmicStudioControllerProvider).activeWorkspace,
            );
          }
        });
      }
      unawaited(_workspaceTransitionController.forward(from: 0.0));
    }

    final activeBody = switch (activeWorkspace) {
      WorkspaceTab.viewfinder => const ViewfinderWorkspace(),
      WorkspaceTab.filmLab => const FilmLabWorkspace(),
      WorkspaceTab.darkroom => const DarkroomWorkspace(),
      WorkspaceTab.diagnostics => const DiagnosticsWorkspace(),
    };

    final transitionedBody = FadeTransition(
      opacity: _workspaceOpacityAnimation,
      child: ScaleTransition(
        scale: _workspaceScaleAnimation,
        child: activeBody,
      ),
    );

    final fullBleed = activeWorkspace != WorkspaceTab.diagnostics;
    final shellBody = LayoutBuilder(
      builder: (context, constraints) => _buildResponsiveShell(
        child: transitionedBody,
        constraints: constraints,
        fullBleed: fullBleed,
      ),
    );

    return FocusScope(
      autofocus: true,
      child: CallbackShortcuts(
        bindings: _isTextInputFocused
            ? const <ShortcutActivator, VoidCallback>{}
            : buildFilmicShellShortcutBindings(
                context: context,
                controller: controller,
                readStudioState: () => ref.read(filmicStudioControllerProvider),
                activeWorkspace: activeWorkspace,
                isTextInputActive: isTextInputActive,
                onNavigateWorkspace: (target) => unawaited(
                  _navigateToWorkspaceFromShortcut(context, controller, target),
                ),
                canControlAnyFocus: canControlAnyFocus,
                canUseHorizonLevel: canUseHorizonLevel,
                canUseRawCaptureModes: canUseRawCaptureModes,
                canToggleBayerRawBench: canToggleBayerRawBench,
                onBeforeOpenModal: _speedKeyController.cancelActiveHold,
              ),
        child: Focus(
          autofocus: true,
          onKeyEvent: (node, event) => _speedKeyController.handleKeyEvent(event)
              ? KeyEventResult.handled
              : KeyEventResult.ignored,
          child: AnnotatedRegion<SystemUiOverlayStyle>(
            value: FilmicCameraApp.edgeToEdgeSystemUiOverlayStyle,
            child: Scaffold(
              backgroundColor: FilmicColors.obsidianChassis,
              body: SpeedKeyShellOverlay(
                controller: _speedKeyController,
                child: fullBleed ? shellBody : SafeArea(child: shellBody),
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// Returns true if an editable text input widget currently has focus.
  static bool isTextInputActive() {
    final primaryFocus = FocusManager.instance.primaryFocus;
    if (primaryFocus == null) {
      return false;
    }
    final context = primaryFocus.context;
    if (context == null || !context.mounted) {
      return false;
    }
    final widget = context.widget;
    if (widget is EditableText ||
        widget is TextField ||
        widget is TextFormField) {
      return true;
    }
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      return false;
    }
    return context.findAncestorWidgetOfExactType<TextField>() != null ||
        context.findAncestorWidgetOfExactType<TextFormField>() != null ||
        context.findAncestorWidgetOfExactType<EditableText>() != null ||
        context.findAncestorStateOfType<EditableTextState>() != null;
  }

  Future<void> _navigateToWorkspaceFromShortcut(
    BuildContext context,
    FilmicStudioController controller,
    WorkspaceTab target,
  ) async {
    final studioState = ref.read(filmicStudioControllerProvider);
    if (!studioState.filmLabGradesSelectedPhoto ||
        target == WorkspaceTab.filmLab) {
      controller.selectWorkspace(target);
      return;
    }
    if (!controller.hasUnsavedEditSessionChanges) {
      controller.finishPhotoEdit(keepChanges: false, returnTo: target);
      return;
    }
    if (_isExitEditSheetOpen) {
      return;
    }
    final clip = studioState.selectedVideoClip;
    final photo = clip == null ? studioState.selectedCapture : null;
    final canSaveCopy =
        (clip != null && !clip.isLogOnly && !clip.isDeveloping) ||
        (photo != null && !photo.isRawOnly && !photo.isDeveloping);
    _speedKeyController.cancelActiveHold();
    _isExitEditSheetOpen = true;
    final FilmLabExitDecision decision;
    try {
      decision = await showFilmLabExitEditSheet(
        context,
        isLogVideo: clip?.is10BitLog ?? false,
        isRawPhoto: photo?.summary.hasNegative ?? false,
        canSaveAsCopy: canSaveCopy,
      );
    } finally {
      _isExitEditSheetOpen = false;
    }
    if (!mounted) {
      return;
    }
    switch (decision) {
      case FilmLabExitDecision.saveAsCopy:
        final saved = await controller.saveActiveEditAsNewCopy();
        if (saved && mounted && target != WorkspaceTab.darkroom) {
          controller.selectWorkspace(target);
        }
      case FilmLabExitDecision.overwrite:
        controller.finishPhotoEdit(keepChanges: true, returnTo: target);
      case FilmLabExitDecision.discard:
        controller.finishPhotoEdit(keepChanges: false, returnTo: target);
      case FilmLabExitDecision.keepEditing:
        break;
    }
  }

  /// Caps phone/tablet workspaces to a readable centered column on wide
  /// windows. [fullBleed] workspaces (`Viewfinder`, `Darkroom`, `Film Lab`)
  /// always use the whole window so live frames and photos grow as large as
  /// the display allows, while `Camera Settings` stays a readable column.
  Widget _buildResponsiveShell({
    required Widget child,
    required BoxConstraints constraints,
    bool fullBleed = false,
  }) {
    final isTabletViewport =
        constraints.maxWidth >= LayoutConstants.tabletViewportBreakpoint;
    final useWideCap =
        isTabletViewport || constraints.maxWidth > constraints.maxHeight;
    final maxShellWidth = useWideCap
        ? LayoutConstants.tabletMaxViewportWidth
        : LayoutConstants.phoneMaxViewportWidth;
    if (constraints.maxWidth <= maxShellWidth || (fullBleed && useWideCap)) {
      return child;
    }
    return Center(
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: maxShellWidth),
        child: ColoredBox(color: FilmicColors.obsidianChassis, child: child),
      ),
    );
  }
}
