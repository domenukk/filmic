import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'core/constants/app_constants.dart';
import 'core/constants/layout_constants.dart';
import 'core/models/camera_enums.dart';
import 'core/theme/filmic_colors.dart';
import 'core/theme/filmic_theme.dart';
import 'features/darkroom/darkroom_workspace.dart';
import 'features/film_lab/film_lab_workspace.dart';
import 'features/settings/diagnostics_workspace.dart';
import 'features/viewfinder/viewfinder_workspace.dart';
import 'state/filmic_controller.dart';

/// Root Flutter widget for the Filmic phone camera application.
class FilmicCameraApp extends StatelessWidget {
  const FilmicCameraApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: AppConstants.appTitle,
      debugShowCheckedModeBanner: false,
      theme: FilmicTheme.buildDarkTheme(),
      home: const FilmicStudioShell(),
    );
  }
}

/// Phone-first camera shell where the viewfinder dominates the viewport and
/// secondary views (Film Lab, Darkroom, Engine Info) open as full-screen sheets.
class FilmicStudioShell extends ConsumerWidget {
  const FilmicStudioShell({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final studioState = ref.watch(filmicStudioControllerProvider);
    final controller = ref.read(filmicStudioControllerProvider.notifier);

    final activeBody = switch (studioState.activeWorkspace) {
      WorkspaceTab.viewfinder => const ViewfinderWorkspace(),
      WorkspaceTab.filmLab => const FilmLabWorkspace(),
      WorkspaceTab.darkroom => const DarkroomWorkspace(),
      WorkspaceTab.diagnostics => const DiagnosticsWorkspace(),
    };

    return CallbackShortcuts(
      bindings: <ShortcutActivator, VoidCallback>{
        const SingleActivator(LogicalKeyboardKey.space):
            controller.triggerShutterCapture,
        const SingleActivator(LogicalKeyboardKey.keyB):
            controller.toggleSplitCompare,
        const SingleActivator(LogicalKeyboardKey.keyR):
            controller.toggleBayerRawPipeline,
        const SingleActivator(LogicalKeyboardKey.digit1): () =>
            controller.selectWorkspace(WorkspaceTab.viewfinder),
        const SingleActivator(LogicalKeyboardKey.digit2): () =>
            controller.selectWorkspace(WorkspaceTab.filmLab),
        const SingleActivator(LogicalKeyboardKey.digit3): () =>
            controller.selectWorkspace(WorkspaceTab.darkroom),
        const SingleActivator(LogicalKeyboardKey.digit4): () =>
            controller.selectWorkspace(WorkspaceTab.diagnostics),
      },
      child: Focus(
        autofocus: true,
        child: Scaffold(
          backgroundColor: FilmicColors.obsidianChassis,
          body: SafeArea(
            child: LayoutBuilder(
              builder: (context, constraints) {
                if (constraints.maxWidth <=
                    LayoutConstants.phoneMaxViewportWidth) {
                  return activeBody;
                }
                return Center(
                  child: Container(
                    constraints: const BoxConstraints(
                      maxWidth: LayoutConstants.phoneMaxViewportWidth,
                    ),
                    decoration: const BoxDecoration(
                      color: FilmicColors.obsidianChassis,
                      border: Border.symmetric(
                        vertical: BorderSide(
                          color: FilmicColors.hairlineDivider,
                        ),
                      ),
                    ),
                    child: activeBody,
                  ),
                );
              },
            ),
          ),
        ),
      ),
    );
  }
}
