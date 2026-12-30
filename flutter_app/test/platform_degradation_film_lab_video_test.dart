// Graceful degradation of the Darkroom → Film Lab video grading flow on hosts
// without native video development (Linux / Windows / web).
//
// `openSelectedPhotoInFilmLab` works on a selected [VideoRollItem] everywhere:
// the grade is previewed on the clip's poster frame and stored on the clip as
// its recipe snapshot. Only hosts with `supportsVideoDevelop` re-render the
// clip file on Done; elsewhere Done must neither start a develop job (no
// stuck progress spinner) nor touch the method channel, and the clip stays
// playable from its recorded file.
@TestOn('vm')
library;

import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _tempDirPrefix = 'filmic_platform_degradation_film_lab_';
const String _noCameraReason = 'No physical camera hardware connected';
const double _contrastDelta = 0.4;
const double _recipeTolerance = 1e-3;
const Duration _settleDelay = Duration(milliseconds: 50);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const methods = MethodChannel(HardwareCameraChannelName.methods);

  /// Records every method-channel call and answers like a host without camera
  /// hardware, so any accidental native develop request is observable.
  List<MethodCall> installRecordingChannel() {
    final calls = <MethodCall>[];
    messenger.setMockMethodCallHandler(methods, (call) async {
      calls.add(call);
      if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
        return <Object?, Object?>{
          HardwareCameraKey.hasCameraHardware: false,
          HardwareCameraKey.fallbackReason: _noCameraReason,
        };
      }
      if (call.method == HardwareCameraMethod.startLiveStream.wire) {
        return false;
      }
      if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
        return null;
      }
      return true;
    });
    addTearDown(() => messenger.setMockMethodCallHandler(methods, null));
    return calls;
  }

  /// A Calibration Bench studio on a Linux camera service (no video develop)
  /// with one recorded clip selected in the Darkroom.
  Future<(ProviderContainer, List<MethodCall>)> studioWithClip(
    WidgetTester tester,
  ) async {
    late final ProviderContainer container;
    late final List<MethodCall> calls;
    await tester.runAsync(() async {
      final tempDir = Directory.systemTemp.createTempSync(_tempDirPrefix);
      addTearDown(() => tempDir.deleteSync(recursive: true));
      final service = CrossPlatformCameraService(
        controllerOverride: PlatformWebCameraController(
          platformOverride: HostCameraPlatform.linux,
          captureCacheDirOverride: tempDir,
        ),
      );
      addTearDown(service.dispose);
      container = createTestContainer(
        extraOverrides: <Override>[
          crossPlatformCameraServiceProvider.overrideWithValue(service),
        ],
      );
      calls = installRecordingChannel();
      await selectCalibrationBench(container);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.setCaptureMode(CaptureMode.video);
      await controller.startVideoCapture();
      await controller.stopVideoCapture();
    });
    final controller = container.read(filmicStudioControllerProvider.notifier);
    final clip = container
        .read(filmicStudioControllerProvider)
        .capturedVideoClips
        .single;
    controller.selectVideoClip(clip.id);
    return (container, calls);
  }

  bool isDevelopCall(MethodCall call) =>
      call.method == HardwareCameraMethod.developVideoClip.wire ||
      call.method == HardwareCameraMethod.videoDevelopProgress.wire ||
      call.method == HardwareCameraMethod.cancelVideoDevelop.wire;

  group('Film Lab video grading without video develop', () {
    testWidgets(
      'Done stores the grade on the clip, restores the camera look, and '
      'never starts a develop job',
      (tester) async {
        final (container, calls) = await studioWithClip(tester);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        FilmicStudioState read() =>
            container.read(filmicStudioControllerProvider);

        final cameraContrast = read().activeRecipe.contrast;
        final clipBefore = read().selectedVideoClip!;
        expect(clipBefore.fileStatus, VideoClipFileStatus.placeholder);

        controller.openSelectedPhotoInFilmLab();
        expect(read().filmLabGradesSelectedPhoto, isTrue);
        expect(read().activeWorkspace, WorkspaceTab.filmLab);
        expect(read().activeStockId, clipBefore.stockId);

        final gradedContrast = read().activeRecipe.contrast + _contrastDelta;
        await tester.runAsync(() async {
          controller.updateRecipe(
            read().activeRecipe.copyWith(contrast: gradedContrast),
          );
          await Future<void>.delayed(_settleDelay);
        });
        expect(
          read().selectedVideoClip!.recipeSnapshot.contrast,
          closeTo(gradedContrast, _recipeTolerance),
          reason: 'slider changes are mirrored onto the edited clip',
        );

        await tester.runAsync(() async {
          controller.finishPhotoEdit(keepChanges: true);
          await Future<void>.delayed(_settleDelay);
        });

        final clipAfter = read().capturedVideoClips.single;
        expect(read().filmLabGradesSelectedPhoto, isFalse);
        expect(read().activeWorkspace, WorkspaceTab.darkroom);
        expect(
          read().activeRecipe.contrast,
          closeTo(cameraContrast, _recipeTolerance),
          reason: 'camera look is restored after editing a clip',
        );
        expect(
          clipAfter.recipeSnapshot.contrast,
          closeTo(gradedContrast, _recipeTolerance),
          reason: 'the committed grade is kept as clip metadata',
        );
        expect(
          clipAfter.isDeveloping,
          isFalse,
          reason: 'no develop progress spinner without video develop',
        );
        expect(clipAfter.developedVideoPath, isNull);
        expect(clipAfter.playbackPath, clipBefore.videoFilePath);
        expect(calls.where(isDevelopCall), isEmpty);
      },
    );

    testWidgets('explicit develop requests are refused without side effects', (
      tester,
    ) async {
      final (container, calls) = await studioWithClip(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final clip = container
          .read(filmicStudioControllerProvider)
          .selectedVideoClip!;

      late final bool developed;
      late final int resumed;
      await tester.runAsync(() async {
        developed = await controller.developVideoClip(clip.id);
        resumed = await controller.resumePendingVideoDevelopments();
      });

      expect(developed, isFalse);
      expect(resumed, 0);
      final after = container
          .read(filmicStudioControllerProvider)
          .capturedVideoClips;
      expect(after.single.isDeveloping, isFalse);
      expect(after.single.developError, isNull);
      expect(calls.where(isDevelopCall), isEmpty);
    });

    testWidgets('Revert restores the clip look from before editing', (
      tester,
    ) async {
      final (container, _) = await studioWithClip(tester);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      FilmicStudioState read() =>
          container.read(filmicStudioControllerProvider);
      final originalContrast =
          read().selectedVideoClip!.recipeSnapshot.contrast;

      controller.openSelectedPhotoInFilmLab();
      await tester.runAsync(() async {
        controller.updateRecipe(
          read().activeRecipe.copyWith(
            contrast: originalContrast + _contrastDelta,
          ),
        );
        await Future<void>.delayed(_settleDelay);
      });
      controller.revertPhotoEdit();

      expect(
        read().activeRecipe.contrast,
        closeTo(originalContrast, _recipeTolerance),
      );
      expect(
        read().selectedVideoClip!.recipeSnapshot.contrast,
        closeTo(originalContrast, _recipeTolerance),
      );
      expect(read().selectedVideoClip!.isDeveloping, isFalse);
    });
  });
}
