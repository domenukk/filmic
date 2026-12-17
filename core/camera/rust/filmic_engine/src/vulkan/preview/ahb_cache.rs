//! Deterministic, bounded LRU cache for Android `AHardwareBuffer` Vulkan imports
//! (`vk::Image`, `vk::ImageView`, `vk::DeviceMemory`), avoiding per-frame external-memory import
//! syscalls across Camera2's fixed ring buffer while protecting in-flight frame slots and holding
//! an `AHardwareBuffer_acquire` reference to prevent pointer ABA reuse.

use std::collections::VecDeque;

use ash::{Device, vk};

/// Maximum number of distinct `AHardwareBuffer` imports retained simultaneously (covers a standard
/// 3–8 buffer Android Camera2 / `ImageReader` ring without unbounded `VkDeviceMemory` growth).
pub(super) const MAX_CACHED_AHB_IMPORTS: usize = 8;

/// Uniquely identifies a live `AHardwareBuffer` allocation and its Vulkan import configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AhbImportKey {
    pub(super) ahb_addr: usize,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) format: u32,
    pub(super) stride: u32,
    pub(super) usage: u64,
    pub(super) allocation_size: u64,
    pub(super) external_format: u64,
}

/// Borrowed handles returned by [`AhbImportCache`] for recording one preview frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct CachedAhbHandles {
    pub(super) image: vk::Image,
    pub(super) view: vk::ImageView,
    pub(super) supports_blit_src: bool,
}

/// Fast-path pointer-keyed cache hit skipping per-frame `vkGetAndroidHardwareBufferPropertiesANDROID`
/// and `AHardwareBuffer_describe` calls across Camera2's fixed ring buffer.
#[derive(Debug, Clone, Copy)]
pub(super) struct CachedAhbFastHit {
    pub(super) handles: CachedAhbHandles,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) external_format: u64,
}

pub(super) struct AhbImportEntry {
    pub(super) key: AhbImportKey,
    pub(super) ahb_ptr: *mut ndk_sys::AHardwareBuffer,
    pub(super) image: vk::Image,
    pub(super) memory: vk::DeviceMemory,
    pub(super) view: vk::ImageView,
    pub(super) supports_blit_src: bool,
    in_flight_mask: u8,
}

// SAFETY: `AHardwareBuffer` is thread-safe reference-counted by Android NDK (`acquire`/`release`),
// and Vulkan handles are externally synchronized by the owning `PreviewPipeline`.
unsafe impl Send for AhbImportEntry {}

// SAFETY: Shared references to `AhbImportEntry` do not mutate the NDK buffer or Vulkan handles.
unsafe impl Sync for AhbImportEntry {}

impl AhbImportEntry {
    /// Destroys Vulkan handles in strict reverse dependency order (`view -> image -> memory`) and
    /// releases the retained `AHardwareBuffer` reference.
    ///
    /// # Safety
    /// No in-flight GPU command buffer may reference `self.view`, `self.image`, or `self.memory`,
    /// and all Vulkan handles must belong to `device`.
    unsafe fn destroy(self, device: &Device) {
        // SAFETY: Caller guarantees GPU idle on this entry and ownership by `device`.
        unsafe {
            if self.view != vk::ImageView::null() {
                device.destroy_image_view(self.view, None);
            }
            if self.image != vk::Image::null() {
                device.destroy_image(self.image, None);
            }
            if self.memory != vk::DeviceMemory::null() {
                device.free_memory(self.memory, None);
            }
            if !self.ahb_ptr.is_null() {
                super::ahb_dl::release(self.ahb_ptr);
            }
        }
    }
}

/// Instance-owned LRU cache of imported `AHardwareBuffer` Vulkan resources (front = LRU, back = MRU).
pub(super) struct AhbImportCache {
    entries: VecDeque<AhbImportEntry>,
}

impl AhbImportCache {
    #[must_use]
    pub(super) fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(MAX_CACHED_AHB_IMPORTS),
        }
    }

    #[inline]
    const fn slot_bit(frame_slot: usize) -> u8 {
        1_u8 << frame_slot
    }

    /// Clears the in-flight pin for `frame_slot` once its fence has signaled.
    pub(super) fn release_frame_slot(&mut self, frame_slot: usize) {
        let mask = !Self::slot_bit(frame_slot);
        for entry in &mut self.entries {
            entry.in_flight_mask &= mask;
        }
    }

    /// Fast-path lookup by `AHardwareBuffer` pointer address when an NDK refcount is retained
    /// (`!entry.ahb_ptr.is_null()`, guaranteeing no pointer ABA reuse) and the pipeline's active
    /// `external_format` matches the cached import.
    pub(super) fn get_by_addr_and_pin(
        &mut self,
        ahb_addr: usize,
        expected_external_format: u64,
        frame_slot: usize,
    ) -> Option<CachedAhbFastHit> {
        let idx = self.entries.iter().position(|entry| {
            !entry.ahb_ptr.is_null()
                && entry.key.ahb_addr == ahb_addr
                && entry.key.external_format == expected_external_format
        })?;
        let mut entry = self.entries.remove(idx)?;
        entry.in_flight_mask |= Self::slot_bit(frame_slot);
        let hit = CachedAhbFastHit {
            handles: CachedAhbHandles {
                image: entry.image,
                view: entry.view,
                supports_blit_src: entry.supports_blit_src,
            },
            width: entry.key.width,
            height: entry.key.height,
            external_format: entry.key.external_format,
        };
        self.entries.push_back(entry);
        Some(hit)
    }

    /// Looks up `key`; on hit, promotes it to MRU, marks it in flight for `frame_slot`, and
    /// returns its Vulkan handles without reallocating or re-importing.
    pub(super) fn get_and_pin(
        &mut self,
        key: &AhbImportKey,
        frame_slot: usize,
    ) -> Option<CachedAhbHandles> {
        let idx = self.entries.iter().position(|entry| entry.key == *key)?;
        let mut entry = self.entries.remove(idx)?;
        entry.in_flight_mask |= Self::slot_bit(frame_slot);
        let handles = CachedAhbHandles {
            image: entry.image,
            view: entry.view,
            supports_blit_src: entry.supports_blit_src,
        };
        self.entries.push_back(entry);
        Some(handles)
    }

    /// Inserts a newly imported `AHardwareBuffer` (acquiring an NDK refcount so the handle remains
    /// live until eviction), deterministically evicting idle least-recently-used entries first so
    /// capacity stays bounded by [`MAX_CACHED_AHB_IMPORTS`].
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid non-null `AHardwareBuffer`, and `(image, memory, view)` must be
    /// freshly created handles owned by `device`.
    pub(super) unsafe fn insert_and_pin(
        &mut self,
        device: &Device,
        key: AhbImportKey,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        (image, memory, view): (vk::Image, vk::DeviceMemory, vk::ImageView),
        supports_blit_src: bool,
        frame_slot: usize,
    ) -> CachedAhbHandles {
        while self.entries.len() >= MAX_CACHED_AHB_IMPORTS {
            let Some(idle_idx) = self
                .entries
                .iter()
                .position(|entry| entry.in_flight_mask == 0)
            else {
                break;
            };
            if let Some(evicted) = self.entries.remove(idle_idx) {
                // SAFETY: `evicted.in_flight_mask == 0` guarantees every frame fence that ever used
                // `evicted` has already signaled and called `release_frame_slot`.
                unsafe { evicted.destroy(device) };
            }
        }
        // SAFETY: Caller guarantees `ahb_ptr` is a valid non-null `AHardwareBuffer`; retaining a
        // reference keeps the buffer alive and prevents address reuse while cached.
        let retained_ahb = if unsafe { super::ahb_dl::acquire(ahb_ptr) } {
            ahb_ptr
        } else {
            std::ptr::null_mut()
        };
        self.entries.push_back(AhbImportEntry {
            key,
            ahb_ptr: retained_ahb,
            image,
            memory,
            view,
            supports_blit_src,
            in_flight_mask: Self::slot_bit(frame_slot),
        });
        CachedAhbHandles {
            image,
            view,
            supports_blit_src,
        }
    }

    /// Destroys every cached `AHardwareBuffer` Vulkan import and releases all retained NDK refs.
    ///
    /// # Safety
    /// Caller must have waited for `device` idle before calling `clear`.
    pub(super) unsafe fn clear(&mut self, device: &Device) {
        while let Some(entry) = self.entries.pop_front() {
            // SAFETY: Caller waited for `device` idle and owns all handles in `self.entries`.
            unsafe { entry.destroy(device) };
        }
    }
}
