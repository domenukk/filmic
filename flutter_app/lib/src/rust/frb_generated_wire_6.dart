// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire6 extends RustLibApiImplWire5
    implements RustLibApi {
  RustLibApiImplWire6({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  BigInt crateApiCaptureMetadataEditSweepExpiredStagedShareFiles(
      {required BigInt maxAgeSeconds}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_64(maxAgeSeconds, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 164)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_u_64,
        decodeErrorData: sse_decode_String,
      ),
      constMeta:
          kCrateApiCaptureMetadataEditSweepExpiredStagedShareFilesConstMeta,
      argValues: [maxAgeSeconds],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditSweepExpiredStagedShareFilesConstMeta =>
          const TaskConstMeta(
            debugName: "sweep_expired_staged_share_files",
            argNames: ["maxAgeSeconds"],
          );

  @override
  FrbPhotoEditDocument
      crateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayers(
          {required FrbPhotoEditDocument doc,
          required FilmRecipe newStockRecipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_box_autoadd_film_recipe(newStockRecipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 165)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayersConstMeta,
      argValues: [doc, newStockRecipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayersConstMeta =>
          const TaskConstMeta(
            debugName: "switch_document_stock_preserving_layers",
            argNames: ["doc", "newStockRecipe"],
          );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiToggleDocumentModifier(
      {required FrbPhotoEditDocument doc,
      required BigInt id,
      required bool isStockLocked}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_u_64(id, serializer);
        sse_encode_bool(isStockLocked, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 166)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiToggleDocumentModifierConstMeta,
      argValues: [doc, id, isStockLocked],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiToggleDocumentModifierConstMeta =>
          const TaskConstMeta(
            debugName: "toggle_document_modifier",
            argNames: ["doc", "id", "isStockLocked"],
          );

  @override
  AfTrackingUpdate crateApiViewfinderUpdateAfSubjectTracker(
      {required List<int> rgbBytes, required int width, required int height}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 167)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_af_tracking_update,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiViewfinderUpdateAfSubjectTrackerConstMeta,
      argValues: [rgbBytes, width, height],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderUpdateAfSubjectTrackerConstMeta =>
      const TaskConstMeta(
        debugName: "update_af_subject_tracker",
        argNames: ["rgbBytes", "width", "height"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiUpsertDocumentModifier(
      {required FrbPhotoEditDocument doc,
      required FrbRecipeModifier modifier,
      required bool isStockLocked}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_box_autoadd_frb_recipe_modifier(modifier, serializer);
        sse_encode_bool(isStockLocked, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 168)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiUpsertDocumentModifierConstMeta,
      argValues: [doc, modifier, isStockLocked],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiUpsertDocumentModifierConstMeta =>
          const TaskConstMeta(
            debugName: "upsert_document_modifier",
            argNames: ["doc", "modifier", "isStockLocked"],
          );

  @protected
  FrbSavedFilterStackDocument
      dco_decode_box_autoadd_frb_saved_filter_stack_document(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frb_saved_filter_stack_document(raw);
  }

  @protected
  LiveViewfinderFrameRequest
      dco_decode_box_autoadd_live_viewfinder_frame_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_live_viewfinder_frame_request(raw);
  }

  @protected
  PhotoMetadataRestampRequest
      dco_decode_box_autoadd_photo_metadata_restamp_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_photo_metadata_restamp_request(raw);
  }

  @protected
  SensorExposureCapabilities
      dco_decode_box_autoadd_sensor_exposure_capabilities(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_sensor_exposure_capabilities(raw);
  }

  @protected
  List<CameraLensRoutingCandidate>
      dco_decode_list_camera_lens_routing_candidate(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_camera_lens_routing_candidate)
        .toList();
  }

  @protected
  CloseFocusHandoffResult?
      dco_decode_opt_box_autoadd_close_focus_handoff_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_close_focus_handoff_result(raw);
  }

  @protected
  FrbSavedFilterStackDocument
      sse_decode_box_autoadd_frb_saved_filter_stack_document(
          SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frb_saved_filter_stack_document(deserializer));
  }

  @protected
  LiveViewfinderFrameRequest
      sse_decode_box_autoadd_live_viewfinder_frame_request(
          SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_live_viewfinder_frame_request(deserializer));
  }

  @protected
  PhotoMetadataRestampRequest
      sse_decode_box_autoadd_photo_metadata_restamp_request(
          SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_photo_metadata_restamp_request(deserializer));
  }

  @protected
  SensorExposureCapabilities
      sse_decode_box_autoadd_sensor_exposure_capabilities(
          SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_sensor_exposure_capabilities(deserializer));
  }

  @protected
  List<CameraLensRoutingCandidate>
      sse_decode_list_camera_lens_routing_candidate(
          SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <CameraLensRoutingCandidate>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_camera_lens_routing_candidate(deserializer));
    }
    return ans_;
  }

  @protected
  CloseFocusHandoffResult?
      sse_decode_opt_box_autoadd_close_focus_handoff_result(
          SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_close_focus_handoff_result(deserializer));
    } else {
      return null;
    }
  }
}
