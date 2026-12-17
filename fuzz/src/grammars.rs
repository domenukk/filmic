//! `LibAFL` Nautilus context-free grammars for `.cube` LUT files and XMP/RDF XML packets.

use libafl::generators::nautilus::NautilusContext;

/// Maximum Nautilus syntax-tree depth for `.cube` LUT generation.
pub const CUBE_GRAMMAR_TREE_DEPTH: usize = 6;
/// Maximum Nautilus syntax-tree depth for XMP/RDF packet generation.
pub const XMP_GRAMMAR_TREE_DEPTH: usize = 6;

/// Builds a [`NautilusContext`] encoding the Adobe/Iridas `.cube` 1D+3D LUT grammar,
/// including edge-case headers, domains, color-space directives, comments, and numeric rows.
#[must_use]
pub fn cube_lut_nautilus_context() -> Option<NautilusContext> {
    let rules: &[(&str, &[u8])] = &[
        ("DOC", b"{HEADERS}{BODY}"),
        ("HEADERS", b""),
        ("HEADERS", b"{HEADER}\n"),
        ("HEADERS", b"{HEADER}\n{HEADER}\n"),
        ("HEADERS", b"{HEADER}\n{HEADERS}"),
        ("HEADER", b"TITLE \"{WORD}\""),
        ("HEADER", b"# FILMIC_LUT_SPACE: {SPACE}"),
        ("HEADER", b"# LUT_SPACE: {SPACE}"),
        ("HEADER", b"# {WORD}"),
        ("HEADER", b"LUT_1D_SIZE {SIZE1D}"),
        ("HEADER", b"LUT_3D_SIZE {SIZE3D}"),
        ("HEADER", b"DOMAIN_MIN {NUM} {NUM} {NUM}"),
        ("HEADER", b"DOMAIN_MAX {NUM} {NUM} {NUM}"),
        ("HEADER", b"LUT_1D_INPUT_RANGE {NUM} {NUM}"),
        ("SPACE", b"PostDisplay"),
        ("SPACE", b"AcesCctAp1"),
        ("SPACE", b"LinearRec2020"),
        ("SPACE", b"AppleLog"),
        ("SPACE", b"UnknownSpace"),
        ("SIZE1D", b"0"),
        ("SIZE1D", b"1"),
        ("SIZE1D", b"2"),
        ("SIZE1D", b"4"),
        ("SIZE1D", b"999999"),
        ("SIZE3D", b"0"),
        ("SIZE3D", b"1"),
        ("SIZE3D", b"2"),
        ("SIZE3D", b"3"),
        ("SIZE3D", b"9999"),
        ("BODY", b""),
        ("BODY", b"{ROW}\n"),
        ("BODY", b"{ROW}\n{ROW}\n{ROW}\n{ROW}\n"),
        (
            "BODY",
            b"{ROW}\n{ROW}\n{ROW}\n{ROW}\n{ROW}\n{ROW}\n{ROW}\n{ROW}\n",
        ),
        ("ROW", b"{NUM} {NUM} {NUM}"),
        ("ROW", b"{NUM} {NUM}"),
        ("ROW", b"{NUM} {NUM} {NUM} {NUM}"),
        ("NUM", b"0.0"),
        ("NUM", b"0.5"),
        ("NUM", b"1.0"),
        ("NUM", b"-0.25"),
        ("NUM", b"1.5e2"),
        ("NUM", b"NaN"),
        ("NUM", b"inf"),
        ("NUM", b"-inf"),
        ("WORD", b"WarmPrint"),
        ("WORD", b"Neutral"),
        ("WORD", b"Edge_Case"),
    ];
    NautilusContext::with_rules(CUBE_GRAMMAR_TREE_DEPTH, rules)
}

/// Builds a [`NautilusContext`] encoding Adobe XMP / ISO 21496-1 Ultra HDR XML packets,
/// including `Container:Directory`, `hdrgm:*`, `filmic:*`, entities, and malformed tails.
#[must_use]
pub fn xmp_packet_nautilus_context() -> Option<NautilusContext> {
    let rules: &[(&str, &[u8])] = &[
        (
            "XMP",
            b"<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">{DESCS}</rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>",
        ),
        ("XMP", b"<x:xmpmeta>{DESCS}</x:xmpmeta>"),
        ("XMP", b"<rdf:Description {ATTRS}/>"),
        ("DESCS", b"{DESC}"),
        ("DESCS", b"{DESC}{DESCS}"),
        (
            "DESC",
            b"<rdf:Description rdf:about=\"\" xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" xmlns:filmic=\"https://filmic.camera/ns/1.0/\" {ATTRS}>{CHILDREN}</rdf:Description>",
        ),
        ("ATTRS", b""),
        ("ATTRS", b"{ATTR} "),
        ("ATTRS", b"{ATTR} {ATTRS}"),
        ("ATTR", b"hdrgm:Version=\"1.0\""),
        ("ATTR", b"hdrgm:GainMapMin=\"{VAL}\""),
        ("ATTR", b"hdrgm:GainMapMax=\"{VAL}\""),
        ("ATTR", b"hdrgm:Gamma=\"{VAL}\""),
        ("ATTR", b"hdrgm:HDRCapacityMin=\"{VAL}\""),
        ("ATTR", b"hdrgm:HDRCapacityMax=\"{VAL}\""),
        ("ATTR", b"filmic:RecipeJson=\"{JSON}\""),
        ("ATTR", b"filmic:BitDepth=\"{INT}\""),
        ("CHILDREN", b""),
        (
            "CHILDREN",
            b"<Container:Directory><rdf:Seq>{ITEMS}</rdf:Seq></Container:Directory>",
        ),
        ("CHILDREN", b"<filmic:Note>{TEXT}</filmic:Note>{CHILDREN}"),
        ("ITEMS", b"{ITEM}"),
        ("ITEMS", b"{ITEM}{ITEM}"),
        (
            "ITEM",
            b"<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"{MIME}\" Item:Semantic=\"{SEM}\" Item:Length=\"{INT}\"/></rdf:li>",
        ),
        ("MIME", b"image/jpeg"),
        ("MIME", b"image/jxl"),
        ("SEM", b"Primary"),
        ("SEM", b"GainMap"),
        ("VAL", b"0.0"),
        ("VAL", b"1.5"),
        ("VAL", b"-2.0"),
        ("VAL", b"NaN"),
        ("INT", b"0"),
        ("INT", b"128"),
        ("INT", b"999999999"),
        ("INT", b"-1"),
        ("JSON", b"&#x7b;&quot;name&quot;:&quot;Test&quot;&#x7d;"),
        ("JSON", b"&#x7b;&#125;"),
        ("TEXT", b"plain &amp; &lt;tag&gt; &#65;"),
    ];
    NautilusContext::with_rules(XMP_GRAMMAR_TREE_DEPTH, rules)
}
