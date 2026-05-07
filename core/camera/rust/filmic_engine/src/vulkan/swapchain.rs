use ash::vk;

#[derive(Debug)]
pub struct SwapchainSupport {
    pub capabilities: vk::SurfaceCapabilitiesKHR,
    pub formats: Vec<vk::SurfaceFormatKHR>,
    pub present_modes: Vec<vk::PresentModeKHR>,
}

pub fn query_swapchain_support(
    surface_loader: &ash::extensions::khr::Surface,
    surface: vk::SurfaceKHR,
    device: vk::PhysicalDevice,
) -> Result<SwapchainSupport, String> {
    let capabilities = unsafe {
        surface_loader
            .get_physical_device_surface_capabilities(device, surface)
            .map_err(|e| format!("Failed to query surface capabilities: {:?}", e))?
    };

    let formats = unsafe {
        surface_loader
            .get_physical_device_surface_formats(device, surface)
            .map_err(|e| format!("Failed to query surface formats: {:?}", e))?
    };

    let present_modes = unsafe {
        surface_loader
            .get_physical_device_surface_present_modes(device, surface)
            .map_err(|e| format!("Failed to query surface present modes: {:?}", e))?
    };

    Ok(SwapchainSupport {
        capabilities,
        formats,
        present_modes,
    })
}
