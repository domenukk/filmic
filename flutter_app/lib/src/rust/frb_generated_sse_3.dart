// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse3 extends RustLibApiImplSse2
    implements RustLibApi {
  RustLibApiImplSse3({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  FrbRecipeModifier sse_decode_frb_recipe_modifier(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_id = sse_decode_u_64(deserializer);
    var var_enabled = sse_decode_bool(deserializer);
    var var_strength = sse_decode_f_32(deserializer);
    var var_blendMode = sse_decode_modifier_blend_mode(deserializer);
    var var_kind = sse_decode_modifier_kind(deserializer);
    var var_stageScope = sse_decode_modifier_stage_scope(deserializer);
    var var_mediaSupport = sse_decode_modifier_media_support(deserializer);
    var var_supportsStripToZero = sse_decode_bool(deserializer);
    var var_allowedWhileRollLocked = sse_decode_bool(deserializer);
    var var_grainGauge = sse_decode_film_format_gauge(deserializer);
    var var_grainRoughness = sse_decode_f_32(deserializer);
    var var_grainColorCorrelation = sse_decode_f_32(deserializer);
    var var_halationBounces = sse_decode_u_32(deserializer);
    var var_halationResponseMode =
        sse_decode_halation_response_mode(deserializer);
    var var_mistProfile = sse_decode_optical_mist_profile(deserializer);
    var var_mistScale = sse_decode_f_32(deserializer);
    var var_mistWarmth = sse_decode_f_32(deserializer);
    var var_spectralGlassFilter =
        sse_decode_spectral_glass_filter(deserializer);
    var var_monoContrastFilter = sse_decode_mono_contrast_filter(deserializer);
    var var_infraredMode = sse_decode_infrared_mode(deserializer);
    var var_flareAnamorphicStreak = sse_decode_f_32(deserializer);
    var var_flareStreakTint = sse_decode_anamorphic_coating(deserializer);
    var var_flareGhostIntensity = sse_decode_f_32(deserializer);
    var var_flareSpectralDispersion = sse_decode_f_32(deserializer);
    var var_flareApertureBlades = sse_decode_aperture_blade_count(deserializer);
    var var_denoiseLuma = sse_decode_f_32(deserializer);
    var var_denoiseChroma = sse_decode_f_32(deserializer);
    var var_pushPullStops = sse_decode_f_32(deserializer);
    var var_crossProcessMode = sse_decode_cross_process_mode(deserializer);
    var var_bleachBypassMode = sse_decode_bleach_bypass_mode(deserializer);
    var var_paperToner = sse_decode_darkroom_toner(deserializer);
    var var_paperTonerBalance = sse_decode_f_32(deserializer);
    var var_solarizationMode = sse_decode_solarization_mode(deserializer);
    var var_solarizationThreshold = sse_decode_f_32(deserializer);
    var var_customLutTitle = sse_decode_String(deserializer);
    var var_customLutPath = sse_decode_opt_String(deserializer);
    var var_printFrameStyle = sse_decode_photo_frame_style(deserializer);
    var var_printFrameVisibility =
        sse_decode_frb_print_frame_visibility(deserializer);
    var var_printFrameCaptionLabel = sse_decode_String(deserializer);
    return FrbRecipeModifier(
        id: var_id,
        enabled: var_enabled,
        strength: var_strength,
        blendMode: var_blendMode,
        kind: var_kind,
        stageScope: var_stageScope,
        mediaSupport: var_mediaSupport,
        supportsStripToZero: var_supportsStripToZero,
        allowedWhileRollLocked: var_allowedWhileRollLocked,
        grainGauge: var_grainGauge,
        grainRoughness: var_grainRoughness,
        grainColorCorrelation: var_grainColorCorrelation,
        halationBounces: var_halationBounces,
        halationResponseMode: var_halationResponseMode,
        mistProfile: var_mistProfile,
        mistScale: var_mistScale,
        mistWarmth: var_mistWarmth,
        spectralGlassFilter: var_spectralGlassFilter,
        monoContrastFilter: var_monoContrastFilter,
        infraredMode: var_infraredMode,
        flareAnamorphicStreak: var_flareAnamorphicStreak,
        flareStreakTint: var_flareStreakTint,
        flareGhostIntensity: var_flareGhostIntensity,
        flareSpectralDispersion: var_flareSpectralDispersion,
        flareApertureBlades: var_flareApertureBlades,
        denoiseLuma: var_denoiseLuma,
        denoiseChroma: var_denoiseChroma,
        pushPullStops: var_pushPullStops,
        crossProcessMode: var_crossProcessMode,
        bleachBypassMode: var_bleachBypassMode,
        paperToner: var_paperToner,
        paperTonerBalance: var_paperTonerBalance,
        solarizationMode: var_solarizationMode,
        solarizationThreshold: var_solarizationThreshold,
        customLutTitle: var_customLutTitle,
        customLutPath: var_customLutPath,
        printFrameStyle: var_printFrameStyle,
        printFrameVisibility: var_printFrameVisibility,
        printFrameCaptionLabel: var_printFrameCaptionLabel);
  }

  @protected
  FrbSavedFilterStackDocument sse_decode_frb_saved_filter_stack_document(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_format = sse_decode_filmic_document_format(deserializer);
    var var_fileExtension = sse_decode_String(deserializer);
    var var_name = sse_decode_String(deserializer);
    var var_description = sse_decode_String(deserializer);
    var var_modifiers = sse_decode_list_frb_recipe_modifier(deserializer);
    return FrbSavedFilterStackDocument(
        format: var_format,
        fileExtension: var_fileExtension,
        name: var_name,
        description: var_description,
        modifiers: var_modifiers);
  }

  @protected
  FrbVideoGradeKeyframe sse_decode_frb_video_grade_keyframe(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_timeFraction = sse_decode_f_32(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_cropZoom = sse_decode_f_32(deserializer);
    var var_panX = sse_decode_f_32(deserializer);
    var var_panY = sse_decode_f_32(deserializer);
    var var_easing = sse_decode_keyframe_easing(deserializer);
    return FrbVideoGradeKeyframe(
        timeFraction: var_timeFraction,
        stockId: var_stockId,
        recipe: var_recipe,
        cropZoom: var_cropZoom,
        panX: var_panX,
        panY: var_panY,
        easing: var_easing);
  }

  @protected
  FrbWindowsCameraDevice sse_decode_frb_windows_camera_device(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_friendlyName = sse_decode_String(deserializer);
    var var_alternativeName = sse_decode_opt_String(deserializer);
    var var_lensFacing = sse_decode_lens_facing(deserializer);
    return FrbWindowsCameraDevice(
        friendlyName: var_friendlyName,
        alternativeName: var_alternativeName,
        lensFacing: var_lensFacing);
  }

  @protected
  FrbWindowsCameraFormat sse_decode_frb_windows_camera_format(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_codecOrPixelFormat = sse_decode_String(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_maxFps = sse_decode_f_32(deserializer);
    return FrbWindowsCameraFormat(
        codecOrPixelFormat: var_codecOrPixelFormat,
        width: var_width,
        height: var_height,
        maxFps: var_maxFps);
  }

  @protected
  FreeformSplineCurve sse_decode_freeform_spline_curve(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_points = sse_decode_list_spline_control_point(deserializer);
    return FreeformSplineCurve(points: var_points);
  }

  @protected
  GamutWarningSpace sse_decode_gamut_warning_space(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return GamutWarningSpace.values[inner];
  }

  @protected
  GpsCoordinates sse_decode_gps_coordinates(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_latitudeDeg = sse_decode_f_64(deserializer);
    var var_longitudeDeg = sse_decode_f_64(deserializer);
    var var_altitudeM = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_timestampUtcUnixS = sse_decode_opt_box_autoadd_u_64(deserializer);
    return GpsCoordinates(
        latitudeDeg: var_latitudeDeg,
        longitudeDeg: var_longitudeDeg,
        altitudeM: var_altitudeM,
        timestampUtcUnixS: var_timestampUtcUnixS);
  }

  @protected
  GpsTaggingMode sse_decode_gps_tagging_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return GpsTaggingMode.values[inner];
  }

  @protected
  GraduatedNdRecipe sse_decode_graduated_nd_recipe(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_densityStops = sse_decode_f_32(deserializer);
    var var_anchorX = sse_decode_f_32(deserializer);
    var var_anchorY = sse_decode_f_32(deserializer);
    var var_angleDeg = sse_decode_f_32(deserializer);
    var var_softness = sse_decode_f_32(deserializer);
    var var_tintRgb = sse_decode_f_32_array_3(deserializer);
    return GraduatedNdRecipe(
        densityStops: var_densityStops,
        anchorX: var_anchorX,
        anchorY: var_anchorY,
        angleDeg: var_angleDeg,
        softness: var_softness,
        tintRgb: var_tintRgb);
  }

  @protected
  GravitySource sse_decode_gravity_source(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return GravitySource.values[inner];
  }

  @protected
  GravityVector sse_decode_gravity_vector(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_x = sse_decode_f_32(deserializer);
    var var_y = sse_decode_f_32(deserializer);
    var var_z = sse_decode_f_32(deserializer);
    var var_source = sse_decode_gravity_source(deserializer);
    return GravityVector(x: var_x, y: var_y, z: var_z, source: var_source);
  }

  @protected
  HalationResponseMode sse_decode_halation_response_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return HalationResponseMode.values[inner];
  }

  @protected
  HardwareFaceRect sse_decode_hardware_face_rect(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_centerXNorm = sse_decode_f_32(deserializer);
    var var_centerYNorm = sse_decode_f_32(deserializer);
    var var_widthNorm = sse_decode_f_32(deserializer);
    var var_heightNorm = sse_decode_f_32(deserializer);
    var var_confidence = sse_decode_f_32(deserializer);
    return HardwareFaceRect(
        centerXNorm: var_centerXNorm,
        centerYNorm: var_centerYNorm,
        widthNorm: var_widthNorm,
        heightNorm: var_heightNorm,
        confidence: var_confidence);
  }

  @protected
  HardwareLogSource sse_decode_hardware_log_source(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return HardwareLogSource.values[inner];
  }

  @protected
  HighlightReconstructConfig sse_decode_highlight_reconstruct_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_mode = sse_decode_highlight_reconstruct_mode(deserializer);
    var var_whiteLevelScale = sse_decode_f_32(deserializer);
    var var_desatStrength = sse_decode_f_32(deserializer);
    var var_softness = sse_decode_f_32(deserializer);
    return HighlightReconstructConfig(
        mode: var_mode,
        whiteLevelScale: var_whiteLevelScale,
        desatStrength: var_desatStrength,
        softness: var_softness);
  }

  @protected
  HighlightReconstructMode sse_decode_highlight_reconstruct_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return HighlightReconstructMode.values[inner];
  }

  @protected
  HorizonLevelMode sse_decode_horizon_level_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return HorizonLevelMode.values[inner];
  }

  @protected
  HorizonLevelState sse_decode_horizon_level_state(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_orientation = sse_decode_capture_orientation(deserializer);
    var var_mode = sse_decode_horizon_level_mode(deserializer);
    var var_rollDegrees = sse_decode_f_32(deserializer);
    var var_plumbXNorm = sse_decode_f_32(deserializer);
    var var_plumbYNorm = sse_decode_f_32(deserializer);
    var var_isLevel = sse_decode_bool(deserializer);
    return HorizonLevelState(
        orientation: var_orientation,
        mode: var_mode,
        rollDegrees: var_rollDegrees,
        plumbXNorm: var_plumbXNorm,
        plumbYNorm: var_plumbYNorm,
        isLevel: var_isLevel);
  }

  @protected
  int sse_decode_i_16(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getInt16();
  }

  @protected
  int sse_decode_i_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getInt32();
  }

  @protected
  PlatformInt64 sse_decode_i_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getPlatformInt64();
  }

  @protected
  ImuOrientationState sse_decode_imu_orientation_state(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_initialized = sse_decode_bool(deserializer);
    var var_rollDeg = sse_decode_f_64(deserializer);
    var var_pitchDeg = sse_decode_f_64(deserializer);
    var var_gyroMotionMagnitudeRadS = sse_decode_f_64(deserializer);
    var var_filteredGravityX = sse_decode_f_64(deserializer);
    var var_filteredGravityY = sse_decode_f_64(deserializer);
    var var_filteredGravityZ = sse_decode_f_64(deserializer);
    return ImuOrientationState(
        initialized: var_initialized,
        rollDeg: var_rollDeg,
        pitchDeg: var_pitchDeg,
        gyroMotionMagnitudeRadS: var_gyroMotionMagnitudeRadS,
        filteredGravityX: var_filteredGravityX,
        filteredGravityY: var_filteredGravityY,
        filteredGravityZ: var_filteredGravityZ);
  }

  @protected
  ImuSampleInput sse_decode_imu_sample_input(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_accelX = sse_decode_f_64(deserializer);
    var var_accelY = sse_decode_f_64(deserializer);
    var var_accelZ = sse_decode_f_64(deserializer);
    var var_gyroXRadS = sse_decode_f_64(deserializer);
    var var_gyroYRadS = sse_decode_f_64(deserializer);
    var var_gyroZRadS = sse_decode_f_64(deserializer);
    var var_dtSeconds = sse_decode_f_64(deserializer);
    var var_complementaryAlpha = sse_decode_f_64(deserializer);
    return ImuSampleInput(
        accelX: var_accelX,
        accelY: var_accelY,
        accelZ: var_accelZ,
        gyroXRadS: var_gyroXRadS,
        gyroYRadS: var_gyroYRadS,
        gyroZRadS: var_gyroZRadS,
        dtSeconds: var_dtSeconds,
        complementaryAlpha: var_complementaryAlpha);
  }

  @protected
  InfraredMode sse_decode_infrared_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return InfraredMode.values[inner];
  }

  @protected
  KeyframeEasing sse_decode_keyframe_easing(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return KeyframeEasing.values[inner];
  }

  @protected
  LensCorrectionMode sse_decode_lens_correction_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LensCorrectionMode.values[inner];
  }

  @protected
  LensFacing sse_decode_lens_facing(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LensFacing.values[inner];
  }

  @protected
  LensRoute sse_decode_lens_route(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_physicalCameraId = sse_decode_String(deserializer);
    var var_cropFactor = sse_decode_f_32(deserializer);
    var var_equivalentFocalMm = sse_decode_f_32(deserializer);
    var var_effectiveMegapixels = sse_decode_f_32(deserializer);
    return LensRoute(
        physicalCameraId: var_physicalCameraId,
        cropFactor: var_cropFactor,
        equivalentFocalMm: var_equivalentFocalMm,
        effectiveMegapixels: var_effectiveMegapixels);
  }

  @protected
  List<String> sse_decode_list_String(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <String>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_String(deserializer));
    }
    return ans_;
  }

  @protected
  List<FilmRecipe> sse_decode_list_film_recipe(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FilmRecipe>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_film_recipe(deserializer));
    }
    return ans_;
  }

  @protected
  List<FilmStockPreset> sse_decode_list_film_stock_preset(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FilmStockPreset>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_film_stock_preset(deserializer));
    }
    return ans_;
  }

  @protected
  List<FrbLutExportArtifact> sse_decode_list_frb_lut_export_artifact(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FrbLutExportArtifact>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_frb_lut_export_artifact(deserializer));
    }
    return ans_;
  }

  @protected
  List<FrbRecipeModifier> sse_decode_list_frb_recipe_modifier(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FrbRecipeModifier>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_frb_recipe_modifier(deserializer));
    }
    return ans_;
  }

  @protected
  List<FrbVideoGradeKeyframe> sse_decode_list_frb_video_grade_keyframe(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FrbVideoGradeKeyframe>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_frb_video_grade_keyframe(deserializer));
    }
    return ans_;
  }

  @protected
  List<FrbWindowsCameraDevice> sse_decode_list_frb_windows_camera_device(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FrbWindowsCameraDevice>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_frb_windows_camera_device(deserializer));
    }
    return ans_;
  }

  @protected
  List<FrbWindowsCameraFormat> sse_decode_list_frb_windows_camera_format(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FrbWindowsCameraFormat>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_frb_windows_camera_format(deserializer));
    }
    return ans_;
  }

  @protected
  List<HardwareFaceRect> sse_decode_list_hardware_face_rect(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <HardwareFaceRect>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_hardware_face_rect(deserializer));
    }
    return ans_;
  }

  @protected
  List<LensRoute> sse_decode_list_lens_route(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <LensRoute>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_lens_route(deserializer));
    }
    return ans_;
  }

  @protected
  List<Uint16List> sse_decode_list_list_prim_u_16_strict(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <Uint16List>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_list_prim_u_16_strict(deserializer));
    }
    return ans_;
  }

  @protected
  List<Uint8List> sse_decode_list_list_prim_u_8_strict(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <Uint8List>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_list_prim_u_8_strict(deserializer));
    }
    return ans_;
  }

  @protected
  List<LocalAdjustmentLayer> sse_decode_list_local_adjustment_layer(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <LocalAdjustmentLayer>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_local_adjustment_layer(deserializer));
    }
    return ans_;
  }

  @protected
  List<MagicMaskSeed> sse_decode_list_magic_mask_seed(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <MagicMaskSeed>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_magic_mask_seed(deserializer));
    }
    return ans_;
  }

  @protected
  List<ModifierKind> sse_decode_list_modifier_kind(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <ModifierKind>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_modifier_kind(deserializer));
    }
    return ans_;
  }

  @protected
  List<PhysicalCamera> sse_decode_list_physical_camera(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <PhysicalCamera>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_physical_camera(deserializer));
    }
    return ans_;
  }

  @protected
  List<double> sse_decode_list_prim_f_32_loose(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getFloat32List(len_);
  }

  @protected
  Float32List sse_decode_list_prim_f_32_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getFloat32List(len_);
  }

  @protected
  List<int> sse_decode_list_prim_u_16_loose(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint16List(len_);
  }

  @protected
  Uint16List sse_decode_list_prim_u_16_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint16List(len_);
  }

  @protected
  List<int> sse_decode_list_prim_u_32_loose(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint32List(len_);
  }

  @protected
  Uint32List sse_decode_list_prim_u_32_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint32List(len_);
  }

  @protected
  List<int> sse_decode_list_prim_u_8_loose(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint8List(len_);
  }

  @protected
  Uint8List sse_decode_list_prim_u_8_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint8List(len_);
  }

  @protected
  List<RecipeCopyCategory> sse_decode_list_recipe_copy_category(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <RecipeCopyCategory>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_recipe_copy_category(deserializer));
    }
    return ans_;
  }

  @protected
  List<SplineControlPoint> sse_decode_list_spline_control_point(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <SplineControlPoint>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_spline_control_point(deserializer));
    }
    return ans_;
  }

  @protected
  List<SpotHealStroke> sse_decode_list_spot_heal_stroke(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <SpotHealStroke>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_spot_heal_stroke(deserializer));
    }
    return ans_;
  }

  @protected
  List<StockCatalogThumbnail> sse_decode_list_stock_catalog_thumbnail(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <StockCatalogThumbnail>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_stock_catalog_thumbnail(deserializer));
    }
    return ans_;
  }

  @protected
  List<TargetedColorSlice> sse_decode_list_targeted_color_slice(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <TargetedColorSlice>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_targeted_color_slice(deserializer));
    }
    return ans_;
  }

  @protected
  List<WaveformColumn> sse_decode_list_waveform_column(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <WaveformColumn>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_waveform_column(deserializer));
    }
    return ans_;
  }

  @protected
  LiveViewfinderFrame sse_decode_live_viewfinder_frame(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_gradedBmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_ungradedBmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_scopes = sse_decode_frame_scopes(deserializer);
    var var_executionBackend = sse_decode_String(deserializer);
    var var_processingTimeMs = sse_decode_f_32(deserializer);
    return LiveViewfinderFrame(
        width: var_width,
        height: var_height,
        gradedBmpBytes: var_gradedBmpBytes,
        ungradedBmpBytes: var_ungradedBmpBytes,
        scopes: var_scopes,
        executionBackend: var_executionBackend,
        processingTimeMs: var_processingTimeMs);
  }

  @protected
  LiveViewfinderFrameRequest sse_decode_live_viewfinder_frame_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_scene = sse_decode_synthetic_scene_preset(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_shutterSpeedS = sse_decode_f_32(deserializer);
    var var_focusDistanceM = sse_decode_f_32(deserializer);
    var var_timeSec = sse_decode_f_32(deserializer);
    var var_useBayerRawPipeline = sse_decode_bool(deserializer);
    return LiveViewfinderFrameRequest(
        scene: var_scene,
        width: var_width,
        height: var_height,
        recipe: var_recipe,
        stockId: var_stockId,
        iso: var_iso,
        shutterSpeedS: var_shutterSpeedS,
        focusDistanceM: var_focusDistanceM,
        timeSec: var_timeSec,
        useBayerRawPipeline: var_useBayerRawPipeline);
  }

  @protected
  LocalAdjustmentLayer sse_decode_local_adjustment_layer(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_enabled = sse_decode_bool(deserializer);
    var var_kind = sse_decode_local_mask_kind(deserializer);
    var var_opacity = sse_decode_f_32(deserializer);
    var var_invert = sse_decode_bool(deserializer);
    var var_showMaskOverlay = sse_decode_bool(deserializer);
    var var_feather = sse_decode_f_32(deserializer);
    var var_selectivity = sse_decode_f_32(deserializer);
    var var_startX = sse_decode_f_32(deserializer);
    var var_startY = sse_decode_f_32(deserializer);
    var var_endX = sse_decode_f_32(deserializer);
    var var_endY = sse_decode_f_32(deserializer);
    var var_centerX = sse_decode_f_32(deserializer);
    var var_centerY = sse_decode_f_32(deserializer);
    var var_radiusX = sse_decode_f_32(deserializer);
    var var_radiusY = sse_decode_f_32(deserializer);
    var var_lumaMin = sse_decode_f_32(deserializer);
    var var_lumaMax = sse_decode_f_32(deserializer);
    var var_seeds = sse_decode_list_magic_mask_seed(deserializer);
    var var_exposureEv = sse_decode_f_32(deserializer);
    var var_contrast = sse_decode_f_32(deserializer);
    var var_highlights = sse_decode_f_32(deserializer);
    var var_shadows = sse_decode_f_32(deserializer);
    var var_tempShift = sse_decode_f_32(deserializer);
    var var_tintShift = sse_decode_f_32(deserializer);
    var var_saturation = sse_decode_f_32(deserializer);
    var var_clarity = sse_decode_f_32(deserializer);
    var var_dehaze = sse_decode_f_32(deserializer);
    return LocalAdjustmentLayer(
        enabled: var_enabled,
        kind: var_kind,
        opacity: var_opacity,
        invert: var_invert,
        showMaskOverlay: var_showMaskOverlay,
        feather: var_feather,
        selectivity: var_selectivity,
        startX: var_startX,
        startY: var_startY,
        endX: var_endX,
        endY: var_endY,
        centerX: var_centerX,
        centerY: var_centerY,
        radiusX: var_radiusX,
        radiusY: var_radiusY,
        lumaMin: var_lumaMin,
        lumaMax: var_lumaMax,
        seeds: var_seeds,
        exposureEv: var_exposureEv,
        contrast: var_contrast,
        highlights: var_highlights,
        shadows: var_shadows,
        tempShift: var_tempShift,
        tintShift: var_tintShift,
        saturation: var_saturation,
        clarity: var_clarity,
        dehaze: var_dehaze);
  }

  @protected
  LocalContrastMode sse_decode_local_contrast_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LocalContrastMode.values[inner];
  }

  @protected
  LocalLaplacianConfig sse_decode_local_laplacian_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_detailFine = sse_decode_f_32(deserializer);
    var var_detailMedium = sse_decode_f_32(deserializer);
    var var_detailCoarse = sse_decode_f_32(deserializer);
    var var_edgeSigma = sse_decode_f_32(deserializer);
    var var_shadowLift = sse_decode_f_32(deserializer);
    var var_highlightPull = sse_decode_f_32(deserializer);
    return LocalLaplacianConfig(
        detailFine: var_detailFine,
        detailMedium: var_detailMedium,
        detailCoarse: var_detailCoarse,
        edgeSigma: var_edgeSigma,
        shadowLift: var_shadowLift,
        highlightPull: var_highlightPull);
  }

  @protected
  LocalMaskKind sse_decode_local_mask_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LocalMaskKind.values[inner];
  }

  @protected
  LoupeRoiCropResult sse_decode_loupe_roi_crop_result(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_fullWidth = sse_decode_u_32(deserializer);
    var var_fullHeight = sse_decode_u_32(deserializer);
    var var_bmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    return LoupeRoiCropResult(
        width: var_width,
        height: var_height,
        fullWidth: var_fullWidth,
        fullHeight: var_fullHeight,
        bmpBytes: var_bmpBytes);
  }

  @protected
  LutHeaderProfile sse_decode_lut_header_profile(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LutHeaderProfile.values[inner];
  }

  @protected
  LutInputSpace sse_decode_lut_input_space(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LutInputSpace.values[inner];
  }

  @protected
  MagicMaskSeed sse_decode_magic_mask_seed(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_x = sse_decode_f_32(deserializer);
    var var_y = sse_decode_f_32(deserializer);
    var var_isPositive = sse_decode_bool(deserializer);
    return MagicMaskSeed(x: var_x, y: var_y, isPositive: var_isPositive);
  }

  @protected
  ManifestCodecError sse_decode_manifest_codec_error(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_kind = sse_decode_manifest_codec_error_kind(deserializer);
    var var_detail = sse_decode_String(deserializer);
    return ManifestCodecError(kind: var_kind, detail: var_detail);
  }

  @protected
  ManifestCodecErrorKind sse_decode_manifest_codec_error_kind(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ManifestCodecErrorKind.values[inner];
  }

  @protected
  MeteredExposureInput sse_decode_metered_exposure_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_shutterS = sse_decode_f_64(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    return MeteredExposureInput(
        shutterS: var_shutterS, iso: var_iso, focalLengthMm: var_focalLengthMm);
  }

  @protected
  ModifierBlendMode sse_decode_modifier_blend_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierBlendMode.values[inner];
  }

  @protected
  ModifierKind sse_decode_modifier_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierKind.values[inner];
  }

  @protected
  ModifierMediaSupport sse_decode_modifier_media_support(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierMediaSupport.values[inner];
  }

  @protected
  ModifierStageScope sse_decode_modifier_stage_scope(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierStageScope.values[inner];
  }
}
