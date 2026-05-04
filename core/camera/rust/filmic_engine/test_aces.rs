fn main() {
    let mut x_param: f32 = 250.0 / 255.0;
    let luma_norm: f32 = x_param;
    let highlight_rolloff: f32 = 1.0;
    x_param *= 1.0 - highlight_rolloff * luma_norm.powf(3.0);
    
    let aces_a = 2.51;
    let aces_b = 0.03;
    let aces_c = 2.43;
    let aces_d = 0.59;
    let aces_e = 0.14;
    let aces = ((x_param * (aces_a * x_param + aces_b))
        / (x_param * (aces_c * x_param + aces_d) + aces_e))
        .clamp(0.0, 1.0);
    println!("250 -> x_param={}, aces={}", x_param, aces);

    let mut x_param2: f32 = 240.0 / 255.0;
    let luma_norm2: f32 = x_param2;
    x_param2 *= 1.0 - highlight_rolloff * luma_norm2.powf(3.0);
    let aces2 = ((x_param2 * (aces_a * x_param2 + aces_b))
        / (x_param2 * (aces_c * x_param2 + aces_d) + aces_e))
        .clamp(0.0, 1.0);
    println!("240 -> x_param={}, aces={}", x_param2, aces2);
}
