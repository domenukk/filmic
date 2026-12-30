import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/rust/api.dart' show HardwareLogSource;
import 'package:filmic/src/rust/api/ssot_recipe/edit_doc_api.dart' as rust_ssot;
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/video_recording_models.dart'
    show encodeRgb8ToBmp;
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const double _photoAContrast = 1.26;
const double _photoBExposureEv = -0.60;
const double _importedExposureEv = 1.15;
const double _importedContrast = 1.32;
const double _videoStartExposureEv = -0.50;
const double _videoEndExposureEv = 0.90;
const double _resetOverrideEv = 1.10;
const double _resetOverrideTempK = 7200.0;
const double _resetOverrideShadowLift = 0.35;
const double _darkFrameShadowLift = 0.42;
const int _darkSceneByte = 36;
const double _floatTolerance = 1e-3;
const int _videoThumbWidth = 32;
const int _videoThumbHeight = 24;
const int _videoClipFps = 24;
const Duration _videoClipDuration = Duration(seconds: 4);
const int _rgbChannels = 3;
const int _midGrayByte = 120;
const int _warmRedByte = 160;

Uint8List _syntheticVideoFrameBmp({int seedOffset = 0}) {
  final rgb = Uint8List(_videoThumbWidth * _videoThumbHeight * _rgbChannels);
  for (var i = 0; i < rgb.length; i += _rgbChannels) {
    rgb[i] = _warmRedByte + seedOffset;
    rgb[i + 1] = _midGrayByte;
    rgb[i + 2] = _midGrayByte - seedOffset;
  }
  return encodeRgb8ToBmp(
    rgbBytes: rgb,
    width: _videoThumbWidth,
    height: _videoThumbHeight,
  );
}

VideoRollItem _makeTestVideoClip({
  required String id,
  required FilmicStudioState baseState,
}) {
  final f0 = _syntheticVideoFrameBmp();
  final f1 = _syntheticVideoFrameBmp(seedOffset: 4);
  final f2 = _syntheticVideoFrameBmp(seedOffset: 8);
  return VideoRollItem(
    id: id,
    capturedAt: DateTime.utc(2026, 12, 2, 12),
    videoFilePath: '${Directory.systemTemp.path}/$id.mp4',
    fileStatus: VideoClipFileStatus.placeholder,
    posterBmpBytes: f0,
    recordedFrameBmps: <Uint8List>[f0, f1, f2],
    width: _videoThumbWidth,
    height: _videoThumbHeight,
    fps: _videoClipFps,
    duration: _videoClipDuration,
    droppedFrames: 0,
    is10BitLog: false,
    logSource: HardwareLogSource.none,
    logSourceLabel: 'SDR',
    stockId: FilmStockId.golden200,
    recipeSnapshot: baseState.filmStockCatalog
        .firstWhere((p) => p.id == FilmStockId.golden200)
        .recipe,
  );
}

Future<ProviderContainer> _createBenchContainerWithTwoPhotos(
  WidgetTester tester,
) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
    final ctrl = container.read(filmicStudioControllerProvider.notifier);
    ctrl.selectCaptureMode(CaptureMode.singleRawDng);

    // Photo A on Golden 200 with a distinctive contrast.
    ctrl.selectFilmStock(FilmStockId.golden200);
    final rA = container.read(filmicStudioControllerProvider).activeRecipe;
    ctrl.updateRecipe(rA.copyWith(contrast: _photoAContrast));
    await ctrl.triggerShutterCapture();
    await ctrl.waitForPendingCaptureFlushes();

    // Photo B on Tungsten 800T with a distinctive negative EV.
    ctrl.selectFilmStock(FilmStockId.tungsten800T);
    final rB = container.read(filmicStudioControllerProvider).activeRecipe;
    ctrl.updateRecipe(rB.copyWith(exposureCompensation: _photoBExposureEv));
    await ctrl.triggerShutterCapture();
    await ctrl.waitForPendingCaptureFlushes();

    // Switch live camera back to Chrome 64 so camera look differs from both photos.
    ctrl.selectFilmStock(FilmStockId.chrome64);
  });
  addTearDown(container.dispose);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S79.9 activeEditDocument state machine across all transitions', () {
    testWidgets(
      'Photo A modifier toggle -> finish(keepChanges: true) -> Photo B open & toggle never leaks Photo A recipe, and reopening Photo A restores persisted editDocument',
      (tester) async {
        final container = await _createBenchContainerWithTwoPhotos(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        // Give live camera its own Layer-3 modifier so we verify camera stash/restore too.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        final cameraDocBeforeEdit = container
            .read(filmicStudioControllerProvider)
            .activeEditDocument;
        expect(cameraDocBeforeEdit, isNotNull);

        // Roll is newest-first: index 0 = Photo B, index 1 = Photo A.
        final rollBefore = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(rollBefore.length, equals(2));
        final photoBId = rollBefore[0].id;
        final photoAId = rollBefore[1].id;
        expect(rollBefore[0].stockPreset.id, equals(FilmStockId.tungsten800T));
        expect(rollBefore[1].stockPreset.id, equals(FilmStockId.golden200));

        // Open Photo A in Film Lab: camera's activeEditDocument must not leak into Photo A.
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNull,
        );

        // Add a disabled StripToZero filmGrain modifier on Photo A (only representable in
        // CapturedFrameRecord.editDocument, not reconstructible from flat recipeSnapshot alone).
        expect(ctrl.applyInlineModifierSpec('grain:strip'), isTrue);
        final grainMod = container
            .read(filmicStudioControllerProvider)
            .activeModifiers
            .singleWhere((m) => m.kind == ModifierKind.filmGrain);
        expect(ctrl.toggleModifierById(grainMod.id), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeModifiers
              .singleWhere((m) => m.kind == ModifierKind.filmGrain)
              .enabled,
          isFalse,
        );

        // Finish Photo A keeping changes -> camera activeEditDocument is restored and
        // Photo A's CapturedFrameRecord.editDocument persists the disabled StripToZero modifier.
        await tester.runAsync(() async {
          ctrl.finishPhotoEdit(keepChanges: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        final cameraAfterFinish = container.read(
          filmicStudioControllerProvider,
        );
        expect(cameraAfterFinish.activeStockId, equals(FilmStockId.chrome64));
        expect(
          cameraAfterFinish.activeEditDocument,
          equals(cameraDocBeforeEdit),
        );
        final savedPhotoA = cameraAfterFinish.capturedRoll.singleWhere(
          (r) => r.id == photoAId,
        );
        expect(savedPhotoA.editDocument, isNotNull);
        expect(
          savedPhotoA.editDocument!.modifiers
              .singleWhere((m) => m.kind == ModifierKind.filmGrain)
              .blendMode,
          equals(ModifierBlendMode.stripToZero),
        );

        // Open Photo B (which has editDocument == null): activeEditDocument must be null,
        // and toggling a modifier on Photo B must preserve Photo B's stock & EV (not Photo A's!).
        final photoBIndex = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .indexWhere((r) => r.id == photoBId);
        ctrl
          ..selectCapturedFrame(photoBIndex)
          ..openSelectedPhotoInFilmLab();
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNull,
        );
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        final photoBAfterToggle = container.read(
          filmicStudioControllerProvider,
        );
        expect(
          photoBAfterToggle.activeRecipe.filmStock,
          equals(FilmStockId.tungsten800T),
        );
        expect(
          photoBAfterToggle.activeRecipe.exposureCompensation,
          closeTo(_photoBExposureEv, _floatTolerance),
        );
        ctrl.finishPhotoEdit(keepChanges: false);

        // Re-open Photo A: persisted CapturedFrameRecord.editDocument must be loaded directly.
        final photoAIndex = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .indexWhere((r) => r.id == photoAId);
        ctrl
          ..selectCapturedFrame(photoAIndex)
          ..openSelectedPhotoInFilmLab();
        final reopenedPhotoA = container.read(filmicStudioControllerProvider);
        expect(reopenedPhotoA.activeEditDocument, isNotNull);
        final restoredGrain = reopenedPhotoA.activeModifiers.singleWhere(
          (m) => m.kind == ModifierKind.filmGrain,
        );
        expect(restoredGrain.enabled, isFalse);
        expect(restoredGrain.blendMode, equals(ModifierBlendMode.stripToZero));
      },
    );

    testWidgets(
      'revertPhotoEdit and finishPhotoEdit(keepChanges: false) restore pre-edit photo and camera activeEditDocument cleanly',
      (tester) async {
        final container = await _createBenchContainerWithTwoPhotos(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        // Set a camera modifier before entering Film Lab.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.opticalMist), isTrue);
        final cameraDoc = container
            .read(filmicStudioControllerProvider)
            .activeEditDocument;
        expect(cameraDoc, isNotNull);

        // First edit Photo A and save a FilmGrain modifier onto its record.
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        await tester.runAsync(() async {
          ctrl.finishPhotoEdit(keepChanges: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        final photoAInitialDoc = container
            .read(filmicStudioControllerProvider)
            .capturedRoll[1]
            .editDocument;
        expect(photoAInitialDoc, isNotNull);

        // Re-open Photo A, add an extra Halation modifier, then revertPhotoEdit ->
        // Photo A's activeEditDocument must revert to photoAInitialDoc (no Halation).
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.halation), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeModifiers
              .any((m) => m.kind == ModifierKind.halation),
          isTrue,
        );
        ctrl.revertPhotoEdit();
        final afterRevert = container.read(filmicStudioControllerProvider);
        expect(afterRevert.activeEditDocument, equals(photoAInitialDoc));
        expect(
          afterRevert.activeModifiers.any(
            (m) => m.kind == ModifierKind.halation,
          ),
          isFalse,
        );

        // Add Halation again and finishPhotoEdit(keepChanges: false) ->
        // Photo A keeps photoAInitialDoc and live camera restores cameraDoc.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.halation), isTrue);
        ctrl.finishPhotoEdit(keepChanges: false);
        final afterCancel = container.read(filmicStudioControllerProvider);
        expect(afterCancel.activeEditDocument, equals(cameraDoc));
        expect(
          afterCancel.capturedRoll[1].editDocument,
          equals(photoAInitialDoc),
        );
      },
    );

    testWidgets(
      'applyImportedRecipeToEditor clears activeEditDocument so subsequent modifier toggle preserves the imported recipe',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        const bridge = FilmicBridgeService();

        // Populate activeEditDocument with a modifier before importing.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.halation), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNotNull,
        );

        // Import a flat .filmic JSON recipe with distinct stock, EV, and contrast.
        final importedRecipe = bridge
            .presetForStock(FilmStockId.tungsten800T)
            .recipe
            .copyWith(
              name: 'Imported Night Tungsten',
              exposureCompensation: _importedExposureEv,
              contrast: _importedContrast,
            );
        final importedJson = bridge.toJson(importedRecipe);
        expect(ctrl.importRecipeDeepLinkOrJson(importedJson), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNull,
        );

        // Follow-up modifier toggle must compile from the imported recipe, never the stale pre-import doc.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        final afterToggle = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(afterToggle.filmStock, equals(FilmStockId.tungsten800T));
        expect(
          afterToggle.exposureCompensation,
          closeTo(_importedExposureEv, _floatTolerance),
        );
        expect(
          afterToggle.contrast,
          closeTo(_importedContrast, _floatTolerance),
        );
      },
    );

    testWidgets(
      'live-camera setMonoContrastFilter resyncs activeEditDocument so subsequent modifier toggle preserves the mono filter',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        // Monochrome live-camera stock branch.
        ctrl.selectFilmStock(FilmStockId.classicBw);
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNotNull,
        );

        ctrl.setMonoContrastFilter(MonoContrastGlassFilter.red);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .monoContrastFilter,
          equals(MonoContrastFilter.red),
        );
        final compiledAfterMono = rust_ssot.compilePhotoEditDocument(
          doc: container
              .read(filmicStudioControllerProvider)
              .activeEditDocument!,
        );
        expect(
          compiledAfterMono.monoContrastFilter,
          equals(MonoContrastFilter.red),
        );

        // Follow-up modifier toggle must keep the Red mono filter!
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .monoContrastFilter,
          equals(MonoContrastFilter.red),
        );

        // Non-monochrome live-camera stock branch.
        ctrl.selectFilmStock(FilmStockId.golden200);
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        ctrl.setMonoContrastFilter(MonoContrastGlassFilter.orange);
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .monoContrastFilter,
          equals(MonoContrastFilter.orange),
        );
      },
    );

    testWidgets(
      'evaluateVideoGradeTimeline scrub resyncs activeEditDocument so subsequent modifier toggle preserves the scrubbed keyframe recipe',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final clip = _makeTestVideoClip(
          id: 'vid-s79-9-edit-doc',
          baseState: container.read(filmicStudioControllerProvider),
        );
        ctrl
          ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
          ..selectVideoClip(clip.id)
          ..openSelectedPhotoInFilmLab();

        // Pin keyframe 0 at t=0.0 (-0.50 EV) and keyframe 1 at t=1.0 (+0.90 EV).
        ctrl.seekVideoEditPreviewTimeMs(0);
        final baseRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        ctrl
          ..updateRecipe(
            baseRecipe.copyWith(exposureCompensation: _videoStartExposureEv),
          )
          ..toggleVideoGradeKeyframeAtCurrentFrame()
          ..seekVideoEditPreviewTimeMs(_videoClipDuration.inMilliseconds)
          ..updateRecipe(
            baseRecipe.copyWith(exposureCompensation: _videoEndExposureEv),
          )
          ..toggleVideoGradeKeyframeAtCurrentFrame();

        // Populate activeEditDocument while parked at t=1.0 (+0.90 EV).
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNotNull,
        );

        // Scrub to midpoint t=0.5 -> smoothstep(0.5) = 0.5 -> EV = +0.20.
        ctrl.scrubVideoPreviewFraction(0.5);
        const expectedMidEv =
            (_videoStartExposureEv + _videoEndExposureEv) * 0.5;
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(expectedMidEv, _floatTolerance),
        );

        // Follow-up modifier toggle must preserve the scrubbed midpoint EV (+0.20),
        // not rewind back to t=1.0 (+0.90 EV)!
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(expectedMidEv, _floatTolerance),
        );
      },
    );

    testWidgets(
      'selectFilmStock with modifier-empty activeEditDocument (Auto-Solve or add+remove) clears activeEditDocument so next modifier toggle never rewinds EV/WB/Layer-1',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
          await selectCalibrationBench(container);
        });
        addTearDown(container.dispose);

        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        const bridge = FilmicBridgeService();
        final tungstenDefault = bridge
            .presetForStock(FilmStockId.tungsten800T)
            .recipe;
        final chromeDefault = bridge
            .presetForStock(FilmStockId.chrome64)
            .recipe;

        // Path 1: Layer-1 Auto-Solve produces a non-null, modifier-empty activeEditDocument.
        final darkRgb =
            Uint8List(_videoThumbWidth * _videoThumbHeight * _rgbChannels)
              ..fillRange(
                0,
                _videoThumbWidth * _videoThumbHeight * _rgbChannels,
                _darkSceneByte,
              );
        final darkBmp = encodeRgb8ToBmp(
          rgbBytes: darkRgb,
          width: _videoThumbWidth,
          height: _videoThumbHeight,
        );
        ctrl.selectFilmStock(FilmStockId.golden200);
        await tester.runAsync(() async {
          final solved = await ctrl.runLayer1AutoSolve(
            AutoSolveKind.tone,
            explicitPhotoBytes: darkBmp,
          );
          expect(solved, isNotNull);
        });
        final afterSolve = container.read(filmicStudioControllerProvider);
        expect(afterSolve.activeEditDocument, isNotNull);
        expect(afterSolve.activeEditDocument!.modifiers, isEmpty);

        // Switching stock with no active modifiers resets Layer-1 shadowLift/EV/WB
        // to the target stock default; activeEditDocument must be cleared so the next
        // modifier toggle never rewinds back to the solved pre-switch Layer-1 values.
        ctrl.selectFilmStock(
          FilmStockId.tungsten800T,
          preserveExposureCompensation: false,
        );
        final afterSwitchFromSolve = container.read(
          filmicStudioControllerProvider,
        );
        expect(afterSwitchFromSolve.activeEditDocument, isNull);
        final expectedEvAfterSwitch =
            afterSwitchFromSolve.activeRecipe.exposureCompensation;
        final expectedShadowAfterSwitch =
            afterSwitchFromSolve.activeRecipe.shadowLift;
        expect(
          expectedEvAfterSwitch,
          closeTo(tungstenDefault.defaultExposureEv, _floatTolerance),
        );
        expect(
          expectedShadowAfterSwitch,
          closeTo(tungstenDefault.shadowLift, _floatTolerance),
        );

        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        final afterToggleFromSolve = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          afterToggleFromSolve.exposureCompensation,
          closeTo(expectedEvAfterSwitch, _floatTolerance),
        );
        expect(
          afterToggleFromSolve.shadowLift,
          closeTo(expectedShadowAfterSwitch, _floatTolerance),
        );

        // Path 2: Add + remove a Layer-3 modifier leaves non-null, modifier-empty activeEditDocument
        // carrying a customized Layer-1 shadowLift; a non-reset stock switch must clear it.
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(shadowLift: _darkFrameShadowLift),
        );
        final existingVignette = container
            .read(filmicStudioControllerProvider)
            .activeModifiers
            .singleWhere((m) => m.kind == ModifierKind.vignette);
        expect(ctrl.removeModifierById(existingVignette.id), isTrue);
        final afterRemove = container.read(filmicStudioControllerProvider);
        expect(afterRemove.activeEditDocument, isNotNull);
        expect(afterRemove.activeEditDocument!.modifiers, isEmpty);

        ctrl.selectFilmStock(FilmStockId.chrome64);
        final afterPlainSwitch = container.read(filmicStudioControllerProvider);
        expect(afterPlainSwitch.activeEditDocument, isNull);
        expect(
          afterPlainSwitch.activeRecipe.shadowLift,
          closeTo(chromeDefault.shadowLift, _floatTolerance),
        );
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .shadowLift,
          closeTo(chromeDefault.shadowLift, _floatTolerance),
        );
      },
    );

    testWidgets(
      'resetRecipeToActiveStockDefault with active Layer-3 modifiers and Layer-1 overrides resets activeRecipe and clears activeEditDocument & modifiersBypassed',
      (tester) async {
        final container = await _createBenchContainerWithTwoPhotos(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        const bridge = FilmicBridgeService();

        // 1. Live camera reset with Layer-1 EV/WB/shadow overrides + modifiers + bypass.
        ctrl.selectFilmStock(FilmStockId.golden200);
        final goldenDefault = bridge
            .presetForStock(FilmStockId.golden200)
            .recipe;
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                exposureCompensation: _resetOverrideEv,
                smartAwb: false,
                temperature: _resetOverrideTempK,
                shadowLift: _resetOverrideShadowLift,
              ),
        );
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.halation), isTrue);
        ctrl.toggleBypassAllModifiers();
        expect(
          container.read(filmicStudioControllerProvider).modifiersBypassed,
          isTrue,
        );
        expect(
          container.read(filmicStudioControllerProvider).activeModifiers,
          isNotEmpty,
        );

        ctrl.resetRecipeToActiveStockDefault();
        final afterLiveReset = container.read(filmicStudioControllerProvider);
        expect(afterLiveReset.activeEditDocument, isNull);
        expect(afterLiveReset.activeModifiers, isEmpty);
        expect(afterLiveReset.modifiersBypassed, isFalse);
        expect(afterLiveReset.hasManualEvOverride, isFalse);
        expect(afterLiveReset.hasManualWbOverride, isFalse);
        expect(
          afterLiveReset.activeRecipe.exposureCompensation,
          closeTo(goldenDefault.defaultExposureEv, _floatTolerance),
        );
        expect(
          afterLiveReset.activeRecipe.smartAwb,
          equals(goldenDefault.smartAwb),
        );
        expect(
          afterLiveReset.activeRecipe.temperature,
          closeTo(goldenDefault.temperature, _floatTolerance),
        );
        expect(
          afterLiveReset.activeRecipe.shadowLift,
          closeTo(goldenDefault.shadowLift, _floatTolerance),
        );

        // 2. Film Lab photo-grading reset with Layer-1 overrides + active modifiers + bypass.
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        final photoStockDefault = bridge
            .presetForStock(
              container.read(filmicStudioControllerProvider).activeStockId,
            )
            .recipe;
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                exposureCompensation: _resetOverrideEv,
                smartAwb: false,
                temperature: _resetOverrideTempK,
                shadowLift: _resetOverrideShadowLift,
              ),
        );
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        ctrl.toggleBypassAllModifiers();
        expect(
          container.read(filmicStudioControllerProvider).modifiersBypassed,
          isTrue,
        );

        ctrl.resetRecipeToActiveStockDefault();
        final afterPhotoReset = container.read(filmicStudioControllerProvider);
        expect(afterPhotoReset.activeEditDocument, isNull);
        expect(afterPhotoReset.activeModifiers, isEmpty);
        expect(afterPhotoReset.modifiersBypassed, isFalse);
        expect(
          afterPhotoReset.activeRecipe.exposureCompensation,
          closeTo(photoStockDefault.defaultExposureEv, _floatTolerance),
        );
        expect(
          afterPhotoReset.activeRecipe.temperature,
          closeTo(photoStockDefault.temperature, _floatTolerance),
        );
        expect(
          afterPhotoReset.activeRecipe.shadowLift,
          closeTo(photoStockDefault.shadowLift, _floatTolerance),
        );
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.opticalMist), isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(photoStockDefault.defaultExposureEv, _floatTolerance),
        );
        ctrl.finishPhotoEdit(keepChanges: false);
      },
    );

    testWidgets(
      'pasteLookToSelectedCapture and pasteLookToCaptures clear CapturedFrameRecord.editDocument so reopening never reverts to pre-paste look',
      (tester) async {
        final container = await _createBenchContainerWithTwoPhotos(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final roll = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        final photoBId = roll[0].id;
        final photoAId = roll[1].id;

        // Persist a Layer-3 editDocument onto Photo A (Golden 200 + disabled grain:strip).
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.applyInlineModifierSpec('grain:strip'), isTrue);
        await tester.runAsync(() async {
          ctrl.finishPhotoEdit(keepChanges: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .singleWhere((r) => r.id == photoAId)
              .editDocument,
          isNotNull,
        );

        // Copy Photo B's Tungsten 800T look and paste onto Photo A via pasteLookToSelectedCapture.
        final photoBIdx = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .indexWhere((r) => r.id == photoBId);
        ctrl.selectCapturedFrame(photoBIdx);
        expect(ctrl.copySelectedCaptureLook(), isTrue);

        final photoAIdx = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .indexWhere((r) => r.id == photoAId);
        ctrl.selectCapturedFrame(photoAIdx);
        await tester.runAsync(() async {
          expect(await ctrl.pasteLookToSelectedCapture(), isTrue);
          await ctrl.waitForPendingCaptureFlushes();
        });

        final photoAAfterSinglePaste = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .singleWhere((r) => r.id == photoAId);
        expect(
          photoAAfterSinglePaste.stockPreset.id,
          equals(FilmStockId.tungsten800T),
        );
        expect(photoAAfterSinglePaste.editDocument, isNull);

        // Re-open Photo A and toggle a modifier: must keep pasted Tungsten 800T, not Golden 200!
        ctrl
          ..selectCapturedFrame(photoAIdx)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.filmStock,
          equals(FilmStockId.tungsten800T),
        );
        await tester.runAsync(() async {
          ctrl.finishPhotoEdit(keepChanges: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .singleWhere((r) => r.id == photoAId)
              .editDocument,
          isNotNull,
        );

        // Batch pasteLookToCaptures must also clear editDocument.
        await tester.runAsync(() async {
          expect(await ctrl.pasteLookToCaptures(<String>[photoAId]), equals(1));
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .singleWhere((r) => r.id == photoAId)
              .editDocument,
          isNull,
        );
      },
    );

    testWidgets(
      'savePhotoEditAsNewRender writes edited activeEditDocument without corrupting parent, and duplicateCaptureAsNewRender clears on stockOverride while preserving without override',
      (tester) async {
        final container = await _createBenchContainerWithTwoPhotos(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final photoAId = container
            .read(filmicStudioControllerProvider)
            .capturedRoll[1]
            .id;

        // Give Photo A an initial persisted editDocument with filmGrain only.
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        await tester.runAsync(() async {
          ctrl.finishPhotoEdit(keepChanges: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        final parentDocBefore = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .singleWhere((r) => r.id == photoAId)
            .editDocument;
        expect(parentDocBefore, isNotNull);

        // Re-open Photo A, add halation, and savePhotoEditAsNewRender.
        final photoAIdx = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .indexWhere((r) => r.id == photoAId);
        ctrl
          ..selectCapturedFrame(photoAIdx)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.halation), isTrue);
        final editedSessionDoc = container
            .read(filmicStudioControllerProvider)
            .activeEditDocument;
        expect(editedSessionDoc, isNotNull);
        expect(
          editedSessionDoc!.modifiers.any(
            (m) => m.kind == ModifierKind.halation,
          ),
          isTrue,
        );

        CapturedFrameRecord? savedRender;
        await tester.runAsync(() async {
          savedRender = await ctrl.savePhotoEditAsNewRender();
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(savedRender, isNotNull);
        final rollAfterSave = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        final parentAfterSave = rollAfterSave.singleWhere(
          (r) => r.id == photoAId,
        );
        final childAfterSave = rollAfterSave.singleWhere(
          (r) => r.id == savedRender!.id,
        );
        expect(parentAfterSave.editDocument, equals(parentDocBefore));
        expect(
          parentAfterSave.editDocument!.modifiers.any(
            (m) => m.kind == ModifierKind.halation,
          ),
          isFalse,
        );
        expect(childAfterSave.editDocument, equals(editedSessionDoc));

        // duplicateCaptureAsNewRender with stockOverride clears editDocument;
        // duplicateCaptureAsNewRender without stockOverride preserves baseRecord.editDocument.
        CapturedFrameRecord? stockDup;
        CapturedFrameRecord? plainDup;
        await tester.runAsync(() async {
          stockDup = await ctrl.duplicateCaptureAsNewRender(
            sourceRenderId: childAfterSave.id,
            stockOverride: FilmStockId.chrome64,
          );
          plainDup = await ctrl.duplicateCaptureAsNewRender(
            sourceRenderId: childAfterSave.id,
          );
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(stockDup, isNotNull);
        expect(plainDup, isNotNull);
        final rollAfterDups = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        final stockDupRecord = rollAfterDups.singleWhere(
          (r) => r.id == stockDup!.id,
        );
        final plainDupRecord = rollAfterDups.singleWhere(
          (r) => r.id == plainDup!.id,
        );
        expect(stockDupRecord.stockPreset.id, equals(FilmStockId.chrome64));
        expect(stockDupRecord.editDocument, isNull);
        expect(plainDupRecord.editDocument, equals(editedSessionDoc));

        // Opening stockDupRecord and toggling a modifier stays on Chrome 64.
        final stockDupIdx = rollAfterDups.indexWhere(
          (r) => r.id == stockDupRecord.id,
        );
        ctrl
          ..selectCapturedFrame(stockDupIdx)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.vignette), isTrue);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.filmStock,
          equals(FilmStockId.chrome64),
        );
        ctrl.finishPhotoEdit(keepChanges: false);

        // Opening parent with non-null editDocument, resetting to clear activeEditDocument,
        // and calling savePhotoEditAsNewRender must clear editDocument on the new render
        // while keeping the parent's editDocument intact.
        final parentIdx = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .indexWhere((r) => r.id == photoAId);
        ctrl
          ..selectCapturedFrame(parentIdx)
          ..openSelectedPhotoInFilmLab()
          ..resetRecipeToActiveStockDefault();
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNull,
        );
        CapturedFrameRecord? clearedRender;
        await tester.runAsync(() async {
          clearedRender = await ctrl.savePhotoEditAsNewRender();
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(clearedRender, isNotNull);
        final rollAfterClearSave = container
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(
          rollAfterClearSave
              .singleWhere((r) => r.id == clearedRender!.id)
              .editDocument,
          isNull,
        );
        expect(
          rollAfterClearSave.singleWhere((r) => r.id == photoAId).editDocument,
          equals(parentDocBefore),
        );
      },
    );

    testWidgets(
      'redevelopCaptureById(useActiveRecipe: true) syncs/clears editDocument and toggleCaptureRollCharacterFresh clears stale editDocument',
      (tester) async {
        final container = await _createBenchContainerWithTwoPhotos(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final photoAId = container
            .read(filmicStudioControllerProvider)
            .capturedRoll[1]
            .id;

        // Persist an editDocument onto Photo A.
        ctrl
          ..selectCapturedFrame(1)
          ..openSelectedPhotoInFilmLab();
        expect(ctrl.applyInlineModifierSpec('grain:strip'), isTrue);
        await tester.runAsync(() async {
          ctrl.finishPhotoEdit(keepChanges: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .singleWhere((r) => r.id == photoAId)
              .editDocument,
          isNotNull,
        );

        // Live camera switches cleanly to Tungsten 800T with activeEditDocument == null ->
        // redevelopCaptureById(useActiveRecipe: true) must clear Photo A's stale editDocument.
        ctrl.selectFilmStock(
          FilmStockId.tungsten800T,
          preserveExposureCompensation: false,
        );
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNull,
        );
        await tester.runAsync(() async {
          await ctrl.redevelopCaptureById(photoAId, useActiveRecipe: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        final afterClearRedev = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .singleWhere((r) => r.id == photoAId);
        expect(
          afterClearRedev.stockPreset.id,
          equals(FilmStockId.tungsten800T),
        );
        expect(afterClearRedev.editDocument, isNull);

        // Live camera adds a Layer-3 modifier -> redevelopCaptureById(useActiveRecipe: true)
        // must write activeEditDocument onto Photo A.
        expect(ctrl.toggleOrAddModifierKind(ModifierKind.opticalMist), isTrue);
        final activeDoc = container
            .read(filmicStudioControllerProvider)
            .activeEditDocument;
        expect(activeDoc, isNotNull);
        await tester.runAsync(() async {
          await ctrl.redevelopCaptureById(photoAId, useActiveRecipe: true);
          await ctrl.waitForPendingCaptureFlushes();
        });
        final afterApplyRedev = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .singleWhere((r) => r.id == photoAId);
        expect(afterApplyRedev.editDocument, equals(activeDoc));

        // Archive redevelop via toggleCaptureRollCharacterFresh must clear stale editDocument.
        await tester.runAsync(() async {
          await ctrl.toggleCaptureRollCharacterFresh(photoAId);
          await ctrl.waitForPendingCaptureFlushes();
        });
        final afterArchiveRedev = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .singleWhere((r) => r.id == photoAId);
        expect(afterArchiveRedev.editDocument, isNull);
      },
    );
  });
}
