import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_stack_switcher.dart';
import 'package:filmic/src/rust/color_science/bleach_bypass.dart'
    as rust_bleach_bypass;
import 'package:filmic/src/rust/color_science/cross_processing.dart'
    as rust_cross_processing;
import 'package:filmic/src/rust/color_science/infrared.dart' as rust_infrared;
import 'package:filmic/src/rust/color_science/solarization.dart'
    as rust_solarization;
import 'package:filmic/src/rust/color_science/toning.dart' as rust_toning;
import 'package:filmic/src/rust/optics/types.dart' as rust_optics;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'darkroom_stack_switcher_test_support.dart';

void main() {
  const bridge = FilmicBridgeService();

  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await loadBundledRobotoMonoFontForTest();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Pure Darkroom Stack Variant Label Disambiguation', () {
    test(
      '1. Distinct stocks render clean stock names with zero 1 · / 2 · numeric prefixes',
      () {
        final chrome = bridge.presetForStock(FilmStockId.chrome64);
        final bw = bridge.presetForStock(FilmStockId.classicBw);
        final tungsten = bridge.presetForStock(FilmStockId.tungsten800T);

        final labels =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(chrome, id: idV1),
              buildPresetSpec(bw, id: idV2),
              buildPresetSpec(tungsten, id: idV3),
            ]);

        expect(
          labels,
          equals(const <String>[
            expectedChrome64,
            expectedClassicBw,
            expectedTungsten800T,
          ]),
        );
        expectAllStackLabelsUnique(labels);
      },
    );

    test(
      '2. Identical-stock unedited duplicates & in-camera Push/+EV clones disambiguate cleanly as Copy',
      () {
        final golden = bridge.presetForStock(FilmStockId.golden200);
        final twoCopies = resolveDarkroomStackVariantLabels(
          <DarkroomStackVariantSpec>[
            buildPresetSpec(golden, id: idV1),
            buildPresetSpec(
              golden,
              id: idV2,
              recipe: golden.recipe.copyWith(temperature: awbEstimatedKelvinK),
            ),
          ],
        );
        expect(
          twoCopies,
          equals(const <String>[expectedGolden200, expectedGolden200Copy]),
        );
        expectAllStackLabelsUnique(twoCopies);

        final threeCopies = resolveDarkroomStackVariantLabels(
          <DarkroomStackVariantSpec>[
            for (final id in const <String>[idV1, idV2, idV3])
              buildPresetSpec(golden, id: id),
          ],
        );
        expect(
          threeCopies,
          equals(const <String>[
            expectedGolden200,
            expectedGolden200Copy,
            expectedGolden200Copy2,
          ]),
        );

        // Unedited '+' copy of an in-camera Push +1 capture -> ['Golden 200', 'Golden 200 · Copy'].
        final pushedRecipe = FilmPushPullStop.push1.applyToBaseRecipe(
          golden.recipe,
        );
        final inCameraPushClone =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(
                golden,
                id: idV1,
                recipe: pushedRecipe,
                pushPullStop: FilmPushPullStop.push1,
              ),
              buildPresetSpec(
                golden,
                id: idV2,
                recipe: pushedRecipe,
                pushPullStop: FilmPushPullStop.push1,
              ),
            ]);
        expect(
          inCameraPushClone,
          equals(const <String>[expectedGolden200, expectedGolden200Copy]),
        );

        // Unedited '+' copy of an in-camera +0.7 EV capture -> ['Golden 200', 'Golden 200 · Copy'].
        final plusEvRecipe = golden.recipe.copyWith(
          exposureCompensation: evPlusSevenTenths,
        );
        final inCameraPlusEvClone =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(golden, id: idV1, recipe: plusEvRecipe),
              buildPresetSpec(golden, id: idV2, recipe: plusEvRecipe),
            ]);
        expect(
          inCameraPlusEvClone,
          equals(const <String>[expectedGolden200, expectedGolden200Copy]),
        );

        // Chrome 64 intrinsic defaultExposureEv (-0.33 EV) + clone + +0.7 EV.
        final chrome = bridge.presetForStock(FilmStockId.chrome64);
        final chromeLabels =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(chrome, id: idV1),
              buildPresetSpec(chrome, id: idV2),
              buildPresetSpec(
                chrome,
                id: idV3,
                recipe: chrome.recipe.copyWith(
                  exposureCompensation:
                      chrome.recipe.exposureCompensation + evPlusSevenTenths,
                ),
              ),
            ]);
        expect(
          chromeLabels,
          equals(const <String>[
            expectedChrome64,
            expectedChrome64Copy,
            expectedChrome64PlusEv,
          ]),
        );
      },
    );

    test(
      '3. Photo look, chemistry, framing & newly covered FilmRecipe fields (denoise, HDR, optics, baseline toner disable)',
      () {
        final golden = bridge.presetForStock(FilmStockId.golden200);
        final bw = bridge.presetForStock(FilmStockId.classicBw);
        final iron = bridge.presetForStock(FilmStockId.ironAndSilver);

        final goldenLabels =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(golden, id: 'g0'),
              buildPresetSpec(
                golden,
                id: 'g_plus_ev',
                recipe: golden.recipe.copyWith(
                  exposureCompensation:
                      golden.recipe.exposureCompensation + evPlusSevenTenths,
                ),
              ),
              buildPresetSpec(
                golden,
                id: 'g_minus_ev',
                recipe: golden.recipe.copyWith(
                  exposureCompensation:
                      golden.recipe.exposureCompensation + evMinusHalf,
                ),
              ),
              buildPresetSpec(
                golden,
                id: 'g_push1',
                recipe: FilmPushPullStop.push1.applyToBaseRecipe(golden.recipe),
                pushPullStop: FilmPushPullStop.push1,
              ),
              buildPresetSpec(
                golden,
                id: 'g_pull1',
                recipe: FilmPushPullStop.pull1.applyToBaseRecipe(golden.recipe),
                pushPullStop: FilmPushPullStop.pull1,
              ),
              buildPresetSpec(golden, id: 'g_lut', savedCubeLutId: savedLutId),
              buildPresetSpec(
                golden,
                id: 'g_framed',
                mediaDetails: const DarkroomPhotoVariantDetails(
                  frameConfigOverride: PhotoFrameConfig(
                    preset: PhotoFramePreset.galleryWhite,
                  ),
                ),
              ),
              buildPresetSpec(
                golden,
                id: 'g_cropped',
                mediaDetails: const DarkroomPhotoVariantDetails(
                  cropFactor: cropOnePointFive,
                ),
              ),
              buildPresetSpec(
                golden,
                id: 'g_full_frame',
                mediaDetails: const DarkroomPhotoVariantDetails(
                  showFullNegative: true,
                ),
              ),
              buildPresetSpec(
                golden,
                id: 'g_edited',
                recipe: golden.recipe.copyWith(contrast: editedContrast),
              ),
            ]);
        expect(
          goldenLabels,
          equals(const <String>[
            expectedGolden200,
            expectedGolden200PlusEv,
            expectedGolden200MinusEv,
            expectedGolden200Push1,
            expectedGolden200Pull1,
            expectedGolden200Lut,
            expectedGolden200Framed,
            expectedGolden200Crop,
            expectedGolden200FullFrame,
            expectedGolden200Edited,
          ]),
        );
        expectAllStackLabelsUnique(goldenLabels);

        final bwLabels =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(bw, id: idV1),
              buildPresetSpec(
                bw,
                id: idV2,
                recipe: bw.recipe.copyWith(
                  monoContrastFilter: MonoContrastFilter.red,
                ),
              ),
              buildPresetSpec(
                bw,
                id: idV3,
                recipe: bw.recipe.copyWith(
                  darkroomToner: rust_toning.DarkroomToner.sepia,
                ),
              ),
            ]);
        expect(
          bwLabels,
          equals(const <String>[
            expectedClassicBw,
            expectedClassicBwRed,
            expectedClassicBwSepia,
          ]),
        );

        final nextLensCorrection =
            golden.recipe.lensCorrection == LensCorrectionMode.auto
            ? LensCorrectionMode.off
            : LensCorrectionMode.auto;
        final nextFlareTint =
            golden.recipe.flareStreakTint ==
                rust_optics.AnamorphicCoating.cookeBlue
            ? rust_optics.AnamorphicCoating.vintageAmber
            : rust_optics.AnamorphicCoating.cookeBlue;
        final nextBlades =
            golden.recipe.apertureBlades == rust_optics.ApertureBladeCount.six
            ? rust_optics.ApertureBladeCount.nine
            : rust_optics.ApertureBladeCount.six;
        final nextMaskOpacity =
            golden.recipe.framingMaskMode ==
                rust_optics.FramingMaskOpacity.solid100
            ? rust_optics.FramingMaskOpacity.matte50
            : rust_optics.FramingMaskOpacity.solid100;

        final sliderAndModeVariants = <FilmRecipe>[
          golden.recipe.copyWith(saturation: editedSaturation),
          golden.recipe.copyWith(awbShiftKelvin: editedWarmthShiftK),
          golden.recipe.copyWith(smartAwb: false, temperature: manualKelvinK),
          golden.recipe.copyWith(grainAmount: editedGrainAmount),
          golden.recipe.copyWith(halationAmount: editedHalationAmount),
          golden.recipe.copyWith(vignetteAmount: editedVignetteAmount),
          golden.recipe.copyWith(curvesMidpoint: editedCurvesMidpoint),
          golden.recipe.copyWith(splitShadowSaturation: editedSplitShadowSat),
          golden.recipe.copyWith(denoiseLuma: editedDenoiseLuma),
          golden.recipe.copyWith(denoiseChroma: editedDenoiseChroma),
          golden.recipe.copyWith(hdrIntensity: editedHdrIntensity),
          golden.recipe.copyWith(lensCorrection: nextLensCorrection),
          golden.recipe.copyWith(flareStreakTint: nextFlareTint),
          golden.recipe.copyWith(apertureBlades: nextBlades),
          golden.recipe.copyWith(framingMaskMode: nextMaskOpacity),
          golden.recipe.copyWith(
            crossProcessMode: rust_cross_processing.CrossProcessMode.e6InC41,
          ),
          golden.recipe.copyWith(
            bleachBypassMode: rust_bleach_bypass.BleachBypassMode.moderate50,
          ),
          golden.recipe.copyWith(
            infraredMode: rust_infrared.InfraredMode.aerochromeEir,
          ),
          golden.recipe.copyWith(
            solarizationMode: rust_solarization.SolarizationMode.subtle,
          ),
        ];
        for (final editedRecipe in sliderAndModeVariants) {
          final pair =
              resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
                buildPresetSpec(golden, id: idV1),
                buildPresetSpec(golden, id: idV2, recipe: editedRecipe),
              ]);
          expect(
            pair,
            equals(const <String>[expectedGolden200, expectedGolden200Edited]),
          );
        }

        // Disabling Iron & Silver's non-none baseline Selenium toner resolves to 'Edited' (not 'Copy').
        expect(
          iron.recipe.darkroomToner,
          isNot(equals(rust_toning.DarkroomToner.none)),
        );
        final ironTonerDisabled =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(iron, id: idV1),
              buildPresetSpec(
                iron,
                id: idV2,
                recipe: iron.recipe.withChemicalToner(ChemicalTonerType.none),
              ),
            ]);
        expect(
          ironTonerDisabled,
          equals(<String>[iron.name, '${iron.name}$expectedEditedSuffix']),
        );
      },
    );

    test(
      '4. Multi-cue & shared-cue disambiguation: Push+EV, Push+Sepia, Red+Sepia, Trim+0.5x, +EV+Edited, and 3-way stacks',
      () {
        final golden = bridge.presetForStock(FilmStockId.golden200);
        final bw = bridge.presetForStock(FilmStockId.classicBw);
        final catalog = loadFullStockCatalog(bridge);
        final sampleBmp = makeStackTestSampleBmp();
        final pushedGolden = FilmPushPullStop.push1.applyToBaseRecipe(
          golden.recipe,
        );
        final pushedPlusEv = pushedGolden.copyWith(
          exposureCompensation:
              pushedGolden.exposureCompensation + evPlusSevenTenths,
        );

        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(
              golden,
              id: idV1,
              recipe: pushedGolden,
              pushPullStop: FilmPushPullStop.push1,
            ),
            buildPresetSpec(
              golden,
              id: idV2,
              recipe: pushedPlusEv,
              pushPullStop: FilmPushPullStop.push1,
            ),
          ]),
          equals(const <String>[
            expectedGolden200Push1,
            expectedGolden200PlusEv,
          ]),
        );

        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(
              golden,
              id: idV1,
              recipe: pushedGolden,
              pushPullStop: FilmPushPullStop.push1,
            ),
            buildPresetSpec(
              golden,
              id: idV2,
              recipe: pushedGolden.withChemicalToner(ChemicalTonerType.sepia),
              pushPullStop: FilmPushPullStop.push1,
            ),
          ]),
          equals(const <String>[
            expectedGolden200Push1,
            expectedGolden200Sepia,
          ]),
        );

        final redBw = bw.recipe.copyWith(
          monoContrastFilter: MonoContrastFilter.red,
        );
        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(bw, id: idV1, recipe: redBw),
            buildPresetSpec(
              bw,
              id: idV2,
              recipe: redBw.withChemicalToner(ChemicalTonerType.sepia),
            ),
          ]),
          equals(const <String>[expectedClassicBwRed, expectedClassicBwSepia]),
        );

        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            DarkroomStackVariantSpec.fromVideoRender(
              buildTestVideoVariant(
                id: idV1,
                recipe: golden.recipe,
                posterBmp: sampleBmp,
                trimStartMs: sampleTrimStartMs,
                trimEndMs: sampleTrimEndMs,
              ),
              filmStockCatalog: catalog,
            ),
            DarkroomStackVariantSpec.fromVideoRender(
              buildTestVideoVariant(
                id: idV2,
                recipe: golden.recipe,
                posterBmp: sampleBmp,
                trimStartMs: sampleTrimStartMs,
                trimEndMs: sampleTrimEndMs,
                playbackSpeed: VideoPlaybackSpeedPreset.half.multiplier,
              ),
              filmStockCatalog: catalog,
            ),
          ]),
          equals(const <String>[
            expectedGolden200Trim,
            expectedGolden200HalfSpeed,
          ]),
        );

        final plusEvGolden = golden.recipe.copyWith(
          exposureCompensation:
              golden.recipe.exposureCompensation + evPlusSevenTenths,
        );
        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(golden, id: idV1, recipe: plusEvGolden),
            buildPresetSpec(
              golden,
              id: idV2,
              recipe: plusEvGolden.copyWith(contrast: editedContrast),
            ),
          ]),
          equals(const <String>[
            expectedGolden200PlusEv,
            expectedGolden200Edited,
          ]),
        );

        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(golden, id: idV1),
            buildPresetSpec(
              golden,
              id: idV2,
              recipe: pushedGolden,
              pushPullStop: FilmPushPullStop.push1,
            ),
            buildPresetSpec(
              golden,
              id: idV3,
              recipe: pushedPlusEv,
              pushPullStop: FilmPushPullStop.push1,
            ),
          ]),
          equals(const <String>[
            expectedGolden200,
            expectedGolden200Push1,
            expectedGolden200Push1PlusEv,
          ]),
        );

        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(golden, id: idV1),
            buildPresetSpec(golden, id: idV2, recipe: plusEvGolden),
            buildPresetSpec(golden, id: idV3, recipe: plusEvGolden),
          ]),
          equals(const <String>[
            expectedGolden200,
            expectedGolden200PlusEv,
            expectedGolden200PlusEvCopy,
          ]),
        );

        expect(
          resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
            buildPresetSpec(
              golden,
              id: idV1,
              recipe: golden.recipe.copyWith(contrast: editedContrast),
            ),
            buildPresetSpec(
              golden,
              id: idV2,
              recipe: golden.recipe.copyWith(contrast: editedContrastHigher),
            ),
          ]),
          equals(const <String>[
            expectedGolden200Edited,
            expectedGolden200Edited2,
          ]),
        );
      },
    );

    test(
      '5. Video timeline cues, isEquivalentLookAndMedia parameter checks, RAW/Log variants & 100% uniqueness invariant',
      () {
        final catalog = loadFullStockCatalog(bridge);
        final golden = bridge.presetForStock(FilmStockId.golden200);
        final sampleBmp = makeStackTestSampleBmp();

        final videoClips = <VideoRollItem>[
          buildTestVideoVariant(
            id: 'v_base',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
          ),
          buildTestVideoVariant(
            id: 'v_trim',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            trimStartMs: sampleTrimStartMs,
            trimEndMs: sampleTrimEndMs,
          ),
          buildTestVideoVariant(
            id: 'v_half',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            playbackSpeed: VideoPlaybackSpeedPreset.half.multiplier,
          ),
          buildTestVideoVariant(
            id: 'v_double',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            playbackSpeed: VideoPlaybackSpeedPreset.doubleSpeed.multiplier,
          ),
          buildTestVideoVariant(
            id: 'v_zoom',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            cropZoom: videoZoomOnePointFour,
          ),
          buildTestVideoVariant(
            id: 'v_pan',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            panX: videoPanOffset,
          ),
          buildTestVideoVariant(
            id: 'v_kf',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            keyframes: <VideoGradeKeyframe>[
              VideoGradeKeyframe(
                timeFraction: halfTimelineFraction,
                stockId: FilmStockId.golden200,
                recipe: golden.recipe,
              ),
            ],
          ),
          buildTestVideoVariant(
            id: 'v_log1',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            developedVideoPath: null,
          ),
          buildTestVideoVariant(
            id: 'v_log2',
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            developedVideoPath: null,
          ),
        ];

        final videoLabels =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              for (final clip in videoClips)
                DarkroomStackVariantSpec.fromVideoRender(
                  clip,
                  filmStockCatalog: catalog,
                ),
            ]);
        expect(
          videoLabels,
          equals(const <String>[
            expectedGolden200,
            expectedGolden200Trim,
            expectedGolden200HalfSpeed,
            expectedGolden200DoubleSpeed,
            expectedGolden200Zoom,
            expectedGolden200Pan,
            expectedGolden200Keyframes,
            expectedLog,
            expectedLogCopy,
          ]),
        );
        expectAllStackLabelsUnique(videoLabels);

        final lutFull = buildPresetSpec(
          golden,
          id: idV1,
          savedCubeLutId: savedLutId,
        );
        final lutHalf = buildPresetSpec(
          golden,
          id: idV2,
          savedCubeLutId: savedLutId,
          customLutMixStrength: editedLutMixHalf,
        );
        final lutOther = buildPresetSpec(
          golden,
          id: idV3,
          savedCubeLutId: altSavedLutId,
        );
        expect(isEquivalentLookAndMedia(lutFull, lutFull), isTrue);
        expect(isEquivalentLookAndMedia(lutFull, lutHalf), isFalse);
        expect(isEquivalentLookAndMedia(lutFull, lutOther), isFalse);

        final trimA = DarkroomStackVariantSpec.fromVideoRender(
          buildTestVideoVariant(
            id: idV1,
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            trimStartMs: sampleTrimStartMs,
            trimEndMs: sampleTrimEndMs,
          ),
          filmStockCatalog: catalog,
        );
        final trimB = DarkroomStackVariantSpec.fromVideoRender(
          buildTestVideoVariant(
            id: idV2,
            recipe: golden.recipe,
            posterBmp: sampleBmp,
            trimStartMs: altTrimStartMs,
            trimEndMs: altTrimEndMs,
          ),
          filmStockCatalog: catalog,
        );
        expect(isEquivalentLookAndMedia(trimA, trimB), isFalse);

        final mixedLabels =
            resolveDarkroomStackVariantLabels(<DarkroomStackVariantSpec>[
              buildPresetSpec(
                golden,
                id: idV1,
                includeBaseline: false,
                baseKind: DarkroomStackBaseKind.rawOnly,
              ),
              buildPresetSpec(
                golden,
                id: idV2,
                includeBaseline: false,
                baseKind: DarkroomStackBaseKind.rawOnly,
              ),
              buildPresetSpec(
                golden,
                id: idV3,
                recipe: golden.recipe.copyWith(
                  exposureCompensation:
                      golden.recipe.exposureCompensation +
                      evPlusSixtySixHundredths,
                ),
              ),
              buildPresetSpec(
                golden,
                id: idV4,
                recipe: golden.recipe.copyWith(
                  exposureCompensation:
                      golden.recipe.exposureCompensation + evPlusSevenTenths,
                ),
              ),
              buildPresetSpec(
                golden,
                id: idV5,
                recipe: golden.recipe.copyWith(
                  exposureCompensation:
                      golden.recipe.exposureCompensation +
                      evPlusSeventyFourHundredths,
                ),
              ),
            ]);
        expect(
          mixedLabels,
          equals(const <String>[
            expectedRaw,
            expectedRawCopy,
            expectedGolden200PlusEv,
            expectedGolden200PlusEv2,
            expectedGolden200PlusEv3,
          ]),
        );
        expectAllStackLabelsUnique(mixedLabels);
      },
    );
  });

  group('DarkroomStackSwitcherPill Widget Clarity & Narrow Viewport Scroll', () {
    testWidgets(
      '6. Photo DarkroomStackSwitcherPill renders Versions header, Golden 200 & Golden 200 · Copy with FilmicTallyChoice, borderless + New Version, and adds Golden 200 · Copy 2',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          final controller = await mountTwoVersionPhotoStackInDarkroom(
            tester,
            viewport: phoneViewport430,
          );

          final pillFinder = find.byKey(DarkroomStackSwitcherPill.pillKey);
          expect(pillFinder, findsOneWidget);
          final iconFinder = find.descendant(
            of: pillFinder,
            matching: find.byType(StackLayersVectorIcon),
          );
          expect(iconFinder, findsOneWidget);
          expect(
            tester.widget<StackLayersVectorIcon>(iconFinder).color,
            equals(FilmicColors.seleniumSecondary),
          );
          expect(find.byTooltip(expectedVersions2Of2), findsOneWidget);
          expect(
            find.descendant(
              of: pillFinder,
              matching: find.textContaining(
                FilmicDarkroomStrings.darkroomStackCountSeparator,
              ),
            ),
            findsNothing,
          );

          final chip1 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(photo1Id),
          );
          final chip2 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(photo1R2Id),
          );
          expect(tester.getSemantics(chip1).label, equals(expectedGolden200));
          expect(
            tester.getSemantics(chip2).label,
            equals(expectedGolden200Copy),
          );
          expect(
            find.descendant(
              of: pillFinder,
              matching: find.byType(FilmicTallyChoice),
            ),
            findsNWidgets(twoVariantsCount),
          );
          expect(
            find.descendant(
              of: pillFinder,
              matching: find.byType(PlusHairlineVectorIcon),
            ),
            findsOneWidget,
          );
          expectCleanBorderlessSwitcherSurface(tester, pillFinder);
          expectActiveChipAndBrassTallyVisibleInScrollViewport(
            tester: tester,
            pillFinder: pillFinder,
            activeRenderId: photo1R2Id,
            viewportWidth: phoneViewport430.width,
          );

          await tapAddPhotoVersionAndSettle(tester, controller);

          final chip3 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(photo1R3Id),
          );
          expect(
            tester.getSemantics(chip3).label,
            equals(expectedGolden200Copy2),
          );
          expectActiveChipAndBrassTallyVisibleInScrollViewport(
            tester: tester,
            pillFinder: pillFinder,
            activeRenderId: photo1R3Id,
            viewportWidth: phoneViewport430.width,
          );
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    testWidgets(
      '7. Video DarkroomStackSwitcherPill.forVideo renders Versions, Golden 200 + Golden 200 · Copy, zero nested pill/circle fills, and + adds Golden 200 · Copy 2 then Versions 4/4',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          final scope = await mountTwoVersionVideoStackInDarkroom(
            tester,
            bridge,
            viewport: phoneViewport430,
          );

          final pillFinder = find.byKey(DarkroomStackSwitcherPill.pillKey);
          expect(pillFinder, findsOneWidget);
          expect(
            find.descendant(
              of: pillFinder,
              matching: find.byType(StackLayersVectorIcon),
            ),
            findsOneWidget,
          );
          expect(find.byTooltip(expectedVersions2Of2), findsOneWidget);

          final vChip1 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(video1Id),
          );
          final vChip2 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(video1R2Id),
          );
          expect(tester.getSemantics(vChip1).label, equals(expectedGolden200));
          expect(
            tester.getSemantics(vChip2).label,
            equals(expectedGolden200Copy),
          );
          expectCleanBorderlessSwitcherSurface(tester, pillFinder);

          await tester.tap(vChip1);
          await tester.pump();
          expect(
            find.descendant(
              of: vChip1,
              matching: find.byKey(FilmicBrassTally.activeKey),
            ),
            findsOneWidget,
          );

          final addBtn = find.byKey(
            DarkroomStackSwitcherPill.addRenderButtonKey,
          );
          await tester.tap(addBtn);
          await tester.pump(settlePumpDuration);
          await tester.pump();
          expect(
            scope.read(filmicStudioControllerProvider).capturedVideoClips,
            hasLength(threeVariantsCount),
          );
          final vChip3 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(video1R3Id),
          );
          expect(
            tester.getSemantics(vChip3).label,
            equals(expectedGolden200Copy2),
          );
          expectActiveChipAndBrassTallyVisibleInScrollViewport(
            tester: tester,
            pillFinder: pillFinder,
            activeRenderId: video1R3Id,
            viewportWidth: phoneViewport430.width,
          );

          await tester.tap(addBtn);
          await tester.pump(settlePumpDuration);
          await tester.pump();
          expect(
            scope.read(filmicStudioControllerProvider).capturedVideoClips,
            hasLength(fourVariantsCount),
          );
          expect(
            find.descendant(
              of: pillFinder,
              matching: find.text(expectedCount4Of4),
            ),
            findsOneWidget,
          );
          expect(find.byTooltip(expectedVersions4Of4), findsOneWidget);
          final vChip4 = find.byKey(
            DarkroomStackSwitcherPill.renderChipKey(video1R4Id),
          );
          expect(
            tester.getSemantics(vChip4).label,
            equals(expectedGolden200Copy3),
          );
          expectActiveChipAndBrassTallyVisibleInScrollViewport(
            tester: tester,
            pillFinder: pillFinder,
            activeRenderId: video1R4Id,
            viewportWidth: phoneViewport430.width,
          );
        } finally {
          semanticsHandle.dispose();
        }
      },
    );

    for (final viewport in const <Size>[
      narrowPhoneViewport320,
      narrowPhoneViewport360,
    ]) {
      testWidgets(
        '8. Narrow portrait (${viewport.width.toInt()}x${viewport.height.toInt()}): 2, 3, and 4 versions have zero RenderFlex overflow, overflow-aware Versions X/Y header, and auto-scroll active chip + FilmicBrassTally into view',
        (tester) async {
          final semanticsHandle = tester.ensureSemantics();
          try {
            final controller = await mountTwoVersionPhotoStackInDarkroom(
              tester,
              viewport: viewport,
            );

            final pillFinder = find.byKey(DarkroomStackSwitcherPill.pillKey);
            expect(pillFinder, findsOneWidget);
            expectActiveChipAndBrassTallyVisibleInScrollViewport(
              tester: tester,
              pillFinder: pillFinder,
              activeRenderId: photo1R2Id,
              viewportWidth: viewport.width,
            );

            await tapAddPhotoVersionAndSettle(tester, controller);
            expect(
              find.descendant(
                of: pillFinder,
                matching: find.byType(StackLayersVectorIcon),
              ),
              findsOneWidget,
            );
            expect(find.byTooltip(expectedVersions3Of3), findsOneWidget);
            expect(
              find.descendant(
                of: pillFinder,
                matching: find.text(expectedOverflow3Of3Suffix),
              ),
              findsOneWidget,
            );
            expectActiveChipAndBrassTallyVisibleInScrollViewport(
              tester: tester,
              pillFinder: pillFinder,
              activeRenderId: photo1R3Id,
              viewportWidth: viewport.width,
            );

            await tapAddPhotoVersionAndSettle(tester, controller);
            expect(
              find.descendant(
                of: pillFinder,
                matching: find.text(expectedCount4Of4),
              ),
              findsOneWidget,
            );
            expect(find.byTooltip(expectedVersions4Of4), findsOneWidget);
            expectActiveChipAndBrassTallyVisibleInScrollViewport(
              tester: tester,
              pillFinder: pillFinder,
              activeRenderId: photo1R4Id,
              viewportWidth: viewport.width,
            );
          } finally {
            semanticsHandle.dispose();
          }
        },
      );
    }
  });
}
