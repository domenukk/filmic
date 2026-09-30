import 'dart:typed_data';

import '../core/constants/app_constants.dart';
import '../rust/api.dart' as rust_api;
import '../rust/frb_generated.dart';
import '../rust/presets.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'library_locator_web.dart'
    if (dart.library.io) 'library_locator_io.dart';

/// Thin FFI facade over `flutter_rust_bridge` and `libfilmic_engine`.
///
/// Maintains a strict Single Source of Truth in Rust for all recipe defaults,
/// film stock presets, tone curve evaluation, 3D LUT parsing, AWB, scopes,
/// live viewfinder grading, and RAW/DNG/Burst development.
class FilmicBridgeService {
  const FilmicBridgeService();

  static bool _initialized = false;

  /// Initializes the `flutter_rust_bridge` runtime once per process.
  static Future<void> ensureInitialized() async {
    if (_initialized) {
      return;
    }
    final externalLibrary = resolveNativeExternalLibrary();
    await RustLib.init(externalLibrary: externalLibrary);
    _initialized = true;
  }

  /// Queries engine version, active GPU compute backend, and shader/LUT counts.
  rust_api.EngineStatusInfo queryEngineInfo() => rust_api.filmicEngineInfo();

  /// Returns all 10 canonical built-in film simulation presets from Rust.
  List<FilmStockPreset> loadFilmStockCatalog() =>
      rust_api.getFilmStockPresets();

  /// Looks up a specific [FilmStockPreset] by its [FilmStockId].
  FilmStockPreset presetForStock(FilmStockId stockId) =>
      rust_api.getPresetById(stockId: stockId);

  /// Returns the canonical default neutral [FilmRecipe] from Rust.
  FilmRecipe defaultRecipe() => rust_api.getDefaultRecipe();

  /// Clamps and sanitizes a [FilmRecipe] using Rust's pipeline bounds.
  FilmRecipe sanitize(FilmRecipe recipe) =>
      rust_api.sanitizeRecipe(recipe: recipe);

  /// Updates the active engine recipe in Rust and returns the sanitized recipe.
  FilmRecipe syncActiveRecipe(FilmRecipe recipe) =>
      rust_api.setActiveEngineRecipe(recipe: recipe);

  /// Evaluates the exact Rust/WGSL tone curves (`masterLuma`, `red`, `green`, `blue`).
  ToneCurveSamples evaluateToneCurves(
    FilmRecipe recipe, {
    int numPoints = AppConstants.toneCurveSamplePoints,
  }) =>
      rust_api.evaluateRecipeToneCurves(
        recipe: recipe,
        numPoints: numPoints,
      );

  /// Renders a live viewfinder frame from the Rust optical/Bayer sensor simulator.
  rust_api.LiveViewfinderFrame renderSimulatedViewfinderFrame({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required bool useBayerRawPipeline,
  }) =>
      rust_api.renderLiveViewfinderFrame(
        scene: scene,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        useBayerRawPipeline: useBayerRawPipeline,
      );

  /// Computes auto white balance telemetry on an 8-bit RGB frame.
  AwbTelemetry computeAwb({
    required Uint8List rgbBytes,
    required int width,
    required AwbAlgorithm algorithm,
  }) =>
      rust_api.calculateFrameAwb(
        rgbBytes: rgbBytes,
        width: width,
        algorithm: algorithm,
      );

  /// Computes 256-bin RGB/Luma histograms, 64-column IRE waveform, and focus sharpness.
  FrameScopes computeScopes({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required AwbAlgorithm awbAlgorithm,
  }) =>
      rust_api.computeLiveScopes(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        awbAlgorithm: awbAlgorithm,
      );

  /// Develops an 8-bit RGB image buffer (e.g. from Web `getUserMedia` or hardware camera).
  rust_api.DevelopedPhotoResult developRgbFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      rust_api.developRgbImage(
        rgbBytes: rgbBytes,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  /// Develops an encoded JPEG/PNG/TIFF image buffer through the Filmic pipeline.
  rust_api.DevelopedPhotoResult developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      rust_api.developEncodedImageBytes(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  /// Develops a Bayer RAW buffer and optionally archives a 16-bit uncompressed DNG.
  rust_api.DevelopedPhotoResult developBayerRaw({
    required Uint8List rawBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      rust_api.developBayerRawBytes(
        rawBytes: rawBytes,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
        includeDng: includeDng,
      );

  /// Decodes a DNG/RAW file via `rawloader` and develops it through the Filmic pipeline.
  rust_api.DevelopedPhotoResult developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      rust_api.developDngBytes(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  /// Extracts EXIF/CFA/BlackLevel/WhiteLevel metadata from a DNG/RAW buffer.
  rust_api.RawMetadataInfo inspectDngMetadata(Uint8List dngBytes) =>
      rust_api.inspectRawDngBytes(dngBytes: dngBytes);

  /// Generates a standards-compliant 16-bit synthetic Bayer DNG file from `scene`.
  Uint8List exportSyntheticDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
  }) =>
      rust_api.exportSyntheticRawDng(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
      );

  /// Aligns and merges multiple burst RAW frames to boost SNR and develops the stacked result.
  rust_api.DevelopedPhotoResult mergeAndDevelopBurst({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      rust_api.mergeAndDevelopBurstRaw(
        frames: frames,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  /// Parses and validates an Adobe/Iridas `.cube` 3D LUT string.
  CustomLutSummary parseCustomCubeLut(String cubeText) =>
      rust_api.parseCustomCubeLut(cubeText: cubeText);

  /// Encodes a [FilmRecipe] into a `filmic://recipe?json=...` deep-link URL.
  String encodeDeepLink(FilmRecipe recipe) =>
      rust_api.encodeRecipeDeepLink(recipe: recipe);

  /// Decodes and sanitizes a [FilmRecipe] from a `filmic://recipe?json=...` deep-link URL.
  FilmRecipe decodeDeepLink(String url) =>
      rust_api.decodeRecipeDeepLink(url: url);

  /// Serializes a [FilmRecipe] to formatted JSON.
  String toJson(FilmRecipe recipe) =>
      rust_api.serializeRecipeToJson(recipe: recipe);

  /// Deserializes and sanitizes a [FilmRecipe] from JSON.
  FilmRecipe fromJson(String jsonStr) =>
      rust_api.deserializeRecipeFromJson(jsonStr: jsonStr);

  /// Grades a 10-bit hardware Log video frame buffer to an 8-bit RGB image buffer (`S13.3`).
  Uint8List developLogVideoFrame({
    required Uint16List logFrame10Bit,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required rust_api.HardwareLogSource source,
  }) =>
      rust_api.developLogVideoFrame(
        logFrame10Bit: logFrame10Bit,
        width: width,
        height: height,
        recipe: recipe,
        source: source,
      );
}

