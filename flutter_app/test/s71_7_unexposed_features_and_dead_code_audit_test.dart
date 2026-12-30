import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/features/scopes/histogram_painter.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_models.dart'
    show CameraLensFacing, RawResolutionMode;
import 'package:filmic/src/services/host_camera_platform.dart';
import 'package:filmic/src/services/io_camera/io_video_recorder_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _portraitPhoneViewport = Size(430, 932);
const Size _landscapePhoneViewport = Size(932, 430);
const Size _desktopStudioViewport = Size(1280, 800);

const Duration _settlePump = Duration(milliseconds: 60);
const Duration _dialogSettlePump = Duration(milliseconds: 250);
const double _sizeTolerance = 0.5;
const double _scrollStepDelta = 240.0;
const int _maxNonGeneratedLibLines = 1199;
const int _maxTestFileLines = 1199;
const int _unknownLegacyFieldSample = 42;
const int _probedSensorWidth = 4032;
const int _probedSensorHeight = 3024;
const int _probedSensorOrientationDeg = 90;
const int _probedMaxVideoFps60 = 60;
const int _shutter90DegAt30FpsNs = 8333333;

const String _legacyCountdownJsonKey = 'frameCounterCountsDown';
const String _legacyVideoCodecJsonKey = 'videoCodecPreference';
const String _legacyUnknownJsonKey = 'retiredFutureExperimentalFlag';
const String _legacyH264WireValue = 'h264';
const String _sampleDeviceMake = 'Filmic';
const String _sampleDeviceModel = 'Rangefinder Pro';
const String _sampleCfaPattern = 'RGGB';

const List<String> _retiredLibSymbols = <String>[
  'ImmersiveChromeVectorIcon',
  'immersiveRestoreControlsPath',
  'immersiveExpandOuterCornersPath',
  'FilmicRecipeIoPanel',
  'RecipeShareVectorIcon',
  'RecipeApplyPlayVectorIcon',
  'AnimatedActionPillButton',
  'DevelopingTankVectorIcon',
  'VideoCodecPreference',
  'countdownFrom32',
  'toggleExposureCounterMode',
  'setVideoCodecPreference',
  'toggleVideoCodecPreference',
  'recipeStudioPulseThreshold',
  'filmLabRecipeStudioTooltip',
  'rangefinderTopPlateHistToggleLabel',
  'setMultiExposureGhostOpacity',
  'updateRangefinderPatch',
  'serializeActiveRecipeAsFilmicJson',
  'preferredActiveRecipeShareLink',
  'pickAndImportFilmicRecipeFile',
  'selectOutputResolution',
  'selectFramingViewMode',
  'cycleTabletShutterPlacement',
  'cyclePinchZoomMode',
  'selectMonoContrastFilter',
  'importExternalPhotoOrPromptPicker',
  'cyclePhotoCompressionPreset',
  'selectChemicalToner',
  'setCrossProcessMode',
  'cycleCrossProcessMode',
  'setSolarizationMode',
  'cycleSolarizationMode',
  'setSolarizationIntensity',
  'setSolarizationThreshold',
  'setBleachBypassMode',
  'setBleachBypassIntensity',
  'selectFlareAnamorphicTint',
  'selectApertureBladeCount',
  'setInfraredIntensity',
  'setSharpening',
  'removeSelectedVideoExport',
  'updateSelectedRollItemCaptureDateTime',
  'quickShutterPresets',
  'quickFocusPresets',
  'quickEvPresets',
  'quickWbKelvinPresets',
  'quickTintPresets',
  'quickAwbShiftKelvinPresets',
  'quickAwbShiftTintPresets',
];

bool _isFourSidedOutline(BoxBorder? border) {
  if (border is! Border) {
    return false;
  }
  return border.top.style != BorderStyle.none &&
      border.right.style != BorderStyle.none &&
      border.bottom.style != BorderStyle.none &&
      border.left.style != BorderStyle.none;
}

void _expectZeroBorderAllInside(Finder root, {required String contextLabel}) {
  expect(root, findsWidgets, reason: '$contextLabel root must exist');
  final candidates = find.descendant(
    of: root,
    matching: find.byWidgetPredicate(
      (widget) => widget is Container || widget is DecoratedBox,
    ),
  );
  for (final element in candidates.evaluate()) {
    final Decoration? decoration = switch (element.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    final Decoration? fgDecoration = switch (element.widget) {
      final Container c => c.foregroundDecoration,
      _ => null,
    };
    for (final dec in <Decoration?>[decoration, fgDecoration]) {
      if (dec is BoxDecoration) {
        expect(
          _isFourSidedOutline(dec.border),
          isFalse,
          reason: '$contextLabel must have zero Border.all outlines ($dec)',
        );
      }
    }
  }
}

Directory _resolveFlutterAppRoot() {
  final cwd = Directory.current;
  if (Directory('${cwd.path}/lib').existsSync() &&
      Directory('${cwd.path}/test').existsSync()) {
    return cwd;
  }
  final nested = Directory('${cwd.path}/flutter_app');
  if (nested.existsSync()) {
    return nested;
  }
  throw StateError('Unable to locate flutter_app root from ${cwd.path}');
}

List<File> _collectDartFiles(Directory dir, {bool skipGeneratedRust = false}) {
  if (!dir.existsSync()) {
    return const <File>[];
  }
  final files = <File>[];
  for (final entity in dir.listSync(recursive: true, followLinks: false)) {
    if (entity is! File || !entity.path.endsWith('.dart')) {
      continue;
    }
    final normalized = entity.path.replaceAll(r'\', '/');
    if (skipGeneratedRust && normalized.contains('/lib/src/rust/')) {
      continue;
    }
    files.add(entity);
  }
  files.sort((a, b) => a.path.compareTo(b.path));
  return files;
}

Future<ProviderContainer> _pumpStudioApp(
  WidgetTester tester,
  Size viewport,
) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_settlePump);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S71.7 — Corner Histogram Exposure & Persistence', () {
    testWidgets(
      'Corner Histogram toggle in Camera Settings mounts borderless live mini-histogram in portrait, landscape, and desktop viewports',
      (tester) async {
        final container = await _pumpStudioApp(tester, _portraitPhoneViewport);
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(
          container.read(filmicStudioControllerProvider).showMiniHistogram,
          isFalse,
        );
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderCornerMiniHistogram),
          findsNothing,
        );

        // Open Camera Settings -> scroll to MONITORING -> Corner Histogram row.
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_settlePump);

        final rowFinder = find.byKey(
          FilmicSettingsKeys.settingsCornerHistogramRow,
        );
        await tester.scrollUntilVisible(
          rowFinder,
          _scrollStepDelta,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pump(_settlePump);

        expect(rowFinder, findsOneWidget);
        expect(
          find.text(StringConstants.settingsCornerHistogramLabel),
          findsOneWidget,
        );
        _expectZeroBorderAllInside(
          rowFinder,
          contextLabel: 'Diagnostics Corner Histogram row',
        );

        // Tap On -> updates state and mounts in-frame mini-histogram on portrait canvas.
        await tester.tap(
          find.byKey(FilmicSettingsKeys.settingsCornerHistogramOn),
        );
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).showMiniHistogram,
          isTrue,
        );

        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settlePump);

        final miniHistFinder = find.byKey(
          FilmicViewfinderKeys.viewfinderCornerMiniHistogram,
        );
        expect(miniHistFinder, findsOneWidget);
        final portraitSize = tester.getSize(miniHistFinder);
        expect(
          portraitSize.width,
          closeTo(LayoutConstants.miniHistogramWidth, _sizeTolerance),
        );
        expect(
          portraitSize.height,
          closeTo(LayoutConstants.miniHistogramHeight, _sizeTolerance),
        );
        _expectZeroBorderAllInside(
          miniHistFinder,
          contextLabel: 'Viewfinder Corner Mini-Histogram',
        );
        final paintWidgets = tester.widgetList<CustomPaint>(
          find.descendant(
            of: miniHistFinder,
            matching: find.byType(CustomPaint),
          ),
        );
        expect(
          paintWidgets.any((cp) => cp.painter is HistogramPainter),
          isTrue,
        );

        final portraitFrameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        final portraitHistRect = tester.getRect(miniHistFinder);
        expect(
          portraitFrameRect.contains(portraitHistRect.center),
          isTrue,
          reason: 'Corner mini-histogram must render inside the portrait frame',
        );

        // Rotate to phone landscape (932x430) -> mini-histogram stays mounted in frame.
        tester.view.physicalSize = _landscapePhoneViewport;
        await tester.pump(_settlePump);
        expect(tester.takeException(), isNull);
        expect(miniHistFinder, findsOneWidget);
        final landscapeFrameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        expect(
          landscapeFrameRect.contains(tester.getRect(miniHistFinder).center),
          isTrue,
          reason:
              'Corner mini-histogram must render inside the landscape frame',
        );

        // Resize to desktop studio (1280x800) -> mini-histogram stays mounted & Shift+H toggles cleanly.
        tester.view.physicalSize = _desktopStudioViewport;
        await tester.pump(_settlePump);
        expect(tester.takeException(), isNull);
        expect(miniHistFinder, findsOneWidget);

        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyH);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyH);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).showMiniHistogram,
          isFalse,
        );
        expect(miniHistFinder, findsNothing);

        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyH);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyH);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).showMiniHistogram,
          isTrue,
        );
        expect(miniHistFinder, findsOneWidget);

        // Open desktop shortcuts overlay (F1) -> verifies Shift + H / Corner Histogram entry.
        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pump(_dialogSettlePump);
        final overlayFinder = find.byType(FilmicShortcutsOverlay);
        expect(overlayFinder, findsOneWidget);
        expect(
          find.descendant(
            of: overlayFinder,
            matching: find.text(StringConstants.shortcutsCornerHistogramKey),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: overlayFinder,
            matching: find.text(StringConstants.shortcutsCornerHistogramLabel),
          ),
          findsOneWidget,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pump();
        await tester.pump(_dialogSettlePump);
        expect(overlayFinder, findsNothing);

        // Toggle Off via Camera Settings -> hides mini-histogram cleanly.
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump(_settlePump);
        await tester.scrollUntilVisible(
          rowFinder,
          _scrollStepDelta,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pump(_settlePump);
        await tester.tap(
          find.byKey(FilmicSettingsKeys.settingsCornerHistogramOff),
        );
        await tester.pump(_settlePump);
        expect(
          container.read(filmicStudioControllerProvider).showMiniHistogram,
          isFalse,
        );
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump(_settlePump);
        expect(miniHistFinder, findsNothing);
      },
    );

    test(
      'PersistedStudioSettings round-trips showMiniHistogram across cold restarts and tolerates retired legacy JSON keys',
      () {
        final locations = createTestStorageLocations();

        final container1 = createTestContainer(locations: locations);
        container1.read(filmicStudioControllerProvider.notifier)
          ..toggleMiniHistogram()
          ..flushPersistedStudioSettings();
        expect(
          container1.read(filmicStudioControllerProvider).showMiniHistogram,
          isTrue,
        );
        container1.dispose();

        final container2 = createTestContainer(locations: locations);
        addTearDown(container2.dispose);
        expect(
          container2.read(filmicStudioControllerProvider).showMiniHistogram,
          isTrue,
        );

        // Decode legacy JSON payload containing retired keys on disk.
        final legacyDecoded =
            PersistedStudioSettings.fromJson(const <String, Object?>{
              StorageConstants.showMiniHistogramKey: true,
              StorageConstants.showRangefinderHistogramKey: true,
              _legacyCountdownJsonKey: true,
              _legacyVideoCodecJsonKey: _legacyH264WireValue,
              _legacyUnknownJsonKey: _unknownLegacyFieldSample,
            });
        expect(legacyDecoded.showMiniHistogram, isTrue);
        expect(legacyDecoded.showRangefinderHistogram, isTrue);

        final reEncoded = legacyDecoded.toJson();
        expect(reEncoded[StorageConstants.showMiniHistogramKey], isTrue);
        expect(reEncoded.containsKey(_legacyCountdownJsonKey), isFalse);
        expect(reEncoded.containsKey(_legacyVideoCodecJsonKey), isFalse);
        expect(reEncoded.containsKey(_legacyUnknownJsonKey), isFalse);
      },
    );

    test(
      'decodeCapabilities decodes maxVideoFps, supportsOpticalStabilization, and supportsVideoStabilization, and IoVideoRecorderService preserves exposureTimeNsOverride',
      () async {
        final baseMap = <Object?, Object?>{
          HardwareCameraKey.hasCameraHardware: true,
          HardwareCameraKey.supportsRawSensor: true,
          HardwareCameraKey.deviceMake: _sampleDeviceMake,
          HardwareCameraKey.deviceModel: _sampleDeviceModel,
          HardwareCameraKey.cfaPattern: _sampleCfaPattern,
          HardwareCameraKey.sensorWidth: _probedSensorWidth,
          HardwareCameraKey.sensorHeight: _probedSensorHeight,
          HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
          HardwareCameraKey.sensorOrientationDegrees:
              _probedSensorOrientationDeg,
          HardwareCameraKey.rawResolutionMode: RawResolutionMode.standard.wire,
        };

        final defaultCaps = decodeCapabilities(baseMap);
        expect(defaultCaps.maxVideoFps, 0);
        expect(defaultCaps.supportsOpticalStabilization, isFalse);
        expect(defaultCaps.supportsVideoStabilization, isFalse);

        final proAvCaps = decodeCapabilities(<Object?, Object?>{
          ...baseMap,
          HardwareCameraKey.maxVideoFps: _probedMaxVideoFps60,
          HardwareCameraKey.supportsOpticalStabilization: true,
          HardwareCameraKey.supportsVideoStabilization: true,
        });
        expect(proAvCaps.maxVideoFps, _probedMaxVideoFps60);
        expect(proAvCaps.supportsOpticalStabilization, isTrue);
        expect(proAvCaps.supportsVideoStabilization, isTrue);

        Map<String, Object?>? capturedStartArgs;
        final recorder = IoVideoRecorderService(
          invokeRaw: (method, args) async {
            if (method == HardwareCameraMethod.startVideoRecording) {
              capturedStartArgs = Map<String, Object?>.of(args);
              return true;
            }
            return null;
          },
          invokeMap: (_, _) async => const <Object?, Object?>{},
          resolveCaptureCacheDir: () async => Directory.systemTemp,
          grabCurrentRgbFrame: () => null,
        );

        final started = await recorder.startVideoRecording(
          request: const VideoRecordingRequest(
            resolution: VideoResolutionPreset.fhd1080p,
            fps: VideoFrameRate.fps30,
            exposureTimeNsOverride: _shutter90DegAt30FpsNs,
          ),
          isStreaming: true,
          capabilities: proAvCaps,
          platform: HostCameraPlatform.android,
          driverOverride: null,
        );
        expect(started, isTrue);
        expect(recorder.lastAppliedVideoExposureTimeNs, _shutter90DegAt30FpsNs);
        expect(capturedStartArgs, isNotNull);
        expect(
          capturedStartArgs![HardwareCameraArg.exposureTimeNs],
          _shutter90DegAt30FpsNs,
        );
      },
    );
  });

  group('Track S71.7 — Structural Line-Count & Dead-Code Regression Gate', () {
    test(
      'All non-generated lib/**/*.dart and test/**/*.dart files stay < 1,200 lines, and retired symbols remain absent from lib/',
      () {
        final appRoot = _resolveFlutterAppRoot();
        final libFiles = _collectDartFiles(
          Directory('${appRoot.path}/lib'),
          skipGeneratedRust: true,
        );
        final testFiles = <File>[
          ..._collectDartFiles(Directory('${appRoot.path}/test')),
          ..._collectDartFiles(Directory('${appRoot.path}/integration_test')),
        ];
        expect(libFiles, isNotEmpty);
        expect(testFiles, isNotEmpty);

        final oversizedLib = <String>[];
        final retiredSymbolHits = <String>[];

        for (final file in libFiles) {
          final relPath = file.path
              .substring(appRoot.path.length + 1)
              .replaceAll(r'\', '/');
          final content = file.readAsStringSync();
          final lineCount =
              content.split('\n').length - (content.endsWith('\n') ? 1 : 0);
          if (lineCount > _maxNonGeneratedLibLines) {
            oversizedLib.add('$relPath ($lineCount lines)');
          }
          for (final symbol in _retiredLibSymbols) {
            if (RegExp('\\b${RegExp.escape(symbol)}\\b').hasMatch(content)) {
              retiredSymbolHits.add('$relPath references retired `$symbol`');
            }
          }
        }

        final oversizedTests = <String>[];
        for (final file in testFiles) {
          final relPath = file.path
              .substring(appRoot.path.length + 1)
              .replaceAll(r'\', '/');
          final content = file.readAsStringSync();
          final lineCount =
              content.split('\n').length - (content.endsWith('\n') ? 1 : 0);
          if (lineCount > _maxTestFileLines) {
            oversizedTests.add('$relPath ($lineCount lines)');
          }
        }

        expect(
          oversizedLib,
          isEmpty,
          reason:
              'Every non-generated lib/**/*.dart file must stay strictly < 1,200 lines',
        );
        expect(
          oversizedTests,
          isEmpty,
          reason:
              'Every test/**/*.dart and integration_test/**/*.dart file must stay strictly < 1,200 lines',
        );
        expect(
          retiredSymbolHits,
          isEmpty,
          reason:
              'Retired symbols and dead wrappers must remain absent in lib/',
        );
      },
    );
  });
}
