import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_overlays.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:filmic/src/services/hardware_camera_models.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _unfoldedPortraitViewport = Size(701.0, 841.0);
const Size _foldedOuterCoverViewport = Size(411.0, 797.0);
const double _unitPixelRatio = 1.0;
const Duration _settleDuration = Duration(milliseconds: 220);
const double _scrollDeltaPx = 220.0;
const double _geomEpsilon = 1.5;
const double _maxSnugChevronGapDp = 16.0;
const double _svgTestCanvasDim = 24.0;
const double _tabletopTopInset = 44.0;
const double _tabletopBottomInset = 24.0;
const Rect _tabletopHorizontalCrease = Rect.fromLTWH(0.0, 410.0, 701.0, 20.0);
const double _pinchScaleSample = 1.35;
const double _focalMatchEpsilon = 0.25;
const double _defaultMainFocalMm = 24.0;
const double _defaultUltraWideFocalMm = 16.0;
const double _defaultTeleNativeFocalMm = 104.0;
const double _sensorW = 9.8;
const double _sensorH = 7.35;
const int _pixelW = 4000;
const int _pixelH = 3000;
const int _webMinExposureNs = 100000;
const int _webMaxExposureNs = 1000000000;
const String _retiredPinchZoomText = 'Pinch Zoom';

const List<LensRoute> _fourCalibratedStops = <LensRoute>[
  LensRoute(
    physicalCameraId: 'uw',
    equivalentFocalMm: _defaultUltraWideFocalMm,
    cropFactor: 1.0,
    effectiveMegapixels: 12.0,
  ),
  LensRoute(
    physicalCameraId: 'main',
    equivalentFocalMm: _defaultMainFocalMm,
    cropFactor: 1.0,
    effectiveMegapixels: 48.0,
  ),
  LensRoute(
    physicalCameraId: 'main',
    equivalentFocalMm: _defaultMainFocalMm,
    cropFactor: 2.0,
    effectiveMegapixels: 12.0,
  ),
  LensRoute(
    physicalCameraId: 'tele',
    equivalentFocalMm: _defaultTeleNativeFocalMm,
    cropFactor: 2.0,
    effectiveMegapixels: 12.0,
  ),
];

const List<LensRoute> _twoUncalibratedStops = <LensRoute>[
  LensRoute(
    physicalCameraId: '0',
    equivalentFocalMm: _defaultMainFocalMm,
    cropFactor: 1.0,
    effectiveMegapixels: 12.0,
  ),
  LensRoute(
    physicalCameraId: '0',
    equivalentFocalMm: _defaultMainFocalMm,
    cropFactor: 2.0,
    effectiveMegapixels: 3.0,
  ),
];

class _FixedDisplayPostureNotifier extends DisplayPostureNotifier {
  _FixedDisplayPostureNotifier(this._fixed);

  final DisplayPosture _fixed;

  @override
  DisplayPosture build() => _fixed;
}

const List<PhysicalCamera> _dualPhysicalCameras = <PhysicalCamera>[
  PhysicalCamera(
    cameraId: '0',
    focalLengthMm: 6.8,
    sensorWidthMm: _sensorW,
    sensorHeightMm: _sensorH,
    pixelWidth: _pixelW,
    pixelHeight: _pixelH,
  ),
  PhysicalCamera(
    cameraId: '1',
    focalLengthMm: 15.0,
    sensorWidthMm: _sensorW,
    sensorHeightMm: _sensorH,
    pixelWidth: _pixelW,
    pixelHeight: _pixelH,
  ),
];

bool _hasFourSidedBorder(BoxBorder? border) {
  if (border is! Border) {
    return false;
  }
  return border.top.style != BorderStyle.none &&
      border.right.style != BorderStyle.none &&
      border.bottom.style != BorderStyle.none &&
      border.left.style != BorderStyle.none;
}

void _expectBorderlessSubtree(Finder root, {required String label}) {
  final descendants = find.descendant(
    of: root,
    matching: find.byWidgetPredicate(
      (widget) => widget is Container || widget is DecoratedBox,
    ),
  );
  for (final elem in descendants.evaluate()) {
    final Decoration? dec = switch (elem.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    if (dec is BoxDecoration) {
      expect(
        _hasFourSidedBorder(dec.border),
        isFalse,
        reason: '$label must remain borderless (found ${dec.border})',
      );
    }
  }
}

Future<ProviderContainer> _pumpWorkspace(
  WidgetTester tester, {
  required Size viewport,
  required Widget child,
  EdgeInsets padding = EdgeInsets.zero,
  DisplayPosture posture = DisplayPosture.neutral,
  List<ui.DisplayFeature> displayFeatures = const <ui.DisplayFeature>[],
  StorageLocations? locations,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = _unitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });

  final container = createTestContainer(
    locations: locations,
    extraOverrides: <Override>[
      displayPostureProvider.overrideWith(
        () => _FixedDisplayPostureNotifier(posture),
      ),
    ],
  );
  addTearDown(container.dispose);
  await tester.runAsync(() => selectCalibrationBench(container));

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        home: MediaQuery(
          data: MediaQueryData(
            size: viewport,
            padding: padding,
            viewPadding: padding,
            displayFeatures: displayFeatures,
          ),
          child: Scaffold(body: child),
        ),
      ),
    ),
  );
  await tester.pump(_settleDuration);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Wave S93 — Settings (?) info sheets, Capture Mode & Pinch Zoom', () {
    testWidgets(
      '1. (?) info buttons on Photo Format, Photo Quality, Capture Mode, and Save RAW to Photos open borderless sheets with accurate copy',
      (tester) async {
        await _pumpWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          child: const DiagnosticsWorkspace(),
        );

        final specs =
            <
              ({
                Key buttonKey,
                String expectedTitle,
                List<String> expectedSnippets,
              })
            >[
              (
                buttonKey: FilmicSettingsKeys.settingsInfoPhotoFormat,
                expectedTitle: StringConstants.settingsPhotoDeliveryFormatLabel,
                expectedSnippets: <String>[
                  StringConstants.settingsInfoPhotoFormatJpegBody,
                  StringConstants.settingsInfoPhotoFormatWebpBody,
                  StringConstants.settingsInfoPhotoFormatJxlBody,
                ],
              ),
              (
                buttonKey: FilmicSettingsKeys.settingsInfoPhotoQuality,
                expectedTitle: StringConstants.settingsPhotoQualityLabel,
                expectedSnippets: <String>[
                  StringConstants.settingsInfoPhotoQualityStandardHeading,
                  StringConstants.settingsInfoPhotoQualityStandardBody,
                  StringConstants.settingsInfoPhotoQualityMaximumHeading,
                  StringConstants.settingsInfoPhotoQualityMaximumBody,
                  StringConstants.settingsInfoPhotoQualityFootnote,
                ],
              ),
              (
                buttonKey: FilmicSettingsKeys.settingsInfoCaptureMode,
                expectedTitle: StringConstants.settingsCaptureModeLabel,
                expectedSnippets: <String>[
                  StringConstants.settingsInfoCaptureModeSingleBody,
                  StringConstants.settingsInfoCaptureModeLowLightHeading,
                  StringConstants.settingsInfoCaptureModeLowLightBody,
                  StringConstants.settingsInfoCaptureModeHdrHeading,
                  StringConstants.settingsInfoCaptureModeHdrBody,
                  StringConstants.settingsInfoCaptureModeDoubleBody,
                ],
              ),
              (
                buttonKey: FilmicSettingsKeys.settingsInfoSaveRaw,
                expectedTitle: StringConstants.settingsSaveRawDngLabel,
                expectedSnippets: <String>[
                  StringConstants.settingsInfoSaveRawOffBody,
                  StringConstants.settingsInfoSaveRawOnBody,
                ],
              ),
            ];

        for (final spec in specs) {
          final btn = find.byKey(spec.buttonKey);
          await tester.ensureVisible(btn);
          await tester.pump();
          expect(btn, findsOneWidget);
          final btnSize = tester.getSize(btn);
          expect(
            btnSize.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
          expect(
            btnSize.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );

          await tester.tap(btn);
          await tester.pumpAndSettle();

          final sheet = find.byKey(FilmicSettingsKeys.settingsInfoSheet);
          expect(sheet, findsOneWidget);
          _expectBorderlessSubtree(sheet, label: spec.expectedTitle);
          expect(
            find.descendant(of: sheet, matching: find.text(spec.expectedTitle)),
            findsOneWidget,
          );
          for (final snippet in spec.expectedSnippets) {
            expect(
              find.descendant(of: sheet, matching: find.text(snippet)),
              findsOneWidget,
              reason: 'Missing copy in ${spec.expectedTitle} sheet: $snippet',
            );
          }

          await tester.tap(
            find.byKey(FilmicSettingsKeys.settingsInfoSheetCloseButton),
          );
          await tester.pumpAndSettle();
          expect(sheet, findsNothing);
        }
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '2. Settings Capture Mode omits Video while Single, Low-Light 4x, HDR, and Double Exposure remain selectable',
      (tester) async {
        final container = await _pumpWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          child: const DiagnosticsWorkspace(),
        );

        expect(
          find.byKey(FilmicSettingsKeys.captureFormat(CaptureMode.video.name)),
          findsNothing,
        );

        for (final mode in const <CaptureMode>[
          CaptureMode.burstStack4x,
          CaptureMode.bracketHdr3x,
          CaptureMode.multiExposure2x,
        ]) {
          final pill = find.byKey(FilmicSettingsKeys.captureFormat(mode.name));
          await tester.ensureVisible(pill);
          await tester.tap(pill);
          await tester.pump();
          expect(
            container.read(filmicStudioControllerProvider).captureMode,
            equals(mode),
          );
        }

        final singlePill = find.byKey(FilmicSettingsKeys.captureModeSingle);
        await tester.ensureVisible(singlePill);
        await tester.tap(singlePill);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .captureMode
              .isSingleShotPhoto,
          isTrue,
        );
      },
    );

    testWidgets(
      '3. DiagnosticsPhotoFrameRows renders swipeable miniature cards with all 5 preset keys and opens full-size PageView picker sheet',
      (tester) async {
        final container = await _pumpWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          child: const DiagnosticsWorkspace(),
        );

        final carousel = find.byKey(
          FilmicSettingsKeys.photoFramePreviewCarousel,
        );
        await tester.scrollUntilVisible(
          carousel,
          _scrollDeltaPx,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();

        expect(carousel, findsOneWidget);
        _expectBorderlessSubtree(carousel, label: 'PhotoFramePreviewCarousel');
        for (final preset in PhotoFramePreset.values) {
          expect(
            find.byKey(
              FilmicSettingsKeys.photoFramePreset(preset.name),
              skipOffstage: false,
            ),
            findsOneWidget,
            reason: 'Missing miniature card for ${preset.name}',
          );
        }

        // Swipe horizontal miniature strip to reveal the 5th card (35mm) onscreen.
        await tester.drag(carousel, const Offset(-220.0, 0.0));
        await tester.pumpAndSettle();
        expect(
          find.byKey(
            FilmicSettingsKeys.photoFramePreset(
              PhotoFramePreset.filmRebate35mm.name,
            ),
          ),
          findsOneWidget,
        );
        await tester.drag(carousel, const Offset(220.0, 0.0));
        await tester.pumpAndSettle();

        // Tap Gallery card directly in the carousel strip.
        final galleryCard = find.byKey(
          FilmicSettingsKeys.photoFramePreset(
            PhotoFramePreset.galleryWhite.name,
          ),
        );
        await tester.tap(galleryCard);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .photoFrameConfig
              .preset,
          equals(PhotoFramePreset.galleryWhite),
        );

        // Open full-size swipeable PageView picker sheet via Preview button.
        final previewBtn = find.byKey(
          FilmicSettingsKeys.photoFramePreviewButton,
        );
        await tester.ensureVisible(previewBtn);
        await tester.tap(previewBtn);
        await tester.pumpAndSettle();

        final sheet = find.byKey(FilmicSettingsKeys.photoFrameSwipeSheet);
        final pageView = find.byKey(FilmicSettingsKeys.photoFrameSwipePageView);
        expect(sheet, findsOneWidget);
        expect(pageView, findsOneWidget);
        _expectBorderlessSubtree(sheet, label: 'PhotoFrameSwipePickerSheet');

        // Swipe left inside PageView: galleryWhite -> obsidianMatte immediately.
        await tester.drag(pageView, const Offset(-260.0, 0.0));
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .photoFrameConfig
              .preset,
          equals(PhotoFramePreset.obsidianMatte),
        );

        // Frame metadata field toggles live inside the sheet when enabled.
        final filmSimToggle = find.byKey(
          FilmicSettingsKeys.photoFrameSheetFieldFilmSim,
        );
        expect(filmSimToggle, findsOneWidget);
        await tester.tap(filmSimToggle);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .photoFrameConfig
              .showFilmSimulation,
          isFalse,
        );

        await tester.tap(
          find.byKey(FilmicSettingsKeys.photoFrameSheetDoneButton),
        );
        await tester.pumpAndSettle();
        expect(sheet, findsNothing);
      },
    );

    testWidgets(
      '4. Golden Ratio SVG parses cleanly into an unobstructed rectangle + Fibonacci spiral distinct from Rule of Thirds',
      (tester) async {
        const iconSize = Size.square(_svgTestCanvasDim);
        final goldenPath = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicCameraModeSvgPaths.gridGoldenRatioPath,
          iconSize,
        );
        final thirdsPath = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicCameraModeSvgPaths.gridRuleOfThirdsPath,
          iconSize,
        );
        final goldenBounds = goldenPath.getBounds();
        final thirdsBounds = thirdsPath.getBounds();

        expect(goldenBounds.isEmpty, isFalse);
        expect(goldenBounds.width, closeTo(18.0, _geomEpsilon));
        expect(goldenBounds.height, closeTo(11.6, _geomEpsilon));
        expect(
          goldenBounds.width / goldenBounds.height,
          greaterThan(1.4),
          reason: 'Golden Ratio icon must render a wide golden rectangle',
        );
        expect(goldenBounds, isNot(equals(thirdsBounds)));

        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: Center(
                child: ViewfinderGridModeVectorIcon(
                  mode: ViewfinderGridMode.goldenRatio,
                  size: _svgTestCanvasDim,
                ),
              ),
            ),
          ),
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      '5. PinchZoomMode defaults to continuous, normalizes legacy steppedStops on restore, and omits Pinch Zoom row in Settings',
      (tester) async {
        final locations = createTestStorageLocations();
        final legacyStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: const FilmicBridgeService(),
        );
        await tester.runAsync(
          () => legacyStore.persistPinchZoomMode(PinchZoomMode.steppedStops),
        );

        final container = await _pumpWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          locations: locations,
          child: const DiagnosticsWorkspace(),
        );

        final state = container.read(filmicStudioControllerProvider);
        expect(state.pinchZoomMode, equals(PinchZoomMode.continuous));
        expect(find.text(_retiredPinchZoomText), findsNothing);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.setAvailablePhysicalCameras(_dualPhysicalCameras);
        final mainStop = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('0')!;
        await controller.selectFocalStopWithRouting(mainStop);
        controller
          ..beginPinchZoom()
          ..updatePinchZoom(_pinchScaleSample)
          ..endPinchZoom();
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(
            mainStop.framedFocalMm * _pinchScaleSample,
            _focalMatchEpsilon,
          ),
        );
      },
    );
  });

  group('Wave S93 — Zoom Rail Order, Exposure Chevron & Hero Layouts', () {
    testWidgets(
      '6. Vertical FloatingFocalLengthSelector orders 2x/208 above 1x/16 while horizontal orders 1x/16 left of 2x/208',
      (tester) async {
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                children: <Widget>[
                  FloatingFocalLengthSelector(
                    stops: _fourCalibratedStops,
                    activeStop: _fourCalibratedStops[1],
                    onSelectStop: (_) {},
                    axis: Axis.vertical,
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();

        final top208 = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('208')),
        );
        final mid48 = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('48')),
        );
        final mid24 = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('24')),
        );
        final bottom16 = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('16')),
        );
        expect(top208.dy, lessThan(mid48.dy));
        expect(mid48.dy, lessThan(mid24.dy));
        expect(mid24.dy, lessThan(bottom16.dy));

        // Also check uncalibrated relative zoom factors (2x above 1x).
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: FloatingFocalLengthSelector(
                  stops: _twoUncalibratedStops,
                  activeStop: _twoUncalibratedStops.first,
                  onSelectStop: (_) {},
                  axis: Axis.vertical,
                  hasCalibratedFocalLength: false,
                  mainBaseFocalMm: _defaultMainFocalMm,
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        final vertical2x = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('2x')),
        );
        final vertical1x = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('1x')),
        );
        expect(vertical2x.dy, lessThan(vertical1x.dy));

        // Horizontal keeps wide (16 / 1x) on the left and tele (208 / 2x) on the right.
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: FloatingFocalLengthSelector(
                  stops: _fourCalibratedStops,
                  activeStop: _fourCalibratedStops[1],
                  onSelectStop: (_) {},
                  axis: Axis.horizontal,
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        final left16 = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('16')),
        );
        final right208 = tester.getCenter(
          find.byKey(FilmicViewfinderKeys.lensPill('208')),
        );
        expect(left16.dx, lessThan(right208.dx));
      },
    );

    testWidgets(
      '7. TopTelemetryPlate keeps exposure chevron snug next to AE · 1/125 when aperture and ISO are absent',
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.runAsync(() => selectCalibrationBench(container));
        final baseState = container.read(filmicStudioControllerProvider);
        final webLikeState = baseState.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            deviceMake: 'Web',
            deviceModel: 'Webcam',
            cfaPattern: HardwareCameraCapabilities.noCfaPattern,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
            exposureTimeRangeNs: ExposureTimeRange(
              minNs: _webMinExposureNs,
              maxNs: _webMaxExposureNs,
            ),
            isoRange: IsoRange.zero,
          ),
          cameraApertureFNumbers: const <String, double>{},
          clearLiveApertureFNumber: true,
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: _phonePortraitViewport.width,
                child: TopTelemetryPlate(
                  studioState: webLikeState,
                  showManualDials: false,
                  showToolsBar: false,
                  showLiveScopes: false,
                  onToggleManualDials: () {},
                  onToggleToolsBar: () {},
                  onToggleLiveScopes: () {},
                  onToggleZebra: () {},
                  onToggleFocusPeaking: () {},
                  onCycleCaptureMode: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final textFinder = find.byKey(
          FilmicViewfinderKeys.topExposureReadoutText,
        );
        final chevronFinder = find.byKey(
          FilmicViewfinderKeys.exposurePillChevronOpen,
        );
        expect(textFinder, findsOneWidget);
        expect(chevronFinder, findsOneWidget);
        expect(
          tester.widget<Text>(textFinder).data,
          equals(
            '${StringConstants.modeAutoExposureShort}'
            '${StringConstants.readoutSeparator}'
            '${AppConstants.formatShutterSpeed(webLikeState.displayedShutterSpeedS)}',
          ),
        );

        final textRect = tester.getRect(textFinder);
        final chevronRect = tester.getRect(chevronFinder);
        final gap = chevronRect.left - textRect.right;
        expect(
          gap,
          greaterThanOrEqualTo(0.0),
          reason: 'Chevron must sit cleanly to the right of the readout',
        );
        expect(
          gap,
          lessThanOrEqualTo(_maxSnugChevronGapDp),
          reason: 'Chevron must sit snug next to AE · 1/125 (gap=$gap)',
        );

        final tooltipFinder = find.ancestor(
          of: find.byKey(FilmicViewfinderKeys.toggleManualDialsButton),
          matching: find.byType(Tooltip),
        );
        expect(
          tester.widget<Tooltip>(tooltipFinder.first).message,
          equals(StringConstants.topTelemetryOpenDialsTooltip),
        );
      },
    );

    testWidgets(
      '8. Tablet Shutter row is hidden on standard phone and visible on unfolded tablet or foldable device',
      (tester) async {
        // Standard phone (390x844, non-foldable) -> hidden.
        await _pumpWorkspace(
          tester,
          viewport: _phonePortraitViewport,
          posture: DisplayPosture.neutral,
          child: const DiagnosticsWorkspace(),
        );
        expect(
          find.text(StringConstants.settingsTabletShutterLabel),
          findsNothing,
        );

        // Unfolded tablet portrait (701x841) -> visible.
        await _pumpWorkspace(
          tester,
          viewport: _unfoldedPortraitViewport,
          posture: DisplayPosture.neutral,
          child: const DiagnosticsWorkspace(),
        );
        final tabletLabel = find.text(
          StringConstants.settingsTabletShutterLabel,
        );
        await tester.scrollUntilVisible(
          tabletLabel,
          _scrollDeltaPx,
          scrollable: find.byType(Scrollable).first,
        );
        expect(tabletLabel, findsOneWidget);

        // Folded outer cover (411x797) with isFoldableDevice=true -> visible.
        await _pumpWorkspace(
          tester,
          viewport: _foldedOuterCoverViewport,
          posture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.closed,
            isFoldableDevice: true,
          ),
          child: const DiagnosticsWorkspace(),
        );
        await tester.scrollUntilVisible(
          tabletLabel,
          _scrollDeltaPx,
          scrollable: find.byType(Scrollable).first,
        );
        expect(tabletLabel, findsOneWidget);
      },
    );

    testWidgets(
      '9. Unfolded flat portrait and Tabletop maximize hero live viewfinder without top safe-inset shrinkage',
      (tester) async {
        const safePadding = EdgeInsets.only(
          top: _tabletopTopInset,
          bottom: _tabletopBottomInset,
        );

        // A. Flat unfolded portrait (701x841): full centered 3:4 hero fills 100% height!
        await _pumpWorkspace(
          tester,
          viewport: _unfoldedPortraitViewport,
          padding: safePadding,
          posture: DisplayPosture.neutral,
          child: const ViewfinderWorkspace(),
        );
        final flatFrameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        expect(
          flatFrameRect.top,
          closeTo(0.0, _geomEpsilon),
          reason:
              'Unfolded flat portrait hero frame must fill full viewport height from y=0',
        );
        expect(
          flatFrameRect.height,
          closeTo(_unfoldedPortraitViewport.height, _geomEpsilon),
          reason:
              'Unfolded flat portrait hero frame must not shrink for compactRestingDeckMinHeight',
        );
        expect(tester.takeException(), isNull);

        // B. Tabletop / Flex Mode (701x841 with horizontal crease at y=410..430):
        // upper viewfinder fills 100% of upperHeight (0..410) with zero top padding gap!
        await _pumpWorkspace(
          tester,
          viewport: _unfoldedPortraitViewport,
          padding: safePadding,
          posture: const DisplayPosture(
            hingeStatus: DisplayHingeStatus.partiallyOpen,
            divisionRects: <Rect>[_tabletopHorizontalCrease],
            isFoldableDevice: true,
          ),
          displayFeatures: const <ui.DisplayFeature>[
            ui.DisplayFeature(
              bounds: _tabletopHorizontalCrease,
              type: ui.DisplayFeatureType.fold,
              state: ui.DisplayFeatureState.postureHalfOpened,
            ),
          ],
          child: const ViewfinderWorkspace(),
        );
        expect(
          find.byKey(FilmicViewfinderKeys.viewfinderTabletopLayout),
          findsOneWidget,
        );
        final tabletopFrameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        expect(
          tabletopFrameRect.top,
          closeTo(0.0, _geomEpsilon),
          reason:
              'Tabletop viewfinder frame must start at y=0 without outer top safe-inset padding',
        );
        expect(
          tabletopFrameRect.height,
          closeTo(_tabletopHorizontalCrease.top, _geomEpsilon),
          reason:
              'Tabletop viewfinder frame must fill 100% of upper half-screen height',
        );
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'PhotoFrameSwipePickerSheet keeps all 5 dots and metadata toggles unclipped in 378dp tabletop subscreen',
      (tester) async {
        const subscreenSize = Size(701.0, 378.0);
        final container = await _pumpWorkspace(
          tester,
          viewport: subscreenSize,
          padding: EdgeInsets.zero,
          child: const DiagnosticsWorkspace(),
        );
        final previewBtn = find.byKey(
          FilmicSettingsKeys.photoFramePreviewButton,
        );
        await tester.scrollUntilVisible(
          previewBtn,
          120.0,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.tap(previewBtn);
        await tester.pumpAndSettle();

        // Swipe from Off -> Gallery so the 3 metadata toggle buttons also appear.
        await tester.drag(
          find.byKey(FilmicSettingsKeys.photoFrameSwipePageView),
          const Offset(-280.0, 0.0),
        );
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider.notifier)
              .effectivePhotoFrameConfig
              .preset,
          equals(PhotoFramePreset.galleryWhite),
        );

        for (final preset in PhotoFramePreset.values) {
          final dotRect = tester.getRect(
            find.byKey(FilmicSettingsKeys.photoFrameSheetDot(preset.name)),
          );
          expect(
            dotRect.bottom,
            lessThanOrEqualTo(subscreenSize.height + _geomEpsilon),
            reason: 'Dot for ${preset.name} must stay visible above crease',
          );
        }
        for (final fieldKey in <Key>[
          FilmicSettingsKeys.photoFrameSheetFieldFilmSim,
          FilmicSettingsKeys.photoFrameSheetFieldExif,
          FilmicSettingsKeys.photoFrameSheetFieldCaption,
        ]) {
          final rect = tester.getRect(find.byKey(fieldKey));
          expect(
            rect.bottom,
            lessThanOrEqualTo(subscreenSize.height + _geomEpsilon),
            reason: 'Metadata toggle $fieldKey must stay visible above crease',
          );
        }
        expect(tester.takeException(), isNull);
      },
    );
  });
}
