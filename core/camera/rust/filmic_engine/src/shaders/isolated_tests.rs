#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpu_compute::{CommandStream, KernelId, TypedBuffer};

    use crate::pipeline::grading::shared_compute_device;

    #[test]
    fn test_vulkan_initialization() {
        let (device, backend) = shared_compute_device()
            .expect("Shared GPU compute device must be available on this host");
        assert_ne!(device.name(), "");
        assert_ne!(backend, "");
    }

    fn run_isolated_color_test(
        mode: u32,
        original_pixels: &[f32],
        workgroups_x: u32,
    ) -> Option<Vec<f32>> {
        let (device, _backend) = shared_compute_device()?;
        let template =
            crate::shaders::shader_bindings::embedded::isolated_color_test::Params { mode }
                .template();
        let kernel = device
            .compile_template(KernelId("isolated_color_test"), &template)
            .expect("Failed to compile isolated_color_test on shared ComputeDevice");
        let buf = TypedBuffer::<f32>::storage_with(&device, original_pixels.len(), |dst| {
            dst.copy_from_slice(original_pixels);
        })
        .expect("Failed to allocate storage buffer for isolated_color_test");
        let mut stream = CommandStream::recording(Arc::clone(&device))
            .expect("Failed to record CommandStream for isolated_color_test");
        stream
            .dispatch(kernel.as_ref(), kernel.grid(workgroups_x, 1), &[&buf])
            .expect("Failed to dispatch isolated_color_test");
        stream
            .submit_and_wait()
            .expect("Failed to submit_and_wait isolated_color_test");
        drop(stream);
        Some(
            buf.with_slice(<[f32]>::to_vec)
                .expect("Failed to read isolated_color_test output pixels"),
        )
    }

    #[test]
    fn test_color_space_transforms() {
        let Some(output_pixels) = run_isolated_color_test(0, &[0.2, 0.5, 0.8, 1.0], 4) else {
            return;
        };
        let tolerance = 0.001;
        assert!((output_pixels[0] - 0.0331).abs() < tolerance);
        assert!((output_pixels[1] - 0.2140).abs() < tolerance);
        assert!((output_pixels[2] - 0.6038).abs() < tolerance);
    }

    #[test]
    fn test_halation_blending() {
        // Test a highlight pixel (0.9, 0.9, 0.9) where luma > 0.6
        let Some(output_pixels) = run_isolated_color_test(1, &[0.9, 0.9, 0.9, 1.0], 1) else {
            return;
        };
        // blurred_luma = 0.9 -> bloom = (0.9 - 0.6) * 1.0 * 0.7 = 0.21
        // R = 0.9 + 0.21 = 1.11
        // G = 0.9 + 0.0525 = 0.9525
        // B = 0.9
        let tolerance = 0.001;
        assert!((output_pixels[0] - 1.11).abs() < tolerance);
        assert!((output_pixels[1] - 0.9525).abs() < tolerance);
        assert!((output_pixels[2] - 0.9).abs() < tolerance);
    }

    #[test]
    fn test_hsl_shifts() {
        let Some(output_pixels) = run_isolated_color_test(2, &[0.2, 0.4, 0.6, 1.0], 1) else {
            return;
        };
        // luma = 0.2*0.2126 + 0.4*0.7152 + 0.6*0.0722 = 0.0425 + 0.2861 + 0.0433 = 0.3719
        // R = 0.3719 + (0.2 - 0.3719)*2.0 = 0.3719 - 0.3438 = 0.028
        let tolerance = 0.005;
        assert!((output_pixels[0] - 0.028).abs() < tolerance);
    }
}
