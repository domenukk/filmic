import 'dart:io';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/utils/bmp_rgb_decoder.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_stack_switcher.dart';
import 'package:filmic/src/rust/api.dart' as rust_api;
import 'package:filmic/src/services/camera_feed_io.dart'
    show PlatformWebCameraController;
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    show CrossPlatformCameraService;
import 'package:filmic/src/services/host_camera_platform.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size phoneViewport430 = Size(430.0, 932.0);
const Size narrowPhoneViewport360 = Size(360.0, 800.0);
const Size narrowPhoneViewport320 = Size(320.0, 690.0);
const double unitPixelRatio = 1.0;
const double rectContainmentEpsilonDp = 0.5;
const double wideChipCenterEpsilonDp = 2.0;
const Duration settlePumpDuration = Duration(milliseconds: 240);
const Duration ioSettleDelayDuration = Duration(milliseconds: 60);
const Duration sampleClipDuration = Duration(seconds: 4);

const int sampleBmpWidth = 48;
const int sampleBmpHeight = 36;
const int sampleGrayR = 118;
const int sampleGrayG = 112;
const int sampleGrayB = 104;
const int nominalVideoFps = 24;
const int sampleTrimStartMs = 400;
const int sampleTrimEndMs = 2800;
const int altTrimStartMs = 900;
const int altTrimEndMs = 3400;
const int twoVariantsCount = 2;
const int threeVariantsCount = 3;
const int fourVariantsCount = 4;

const double evPlusSevenTenths = 0.7;
const double evPlusSixtySixHundredths = 0.66;
const double evPlusSeventyFourHundredths = 0.74;
const double evMinusHalf = -0.5;
const double cropOnePointFive = 1.5;
const double videoZoomOnePointFour = 1.4;
const double videoPanOffset = 0.35;
const double editedContrast = 1.35;
const double editedContrastHigher = 1.55;
const double editedSaturation = 1.40;
const double editedGrainAmount = 0.55;
const double editedHalationAmount = 0.42;
const double editedVignetteAmount = 0.38;
const double editedCurvesMidpoint = 0.62;
const double editedSplitShadowSat = 0.35;
const double editedDenoiseLuma = 0.65;
const double editedDenoiseChroma = 0.70;
const double editedHdrIntensity = 0.85;
const double editedLutMixHalf = 0.50;
const double editedWarmthShiftK = 350.0;
const double manualKelvinK = 6800.0;
const double awbEstimatedKelvinK = 4350.0;
const double halfTimelineFraction = 0.5;

const String idV1 = 'V-1';
const String idV2 = 'V-2';
const String idV3 = 'V-3';
const String idV4 = 'V-4';
const String idV5 = 'V-5';
const String video1Id = 'VID-0001';
const String video1R2Id = 'VID-0001_r2';
const String video1R3Id = 'VID-0001_r3';
const String video1R4Id = 'VID-0001_r4';
const String photo1Id = 'FRM-0001';
const String photo1R2Id = 'FRM-0001_r2';
const String photo1R3Id = 'FRM-0001_r3';
const String photo1R4Id = 'FRM-0001_r4';
const String savedLutId = 'kodak_2383_print';
const String altSavedLutId = 'fuji_3513_print';
const String hlg10Label = 'HLG10';
const String videoExportBasename = 'FMC_20261125_010000';
const String videoTempPrefix = 'filmic_stack_clarity_vid_';
const String logFileName = 'FMC_20261125_010000.mp4';
const String dev1FileName = 'FMC_20261125_010000_dev_1.mp4';
const String orientationChannelName = 'co.dmnk.filmic.camera/orientation';
const List<int> dummyMp4Bytes = <int>[1, 2, 3, 4];

const String expectedGolden200 = 'Golden 200';
const String expectedGolden200Copy = 'Golden 200 · Copy';
const String expectedGolden200Copy2 = 'Golden 200 · Copy 2';
const String expectedGolden200Copy3 = 'Golden 200 · Copy 3';
const String expectedGolden200PlusEv = 'Golden 200 · +0.7 EV';
const String expectedGolden200PlusEvCopy = 'Golden 200 · +0.7 EV · Copy';
const String expectedGolden200PlusEv2 = 'Golden 200 · +0.7 EV 2';
const String expectedGolden200PlusEv3 = 'Golden 200 · +0.7 EV 3';
const String expectedGolden200MinusEv = 'Golden 200 · -0.5 EV';
const String expectedGolden200Push1 = 'Golden 200 · Push +1';
const String expectedGolden200Push1PlusEv = 'Golden 200 · Push +1 · +0.7 EV';
const String expectedGolden200Pull1 = 'Golden 200 · Pull −1';
const String expectedGolden200Sepia = 'Golden 200 · Sepia';
const String expectedGolden200Lut = 'Golden 200 · LUT';
const String expectedGolden200Framed = 'Golden 200 · Framed';
const String expectedGolden200Crop = 'Golden 200 · 1.5×';
const String expectedGolden200FullFrame = 'Golden 200 · Full Frame';
const String expectedGolden200Edited = 'Golden 200 · Edited';
const String expectedGolden200Edited2 = 'Golden 200 · Edited 2';
const String expectedGolden200Trim = 'Golden 200 · Trim';
const String expectedGolden200HalfSpeed = 'Golden 200 · 0.5×';
const String expectedGolden200DoubleSpeed = 'Golden 200 · 2×';
const String expectedGolden200Zoom = 'Golden 200 · 1.4×';
const String expectedGolden200Pan = 'Golden 200 · Pan';
const String expectedGolden200Keyframes = 'Golden 200 · Keyframes';
const String expectedClassicBw = 'Classic B&W';
const String expectedClassicBwRed = 'Classic B&W · Red';
const String expectedClassicBwSepia = 'Classic B&W · Sepia';
const String expectedChrome64 = 'Chrome 64';
const String expectedChrome64Copy = 'Chrome 64 · Copy';
const String expectedChrome64PlusEv = 'Chrome 64 · +0.7 EV';
const String expectedTungsten800T = 'Tungsten 800T';
const String expectedEditedSuffix = ' · Edited';
const String expectedRaw = 'RAW';
const String expectedRawCopy = 'RAW · Copy';
const String expectedLog = 'Log';
const String expectedLogCopy = 'Log · Copy';
const String expectedOverflow3Of3Suffix = '3/3';
const String expectedCount4Of4 = '4/4';
const String expectedVersions2Of2 = 'Versions 2/2';
const String expectedVersions3Of3 = 'Versions 3/3';
const String expectedVersions4Of4 = 'Versions 4/4';

const List<String> _bundledRobotoMonoFontPaths = <String>[
  'assets/fonts/Roboto_Mono/RobotoMono-Regular.ttf',
  'assets/fonts/Roboto_Mono/RobotoMono-Medium.ttf',
  'assets/fonts/Roboto_Mono/RobotoMono-Bold.ttf',
];

Future<void> loadBundledRobotoMonoFontForTest() async {
  final loader = FontLoader(FilmicTheme.monospaceFontFamily);
  var loadedAny = false;
  for (final relPath in _bundledRobotoMonoFontPaths) {
    final file = File(relPath);
    if (file.existsSync()) {
      final bytes = file.readAsBytesSync();
      loader.addFont(Future<ByteData>.value(ByteData.sublistView(bytes)));
      loadedAny = true;
    }
  }
  if (loadedAny) {
    await loader.load();
  }
}

final DateTime sampleClipCapturedUtc = DateTime.utc(2026, 11, 25, 1, 0);

DarkroomStackVariantSpec buildPresetSpec(
  FilmStockPreset preset, {
  String id = idV1,
  FilmRecipe? recipe,
  bool includeBaseline = true,
  DarkroomStackBaseKind baseKind = DarkroomStackBaseKind.filmStock,
  FilmPushPullStop pushPullStop = FilmPushPullStop.boxSpeed,
  String? savedCubeLutId,
  double? customLutMixStrength,
  DarkroomVariantMediaDetails mediaDetails =
      const DarkroomPhotoVariantDetails(),
}) {
  return DarkroomStackVariantSpec(
    id: id,
    stockId: preset.id,
    stockName: preset.name,
    recipeSnapshot: recipe ?? preset.recipe,
    baselineRecipe: includeBaseline ? preset.recipe : null,
    baseKind: baseKind,
    pushPullStop: pushPullStop,
    savedCubeLutId: savedCubeLutId,
    customLutMixStrength: customLutMixStrength,
    mediaDetails: mediaDetails,
  );
}

Uint8List makeStackTestSampleBmp() {
  final pixels =
      Uint8List(sampleBmpWidth * sampleBmpHeight * BmpRgbDecoder.rgbChannels);
  for (var i = 0; i < pixels.length; i += BmpRgbDecoder.rgbChannels) {
    pixels[i] = sampleGrayR;
    pixels[i + 1] = sampleGrayG;
    pixels[i + 2] = sampleGrayB;
  }
  return BmpRgbDecoder.encodeRgb8ToBmp(
    pixels,
    width: sampleBmpWidth,
    height: sampleBmpHeight,
  );
}

List<FilmStockPreset> loadFullStockCatalog(FilmicBridgeService bridge) =>
    <FilmStockPreset>[
      for (final stockId in FilmStockId.values) bridge.presetForStock(stockId),
    ];

VideoRollItem buildTestVideoVariant({
  required String id,
  required FilmRecipe recipe,
  required Uint8List posterBmp,
  FilmStockId stockId = FilmStockId.golden200,
  FilmPushPullStop pushPullStop = FilmPushPullStop.boxSpeed,
  int? trimStartMs,
  int? trimEndMs,
  double playbackSpeed = VideoPlaybackSpeedPreset.defaultSpeed,
  double cropZoom = VideoFrameReframe.minZoom,
  double panX = 0.0,
  List<VideoGradeKeyframe> keyframes = const <VideoGradeKeyframe>[],
  String videoFilePath = logFileName,
  String? developedVideoPath = dev1FileName,
  String? exportBasename,
}) {
  return VideoRollItem(
    id: id,
    capturedAt: sampleClipCapturedUtc,
    videoFilePath: videoFilePath,
    developedVideoPath: developedVideoPath,
    fileStatus: VideoClipFileStatus.recorded,
    posterBmpBytes: posterBmp,
    rawLogPosterBmpBytes: posterBmp,
    recordedFrameBmps: <Uint8List>[posterBmp],
    width: sampleBmpWidth,
    height: sampleBmpHeight,
    fps: nominalVideoFps,
    duration: sampleClipDuration,
    droppedFrames: 0,
    is10BitLog: true,
    logSource: rust_api.HardwareLogSource.hlg10,
    logSourceLabel: hlg10Label,
    stockId: stockId,
    recipeSnapshot: recipe,
    pushPullStop: pushPullStop,
    trimStartMs: trimStartMs,
    trimEndMs: trimEndMs,
    playbackSpeed: playbackSpeed,
    cropZoom: cropZoom,
    panX: panX,
    gradeKeyframes: keyframes,
    exportBasename: exportBasename,
  );
}

Future<FilmicStudioController> mountTwoVersionPhotoStackInDarkroom(
  WidgetTester tester, {
  required Size viewport,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final locations = createTestStorageLocations();
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer(locations: locations);
    await selectCalibrationBench(container);
  });
  addTearDown(container.dispose);

  final controller = container.read(filmicStudioControllerProvider.notifier)
    ..selectFilmStock(FilmStockId.golden200)
    ..selectCaptureMode(CaptureMode.singleRawDng);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(settlePumpDuration);
  expect(tester.takeException(), isNull);

  await tester.runAsync(() async {
    await controller.triggerShutterCapture();
    await controller.waitForPendingCaptureFlushes();
    await controller.duplicateCaptureAsNewRender(sourceRenderId: photo1Id);
    await controller.waitForPendingCaptureFlushes();
    await Future<void>.delayed(ioSettleDelayDuration);
  });
  controller.selectWorkspace(WorkspaceTab.darkroom);
  await tester.pump(settlePumpDuration);
  await tester.pumpAndSettle();
  expect(tester.takeException(), isNull);
  return controller;
}

Future<void> tapAddPhotoVersionAndSettle(
  WidgetTester tester,
  FilmicStudioController controller,
) async {
  await tester.tap(find.byKey(DarkroomStackSwitcherPill.addRenderButtonKey));
  await tester.runAsync(() async {
    await controller.waitForPendingCaptureFlushes();
    await Future<void>.delayed(ioSettleDelayDuration);
  });
  await tester.pump(settlePumpDuration);
  await tester.pumpAndSettle();
  expect(tester.takeException(), isNull);
}

Future<ProviderContainer> mountTwoVersionVideoStackInDarkroom(
  WidgetTester tester,
  FilmicBridgeService bridge, {
  required Size viewport,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = unitPixelRatio;
  const orientationChannel = MethodChannel(orientationChannelName);
  TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .setMockMethodCallHandler(orientationChannel, (_) async => null);
  final tempDir = Directory.systemTemp.createTempSync(videoTempPrefix);
  addTearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(orientationChannel, null);
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    if (tempDir.existsSync()) {
      tempDir.deleteSync(recursive: true);
    }
  });

  final logFile = File('${tempDir.path}/$logFileName')
    ..writeAsBytesSync(dummyMp4Bytes);
  final devFile = File('${tempDir.path}/$dev1FileName')
    ..writeAsBytesSync(dummyMp4Bytes);
  final locations = createTestStorageLocations();
  final logBmp = makeStackTestSampleBmp();
  final goldenPreset = bridge.presetForStock(FilmStockId.golden200);
  final v1Clip = buildTestVideoVariant(
    id: video1Id,
    recipe: goldenPreset.recipe,
    posterBmp: logBmp,
    videoFilePath: logFile.path,
    developedVideoPath: devFile.path,
    exportBasename: videoExportBasename,
  );

  await tester.pumpWidget(
    ProviderScope(
      overrides: <Override>[
        ...testStorageOverrides(locations),
        crossPlatformCameraServiceProvider.overrideWith(
          (ref) => CrossPlatformCameraService(
            controllerOverride: PlatformWebCameraController(
              platformOverride: HostCameraPlatform.android,
            ),
          ),
        ),
      ],
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump();

  final scope = ProviderScope.containerOf(
    tester.element(find.byType(FilmicCameraApp)),
  );
  final controller = scope.read(filmicStudioControllerProvider.notifier);
  controller.seedVideoRollItemsForTest(<VideoRollItem>[v1Clip]);
  await controller.duplicateVideoClipAsNewRender(sourceClipId: video1Id);
  controller.selectWorkspace(WorkspaceTab.darkroom);
  await tester.pump(settlePumpDuration);
  await tester.pump();
  return scope;
}

void expectAllStackLabelsUnique(List<String> labels) {
  expect(
    labels.toSet().length,
    equals(labels.length),
    reason: 'Every chip label in a stack must be 100% unique: $labels',
  );
}

void expectCleanBorderlessSwitcherSurface(
  WidgetTester tester,
  Finder pillFinder,
) {
  expect(
    find.descendant(
      of: pillFinder,
      matching: find.byType(HorizontalEdgeFadeMask),
    ),
    findsOneWidget,
    reason:
        'DarkroomStackSwitcherPill must unconditionally wrap its chip row in HorizontalEdgeFadeMask',
  );

  final descendants = find.descendant(
    of: pillFinder,
    matching: find.byWidgetPredicate((widget) {
      if (widget is Container && widget.decoration is BoxDecoration) {
        return true;
      }
      if (widget is AnimatedContainer && widget.decoration is BoxDecoration) {
        return true;
      }
      if (widget is DecoratedBox && widget.decoration is BoxDecoration) {
        return true;
      }
      return false;
    }),
  );

  for (final element in descendants.evaluate()) {
    final widget = element.widget;
    final BoxDecoration decoration;
    if (widget is Container) {
      decoration = widget.decoration! as BoxDecoration;
    } else if (widget is AnimatedContainer) {
      decoration = widget.decoration! as BoxDecoration;
    } else {
      decoration = (widget as DecoratedBox).decoration as BoxDecoration;
    }
    expect(
      decoration.border,
      isNull,
      reason: 'DarkroomStackSwitcherPill must contain zero Border.all',
    );
    expect(
      decoration.shape,
      isNot(equals(BoxShape.circle)),
      reason:
          'DarkroomStackSwitcherPill must contain zero nested BoxShape.circle fills',
    );
    final isOuterFrostedSurface =
        element.findAncestorWidgetOfExactType<FilmicFrostedOverlaySurface>() !=
                null &&
            element.findAncestorWidgetOfExactType<FilmicTallyChoice>() == null;
    final isBrassTally =
        element.findAncestorWidgetOfExactType<FilmicBrassTally>() != null;
    if (!isOuterFrostedSurface && !isBrassTally) {
      final fillAlpha = decoration.color?.a ?? 0.0;
      expect(
        fillAlpha,
        equals(0.0),
        reason:
            'Chips and + button must have zero nested opaque/tinted pill fills',
      );
    }
  }
}

void expectActiveChipAndBrassTallyVisibleInScrollViewport({
  required WidgetTester tester,
  required Finder pillFinder,
  required String activeRenderId,
  required double viewportWidth,
}) {
  expect(tester.takeException(), isNull);

  final pillRect = tester.getRect(pillFinder);
  expect(pillRect.left, greaterThanOrEqualTo(-rectContainmentEpsilonDp));
  expect(
    pillRect.right,
    lessThanOrEqualTo(viewportWidth + rectContainmentEpsilonDp),
  );

  final scrollFinder = find.descendant(
    of: pillFinder,
    matching: find.byType(SingleChildScrollView),
  );
  expect(scrollFinder, findsOneWidget);
  final scrollRect = tester.getRect(scrollFinder);

  final activeChipFinder =
      find.byKey(DarkroomStackSwitcherPill.renderChipKey(activeRenderId));
  expect(activeChipFinder, findsOneWidget);
  final chipRect = tester.getRect(activeChipFinder);

  final tallyFinder = find.descendant(
    of: activeChipFinder,
    matching: find.byKey(FilmicBrassTally.activeKey),
  );
  expect(tallyFinder, findsOneWidget);
  final tallyRect = tester.getRect(tallyFinder);

  expect(
    tallyRect.left,
    greaterThanOrEqualTo(scrollRect.left - rectContainmentEpsilonDp),
    reason:
        'Active FilmicBrassTally ($tallyRect) must not be clipped past left of scroll area ($scrollRect)',
  );
  expect(
    tallyRect.right,
    lessThanOrEqualTo(scrollRect.right + rectContainmentEpsilonDp),
    reason:
        'Active FilmicBrassTally ($tallyRect) must not be clipped past right of scroll area ($scrollRect)',
  );
  if (chipRect.width <= scrollRect.width + rectContainmentEpsilonDp) {
    expect(
      chipRect.left,
      greaterThanOrEqualTo(scrollRect.left - rectContainmentEpsilonDp),
      reason:
          'Active chip ($chipRect) must be scrolled inside left bound of scroll area ($scrollRect)',
    );
    expect(
      chipRect.right,
      lessThanOrEqualTo(scrollRect.right + rectContainmentEpsilonDp),
      reason:
          'Active chip ($chipRect) must be scrolled inside right bound of scroll area ($scrollRect)',
    );
  } else {
    expect(
      (chipRect.center.dx - scrollRect.center.dx).abs(),
      lessThanOrEqualTo(wideChipCenterEpsilonDp),
      reason:
          'Oversized active chip ($chipRect) must be centered inside scroll area ($scrollRect)',
    );
  }
}
