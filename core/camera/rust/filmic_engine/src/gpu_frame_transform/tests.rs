use super::{
    DispatchGrid, FrameTransformOp, OP_BGRA_TO_RGB, OP_CROP_SCALE_BGRA, OP_CROP_SCALE_RGB,
    OP_P010_TO_SRGB8, OP_RGB_TO_NV12, OP_RGB_TO_P010, OP_SYNTHETIC_SCENE_RGB, OP_TEST_PATTERN_RGB,
    OP_UNPACK_ARGB_TO_RGB, OP_UNPACK_RGBA_TO_RGB, OP_VIDEO_GRADE_RGB, OP_YUV420_TO_RGB,
    RgbWordLayout, SensorQuarterTurn,
};

#[test]
fn sensor_quarter_turn_normalizes_angles_and_dimensions() {
    assert_eq!(
        SensorQuarterTurn::from_sensor_degrees(0),
        SensorQuarterTurn::Deg0
    );
    assert_eq!(
        SensorQuarterTurn::from_sensor_degrees(90),
        SensorQuarterTurn::Deg90
    );
    assert_eq!(
        SensorQuarterTurn::from_sensor_degrees(-90),
        SensorQuarterTurn::Deg270
    );
    assert_eq!(
        SensorQuarterTurn::from_sensor_degrees(540),
        SensorQuarterTurn::Deg180
    );
    assert!(!SensorQuarterTurn::Deg0.is_transposed());
    assert!(SensorQuarterTurn::Deg90.is_transposed());
    assert!(!SensorQuarterTurn::Deg180.is_transposed());
    assert!(SensorQuarterTurn::Deg270.is_transposed());
    assert_eq!(
        SensorQuarterTurn::Deg90.upright_dims(1920, 1080),
        (1080, 1920)
    );
    assert_eq!(
        SensorQuarterTurn::Deg180.upright_dims(1920, 1080),
        (1920, 1080)
    );
    assert_eq!(SensorQuarterTurn::Deg90.pack_flags(true), 5);
    assert_eq!(SensorQuarterTurn::Deg270.pack_flags(false), 3);
}

#[test]
fn frame_transform_op_codes_match_shader_constants() {
    assert_eq!(FrameTransformOp::Yuv420ToRgb.code(), OP_YUV420_TO_RGB);
    assert_eq!(FrameTransformOp::BgraToRgb.code(), OP_BGRA_TO_RGB);
    assert_eq!(FrameTransformOp::CropScaleBgra.code(), OP_CROP_SCALE_BGRA);
    assert_eq!(FrameTransformOp::CropScaleRgb.code(), OP_CROP_SCALE_RGB);
    assert_eq!(FrameTransformOp::VideoGradeRgb.code(), OP_VIDEO_GRADE_RGB);
    assert_eq!(
        FrameTransformOp::SyntheticSceneRgb.code(),
        OP_SYNTHETIC_SCENE_RGB
    );
    assert_eq!(FrameTransformOp::TestPatternRgb.code(), OP_TEST_PATTERN_RGB);
    assert_eq!(
        FrameTransformOp::UnpackArgbToRgb.code(),
        OP_UNPACK_ARGB_TO_RGB
    );
    assert_eq!(
        FrameTransformOp::UnpackRgbaToRgb.code(),
        OP_UNPACK_RGBA_TO_RGB
    );
    assert_eq!(FrameTransformOp::RgbToNv12.code(), OP_RGB_TO_NV12);
    assert_eq!(FrameTransformOp::RgbToP010.code(), OP_RGB_TO_P010);
    assert_eq!(FrameTransformOp::P010ToSrgb8.code(), OP_P010_TO_SRGB8);
}

#[test]
fn dispatch_grid_and_rgb_word_layout_cover_bounds() {
    let grid = DispatchGrid::for_items(0);
    assert!(grid.width_invocations >= 1);
    assert_eq!(grid.height_invocations, 1);

    let layout = RgbWordLayout::for_dimensions(8, 4).expect("8x4 RGB layout must succeed");
    assert_eq!(layout.total_rgb_bytes, 96);
    assert_eq!(layout.total_groups, 8);
    assert_eq!(layout.dst_words, 24);
}
