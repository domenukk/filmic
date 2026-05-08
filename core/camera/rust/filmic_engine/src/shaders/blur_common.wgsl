const k0: f32 = 0.06136;
const k1: f32 = 0.24477;
const k2: f32 = 0.38774;
const k3: f32 = 0.24477;
const k4: f32 = 0.06136;

fn apply_blur(coords: vec2<i32>, direction: vec2<i32>) -> vec4<f32> {
    var color = vec4<f32>(0.0);
    
    color = color + read_pixel(coords + direction * -2) * k0;
    color = color + read_pixel(coords + direction * -1) * k1;
    color = color + read_pixel(coords + direction * 0) * k2;
    color = color + read_pixel(coords + direction * 1) * k3;
    color = color + read_pixel(coords + direction * 2) * k4;
    
    return color;
}
