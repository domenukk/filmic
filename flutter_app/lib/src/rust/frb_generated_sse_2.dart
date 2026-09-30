// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse2 extends RustLibApiImplSse {
  RustLibApiImplSse2({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });
  @protected
  WaveformColumn sse_decode_waveform_column(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_xNorm = sse_decode_f_32(deserializer);
    var var_minIre = sse_decode_f_32(deserializer);
    var var_p10Ire = sse_decode_f_32(deserializer);
    var var_medianIre = sse_decode_f_32(deserializer);
    var var_p90Ire = sse_decode_f_32(deserializer);
    var var_maxIre = sse_decode_f_32(deserializer);
    var var_meanRIre = sse_decode_f_32(deserializer);
    var var_meanGIre = sse_decode_f_32(deserializer);
    var var_meanBIre = sse_decode_f_32(deserializer);
    return WaveformColumn(
        xNorm: var_xNorm,
        minIre: var_minIre,
        p10Ire: var_p10Ire,
        medianIre: var_medianIre,
        p90Ire: var_p90Ire,
        maxIre: var_maxIre,
        meanRIre: var_meanRIre,
        meanGIre: var_meanGIre,
        meanBIre: var_meanBIre);
  }
}
