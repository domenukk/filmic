import 'package:flutter/foundation.dart';

/// User-facing strings, numeric layout constants, and widget keys for QR scanning,
/// clickable Film Sim QR sharing, live stock mini-thumbnails, vignette shape controls,
/// and Shutter/ISO Priority exposure modes.
abstract final class FilmicQrAndExposureStrings {
  // Settings & Viewfinder QR scanner
  static const String settingsQrScannerLabel = 'QR Scanner';
  static const String viewfinderQrApplyPrefix = 'Apply';
  static const String viewfinderQrOpenPrefix = 'Open';
  static const String viewfinderQrCopyPrefix = 'Copy';
  static const String viewfinderQrDismissTooltip = 'Dismiss QR';
  static const String viewfinderQrCopiedSummary = 'Copied QR text to clipboard';
  static const String viewfinderQrAppliedPrefix = 'Applied Film Sim';
  static const String viewfinderQrOpenFailedSummary = 'Could not open QR link';

  // Share Film Sim QR sheet
  static const String shareSheetTitle = 'Share Film Sim';
  static const String shareSheetScanHint =
      'Point Filmic or any camera at this QR code to load this look.';
  static const String shareSheetShareLinkLabel = 'Share Link';
  static const String shareSheetCopyLinkLabel = 'Copy Link';
  static const String shareSheetRecipeCardLabel = 'Recipe Card';
  static const String shareSheetFilmicFileLabel = '.filmic File';
  static const String shareSheetDarkCardLabel = 'Dark Card';
  static const String shareSheetLightCardLabel = 'Light Card';
  static const String shareSheetRenderingCardLabel = 'Rendering card…';
  static const String shareSheetCopiedLinkSummary =
      'Copied clickable Film Sim link';
  static const String shareSheetSharedCardSummary = 'Shared Film Sim QR card';
  static const String shareSheetSharedFileSummary = 'Shared .filmic file';
  static const String shareSheetQrUnavailableLabel = 'QR code unavailable';

  // Vignette shape controls
  static const String opticsVignetteMidpointLabel = 'Midpoint';
  static const String opticsVignetteFeatherLabel = 'Feather';

  // Exposure Priority modes (`AE`, `Tv`, `ISO`, `M`) & inline dial controls
  static const String settingsExposureModeLabel = 'Exposure Mode';
  static const String exposureModeAutoCode = 'AE';
  static const String exposureModeShutterPriorityCode = 'Tv';
  static const String exposureModeIsoPriorityCode = 'ISO';
  static const String exposureModeManualCode = 'M';
  static const String exposureAxisAutoLabel = 'AUTO';
  static const String exposureAxisLockLabel = 'LOCK';
  static const String exposureAxisLockedLabel = 'LOCKED';
  static const String dialGuardrailMinIsoPrefix = 'MIN';
  static const String dialGuardrailMaxShutterPrefix = 'MAX';
}

/// Canonical widget keys for QR scanner overlays, Share QR sheet, vignette shape
/// dials, stock thumbnails, and Exposure Priority controls.
abstract final class FilmicQrAndExposureKeys {
  static const Key viewfinderQrReticle = Key('viewfinder_qr_reticle');
  static const Key viewfinderQrPill = Key('viewfinder_qr_pill');
  static const Key viewfinderQrActionButton = Key(
    'viewfinder_qr_action_button',
  );
  static const Key viewfinderQrDismissButton = Key(
    'viewfinder_qr_dismiss_button',
  );

  static const Key shareRecipeQrSheet = Key('share_recipe_qr_sheet');
  static const Key shareRecipeQrCode = Key('share_recipe_qr_code');
  static const Key shareRecipeQrLinkButton = Key('share_recipe_qr_link_button');
  static const Key shareRecipeQrCopyLinkButton = Key(
    'share_recipe_qr_copy_link_button',
  );
  static const Key shareRecipeQrCardButton = Key('share_recipe_qr_card_button');
  static const Key shareRecipeQrFileButton = Key('share_recipe_qr_file_button');
  static const Key shareRecipeQrDarkCardChip = Key(
    'share_recipe_qr_dark_card_chip',
  );
  static const Key shareRecipeQrLightCardChip = Key(
    'share_recipe_qr_light_card_chip',
  );
  static const Key darkroomShareRecipeQrButton = Key(
    'darkroom_share_recipe_qr_button',
  );

  static const Key opticDialVignetteMidpoint = Key(
    'optic_dial_vignette_midpoint',
  );
  static const Key opticDialVignetteFeather = Key(
    'optic_dial_vignette_feather',
  );

  static const Key dialExposureModeAutoChip = Key('dial_exposure_mode_auto');
  static const Key dialExposureModeTvChip = Key('dial_exposure_mode_tv');
  static const Key dialExposureModeIsoChip = Key('dial_exposure_mode_iso');
  static const Key dialExposureModeManualChip = Key(
    'dial_exposure_mode_manual',
  );
  static Key settingsExposureModeChip(String modeName) =>
      Key('settings_exposure_mode_$modeName');
  static Key dialsMinIsoChip(String presetName) =>
      Key('dials_min_iso_$presetName');
  static Key dialsMaxShutterChip(String presetName) =>
      Key('dials_max_shutter_$presetName');
  static Key stockCatalogThumbnail(String slug) =>
      Key('stock_catalog_thumb_$slug');
}
