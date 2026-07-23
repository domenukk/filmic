use ash::vk;

#[derive(Debug)]
pub struct SwapchainSupport {
    pub capabilities: vk::SurfaceCapabilitiesKHR,
    pub formats: Vec<vk::SurfaceFormatKHR>,
    pub present_modes: Vec<vk::PresentModeKHR>,
}

/// Queries swapchain support details for a given physical device and surface.
///
/// # Errors
///
/// Returns an error string if querying surface capabilities, formats, or present modes fails.
pub fn query_swapchain_support(
    surface_loader: &ash::extensions::khr::Surface,
    surface: vk::SurfaceKHR,
    device: vk::PhysicalDevice,
) -> Result<SwapchainSupport, String> {
    // SAFETY: Surface loader, device, and surface handles are valid.
    let capabilities = unsafe {
        surface_loader
            .get_physical_device_surface_capabilities(device, surface)
            .map_err(|e| format!("Failed to query surface capabilities: {e:?}"))?
    };

    // SAFETY: Surface loader, device, and surface handles are valid.
    let formats = unsafe {
        surface_loader
            .get_physical_device_surface_formats(device, surface)
            .map_err(|e| format!("Failed to query surface formats: {e:?}"))?
    };

    if formats.is_empty() {
        return Err("No surface formats available".to_string());
    }

    // SAFETY: Surface loader, device, and surface handles are valid.
    let present_modes = unsafe {
        surface_loader
            .get_physical_device_surface_present_modes(device, surface)
            .map_err(|e| format!("Failed to query surface present modes: {e:?}"))?
    };

    Ok(SwapchainSupport {
        capabilities,
        formats,
        present_modes,
    })
}
