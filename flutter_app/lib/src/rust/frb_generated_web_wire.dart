// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field
// ignore_for_file: argument_type_not_assignable

part of 'frb_generated.web.dart';

abstract class RustLibApiImplPlatformWire
    extends RustLibApiImplPlatformSseEncode2 {
  RustLibApiImplPlatformWire({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  FrbSavedFilterStackDocument
      dco_decode_box_autoadd_frb_saved_filter_stack_document(dynamic raw);

  @protected
  LiveViewfinderFrameRequest
      dco_decode_box_autoadd_live_viewfinder_frame_request(dynamic raw);

  @protected
  PhotoMetadataRestampRequest
      dco_decode_box_autoadd_photo_metadata_restamp_request(dynamic raw);

  @protected
  SensorExposureCapabilities
      dco_decode_box_autoadd_sensor_exposure_capabilities(dynamic raw);

  @protected
  List<CameraLensRoutingCandidate>
      dco_decode_list_camera_lens_routing_candidate(dynamic raw);

  @protected
  CloseFocusHandoffResult?
      dco_decode_opt_box_autoadd_close_focus_handoff_result(dynamic raw);

  @protected
  FrbSavedFilterStackDocument
      sse_decode_box_autoadd_frb_saved_filter_stack_document(
          SseDeserializer deserializer);

  @protected
  LiveViewfinderFrameRequest
      sse_decode_box_autoadd_live_viewfinder_frame_request(
          SseDeserializer deserializer);

  @protected
  PhotoMetadataRestampRequest
      sse_decode_box_autoadd_photo_metadata_restamp_request(
          SseDeserializer deserializer);

  @protected
  SensorExposureCapabilities
      sse_decode_box_autoadd_sensor_exposure_capabilities(
          SseDeserializer deserializer);

  @protected
  List<CameraLensRoutingCandidate>
      sse_decode_list_camera_lens_routing_candidate(
          SseDeserializer deserializer);

  @protected
  CloseFocusHandoffResult?
      sse_decode_opt_box_autoadd_close_focus_handoff_result(
          SseDeserializer deserializer);
}
