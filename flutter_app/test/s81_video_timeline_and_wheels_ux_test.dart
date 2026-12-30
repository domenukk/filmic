import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart' show FilmicBridgeService;
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/darkroom/darkroom_stack_variant_labels.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 's81_video_tilt_and_motion_ux_test.dart' hide main;
import 'test_support.dart';

const Size _compactPhoneViewport = Size(320.0, 690.0);
const Size _standardPhoneViewport = Size(411.0, 797.0);
const Size _desktopViewport = Size(1104.0, 920.0);
const Duration _pumpStep = Duration(milliseconds: 60);
const Duration _clipDuration = Duration(milliseconds: 4000);
const int _clipWidth = 640;
const int _clipHeight = 480;
const int _clipFps = 30;
const int _trimStartMs = 500;
const int _trimEndMs = 3500;
const int _developedFramesStub = 90;
const int _developElapsedMsStub = 40;
const double _startHorizonDeg = -5.0;
const double _endHorizonDeg = 5.0;
const double _editedHorizonDeg = 3.5;
const double _startPitch = -0.20;
const double _endPitch = 0.20;
const double _endYaw = -0.30;
const double _targetPinchZoom = 1.6;
const double _targetPanX = 0.30;
const double _targetPanY = -0.20;
const double _playbackSpeedFast = 1.5;
const double _pinchHalfSpanStart = 50.0;
const double _pinchHalfSpanEngage = 70.0;
const double _floatTolerance = 1e-2;
const double _exactLerpTolerance = 1e-5;
const double _stockIntensityStart = 0.20;
const double _stockIntensityEnd = 0.90;
const double _solarThresholdStart = 0.25;
const double _solarThresholdEnd = 0.75;
const double _solarIntensityEnd = 0.60;
const double _captureSharpeningEnd = 0.50;
const double _dirCouplerEnd = 0.70;
const double _moireSuppressionEnd = 0.40;
const double _lensShadingStart = 0.10;
const double _lensShadingEnd = 0.50;
const double _blackLevelStart = 0.01;
const double _blackLevelEnd = 0.05;
const double _dpcThresholdStart = 0.02;
const double _dpcThresholdEnd = 0.14;
const double _gicThresholdStart = 0.04;
const double _gicThresholdEnd = 0.20;
const double _faceWeightStart = 0.20;
const double _faceWeightEnd = 0.80;
const double _wheelTargetHueDeg = 215.0;
const double _wheelWrapStartHueDeg = 350.0;
const double _wheelWrapEndHueDeg = 10.0;
const double _wheelTargetSat = 0.64;
const double _wheelShadowLumaEnd = -0.18;
const double _wheelMidLumaEnd = 0.12;
const double _wheelHighlightLumaEnd = 0.22;
const List<int> _mp4HeaderStub = <int>[0, 0, 0, 20, 0x66, 0x74, 0x79, 0x70];

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group(
    'Wave S81: video timeline envelope, versions disambiguation, recipe lerp & gesture cleanup',
    () {
      test(
        'finishPhotoEdit and developSelectedLogVideoClip forward full VideoGradeTimelineEnvelope JSON across platform channel',
        () async {
          TestWidgetsFlutterBinding.ensureInitialized();
          final tempDir = Directory.systemTemp.createTempSync(
            'filmic_s81_video_dev_',
          );
          addTearDown(() => tempDir.deleteSync(recursive: true));
          final sourceFile = File('${tempDir.path}/log_clip.mp4')
            ..writeAsBytesSync(_mp4HeaderStub);

          final developVideoRecipePayloads = <String>[];
          final developLogRecipePayloads = <String>[];
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(
                const MethodChannel(HardwareCameraChannelName.methods),
                (call) async {
                  if (call.method ==
                      HardwareCameraMethod.developVideoClip.wire) {
                    final args = Map<Object?, Object?>.from(
                      call.arguments as Map,
                    );
                    developVideoRecipePayloads.add(
                      args[HardwareCameraArg.recipeJson] as String,
                    );
                    final outPath =
                        args[HardwareCameraArg.outputClipPath] as String;
                    File(outPath).writeAsBytesSync(_mp4HeaderStub);
                    return <Object?, Object?>{
                      HardwareCameraKey.videoFilePath: outPath,
                      HardwareCameraKey.developedFrames: _developedFramesStub,
                      HardwareCameraKey.developElapsedMs: _developElapsedMsStub,
                    };
                  }
                  if (call.method ==
                      HardwareCameraMethod.developLogVideoClip.wire) {
                    final args = Map<Object?, Object?>.from(
                      call.arguments as Map,
                    );
                    developLogRecipePayloads.add(
                      args[HardwareCameraArg.recipeJson] as String,
                    );
                    final outPath =
                        args[HardwareCameraArg.outputClipPath] as String;
                    File(outPath).writeAsBytesSync(_mp4HeaderStub);
                    return <Object?, Object?>{
                      HardwareCameraKey.videoFilePath: outPath,
                      HardwareCameraKey.posterBmpBytes: Uint8List(0),
                      HardwareCameraKey.width: _clipWidth,
                      HardwareCameraKey.height: _clipHeight,
                      HardwareCameraKey.fps: _clipFps,
                      HardwareCameraKey.durationMs:
                          _clipDuration.inMilliseconds,
                      HardwareCameraKey.droppedFrames: 0,
                      HardwareCameraKey.orientationDegrees: 0,
                      HardwareCameraKey.is10BitLog: false,
                      HardwareCameraKey.logSource: HardwareLogSource.none.wire,
                    };
                  }
                  if (call.method ==
                      HardwareCameraMethod.extractVideoScrubFrames.wire) {
                    return <Object?, Object?>{
                      HardwareCameraKey.scrubFrameBmps: const <Uint8List>[],
                    };
                  }
                  if (call.method ==
                      HardwareCameraMethod.extractVideoFrameAtMs.wire) {
                    return <Object?, Object?>{
                      HardwareCameraKey.frameBmpBytes: Uint8List(0),
                    };
                  }
                  if (call.method ==
                      HardwareCameraMethod.videoDevelopProgress.wire) {
                    return <Object?, Object?>{
                      HardwareCameraKey.developProgress: 0.5,
                    };
                  }
                  return true;
                },
              );
          addTearDown(() {
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
                .setMockMethodCallHandler(
                  const MethodChannel(HardwareCameraChannelName.methods),
                  null,
                );
          });

          final container = createTestContainer(
            installCameraMock: false,
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWith(
                (ref) => CrossPlatformCameraService(
                  controllerOverride: PlatformWebCameraController(
                    platformOverride: HostCameraPlatform.android,
                  ),
                ),
              ),
            ],
          );
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          final baseState = container.read(filmicStudioControllerProvider);
          final logClip = makeS81TestVideoClip(
            id: 'vid-log-env',
            baseState: baseState,
            filePath: sourceFile.path,
            fileStatus: VideoClipFileStatus.recorded,
            is10BitLog: true,
            logSource: HardwareLogSource.appleLog,
          );

          ctrl
            ..seedVideoRollItemsForTest(<VideoRollItem>[logClip])
            ..selectVideoClip(logClip.id)
            ..openSelectedPhotoInFilmLab()
            ..seekVideoEditPreviewTimeMs(0)
            ..updateRecipe(
              container
                  .read(filmicStudioControllerProvider)
                  .activeRecipe
                  .withHorizonRollDeg(_startHorizonDeg)
                  .withKeystonePitch(_startPitch),
            )
            ..toggleVideoGradeKeyframeAtCurrentFrame()
            ..seekVideoEditPreviewTimeMs(_clipDuration.inMilliseconds)
            ..setVideoReframe(
              cropZoom: _targetPinchZoom,
              panX: _targetPanX,
              panY: _targetPanY,
            )
            ..updateRecipe(
              container
                  .read(filmicStudioControllerProvider)
                  .activeRecipe
                  .withHorizonRollDeg(_endHorizonDeg)
                  .withKeystonePitch(_endPitch)
                  .withKeystoneYaw(_endYaw),
            )
            ..toggleVideoGradeKeyframeAtCurrentFrame()
            ..setVideoTrimStartMs(_trimStartMs)
            ..setVideoTrimEndMs(_trimEndMs)
            ..setVideoPlaybackSpeed(_playbackSpeedFast)
            ..finishPhotoEdit(keepChanges: true);

          await Future<void>.delayed(_pumpStep);
          expect(developVideoRecipePayloads, isNotEmpty);

          void verifyEnvelopeJson(String rawJson) {
            final map = jsonDecode(rawJson) as Map<String, Object?>;
            expect(
              map[VideoGradeKeyframeJsonKeys.videoTrimStartMs],
              equals(_trimStartMs),
            );
            expect(
              map[VideoGradeKeyframeJsonKeys.videoTrimEndMs],
              equals(_trimEndMs),
            );
            expect(
              map[VideoGradeKeyframeJsonKeys.videoSourceDurationMs],
              equals(_clipDuration.inMilliseconds),
            );
            expect(
              (map[VideoGradeKeyframeJsonKeys.videoPlaybackSpeed]! as num)
                  .toDouble(),
              closeTo(_playbackSpeedFast, _floatTolerance),
            );
            final kfs =
                map[VideoGradeKeyframeJsonKeys.videoGradeKeyframes]!
                    as List<Object?>;
            expect(kfs.length, equals(2));
            final kf0 = kfs.first! as Map<String, Object?>;
            final kf1 = kfs.last! as Map<String, Object?>;
            final r0 =
                kf0[VideoGradeKeyframeJsonKeys.recipe]! as Map<String, Object?>;
            final r1 =
                kf1[VideoGradeKeyframeJsonKeys.recipe]! as Map<String, Object?>;
            expect(
              (r0['horizon_roll_deg']! as num).toDouble(),
              closeTo(_startHorizonDeg, _floatTolerance),
            );
            expect(
              (r1['horizon_roll_deg']! as num).toDouble(),
              closeTo(_endHorizonDeg, _floatTolerance),
            );
            expect(
              (r1['keystone_pitch']! as num).toDouble(),
              closeTo(_endPitch, _floatTolerance),
            );
            expect(
              (r1['keystone_yaw']! as num).toDouble(),
              closeTo(_endYaw, _floatTolerance),
            );
            expect(
              (kf1[VideoGradeKeyframeJsonKeys.cropZoom]! as num).toDouble(),
              closeTo(_targetPinchZoom, _floatTolerance),
            );
            expect(
              (kf1[VideoGradeKeyframeJsonKeys.panX]! as num).toDouble(),
              closeTo(_targetPanX, _floatTolerance),
            );
            expect(
              (kf1[VideoGradeKeyframeJsonKeys.panY]! as num).toDouble(),
              closeTo(_targetPanY, _floatTolerance),
            );
          }

          verifyEnvelopeJson(developVideoRecipePayloads.last);

          // Also verify standalone developSelectedLogVideoClip forwards full envelope!
          final developed = await ctrl.developSelectedLogVideoClip(
            clipId: logClip.id,
          );
          expect(developed, isNotNull);
          expect(developLogRecipePayloads, isNotEmpty);
          verifyEnvelopeJson(developLogRecipePayloads.last);
        },
      );

      testWidgets(
        'Darkroom Versions bar disambiguates tilted siblings, GrainAndOpticsPanel has 0 Dividers, and Film Lab video optics has 0 overflows across 320×690, 411×797, and 1104×920',
        (tester) async {
          addTearDown(tester.view.reset);
          final container = createTestContainer();
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);

          final catalog = container
              .read(filmicStudioControllerProvider)
              .filmStockCatalog;
          final golden = catalog.firstWhere(
            (p) => p.id == FilmStockId.golden200,
          );

          final horizonLabels =
              resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
                DarkroomStackVariantSpec(
                  id: 'v1',
                  stockId: golden.id,
                  stockName: golden.name,
                  recipeSnapshot: golden.recipe,
                  baselineRecipe: golden.recipe,
                ),
                DarkroomStackVariantSpec(
                  id: 'v2',
                  stockId: golden.id,
                  stockName: golden.name,
                  recipeSnapshot: golden.recipe.withHorizonRollDeg(
                    _editedHorizonDeg,
                  ),
                  baselineRecipe: golden.recipe,
                ),
              ]);
          expect(
            horizonLabels,
            equals(<String>[
              golden.name,
              '${golden.name}${StringConstants.readoutSeparator}+3.5°',
            ]),
          );

          final tiltLabels =
              resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
                DarkroomStackVariantSpec(
                  id: 'k1',
                  stockId: golden.id,
                  stockName: golden.name,
                  recipeSnapshot: golden.recipe,
                  baselineRecipe: golden.recipe,
                ),
                DarkroomStackVariantSpec(
                  id: 'k2',
                  stockId: golden.id,
                  stockName: golden.name,
                  recipeSnapshot: golden.recipe.withKeystonePitch(_endPitch),
                  baselineRecipe: golden.recipe,
                ),
              ]);
          expect(
            tiltLabels,
            equals(<String>[
              golden.name,
              '${golden.name}${StringConstants.readoutSeparator}'
                  '${FilmicFilmLabStrings.videoTiltVariantCue}',
            ]),
          );

          final video = makeS81TestVideoClip(
            id: 'vid-layout-1',
            baseState: container.read(filmicStudioControllerProvider),
          );
          ctrl
            ..seedVideoRollItemsForTest(<VideoRollItem>[video])
            ..selectVideoClip(video.id)
            ..openSelectedPhotoInFilmLab()
            ..selectFilmLabSection(FilmLabSection.grainAndOptics);

          for (final size in const <Size>[
            _compactPhoneViewport,
            _standardPhoneViewport,
            _desktopViewport,
          ]) {
            await pumpS81FilmLab(tester, container, viewport: size);
            expect(tester.takeException(), isNull, reason: 'Viewport $size');
            expect(
              find.descendant(
                of: find.byType(GrainAndOpticsPanel),
                matching: find.byType(Divider),
              ),
              findsNothing,
              reason: 'GrainAndOpticsPanel must contain 0 Dividers at $size',
            );
            await tester.tap(
              find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
            );
            await tester.pump(_pumpStep);
            expect(
              tester.takeException(),
              isNull,
              reason: 'Motion strip $size',
            );
            await tester.tap(
              find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
            );
            await tester.pump(_pumpStep);
          }
        },
      );

      test(
        'interpolateVideoRecipe matches Rust lerp_film_recipe 1:1 across chemistry, sensor, stockIntensity, and 3-way color balance',
        () {
          final container = createTestContainer();
          addTearDown(container.dispose);
          final catalog = container
              .read(filmicStudioControllerProvider)
              .filmStockCatalog;
          final bwPreset = catalog
              .firstWhere((p) => p.id == FilmStockId.classicBw)
              .recipe;
          final goldPreset = catalog
              .firstWhere((p) => p.id == FilmStockId.golden200)
              .recipe;

          final a = bwPreset.copyWith(
            stockIntensity: _stockIntensityStart,
            solarizationThreshold: _solarThresholdStart,
            solarizationIntensity: 0.0,
            captureSharpening: 0.0,
            dirCouplerStrength: 0.0,
            moireSuppression: 0.0,
            lensShadingR: _lensShadingStart,
            lensShadingG: _lensShadingStart,
            lensShadingB: _lensShadingStart,
            blackLevel: _blackLevelStart,
            dpcThreshold: _dpcThresholdStart,
            gicThreshold: _gicThresholdStart,
            facePriorityWeight: _faceWeightStart,
            colorBalanceThreeWay: const ColorBalanceThreeWay(
              shadowLuma: 0.0,
              midtoneHueDeg: 0.0,
              midtoneSaturation: 0.0,
              midtoneLuma: 0.0,
              highlightLuma: 0.0,
            ),
          );
          final b = goldPreset.copyWith(
            stockIntensity: _stockIntensityEnd,
            solarizationThreshold: _solarThresholdEnd,
            solarizationIntensity: _solarIntensityEnd,
            captureSharpening: _captureSharpeningEnd,
            dirCouplerStrength: _dirCouplerEnd,
            moireSuppression: _moireSuppressionEnd,
            lensShadingR: _lensShadingEnd,
            lensShadingG: _lensShadingEnd,
            lensShadingB: _lensShadingEnd,
            blackLevel: _blackLevelEnd,
            dpcThreshold: _dpcThresholdEnd,
            gicThreshold: _gicThresholdEnd,
            facePriorityWeight: _faceWeightEnd,
            colorBalanceThreeWay: const ColorBalanceThreeWay(
              shadowLuma: _wheelShadowLumaEnd,
              midtoneHueDeg: _wheelTargetHueDeg,
              midtoneSaturation: _wheelTargetSat,
              midtoneLuma: _wheelMidLumaEnd,
              highlightLuma: _wheelHighlightLumaEnd,
            ),
          );

          final mid = interpolateVideoRecipe(a, b, 0.5);
          expect(mid.filmStock, isNull);
          expect(
            mid.stockIntensity,
            closeTo(
              (_stockIntensityStart + _stockIntensityEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.solarizationThreshold,
            closeTo(
              (_solarThresholdStart + _solarThresholdEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.solarizationIntensity,
            closeTo(_solarIntensityEnd * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.captureSharpening,
            closeTo(_captureSharpeningEnd * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.dirCouplerStrength,
            closeTo(_dirCouplerEnd * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.moireSuppression,
            closeTo(_moireSuppressionEnd * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.lensShadingR,
            closeTo(
              (_lensShadingStart + _lensShadingEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.lensShadingG,
            closeTo(
              (_lensShadingStart + _lensShadingEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.lensShadingB,
            closeTo(
              (_lensShadingStart + _lensShadingEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.blackLevel,
            closeTo(
              (_blackLevelStart + _blackLevelEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.dpcThreshold,
            closeTo(
              (_dpcThresholdStart + _dpcThresholdEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.gicThreshold,
            closeTo(
              (_gicThresholdStart + _gicThresholdEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.facePriorityWeight,
            closeTo(
              (_faceWeightStart + _faceWeightEnd) * 0.5,
              _exactLerpTolerance,
            ),
          );
          expect(
            mid.colorBalanceThreeWay.midtoneHueDeg,
            closeTo(_wheelTargetHueDeg, _exactLerpTolerance),
          );
          expect(
            mid.colorBalanceThreeWay.midtoneSaturation,
            closeTo(_wheelTargetSat * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.colorBalanceThreeWay.shadowLuma,
            closeTo(_wheelShadowLumaEnd * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.colorBalanceThreeWay.midtoneLuma,
            closeTo(_wheelMidLumaEnd * 0.5, _exactLerpTolerance),
          );
          expect(
            mid.colorBalanceThreeWay.highlightLuma,
            closeTo(_wheelHighlightLumaEnd * 0.5, _exactLerpTolerance),
          );

          final revMid = interpolateVideoRecipe(b, a, 0.5);
          expect(
            revMid.colorBalanceThreeWay.midtoneHueDeg,
            closeTo(_wheelTargetHueDeg, _exactLerpTolerance),
          );
          final wrapMid = interpolateVideoRecipe(
            a.copyWith(
              colorBalanceThreeWay: const ColorBalanceThreeWay(
                shadowLuma: 0.0,
                midtoneHueDeg: _wheelWrapStartHueDeg,
                midtoneSaturation: _wheelTargetSat,
                midtoneLuma: 0.0,
                highlightLuma: 0.0,
              ),
            ),
            b.copyWith(
              colorBalanceThreeWay: const ColorBalanceThreeWay(
                shadowLuma: 0.0,
                midtoneHueDeg: _wheelWrapEndHueDeg,
                midtoneSaturation: _wheelTargetSat,
                midtoneLuma: 0.0,
                highlightLuma: 0.0,
              ),
            ),
            0.5,
          );
          expect(
            wrapMid.colorBalanceThreeWay.midtoneHueDeg,
            closeTo(0.0, _exactLerpTolerance),
          );
        },
      );

      testWidgets(
        'toggling splitCompareEnabled mid-pinch unmounts gesture stage cleanly and resets videoReframeAlignmentGridNotifier',
        (tester) async {
          addTearDown(tester.view.reset);
          final container = createTestContainer();
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);

          final clip = makeS81TestVideoClip(
            id: 'vid-midpinch-dispose',
            baseState: container.read(filmicStudioControllerProvider),
          );
          ctrl
            ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
            ..selectVideoClip(clip.id)
            ..openSelectedPhotoInFilmLab();
          await pumpS81FilmLab(tester, container, viewport: _desktopViewport);

          final stageFinder = find.byKey(
            FilmicFilmLabKeys.videoReframeGestureStage,
          );
          expect(stageFinder, findsOneWidget);
          final center = tester.getCenter(stageFinder);

          final finger1 = await tester.startGesture(
            center - const Offset(_pinchHalfSpanStart, 0.0),
          );
          final finger2 = await tester.startGesture(
            center + const Offset(_pinchHalfSpanStart, 0.0),
          );
          await finger1.moveTo(
            center - const Offset(_pinchHalfSpanEngage, 0.0),
          );
          await finger2.moveTo(
            center + const Offset(_pinchHalfSpanEngage, 0.0),
          );
          await tester.pump(_pumpStep);
          expect(videoReframeAlignmentGridNotifier.value, isTrue);
          expect(
            find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
            findsOneWidget,
          );

          ctrl.toggleSplitCompare();
          await tester.pump();
          expect(tester.takeException(), isNull);
          await tester.pump(_pumpStep);
          expect(tester.takeException(), isNull);
          expect(stageFinder, findsNothing);
          expect(videoReframeAlignmentGridNotifier.value, isFalse);
          expect(
            find.byKey(FilmicFilmLabKeys.filmLabPerspectiveGridOverlay),
            findsNothing,
          );

          await finger1.up();
          await finger2.up();
          await tester.pump(_pumpStep);
          expect(tester.takeException(), isNull);
          expect(videoReframeAlignmentGridNotifier.value, isFalse);
        },
      );

      testWidgets(
        'switching motion tab, closing drawer, or unmounting mid-zoom-slider-drag releases alignment grid safely',
        (tester) async {
          addTearDown(tester.view.reset);
          final container = createTestContainer();
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          final clip = makeS81TestVideoClip(
            id: 'vid-slider-mid-drag',
            baseState: container.read(filmicStudioControllerProvider),
          );
          ctrl
            ..seedVideoRollItemsForTest(<VideoRollItem>[clip])
            ..selectVideoClip(clip.id)
            ..openSelectedPhotoInFilmLab();
          await pumpS81FilmLab(tester, container, viewport: _desktopViewport);

          await tester.tap(
            find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
          );
          await tester.pumpAndSettle();
          await tester.tap(find.byKey(FilmicFilmLabKeys.videoZoomModeTab));
          await tester.pumpAndSettle();

          Future<TestGesture> startZoomSliderDrag() async {
            final dialFinder = find.byKey(
              FilmicFilmLabKeys.videoCropZoomSlider,
            );
            expect(
              find.ancestor(
                of: dialFinder,
                matching: find.byType(TactileDialRow),
              ),
              findsOneWidget,
            );
            final gesture = await tester.startGesture(
              tester.getCenter(dialFinder),
            );
            await gesture.moveBy(const Offset(36.0, 0.0));
            await tester.pump(_pumpStep);
            expect(activeDialScrubNotifier.value?.showAlignmentGrid, isTrue);
            return gesture;
          }

          final drag1 = await startZoomSliderDrag();
          await tester.tap(find.byKey(FilmicFilmLabKeys.videoSpeedModeTab));
          await tester.pump(_pumpStep);
          expect(tester.takeException(), isNull);
          expect(
            activeDialScrubNotifier.value?.showAlignmentGrid ?? false,
            isFalse,
          );
          expect(videoReframeAlignmentGridNotifier.value, isFalse);
          await drag1.up();
          await tester.pump();

          await tester.tap(find.byKey(FilmicFilmLabKeys.videoZoomModeTab));
          await tester.pumpAndSettle();
          final drag2 = await startZoomSliderDrag();
          await tester.tap(
            find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
          );
          await tester.pump(_pumpStep);
          expect(tester.takeException(), isNull);
          expect(
            activeDialScrubNotifier.value?.showAlignmentGrid ?? false,
            isFalse,
          );
          expect(videoReframeAlignmentGridNotifier.value, isFalse);
          await drag2.up();
          await tester.pump();

          await tester.tap(
            find.byKey(FilmicFilmLabKeys.videoMotionSpeedToggleButton),
          );
          await tester.pumpAndSettle();
          await tester.tap(find.byKey(FilmicFilmLabKeys.videoZoomModeTab));
          await tester.pumpAndSettle();
          final drag3 = await startZoomSliderDrag();
          await tester.pumpWidget(const SizedBox.shrink());
          await tester.pump(_pumpStep);
          expect(tester.takeException(), isNull);
          expect(
            activeDialScrubNotifier.value?.showAlignmentGrid ?? false,
            isFalse,
          );
          expect(videoReframeAlignmentGridNotifier.value, isFalse);
          await drag3.up();
        },
      );
    },
  );
}
