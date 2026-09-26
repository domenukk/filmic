fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    uniffi::uniffi_bindgen_main();
}
