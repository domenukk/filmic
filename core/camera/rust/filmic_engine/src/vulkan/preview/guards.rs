use ash::{Device, vk};

/// Per-frame-in-flight Vulkan resources recycled once the slot's fence signals.
///
/// Imported `AHardwareBuffer` images, views, and device memories are owned by
/// [`super::ahb_cache::AhbImportCache`] and frame-slot-pinned rather than destroyed every frame.
/// Persistent per-slot `film_grade` and `ycbcr` descriptor sets live on [`super::PreviewPipeline`]
/// and are updated in place via `vkUpdateDescriptorSets` after fence wait.
pub(super) struct FrameData {
    pub(super) film_sim_buffer: crate::vulkan::memory::GpuBuffer,
}

/// RAII guard owning AHB-imported Vulkan handles during creation before inserting into
/// [`super::ahb_cache::AhbImportCache`], destroying in reverse order (`view -> image -> memory`)
/// on early error return.
pub(super) struct AhbResourceGuard<'a> {
    device: &'a Device,
    ahb_image: vk::Image,
    ahb_memory: vk::DeviceMemory,
    ahb_view: vk::ImageView,
    committed: bool,
}

impl<'a> AhbResourceGuard<'a> {
    pub(super) fn new(
        device: &'a Device,
        ahb_image: vk::Image,
        ahb_memory: vk::DeviceMemory,
    ) -> Self {
        Self {
            device,
            ahb_image,
            ahb_memory,
            ahb_view: vk::ImageView::null(),
            committed: false,
        }
    }

    pub(super) fn set_ahb_view(&mut self, view: vk::ImageView) {
        self.ahb_view = view;
    }

    pub(super) fn commit(mut self) -> (vk::Image, vk::DeviceMemory, vk::ImageView) {
        self.committed = true;
        (self.ahb_image, self.ahb_memory, self.ahb_view)
    }
}

impl Drop for AhbResourceGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            // SAFETY: All handles were created by this device and are cleaned up in reverse order.
            unsafe {
                if self.ahb_view != vk::ImageView::null() {
                    self.device.destroy_image_view(self.ahb_view, None);
                }
                self.device.destroy_image(self.ahb_image, None);
                self.device.free_memory(self.ahb_memory, None);
            }
        }
    }
}
