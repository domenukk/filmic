// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSseEncode4 extends RustLibApiImplSseEncode3
    implements RustLibApi {
  RustLibApiImplSseEncode4({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  void sse_encode_output_resolution(
    OutputResolution self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_parsed_photo_exif_info(
    ParsedPhotoExifInfo self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_opt_String(self.make, serializer);
    sse_encode_opt_String(self.model, serializer);
    sse_encode_opt_String(self.lensModel, serializer);
    sse_encode_opt_box_autoadd_f_64(self.apertureFNumber, serializer);
    sse_encode_opt_box_autoadd_u_32(self.iso, serializer);
    sse_encode_opt_box_autoadd_f_64(self.shutterSpeedS, serializer);
    sse_encode_opt_box_autoadd_f_64(self.focalLengthMm, serializer);
    sse_encode_opt_box_autoadd_f_64(self.focalLength35MmEquiv, serializer);
    sse_encode_opt_box_autoadd_f_64(self.effectiveFocalLengthMm, serializer);
    sse_encode_opt_box_autoadd_capture_timestamp(
      self.captureTimestamp,
      serializer,
    );
    sse_encode_opt_box_autoadd_gps_coordinates(self.gps, serializer);
  }

  @protected
  void sse_encode_photo_auto_solve_outcome(
    PhotoAutoSolveOutcome self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_photo_edit_document(self.document, serializer);
    sse_encode_film_recipe(self.compiledRecipe, serializer);
    sse_encode_auto_solve_result(self.result, serializer);
  }

  @protected
  void sse_encode_photo_delivery_format(
    PhotoDeliveryFormat self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_photo_frame_spec(
    PhotoFrameSpec self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_photo_frame_style(self.style, serializer);
    sse_encode_String(self.filmSimulation, serializer);
    sse_encode_String(self.stockCode, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
    sse_encode_f_32(self.apertureFNumber, serializer);
    sse_encode_f_64(self.shutterSpeedS, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_String(self.captionLabel, serializer);
    sse_encode_bool(self.showFilmSimulation, serializer);
    sse_encode_bool(self.showExposureMetadata, serializer);
    sse_encode_bool(self.showCaptionLabel, serializer);
  }

  @protected
  void sse_encode_photo_frame_style(
    PhotoFrameStyle self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_photo_metadata_restamp_request(
    PhotoMetadataRestampRequest self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.make, serializer);
    sse_encode_String(self.model, serializer);
    sse_encode_String(self.lensModel, serializer);
    sse_encode_f_64(self.shutterSpeedS, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
    sse_encode_u_16(self.focalLength35MmEquiv, serializer);
    sse_encode_opt_box_autoadd_f_64(self.apertureFNumber, serializer);
    sse_encode_opt_box_autoadd_capture_timestamp(
      self.captureTimestamp,
      serializer,
    );
    sse_encode_opt_box_autoadd_gps_coordinates(self.gps, serializer);
    sse_encode_opt_String(self.userCaption, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
  }

  @protected
  void sse_encode_physical_camera(
    PhysicalCamera self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.cameraId, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
    sse_encode_f_32(self.sensorWidthMm, serializer);
    sse_encode_f_32(self.sensorHeightMm, serializer);
    sse_encode_u_32(self.pixelWidth, serializer);
    sse_encode_u_32(self.pixelHeight, serializer);
  }

  @protected
  void sse_encode_pixel_rect(PixelRect self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.x, serializer);
    sse_encode_u_32(self.y, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
  }

  @protected
  void sse_encode_pixel_size(PixelSize self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
  }

  @protected
  void sse_encode_preview_exposure_match(
    PreviewExposureMatch self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.targetMeanLumaIre, serializer);
    sse_encode_f_32(self.previewRecipeOffsetEv, serializer);
    sse_encode_opt_box_autoadd_f_32(self.targetLumaStdIre, serializer);
  }

  @protected
  void sse_encode_preview_fit(PreviewFit self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_print_paper_profile(
    PrintPaperProfile self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_push_pull(PushPull self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_qr_matrix(QrMatrix self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_list_prim_u_8_strict(self.modules, serializer);
  }

  @protected
  void sse_encode_qr_payload_kind(
    QrPayloadKind self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_qr_scan_detection(
    QrScanDetection self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.payload, serializer);
    sse_encode_qr_payload_kind(self.kind, serializer);
    sse_encode_String(self.displayLabel, serializer);
    sse_encode_String(self.subtitle, serializer);
    sse_encode_opt_String(self.recipeJson, serializer);
    sse_encode_f_32_array_4(self.boundsNorm, serializer);
  }

  @protected
  void sse_encode_rangefinder_patch_state(
    RangefinderPatchState self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.offsetNorm, serializer);
    sse_encode_f_32(self.currentSharpness, serializer);
    sse_encode_f_32(self.peakSharpness, serializer);
    sse_encode_bool(self.aligned, serializer);
  }

  @protected
  void sse_encode_raw_metadata_info(
    RawMetadataInfo self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.make, serializer);
    sse_encode_String(self.model, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_String(self.cfaPattern, serializer);
    sse_encode_list_prim_f_32_strict(self.wbCoeffs, serializer);
    sse_encode_list_prim_u_16_strict(self.blackLevels, serializer);
    sse_encode_list_prim_u_16_strict(self.whiteLevels, serializer);
  }

  @protected
  void sse_encode_recipe_copy_category(
    RecipeCopyCategory self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_recipe_input_domain(
    RecipeInputDomain self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_recipe_qr_card_style(
    RecipeQrCardStyle self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_record_u_32_u_32((int, int) self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.$1, serializer);
    sse_encode_u_32(self.$2, serializer);
  }

  @protected
  void sse_encode_roll_character(RollCharacter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_64(self.batchSeed, serializer);
    sse_encode_film_expiry(self.expiry, serializer);
    sse_encode_push_pull(self.pushPull, serializer);
    sse_encode_bool(self.authenticLeader, serializer);
  }

  @protected
  void sse_encode_sampled_photo_color(
    SampledPhotoColor self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_8(self.srgbR, serializer);
    sse_encode_u_8(self.srgbG, serializer);
    sse_encode_u_8(self.srgbB, serializer);
    sse_encode_String(self.hex, serializer);
    sse_encode_f_32(self.oklchL, serializer);
    sse_encode_f_32(self.oklchC, serializer);
    sse_encode_f_32(self.oklchHDeg, serializer);
    sse_encode_f_32(self.suggestedTemperatureK, serializer);
    sse_encode_f_32(self.suggestedTint, serializer);
  }

  @protected
  void sse_encode_sensor_exposure_capabilities(
    SensorExposureCapabilities self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.minShutterS, serializer);
    sse_encode_f_64(self.maxShutterS, serializer);
    sse_encode_u_32(self.minIso, serializer);
    sse_encode_u_32(self.maxIso, serializer);
  }

  @protected
  void sse_encode_sensor_log_mode(
    SensorLogMode self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_sensor_region(SensorRegion self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.left, serializer);
    sse_encode_u_32(self.top, serializer);
    sse_encode_u_32(self.right, serializer);
    sse_encode_u_32(self.bottom, serializer);
    sse_encode_u_32(self.centerX, serializer);
    sse_encode_u_32(self.centerY, serializer);
    sse_encode_f_32(self.normX, serializer);
    sse_encode_f_32(self.normY, serializer);
  }

  @protected
  void sse_encode_solarization_mode(
    SolarizationMode self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spectral_custom_filter(
    SpectralCustomFilter self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_spectral_filter_shape(self.shape, serializer);
    sse_encode_f_32(self.loNm, serializer);
    sse_encode_f_32(self.hiNm, serializer);
    sse_encode_f_32(self.loRollNm, serializer);
    sse_encode_f_32(self.hiRollNm, serializer);
    sse_encode_f_32(self.floor, serializer);
    sse_encode_f_32(self.strength, serializer);
    sse_encode_bool(self.compensateExposure, serializer);
  }

  @protected
  void sse_encode_spectral_emulsion_mode(
    SpectralEmulsionMode self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spectral_enlarger_config(
    SpectralEnlargerConfig self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.filterC, serializer);
    sse_encode_f_32(self.filterM, serializer);
    sse_encode_f_32(self.filterY, serializer);
    sse_encode_f_32(self.preflashEv, serializer);
    sse_encode_f_32(self.printExposureEv, serializer);
    sse_encode_f_32(self.developerExhaustion, serializer);
    sse_encode_negative_emulsion_profile(self.negativeProfile, serializer);
    sse_encode_print_paper_profile(self.printPaper, serializer);
    sse_encode_f_32(self.paperContrast, serializer);
    sse_encode_f_32(self.printGlare, serializer);
  }

  @protected
  void sse_encode_spectral_filter_shape(
    SpectralFilterShape self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spectral_glass_filter(
    SpectralGlassFilter self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spline_control_point(
    SplineControlPoint self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.x, serializer);
    sse_encode_f_32(self.y, serializer);
  }

  @protected
  void sse_encode_spot_heal_mode(SpotHealMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spot_heal_offset_suggestion(
    SpotHealOffsetSuggestion self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.sourceDx, serializer);
    sse_encode_f_32(self.sourceDy, serializer);
    sse_encode_f_32(self.matchError, serializer);
  }

  @protected
  void sse_encode_spot_heal_stroke(
    SpotHealStroke self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.startX, serializer);
    sse_encode_f_32(self.startY, serializer);
    sse_encode_f_32(self.endX, serializer);
    sse_encode_f_32(self.endY, serializer);
    sse_encode_f_32(self.radius, serializer);
    sse_encode_f_32(self.feather, serializer);
    sse_encode_f_32(self.sourceDx, serializer);
    sse_encode_f_32(self.sourceDy, serializer);
    sse_encode_f_32(self.opacity, serializer);
    sse_encode_spot_heal_mode(self.mode, serializer);
  }

  @protected
  void sse_encode_stabilized_exposure_readout(
    StabilizedExposureReadout self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.displayIso, serializer);
    sse_encode_f_64(self.displayShutterS, serializer);
    sse_encode_bool(self.isoChanged, serializer);
    sse_encode_bool(self.shutterChanged, serializer);
  }

  @protected
  void sse_encode_stock_catalog_thumbnail(
    StockCatalogThumbnail self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_String(self.key, serializer);
    sse_encode_list_prim_u_8_strict(self.bmpBytes, serializer);
  }

  @protected
  void sse_encode_synthetic_scene_preset(
    SyntheticScenePreset self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_targeted_color_slice(
    TargetedColorSlice self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.targetHueDeg, serializer);
    sse_encode_f_32(self.targetChroma, serializer);
    sse_encode_f_32(self.targetLightness, serializer);
    sse_encode_f_32(self.smoothnessDeg, serializer);
    sse_encode_f_32(self.hueShiftDeg, serializer);
    sse_encode_f_32(self.saturationDelta, serializer);
    sse_encode_f_32(self.lightnessDelta, serializer);
    sse_encode_f_32(self.uniformity, serializer);
    sse_encode_bool(self.isolateRangePreview, serializer);
  }

  @protected
  void sse_encode_thin_lens_dof_result(
    ThinLensDofResult self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.nearLimitM, serializer);
    sse_encode_f_64(self.farLimitM, serializer);
    sse_encode_f_64(self.hyperfocalDistanceM, serializer);
    sse_encode_f_64(self.circleOfConfusionMm, serializer);
    sse_encode_bool(self.isFarInfinite, serializer);
  }

  @protected
  void sse_encode_tiff_orientation(
    TiffOrientation self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_tone_curve_samples(
    ToneCurveSamples self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_f_32_strict(self.xAxis, serializer);
    sse_encode_list_prim_f_32_strict(self.masterLuma, serializer);
    sse_encode_list_prim_f_32_strict(self.red, serializer);
    sse_encode_list_prim_f_32_strict(self.green, serializer);
    sse_encode_list_prim_f_32_strict(self.blue, serializer);
  }

  @protected
  void sse_encode_tonemap_mode(TonemapMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_tracked_subject_kind(
    TrackedSubjectKind self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_u_16(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint16(self);
  }

  @protected
  void sse_encode_u_32(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint32(self);
  }

  @protected
  void sse_encode_u_64(BigInt self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putBigUint64(self);
  }

  @protected
  void sse_encode_u_8(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint8(self);
  }

  @protected
  void sse_encode_unit(void self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
  }

  @protected
  void sse_encode_usize(BigInt self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putBigUint64(self);
  }

  @protected
  void sse_encode_view_point(ViewPoint self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.xNorm, serializer);
    sse_encode_f_32(self.yNorm, serializer);
  }

  @protected
  void sse_encode_view_transform(ViewTransform self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.viewportWidth, serializer);
    sse_encode_f_32(self.viewportHeight, serializer);
    sse_encode_u_32(self.sensorWidth, serializer);
    sse_encode_u_32(self.sensorHeight, serializer);
    sse_encode_preview_fit(self.fit, serializer);
    sse_encode_f_32(self.cropFactor, serializer);
    sse_encode_aspect_frame(self.aspect, serializer);
    sse_encode_i_32(self.sensorOrientationDegrees, serializer);
    sse_encode_lens_facing(self.lensFacing, serializer);
    sse_encode_capture_orientation(self.captureOrientation, serializer);
    sse_encode_f_32(self.regionHalfSizeNorm, serializer);
  }

  @protected
  void sse_encode_waveform_column(
    WaveformColumn self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.xNorm, serializer);
    sse_encode_f_32(self.minIre, serializer);
    sse_encode_f_32(self.p10Ire, serializer);
    sse_encode_f_32(self.medianIre, serializer);
    sse_encode_f_32(self.p90Ire, serializer);
    sse_encode_f_32(self.maxIre, serializer);
    sse_encode_f_32(self.meanRIre, serializer);
    sse_encode_f_32(self.meanGIre, serializer);
    sse_encode_f_32(self.meanBIre, serializer);
  }

  @protected
  void sse_encode_web_auto_exposure_action(
    WebAutoExposureAction self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_web_auto_exposure_decision(
    WebAutoExposureDecision self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_web_auto_exposure_action(self.action, serializer);
    sse_encode_bool(self.nextBoundedActive, serializer);
    sse_encode_u_64(self.unclampedMeteredExposureNs, serializer);
    sse_encode_u_32(self.unclampedMeteredIso, serializer);
    sse_encode_u_64(self.targetExposureNs, serializer);
    sse_encode_u_32(self.targetIso, serializer);
    sse_encode_f_64(self.nextReferenceConvergedLumaY, serializer);
    sse_encode_bool(self.canReleaseToContinuous, serializer);
  }

  @protected
  void sse_encode_web_auto_exposure_input(
    WebAutoExposureInput self,
    SseSerializer serializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_auto_exposure_limits(self.limits, serializer);
    sse_encode_f_64(self.effectiveFocalLengthMm, serializer);
    sse_encode_u_64(self.sensorMinExposureNs, serializer);
    sse_encode_u_64(self.sensorMaxExposureNs, serializer);
    sse_encode_u_32(self.sensorMinIso, serializer);
    sse_encode_u_32(self.sensorMaxIso, serializer);
    sse_encode_bool(self.boundedActive, serializer);
    sse_encode_u_64(self.meteredExposureNs, serializer);
    sse_encode_u_32(self.meteredIso, serializer);
    sse_encode_u_64(self.appliedClampedExposureNs, serializer);
    sse_encode_u_32(self.appliedClampedIso, serializer);
    sse_encode_f_64(self.referenceConvergedLumaY, serializer);
    sse_encode_opt_box_autoadd_f_64(self.measuredLumaY, serializer);
    sse_encode_f_64(self.hysteresisRatio, serializer);
  }
}
