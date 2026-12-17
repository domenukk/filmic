//! Deterministic `LibAFL` + Nautilus corpus regression suite across all 5 parser targets.

use filmic_fuzz::{FuzzTarget, run_target_campaign};

const REGRESSION_SEED: u64 = 0x5EED_F11C_0065_u64;
const GRAMMAR_ITERS: usize = 128;
const BINARY_ITERS: usize = 96;

fn assert_campaign_ok(target: FuzzTarget, seed: u64, iterations: usize) {
    let result = run_target_campaign(target, seed, iterations);
    assert!(
        result.is_ok(),
        "LibAFL campaign `{target}` failed: {result:?}"
    );
    if let Ok(stats) = result {
        assert!(
            stats.executions >= u64::try_from(iterations).unwrap_or(1),
            "LibAFL campaign `{target}` executed only {} rounds",
            stats.executions
        );
    }
}

#[test]
fn libafl_nautilus_cube_lut_grammar_campaign_is_panic_free() {
    assert_campaign_ok(FuzzTarget::CubeLut, REGRESSION_SEED, GRAMMAR_ITERS);
}

#[test]
fn libafl_nautilus_xmp_packet_grammar_campaign_is_panic_free() {
    assert_campaign_ok(FuzzTarget::XmpPacket, REGRESSION_SEED + 1, GRAMMAR_ITERS);
}

#[test]
fn libafl_havoc_dng_and_opcodes_campaign_is_panic_free() {
    assert_campaign_ok(FuzzTarget::DngAndOpcodes, REGRESSION_SEED + 2, BINARY_ITERS);
}

#[test]
fn libafl_havoc_img_meta_containers_campaign_is_panic_free() {
    assert_campaign_ok(FuzzTarget::ImgMeta, REGRESSION_SEED + 3, BINARY_ITERS);
}

#[test]
fn libafl_havoc_codecs_and_gainmaps_campaign_is_panic_free() {
    assert_campaign_ok(
        FuzzTarget::CodecsAndGainMaps,
        REGRESSION_SEED + 4,
        BINARY_ITERS,
    );
}
