use ash::{Device, vk};

pub(super) struct FrameData {
    pub(super) descriptor_set: vk::DescriptorSet,
    pub(super) ycbcr_descriptor_set: vk::DescriptorSet,
    pub(super) ahb_view: vk::ImageView,
    pub(super) ahb_image: vk::Image,
    pub(super) ahb_memory: vk::DeviceMemory,
    pub(super) film_sim_buffer: crate::vulkan::memory::GpuBuffer,
}

/// Holds descriptor sets that have been successfully committed from a
/// [`DescriptorSetGuard`]. The sets are safe to use for GPU work and can be
/// stored in long-lived frame data.
pub(super) struct CommittedDescriptorSets {
    pub(super) descriptor_set: vk::DescriptorSet,
    pub(super) ycbcr_descriptor_set: vk::DescriptorSet,
}

/// RAII guard that owns freshly-allocated descriptor sets.
///
/// Descriptor set handles are accessible through [`Self::descriptor_set`] and
/// [`Self::ycbcr_descriptor_set`] for recording commands, but the sets are
/// only transferred to long-lived storage via [`Self::commit`]. If the guard
/// is dropped without committing (e.g. because of an early `?` return), the
/// sets are freed back to the pool automatically.
///
/// Note: `vk::DescriptorSet` is `Copy` so the borrow checker cannot prevent
/// handle copies escaping. The guard makes ownership semantics *explicit*
/// rather than relying on ad-hoc local variables.
pub(super) struct DescriptorSetGuard<'a> {
    pool: vk::DescriptorPool,
    device: &'a Device,
    descriptor_set: vk::DescriptorSet,
    ycbcr_descriptor_set: vk::DescriptorSet,
    committed: bool,
}

impl<'a> DescriptorSetGuard<'a> {
    pub(super) fn new(device: &'a Device, pool: vk::DescriptorPool) -> Self {
        Self {
            pool,
            device,
            descriptor_set: vk::DescriptorSet::null(),
            ycbcr_descriptor_set: vk::DescriptorSet::null(),
            committed: false,
        }
    }

    pub(super) fn set_descriptor_set(&mut self, set: vk::DescriptorSet) {
        self.descriptor_set = set;
    }

    pub(super) fn set_ycbcr_descriptor_set(&mut self, set: vk::DescriptorSet) {
        self.ycbcr_descriptor_set = set;
    }

    pub(super) fn descriptor_set(&self) -> vk::DescriptorSet {
        self.descriptor_set
    }

    pub(super) fn ycbcr_descriptor_set(&self) -> vk::DescriptorSet {
        self.ycbcr_descriptor_set
    }

    /// Consume the guard and return the committed descriptor sets.
    /// After this call the guard will **not** free the sets on drop.
    pub(super) fn commit(mut self) -> CommittedDescriptorSets {
        self.committed = true;
        CommittedDescriptorSets {
            descriptor_set: self.descriptor_set,
            ycbcr_descriptor_set: self.ycbcr_descriptor_set,
        }
    }
}

impl<'a> Drop for DescriptorSetGuard<'a> {
    fn drop(&mut self) {
        if !self.committed {
            let mut sets_to_free = Vec::new();
            if self.descriptor_set != vk::DescriptorSet::null() {
                sets_to_free.push(self.descriptor_set);
            }
            if self.ycbcr_descriptor_set != vk::DescriptorSet::null() {
                sets_to_free.push(self.ycbcr_descriptor_set);
            }
            if !sets_to_free.is_empty() {
                // SAFETY: Descriptor sets were allocated from this pool and are no longer in use.
                unsafe {
                    if let Err(e) = self.device.free_descriptor_sets(self.pool, &sets_to_free) {
                        let msg = format!(
                            "Vulkan: free_descriptor_sets failed in DescriptorSetGuard drop: {:?}",
                            e
                        );
                        if let Ok(c_msg) = std::ffi::CString::new(msg) {
                            ndk_sys::__android_log_print(
                                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _, // ERROR
                                c"RustFilmic".as_ptr(),
                                c_msg.as_ptr(),
                            );
                        }
                    }
                }
            }
        }
    }
}

/// RAII guard that owns AHB-imported Vulkan resources (image, memory, view)
/// during the fallible section of [`super::PreviewPipeline::render`].
///
/// If the guard is dropped without calling [`Self::commit`], the resources are
/// destroyed in the correct reverse order: view → image → memory.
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

impl<'a> Drop for AhbResourceGuard<'a> {
    fn drop(&mut self) {
        if !self.committed {
            // SAFETY: All handles were created by this device and are being cleaned up in reverse order.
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
