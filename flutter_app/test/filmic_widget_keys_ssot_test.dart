import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_export_menu.dart';
import 'package:filmic/src/features/darkroom/darkroom_film_sim_quick_editor.dart';
import 'package:filmic/src/features/darkroom/darkroom_more_menu.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group(
    'FilmicWidgetKeys & StringConstants Single Source of Truth (S60.2a)',
    () {
      test(
        'main.dart re-exports canonical static keys and parameterized helpers',
        () {
          expect(
            FilmicWidgetKeys.shutterReleaseButton,
            equals(const Key('shutter_release_button')),
          );
          expect(
            FilmicWidgetKeys.filmLabLoupeGestureDetector,
            equals(const Key('film_lab_loupe_gesture_detector')),
          );
          expect(
            FilmicWidgetKeys.filmLabInteractiveViewer,
            equals(const Key('film_lab_interactive_viewer')),
          );
          expect(
            FilmicWidgetKeys.proHudFrameBadge,
            equals(const Key(StringConstants.proHudFrameBadgeKey)),
          );
          expect(
            FilmicWidgetKeys.filmLabActiveFrameBadge,
            equals(const Key(StringConstants.filmLabActiveFrameBadgeKey)),
          );
          expect(
            FilmicWidgetKeys.lensPill('24mm'),
            equals(const Key('lens_pill_24mm')),
          );
          expect(
            FilmicWidgetKeys.rawTonemap('AgX'),
            equals(const Key('raw_tonemap_AgX')),
          );
          expect(
            FilmicWidgetKeys.stockPill('kodachrome64'),
            equals(const Key('darkroom_info_stock_kodachrome64')),
          );
          expect(
            FilmicWidgetKeys.hslBandSwatch('red'),
            equals(const Key('hsl_band_swatch_red')),
          );
          expect(
            FilmicSettingsKeys.benchScene('colorChecker'),
            equals(const Key('bench_scene_colorChecker')),
          );
        },
      );

      test(
        'DarkroomMoreAction, DarkroomExportAction, and quick editor share keys',
        () {
          expect(
            DarkroomMoreMenu.buttonKey,
            same(FilmicDarkroomKeys.darkroomMoreButton),
          );
          expect(
            DarkroomMoreAction.fullNegative.itemKey,
            same(FilmicDarkroomKeys.darkroomShowFullNegativeToggle),
          );
          expect(
            DarkroomMoreAction.trashBin.itemKey,
            same(FilmicDarkroomKeys.darkroomToggleTrashButton),
          );
          expect(
            DarkroomExportAction.shareRawDng.itemKey,
            same(FilmicDarkroomKeys.darkroomShareRawDngButton),
          );
          expect(
            DarkroomFilmSimQuickEditor.activeStockLabelKey,
            same(FilmicDarkroomKeys.darkroomInfoActiveStockLabel),
          );
          final moreItemKeys = DarkroomMoreAction.values
              .map((a) => a.itemKey)
              .toSet();
          expect(moreItemKeys.length, equals(DarkroomMoreAction.values.length));
          final exportItemKeys = DarkroomExportAction.values
              .map((a) => a.itemKey)
              .toSet();
          expect(
            exportItemKeys.length,
            equals(DarkroomExportAction.values.length),
          );
        },
      );

      test(
        'centralized UI prefix constants preserve exact display contracts',
        () {
          expect(StringConstants.undoLabelCaptionPrefix, equals('Caption · '));
          expect(
            StringConstants.undoLabelClearedCaptionPrefix,
            equals('Cleared caption · '),
          );
          expect(StringConstants.undoLabelTimestampPrefix, equals('Date · '));
          expect(
            StringConstants.undoLabelLocationPrefix,
            equals('Location · '),
          );
          expect(StringConstants.undoLabelStockPrefix, equals('Stock · '));
          expect(StringConstants.undoLabelProcessPrefix, equals('Process · '));
          expect(
            StringConstants.darkroomRecipeContrastPrefix,
            equals('Contrast '),
          );
          expect(
            StringConstants.darkroomRecipeSaturationPrefix,
            equals('Sat '),
          );
          expect(StringConstants.darkroomRecipeGrainPrefix, equals('Grain '));
          expect(
            StringConstants.darkroomRecipeHalationPrefix,
            equals('Halation '),
          );
        },
      );
    },
  );
}
