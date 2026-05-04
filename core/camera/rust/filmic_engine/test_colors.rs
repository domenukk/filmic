fn main() {
    let mut r = 150.0;
    let mut g = 50.0;
    let mut b = 20.0;
    
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    let mut r_chrome = r * 0.7 + luma * 0.3;
    let mut g_chrome = g * 0.7 + luma * 0.3;
    let mut b_chrome = b * 0.7 + luma * 0.3;
    let new_r = r_chrome * 1.02 + g_chrome * 0.02 - b_chrome * 0.04;
    let new_g = -r_chrome * 0.02 + g_chrome * 1.04 - b_chrome * 0.02;
    let new_b = -r_chrome * 0.05 - g_chrome * 0.05 + b_chrome * 1.10;
    r_chrome = new_r; g_chrome = new_g; b_chrome = new_b;
    println!("Chrome: {}, {}, {}", r_chrome, g_chrome, b_chrome);
    
    let mut r_velvia = r * 1.08 - g * 0.04 - b * 0.04;
    let mut g_velvia = -r * 0.05 + g * 1.15 - b * 0.05;
    let mut b_velvia = -r * 0.05 - g * 0.05 + b * 1.12;
    println!("Velvia: {}, {}, {}", r_velvia, g_velvia, b_velvia);
}
