use filmic_engine::{
    FilmRecipe, FilmStockId,
    api::{LiveViewfinderFrameRequest, develop_rgb_image, render_live_viewfinder_frame},
    gpu_compute_pipeline::FilmicComputePipeline,
    scopes::SyntheticScenePreset,
};

#[test]
fn test_grid_distortion() {
    let w = 800u32;
    let h = 600u32;
    // Create a black image with white grid lines every 50 pixels
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            if x % 50 == 0 || y % 50 == 0 || x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                let idx = ((y * w + x) * 3) as usize;
                rgb[idx] = 255;
                rgb[idx + 1] = 255;
                rgb[idx + 2] = 255;
            }
        }
    }

    let (dev, _) = filmic_engine::pipeline::grading::shared_compute_device()
        .expect("shared GPU compute device");
    let pipeline = FilmicComputePipeline::new(dev).unwrap();

    let recipe_none = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        ..Default::default()
    };
    let out_none = pipeline
        .process_rgb(&rgb, w, h, &recipe_none, None)
        .unwrap();

    let mut recipe_dist = recipe_none.clone();
    recipe_dist.lens_distortion_amount = 0.35;
    let out_dist = pipeline
        .process_rgb(&rgb, w, h, &recipe_dist, None)
        .unwrap();

    // Verify that distortion actually modified the image
    assert_ne!(out_none, out_dist);

    // Verify center pixel remains intact (distortion is 0 at center)
    let center_idx = (((h / 2) * w + (w / 2)) * 3) as usize;
    assert_eq!(
        &out_none[center_idx..center_idx + 3],
        &out_dist[center_idx..center_idx + 3]
    );

    // Test develop_rgb_image with distortion
    let dev_res = develop_rgb_image(
        rgb.clone(),
        w,
        h,
        recipe_dist.clone(),
        Some(FilmStockId::Golden200),
        100,
    )
    .expect("develop_rgb_image with distortion");
    assert_ne!(dev_res.preview_bmp_bytes.len(), 0);

    // Test live viewfinder rendering with distortion
    let vf_frame = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::NeonNightStreet,
        width: 640,
        height: 360,
        recipe: recipe_dist,
        stock_id: Some(FilmStockId::Golden200),
        iso: 200,
        shutter_speed_s: 0.02,
        focus_distance_m: 1.5,
        time_sec: 1.0,
        use_bayer_raw_pipeline: false,
    })
    .expect("render live viewfinder with distortion");
    assert_eq!(vf_frame.width, 640);
    assert_eq!(vf_frame.height, 360);
}
