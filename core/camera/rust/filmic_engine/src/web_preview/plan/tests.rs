use naga::{
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

use super::*;
use crate::{gpu_compute_kernels::PushConstants, recipe::FilmRecipe};

const WEBGPU_PUSH_CONSTANT_BINDING: &str = "@group(1) @binding(0) var<uniform>";
const TONEMAP_MODES: [i32; 3] = [0, 1, 2];
const BLIT_UNIFORM_BYTES: usize = 16;
const PUSH_CONSTANT_UNIFORM_BYTES: usize = 128;
const VGA_WIDTH: u32 = 640;
const VGA_HEIGHT: u32 = 480;
const HD_WIDTH: u32 = 1280;
const HD_HEIGHT: u32 = 720;
const PORTRAIT_HEIGHT: u32 = 1920;
const PORTRAIT_WIDTH: u32 = 1080;
const SMALL_EDGE: u32 = 100;
const SPLIT_RATIO: f32 = 0.4;
const CROP_ZOOM: f32 = 2.0;
const GRAIN: f32 = 0.3;
const PEAKING: f32 = 0.5;

fn validate_webgpu(source: &str, label: &str) -> naga::Module {
    let module =
        wgsl::parse_str(source).unwrap_or_else(|err| panic!("{label} WebGPU parse failed: {err}"));
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|err| panic!("{label} WebGPU validation failed: {err:?}"));
    module
}

fn has_entry_point(module: &naga::Module, name: &str) -> bool {
    module.entry_points.iter().any(|entry| entry.name == name)
}

#[test]
fn blit_shader_is_valid_webgpu_with_both_entry_points() {
    let module = validate_webgpu(VIEWFINDER_BLIT_WGSL, "viewfinder_blit");
    assert!(has_entry_point(&module, BLIT_VERTEX_ENTRY));
    assert!(has_entry_point(&module, BLIT_FRAGMENT_ENTRY));
}

#[test]
fn live_grade_shader_lowers_and_validates_for_every_specialization() {
    for lut_enabled in [false, true] {
        for tonemap_mode in TONEMAP_MODES {
            let key = GradePipelineKey {
                lut_enabled,
                tonemap_mode,
            };
            let source = expand_live_grade_shader(key).expect("expansion must succeed");
            assert!(
                source.contains(WEBGPU_PUSH_CONSTANT_BINDING),
                "push constants must lower to a uniform for {key:?}"
            );
            assert!(source.contains("texture_storage_2d<rgba16float, write>"));
            let module = validate_webgpu(&source, "film_grade_image");
            assert!(has_entry_point(&module, COMPUTE_ENTRY));
        }
    }
}

#[test]
fn blur_shader_lowers_and_validates() {
    let source = expand_blur_shader().expect("expansion must succeed");
    assert!(source.contains(WEBGPU_PUSH_CONSTANT_BINDING));
    let module = validate_webgpu(&source, "blur");
    assert!(has_entry_point(&module, COMPUTE_ENTRY));
}

#[test]
fn uniform_layouts_match_their_wgsl_blocks() {
    assert_eq!(size_of::<ViewfinderBlitParams>(), BLIT_UNIFORM_BYTES);
    assert_eq!(size_of::<PushConstants>(), PUSH_CONSTANT_UNIFORM_BYTES);
}

#[test]
fn blit_params_encode_mirror_split_and_crop() {
    assert_eq!(
        ViewfinderBlitParams::new(false, None, UNSCALED_CROP),
        ViewfinderBlitParams::IDENTITY
    );
    let selfie = ViewfinderBlitParams::new(true, Some(SPLIT_RATIO), CROP_ZOOM);
    assert_eq!(selfie.mirror_x, 1);
    assert_eq!(selfie.split_enabled, 1);
    assert!((selfie.split_ratio - SPLIT_RATIO).abs() < f32::EPSILON);
    assert!((selfie.crop_scale - CROP_ZOOM).abs() < f32::EPSILON);

    let clamped = ViewfinderBlitParams::new(false, Some(CROP_ZOOM), f32::NAN);
    assert!((clamped.split_ratio - 1.0).abs() < f32::EPSILON);
    assert!((clamped.crop_scale - UNSCALED_CROP).abs() < f32::EPSILON);
    let zoom_out = ViewfinderBlitParams::new(false, None, SPLIT_RATIO);
    assert!((zoom_out.crop_scale - UNSCALED_CROP).abs() < f32::EPSILON);
}

#[test]
fn readback_dims_preserve_aspect_and_cap_the_longest_edge() {
    assert_eq!(readback_dims(VGA_WIDTH, VGA_HEIGHT), (256, 192));
    assert_eq!(readback_dims(HD_WIDTH, HD_HEIGHT), (256, 144));
    assert_eq!(readback_dims(PORTRAIT_WIDTH, PORTRAIT_HEIGHT), (144, 256));
    assert_eq!(
        readback_dims(SMALL_EDGE, SMALL_EDGE),
        (SMALL_EDGE, SMALL_EDGE)
    );
    assert_eq!(readback_dims(0, 0), (1, 1));
    assert_eq!(present_dims(HD_WIDTH, HD_HEIGHT), (960, 540));
    assert_eq!(present_dims(VGA_WIDTH, VGA_HEIGHT), (VGA_WIDTH, VGA_HEIGHT));
    assert_eq!(present_dims(PORTRAIT_WIDTH, PORTRAIT_HEIGHT), (540, 960));
}

#[test]
fn copy_rows_are_padded_to_the_wgpu_alignment() {
    assert_eq!(padded_bytes_per_row(256), 1024);
    assert_eq!(padded_bytes_per_row(144), 768);
    assert_eq!(padded_bytes_per_row(1), COPY_BYTES_PER_ROW_ALIGNMENT);
    assert_eq!(readback_frame_bytes(144, 256), 768 * 256);
}

#[test]
fn unpad_drops_alpha_and_row_padding() {
    let width = 2;
    let height = 2;
    let pitch = padded_bytes_per_row(width);
    let mut padded = vec![0_u8; usize::try_from(pitch * height).expect("fits")];
    let pitch_bytes = usize::try_from(pitch).expect("fits");
    let texels: [[u8; 4]; 4] = [[1, 2, 3, 9], [4, 5, 6, 9], [7, 8, 10, 9], [11, 12, 13, 9]];
    for (index, texel) in texels.iter().enumerate() {
        let row = index / 2;
        let col = index % 2;
        let offset = row * pitch_bytes + col * 4;
        padded[offset..offset + 4].copy_from_slice(texel);
    }
    let rgb = unpad_rgba_rows_to_rgb(&padded, width, height, pitch).expect("valid region");
    assert_eq!(rgb, vec![1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13]);
    assert!(unpad_rgba_rows_to_rgb(&padded[..4], width, height, pitch).is_err());
    let rgba = unpad_rgba_rows(&padded, width, height, pitch).expect("valid rgba region");
    assert_eq!(
        rgba,
        vec![1, 2, 3, 9, 4, 5, 6, 9, 7, 8, 10, 9, 11, 12, 13, 9]
    );
    assert!(unpad_rgba_rows(&padded[..4], width, height, pitch).is_err());
}

#[test]
fn readback_cadence_and_dispatch_counts() {
    assert!(is_readback_due(0));
    assert!(!is_readback_due(1));
    assert!(is_readback_due(READBACK_INTERVAL_FRAMES));
    assert_eq!(workgroup_count(VGA_WIDTH, GRADE_WORKGROUP_WIDTH), 40);
    assert_eq!(workgroup_count(VGA_HEIGHT + 1, GRADE_WORKGROUP_HEIGHT), 61);
    assert_eq!(workgroup_count(HD_HEIGHT, BLUR_WORKGROUP_SIZE), 45);
}

#[test]
fn live_recipe_variants_follow_the_viewfinder_rules() {
    let recipe = FilmRecipe {
        overlays: crate::recipe::MonitoringOverlays {
            false_color_enabled: true,
            zebra_stripes_enabled: true,
            waveform_enabled: true,
        },
        peaking_sensitivity: PEAKING,
        grain_amount: GRAIN,
        ..FilmRecipe::default()
    };
    let live = recipe.for_live_preview();
    assert!(live.grain_amount.abs() < f32::EPSILON);
    let plain = recipe.without_preview_overlays();
    assert!(!plain.overlays.any_enabled());
    assert!(plain.peaking_sensitivity.abs() < f32::EPSILON);
    assert!((plain.grain_amount - GRAIN).abs() < f32::EPSILON);

    let no_false_color = FilmRecipe {
        grain_amount: GRAIN,
        ..FilmRecipe::default()
    };
    assert!((no_false_color.for_live_preview().grain_amount - GRAIN).abs() < f32::EPSILON);
    assert_eq!(
        GradePipelineKey::for_recipe(&recipe, true),
        GradePipelineKey {
            lut_enabled: true,
            tonemap_mode: recipe.tonemap_mode.code()
        }
    );
}

fn fill_budget(budget: &FrameBudget) -> Vec<FrameSlot> {
    let slots: Vec<FrameSlot> = (0..MAX_FRAMES_IN_FLIGHT)
        .map(|_| budget.try_reserve().expect("budget has room below the cap"))
        .collect();
    assert!(!budget.has_room());
    assert!(
        budget.try_reserve().is_none(),
        "a full budget must drop the frame"
    );
    slots
}

#[test]
fn frame_budget_drops_frames_at_the_cap_and_releases_on_drop() {
    let budget = FrameBudget::default();
    assert!(budget.has_room());
    let mut slots = fill_budget(&budget);
    drop(slots.pop());
    assert!(budget.has_room());
    let refilled = budget.try_reserve().expect("a released slot is reusable");
    assert!(!budget.has_room());
    drop(refilled);
    drop(slots);
    assert!(budget.has_room());
    assert_eq!(fill_budget(&budget).len(), MAX_FRAMES_IN_FLIGHT as usize);
}

#[test]
fn frame_slots_release_from_deferred_completion_callbacks() {
    let budget = FrameBudget::default();
    let completions: Vec<Box<dyn FnOnce() + Send>> = fill_budget(&budget)
        .into_iter()
        .map(|slot| Box::new(move || drop(slot)) as Box<dyn FnOnce() + Send>)
        .collect();
    assert!(
        !budget.has_room(),
        "slots held by pending callbacks stay reserved"
    );
    let worker = std::thread::spawn(move || completions.into_iter().for_each(|done| done()));
    worker.join().expect("completion thread must not panic");
    assert!(budget.has_room());
}

#[test]
fn frame_budget_clones_share_one_counter() {
    let budget = FrameBudget::default();
    let clone = budget.clone();
    let slots = fill_budget(&budget);
    assert!(!clone.has_room());
    drop(slots);
    assert!(clone.has_room());
}

#[test]
fn software_adapter_architecture_matches_swiftshader_case_insensitively() {
    assert!(is_software_adapter_architecture(SWIFTSHADER_ARCH));
    assert!(is_software_adapter_architecture(" SwiftShader "));
    assert!(!is_software_adapter_architecture("gen-12lp"));
    assert!(!is_software_adapter_architecture(""));
    assert_eq!(CANVAS_2D_CONTEXT_ID, "2d");
}

#[test]
fn plan_readback_separates_scope_cadence_from_offscreen_present() {
    assert_eq!(plan_readback(0, false), Some(ReadbackKind::ScopesOnly));
    assert_eq!(plan_readback(1, false), None);
    assert_eq!(
        plan_readback(READBACK_INTERVAL_FRAMES, false),
        Some(ReadbackKind::ScopesOnly)
    );
    assert_eq!(plan_readback(0, true), Some(ReadbackKind::ScopesAndPresent));
    assert_eq!(plan_readback(1, true), Some(ReadbackKind::PresentOnly));
    assert!(ReadbackKind::ScopesOnly.includes_scopes());
    assert!(!ReadbackKind::ScopesOnly.includes_present());
    assert!(!ReadbackKind::PresentOnly.includes_scopes());
    assert!(ReadbackKind::PresentOnly.includes_present());
    assert!(ReadbackKind::ScopesAndPresent.includes_scopes());
    assert!(ReadbackKind::ScopesAndPresent.includes_present());

    let scope_ext = ReadbackExtent::new(256, 144);
    let present_ext = ReadbackExtent::new(960, 540);
    let scope_bytes = readback_frame_bytes(256, 144);
    let present_bytes = readback_frame_bytes(960, 540);
    assert_eq!(
        readback_buffer_bytes(scope_ext, present_ext),
        scope_bytes * 2 + present_bytes
    );
    assert_eq!(
        ReadbackKind::ScopesOnly.mapped_byte_range(scope_ext, present_ext),
        0..(scope_bytes * 2)
    );
    assert_eq!(
        ReadbackKind::PresentOnly.mapped_byte_range(scope_ext, present_ext),
        (scope_bytes * 2)..(scope_bytes * 2 + present_bytes)
    );
    assert_eq!(
        ReadbackKind::ScopesAndPresent.mapped_byte_range(scope_ext, present_ext),
        0..(scope_bytes * 2 + present_bytes)
    );
}

#[test]
fn compute_scaled_dimensions_preserves_aspect_and_even_alignment() {
    assert_eq!(compute_scaled_dimensions(1920, 1080, 960), (960, 540));
    assert_eq!(compute_scaled_dimensions(1080, 1920, 960), (540, 960));
    assert_eq!(compute_scaled_dimensions(640, 480, 960), (640, 480));
    assert_eq!(compute_scaled_dimensions(0, 0, 256), (256, 256));
    assert_eq!(
        compute_scaled_dimensions(3, 1, 256),
        (2, MIN_WEB_SCALED_DIMENSION)
    );
}

#[test]
fn pack_rgba8_to_rgb8_extracts_expected_channels() {
    let rgba: [u8; 16] = [
        10, 20, 30, 255, // (0,0) -> R = 10
        11, 21, 31, 255, // (1,0) -> G = 21
        12, 22, 32, 255, // (0,1) -> G = 22
        13, 23, 33, 255, // (1,1) -> B = 33
    ];
    let rgb = pack_rgba8_to_rgb8(&rgba, 2, 2).expect("valid 2x2 rgba");
    assert_eq!(rgb, vec![10, 20, 30, 11, 21, 31, 12, 22, 32, 13, 23, 33]);
    assert!(pack_rgba8_to_rgb8(&rgba[..8], 2, 2).is_err());
}

#[test]
fn blur_dims_halves_dimensions_and_clamps_small_edges() {
    assert_eq!(blur_dims(HD_WIDTH, HD_HEIGHT), (640, 360));
    assert_eq!(blur_dims(PORTRAIT_WIDTH, PORTRAIT_HEIGHT), (540, 960));
    assert_eq!(blur_dims(1, 1), (1, 1));
    assert_eq!(blur_dims(0, 0), (1, 1));
}

#[test]
fn recipe_needs_blur_and_overlay_predicates_gate_lazy_passes() {
    let neutral = FilmRecipe::default();
    assert!(!recipe_needs_blur(&neutral));
    assert!(!recipe_has_preview_overlays(&neutral));

    assert!(recipe_needs_blur(&FilmRecipe {
        halation_amount: 0.25,
        ..FilmRecipe::default()
    }));
    assert!(recipe_needs_blur(&FilmRecipe {
        flare_anamorphic_streak: 0.2,
        ..FilmRecipe::default()
    }));
    assert!(recipe_needs_blur(&FilmRecipe {
        local_tonemap_strength: 0.15,
        ..FilmRecipe::default()
    }));
    assert!(recipe_needs_blur(&FilmRecipe {
        diffusion_amount: 0.2,
        ..FilmRecipe::default()
    }));
    assert!(recipe_needs_blur(&FilmRecipe {
        dehaze_amount: -0.2,
        ..FilmRecipe::default()
    }));

    assert!(recipe_has_preview_overlays(&FilmRecipe {
        peaking_sensitivity: PEAKING,
        ..FilmRecipe::default()
    }));
    assert!(recipe_has_preview_overlays(&FilmRecipe {
        overlays: crate::recipe::MonitoringOverlays {
            zebra_stripes_enabled: true,
            ..Default::default()
        },
        ..FilmRecipe::default()
    }));
    assert!(recipe_has_preview_overlays(&FilmRecipe {
        overlays: crate::recipe::MonitoringOverlays {
            false_color_enabled: true,
            ..Default::default()
        },
        ..FilmRecipe::default()
    }));
}
