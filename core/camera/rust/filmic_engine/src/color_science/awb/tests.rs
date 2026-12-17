use super::*;

#[test]
fn test_gray_world_awb_no_face() {
    let raw_buffer: Vec<u8> = vec![200, 100, 100, 200, 100, 100, 200, 100, 100, 200, 100, 100];
    let gains = calculate_awb_gains(&raw_buffer, 2, AwbMethod::GrayWorld, None, 1.0);
    assert!(gains.r < gains.g);
    assert!(gains.r < gains.b);
    assert!((gains.g - gains.b).abs() < f32::EPSILON);
}

#[test]
fn test_gray_world_awb_with_face() {
    let raw_buffer: Vec<u8> = vec![
        200, 100, 100, // (0,0)
        100, 200, 100, // (1,0)
        200, 100, 100, // (0,1)
        200, 100, 100, // (1,1)
    ];

    let face_bounds = Some(BoundingBox {
        x_min: 1,
        y_min: 0,
        x_max: 1,
        y_max: 0,
    });

    let gains_no_weight =
        calculate_awb_gains(&raw_buffer, 2, AwbMethod::GrayWorld, face_bounds, 1.0);
    let gains_weighted =
        calculate_awb_gains(&raw_buffer, 2, AwbMethod::GrayWorld, face_bounds, 10.0);

    assert!(gains_weighted.g < gains_no_weight.g);
}

#[test]
fn test_white_patch_awb() {
    let raw_buffer: Vec<u8> = vec![100, 100, 200, 100, 200, 100, 200, 100, 100, 100, 100, 100];
    let gains = calculate_awb_gains(&raw_buffer, 2, AwbMethod::WhitePatch, None, 1.0);
    assert!((gains.r - 1.0).abs() < f32::EPSILON);
    assert!((gains.g - 1.0).abs() < f32::EPSILON);
    assert!((gains.b - 1.0).abs() < f32::EPSILON);
}
