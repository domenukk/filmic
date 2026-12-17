import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_action_pill.dart';
import 'package:filmic/src/features/darkroom/darkroom_frame_style_bar.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_section_tabs.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_subsections.dart';
import 'package:filmic/src/features/scopes/scopes_hud_panel.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_widgets.dart';
import 'package:filmic/src/features/viewfinder/pro_tools_hud.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _rasterCanvasPx = 48;
const double _unitPixelRatio = 1.0;
const double _renderIconSize = 28.0;
const int _minVisibleLitPixels = 20;
const int _litChannelThreshold = 16;
const double _minCompactHitWidth = 36.0;
const double _minTouchHeight = 44.0;
const double _compactDockBarWidth = 260.0;
const double _tabletSideDockBarWidth = 380.0;
const double _phonePortraitBarWidth = 390.0;
const double _hitOverlapEpsilon = 0.5;
const String _circularShortGlyph = '◯';
const String _sixBladesLabel = '6';
const Duration _settlePump = Duration(milliseconds: 240);

const List<Size> _toolbarViewports = <Size>[
  Size(390, 844),
  Size(844, 390),
  Size(1440, 900),
];

const List<String> _bannedToolbarTextLabels = <String>[
  'Level',
  'Scopes',
  'Hist',
  'Zebra',
  'IRE',
  'Peak',
  'Import Photo',
  'Info',
  'Edit',
  'Share',
  'Save',
  'Saved',
  'Trash',
  'More',
  'Both',
  'Wave',
  'Lock WB',
  'Stocks',
  'Tone',
  'Color',
  'Split',
  'Grain',
  'Sensor',
  'Done',
  'AE·AF L',
  'SHAKE',
  'FRM · GAL',
  'FLS · OFF',
  'AF LED',
  'AF Track Off',
  'Settings',
];

Future<Uint8List> _rasterizeIconWidget(
  WidgetTester tester,
  Widget icon,
) async {
  final boundaryKey = GlobalKey();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        backgroundColor: Colors.black,
        body: Center(
          child: RepaintBoundary(
            key: boundaryKey,
            child: SizedBox(
              width: _rasterCanvasPx.toDouble(),
              height: _rasterCanvasPx.toDouble(),
              child: Center(child: icon),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  final boundary =
      boundaryKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  late final Uint8List rgba;
  await tester.runAsync(() async {
    final img = await boundary.toImage(pixelRatio: _unitPixelRatio);
    final bd = await img.toByteData(format: ui.ImageByteFormat.rawRgba);
    img.dispose();
    rgba = bd!.buffer.asUint8List();
  });
  return rgba;
}

Future<void> _assertDomainIconsPairwiseDistinct(
  WidgetTester tester,
  String domainName,
  List<(String, Widget)> specs,
) async {
  final rasters = <(String, Uint8List)>[];
  for (final (name, widget) in specs) {
    final pixels = await _rasterizeIconWidget(tester, widget);
    var litPixels = 0;
    for (var i = 0; i < pixels.length; i += 4) {
      if (pixels[i] > _litChannelThreshold ||
          pixels[i + 1] > _litChannelThreshold ||
          pixels[i + 2] > _litChannelThreshold) {
        litPixels += 1;
      }
    }
    expect(
      litPixels,
      greaterThan(_minVisibleLitPixels),
      reason: '[$domainName] $name must render crisp non-empty strokes',
    );
    rasters.add((name, pixels));
  }

  for (var i = 0; i < rasters.length; i++) {
    for (var j = i + 1; j < rasters.length; j++) {
      expect(
        rasters[i].$2,
        isNot(equals(rasters[j].$2)),
        reason:
            '[$domainName] ${rasters[i].$1} and ${rasters[j].$1} must render distinct geometric pixels',
      );
    }
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S49.1 Custom SVG Raster Distinctness & Polygonal Iris Gate', () {
    testWidgets(
      '1. ApertureIrisPainter renders pairwise-distinct circular (0) and polygonal (5, 6, 7, 8, 9) diaphragms',
      (tester) async {
        await _assertDomainIconsPairwiseDistinct(
          tester,
          'ApertureBladeCount',
          <(String, Widget)>[
            for (final blade in ApertureBladeCount.values)
              (
                blade.name,
                ApertureIrisIcon(
                  size: _renderIconSize,
                  bladeCount: blade.bladeCount,
                  color: Colors.white,
                ),
              ),
          ],
        );
      },
    );

    testWidgets(
      '2. Camera HUD, Grid, Flash, AF Tracking, Scopes, Photo Frame & Imprint SVGs are non-empty and pairwise-distinct',
      (tester) async {
        await _assertDomainIconsPairwiseDistinct(
          tester,
          'ViewfinderGridMode',
          <(String, Widget)>[
            for (final mode in ViewfinderGridMode.values)
              (
                mode.name,
                ViewfinderGridModeVectorIcon(
                  mode: mode,
                  size: _renderIconSize,
                  color: Colors.white,
                ),
              ),
          ],
        );

        await _assertDomainIconsPairwiseDistinct(
          tester,
          'FlashMode',
          <(String, Widget)>[
            for (final mode in FlashMode.values)
              (
                mode.name,
                FlashModeVectorIcon(
                  mode: mode,
                  size: _renderIconSize,
                  color: Colors.white,
                ),
              ),
          ],
        );

        await _assertDomainIconsPairwiseDistinct(
          tester,
          'AfTrackingMode',
          <(String, Widget)>[
            for (final mode in AfTrackingMode.values)
              (
                mode.name,
                AfTrackingModeVectorIcon(
                  mode: mode,
                  size: _renderIconSize,
                  color: Colors.white,
                ),
              ),
          ],
        );

        await _assertDomainIconsPairwiseDistinct(
          tester,
          'ScopeDisplayMode',
          <(String, Widget)>[
            for (final mode in ScopeDisplayMode.values)
              (
                mode.name,
                ScopeModeVectorIcon(
                  mode: mode,
                  size: _renderIconSize,
                  color: Colors.white,
                ),
              ),
          ],
        );

        await _assertDomainIconsPairwiseDistinct(
          tester,
          'PhotoFramePreset',
          <(String, Widget)>[
            for (final preset in PhotoFramePreset.values)
              (
                preset.name,
                PhotoFramePresetVectorIcon(
                  preset: preset,
                  size: _renderIconSize,
                  color: Colors.white,
                  isActive: true,
                ),
              ),
          ],
        );

        await _assertDomainIconsPairwiseDistinct(
          tester,
          'SpecialHudIcons',
          const <(String, Widget)>[
            (
              'FocusPeaking',
              ProToolChipVectorIcon(
                kind: ProToolVectorKind.peaking,
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'RedevelopSpark',
              RedevelopSparkVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'CalendarRollHash',
              CalendarRollHashVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'AeAfLock',
              AeAfLockVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'FilmRollUnload',
              FilmRollUnloadVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'AnamorphicStreak',
              AnamorphicStreakVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
                isActive: true,
              ),
            ),
            (
              'CinemaVideoSdr',
              CinemaVideoModeVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'CinemaVideoLog',
              CinemaVideoModeVectorIcon(
                isLog: true,
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'FilmicBrandMarkBare',
              FilmicBrandMarkVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'FilmicBrandMarkMedallion',
              FilmicBrandMarkVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
                showMedallion: true,
              ),
            ),
            (
              'FilmLabCursiveGate',
              FilmLabVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
            (
              'FilmSimCursiveFrame',
              FilmSimExtractVectorIcon(
                size: _renderIconSize,
                color: Colors.white,
              ),
            ),
          ],
        );
      },
    );
  });

  group('S49.1 Zero Text Bloat & 100% Semantics Coverage Across Viewports', () {
    for (final viewport in _toolbarViewports) {
      testWidgets(
        'Viewfinder, Darkroom & Film Lab toolbars stay icon-only with preserved Semantics & >=44dp height on $viewport',
        (tester) async {
          tester.view.physicalSize = viewport;
          tester.view.devicePixelRatio = _unitPixelRatio;
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
          });

          late final ProviderContainer container;
          await tester.runAsync(() async {
            container = createTestContainer();
            await selectCalibrationBench(container);
            await container
                .read(filmicStudioControllerProvider.notifier)
                .triggerShutterCapture();
          });
          addTearDown(container.dispose);

          final semanticsHandle = tester.ensureSemantics();
          try {
            final controller =
                container.read(filmicStudioControllerProvider.notifier);
            await tester.pumpWidget(
              UncontrolledProviderScope(
                container: container,
                child: const FilmicCameraApp(),
              ),
            );
            await tester.pump(_settlePump);

            // 1. Viewfinder: expand ProToolsHudBar, then ScopesHudPanel (the
            // deck shows one panel at a time, so scopes replace the tools).
            await tester.tap(
              find.byKey(const Key('toggle_viewfinder_tools_button')),
            );
            await tester.pump(_settlePump);

            expect(find.byType(ProToolsHudBar), findsOneWidget);
            expect(
              find.byKey(const Key('assist_toggle_histogram')),
              findsNothing,
            );
            // The camera tools sheet deliberately pairs each icon with a short
            // caption (Leica-style quick menu); captions are decorative and
            // excluded from semantics, so each button keeps a single label.

            // Every visible ProToolsHudBar button exposes non-empty Semantics.
            for (final key in const <Key>[
              Key('assist_toggle_scopes_hud'),
              Key('assist_toggle_zebra'),
              Key('assist_toggle_peaking'),
              Key('assist_open_settings_button'),
            ]) {
              final finder = find.byKey(key);
              expect(finder, findsOneWidget);
              final size = tester.getSize(finder);
              expect(size.width, greaterThanOrEqualTo(_minCompactHitWidth));
              expect(size.height, greaterThanOrEqualTo(_minTouchHeight));
              final node = tester.getSemantics(finder);
              expect(node.label, isNotEmpty, reason: '$key semantics label');
            }

            controller.setShowLiveScopes(true);
            await tester.pump(_settlePump);
            expect(find.byType(ScopesHudPanel), findsOneWidget);
            expect(find.byType(ProToolsHudBar), findsNothing);
            for (final banned in _bannedToolbarTextLabels) {
              expect(
                find.descendant(
                  of: find.byType(ScopesHudPanel),
                  matching: find.text(banned),
                ),
                findsNothing,
                reason: 'ScopesHudPanel on $viewport must not render "$banned"',
              );
            }

            // 2. Darkroom: ExifAndActionsBar + FrameStyleBar + Info Scopes (minimalHud omitted!).
            controller.selectWorkspace(WorkspaceTab.darkroom);
            await tester.pump();
            await tester.pump(_settlePump);
            expect(find.byType(DarkroomExifAndActionsBar), findsOneWidget);
            for (final banned in _bannedToolbarTextLabels) {
              expect(
                find.descendant(
                  of: find.byType(DarkroomExifAndActionsBar),
                  matching: find.text(banned),
                ),
                findsNothing,
                reason:
                    'DarkroomExifAndActionsBar on $viewport must not render "$banned"',
              );
            }

            final darkroomBarKeys = const <Key>[
              Key('darkroom_toggle_info_button'),
              Key('darkroom_open_in_film_lab_button'),
              Key('darkroom_share_button'),
              Key('darkroom_trash_selected_button'),
              Key('darkroom_more_button'),
            ];
            final rects = <Rect>[];
            for (final key in darkroomBarKeys) {
              final finder = find.byKey(key);
              expect(finder, findsOneWidget);
              final rect = tester.getRect(finder);
              expect(rect.width, greaterThanOrEqualTo(_minCompactHitWidth));
              expect(rect.height, greaterThanOrEqualTo(_minTouchHeight));
              expect(tester.getSemantics(finder).label, isNotEmpty);
              for (final prev in rects) {
                expect(
                  rect.deflate(_hitOverlapEpsilon).overlaps(
                        prev.deflate(_hitOverlapEpsilon),
                      ),
                  isFalse,
                  reason: '$key hit rect must not overlap sibling buttons',
                );
              }
              rects.add(rect);
            }

            // Darkroom Info drawer Scopes omits minimalHud ('Off') close mode completely!
            await tester.tap(
              find.byKey(const Key('darkroom_toggle_info_button')),
            );
            await tester.pumpAndSettle();
            expect(
              find.byKey(
                Key('scope_mode_pill_${ScopeDisplayMode.minimalHud.name}'),
              ),
              findsNothing,
            );

            // Photo Border bar renders icon-only frame tiles & 3 imprint SVGs via More -> Photo Border.
            await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
            await tester.pumpAndSettle();
            final toggleFrameBtn =
                find.byKey(const Key('darkroom_toggle_photo_frame_button'));
            await tester.ensureVisible(toggleFrameBtn);
            await tester.pumpAndSettle();
            await tester.tap(toggleFrameBtn);
            await tester.pumpAndSettle();
            controller.setPhotoFramePreset(PhotoFramePreset.filmRebate35mm);
            await tester.pump(_settlePump);
            await tester.ensureVisible(find.byType(DarkroomFrameStyleBar));
            await tester.pump(_settlePump);
            expect(find.byType(DarkroomFrameStyleBar), findsOneWidget);
            expect(
              find.descendant(
                of: find.byType(DarkroomFrameStyleBar),
                matching: find.byType(Text),
              ),
              findsNothing,
            );
            expect(find.byType(CalendarRollHashVectorIcon), findsOneWidget);
            final frameOffRect = tester.getRect(
              find.byKey(
                Key('darkroom_frame_preset_${PhotoFramePreset.off.name}'),
              ),
            );
            final frameGalleryRect = tester.getRect(
              find.byKey(
                Key(
                  'darkroom_frame_preset_${PhotoFramePreset.galleryWhite.name}',
                ),
              ),
            );
            expect(frameOffRect.width, equals(_minTouchHeight));
            expect(frameGalleryRect.width, equals(_minTouchHeight));
            expect(frameOffRect.top, equals(frameGalleryRect.top));

            // 3. Film Lab: HeaderBar + SectionTabs stay 100% icon-only on all viewports.
            controller.openSelectedPhotoInFilmLab();
            await tester.pump();
            await tester.pump(_settlePump);
            expect(find.byType(FilmLabHeaderBar), findsOneWidget);
            expect(find.byType(FilmLabSectionTabs), findsOneWidget);
            expect(
              find.descendant(
                of: find.byType(FilmLabSectionTabs),
                matching: find.byType(Text),
              ),
              findsNothing,
            );
            // Header action controls remain SVG icon-only; the leading slot shows
            // either Stocks preset actions or the active section's short title.
            final headerActionTexts = <Element>[
              for (final el in find
                  .descendant(
                    of: find.byType(FilmLabHeaderBar),
                    matching: find.byType(Text),
                  )
                  .evaluate())
                if (find
                        .ancestor(
                          of: find.byWidget(el.widget),
                          matching: find.byKey(
                            FilmicFilmLabKeys.stocksPresetActionBar,
                          ),
                        )
                        .evaluate()
                        .isEmpty &&
                    find
                        .ancestor(
                          of: find.byWidget(el.widget),
                          matching: find.byKey(FilmicFilmLabKeys.filmLabTitle),
                        )
                        .evaluate()
                        .isEmpty)
                  el,
            ];
            expect(
              headerActionTexts,
              isEmpty,
              reason:
                  'FilmLabHeaderBar action controls on $viewport are SVG icon-only',
            );
            final activeSec = container
                .read(filmicStudioControllerProvider)
                .activeFilmLabSection;
            if (activeSec == FilmLabSection.filmStocks) {
              expect(
                find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
                findsOneWidget,
              );
            } else {
              final titleFinder = find.byKey(FilmicFilmLabKeys.filmLabTitle);
              expect(
                tester.widget<Semantics>(titleFinder).properties.label,
                equals(activeSec.title),
              );
              expect(
                find.descendant(
                  of: titleFinder,
                  matching: find.text(activeSec.title),
                ),
                findsOneWidget,
              );
            }

            // HudAeAfLockBadge & HudShakeWarningBadge render zero English text.
            await tester.pumpWidget(
              const MaterialApp(
                home: Scaffold(
                  body: Stack(
                    children: <Widget>[
                      HudAeAfLockBadge(counterRotationTurns: 0.0),
                      HudShakeWarningBadge(counterRotationTurns: 0.0),
                    ],
                  ),
                ),
              ),
            );
            await tester.pump();
            expect(find.byType(AeAfLockVectorIcon), findsOneWidget);
            expect(find.text('AE·AF L'), findsNothing);
            expect(find.text('SHAKE'), findsNothing);
          } finally {
            semanticsHandle.dispose();
          }
        },
      );
    }

    testWidgets(
      'DarkroomFrameStyleBar renders 44x44 horizontal row tiles without vertical Wrap stacking',
      (tester) async {
        late final ProviderContainer container;
        await tester.runAsync(() async {
          container = createTestContainer();
        });
        addTearDown(container.dispose);

        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.setPhotoFramePreset(PhotoFramePreset.galleryWhite);

        for (final barWidth in const <double>[
          _compactDockBarWidth,
          _tabletSideDockBarWidth,
          _phonePortraitBarWidth,
        ]) {
          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                home: Scaffold(
                  body: Align(
                    alignment: Alignment.topLeft,
                    child: SizedBox(
                      width: barWidth,
                      child: Consumer(
                        builder: (context, ref, _) {
                          final state =
                              ref.watch(filmicStudioControllerProvider);
                          return DarkroomFrameStyleBar(
                            studioState: state,
                            controller: controller,
                          );
                        },
                      ),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          final allTileKeys = <Key>[
            for (final preset in PhotoFramePreset.values)
              Key('darkroom_frame_preset_${preset.name}'),
            const Key('darkroom_frame_field_film_sim'),
            const Key('darkroom_frame_field_exif'),
            const Key('darkroom_frame_field_caption'),
          ];
          for (final tileKey in allTileKeys) {
            final tileSize = tester.getSize(find.byKey(tileKey));
            expect(
              tileSize.width,
              equals(_minTouchHeight),
              reason: '$tileKey width at barWidth=$barWidth must be 44.0',
            );
            expect(
              tileSize.height,
              equals(_minTouchHeight),
              reason: '$tileKey height at barWidth=$barWidth must be 44.0',
            );
          }

          final rectOff = tester.getRect(
            find.byKey(
              Key('darkroom_frame_preset_${PhotoFramePreset.off.name}'),
            ),
          );
          final rectGallery = tester.getRect(
            find.byKey(
              Key(
                'darkroom_frame_preset_${PhotoFramePreset.galleryWhite.name}',
              ),
            ),
          );
          expect(
            rectOff.top,
            equals(rectGallery.top),
            reason:
                'off and galleryWhite must sit on the same horizontal row at barWidth=$barWidth',
          );

          if (barWidth >= _tabletSideDockBarWidth) {
            for (final tileKey in allTileKeys) {
              expect(
                tester.getRect(find.byKey(tileKey)).top,
                equals(rectOff.top),
                reason:
                    'All 8 frame & imprint tiles must fit on 1 row at barWidth=$barWidth ($tileKey)',
              );
            }
          }
        }
      },
    );

    testWidgets(
      'Circular AperturePolygonChip renders ApertureIrisIcon without duplicate ◯ Text while blades6 renders 6',
      (tester) async {
        final semanticsHandle = tester.ensureSemantics();
        try {
          const bridge = FilmicBridgeService();
          final recipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: SizedBox(
                  width: _tabletSideDockBarWidth,
                  child: FlareAndDiffractionSubSection(
                    recipe: recipe,
                    onUpdateRecipe: (_) {},
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          final circularChip = find.byKey(
            Key('aperture_blades_${ApertureBladeCount.circular.name}'),
          );
          final blades6Chip = find.byKey(
            Key('aperture_blades_${ApertureBladeCount.blades6.name}'),
          );
          expect(circularChip, findsOneWidget);
          expect(blades6Chip, findsOneWidget);

          expect(
            find.descendant(
              of: circularChip,
              matching: find.byType(ApertureIrisIcon),
            ),
            findsOneWidget,
          );
          expect(
            find.descendant(
              of: circularChip,
              matching: find.byType(Text),
            ),
            findsNothing,
          );
          expect(find.text(_circularShortGlyph), findsNothing);
          expect(tester.getSemantics(circularChip).label, isNotEmpty);

          expect(
            find.descendant(
              of: blades6Chip,
              matching: find.byType(ApertureIrisIcon),
            ),
            findsOneWidget,
          );
          expect(
            find.descendant(
              of: blades6Chip,
              matching: find.text(_sixBladesLabel),
            ),
            findsOneWidget,
          );
        } finally {
          semanticsHandle.dispose();
        }
      },
    );
  });
}
