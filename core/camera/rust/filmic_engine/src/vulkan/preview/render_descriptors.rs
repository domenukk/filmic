//! Per-frame persistent UBO writes, blur view preparation, and in-place `vkUpdateDescriptorSets`
//! binding updates for [`super::PreviewPipeline`].

use ash::vk;

use super::{
    PreviewPipeline,
    ahb_cache::CachedAhbHandles,
    blur::{PreviewBlurResources, desc_img, half_res_blur_dims, write_img_desc},
    render::PinnedFrameSubmit,
};
use crate::{presets::SHADER_BUFFER_LUT_DIM, vulkan::pipeline::FilmSimUniforms};

const BLUR_INPUT_BINDING: u32 = 0;
const BLUR_OUTPUT_BINDING: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotUboCacheKey {
    pub(super) recipe_gen: u64,
    pub(super) lut_gen: u64,
    pub(super) render_width: u32,
    pub(super) render_height: u32,
    pub(super) lut_ptr: usize,
    pub(super) thermal_throttled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotYcbcrDescKey {
    ahb_view: vk::ImageView,
    sampler: vk::Sampler,
    out_view: vk::ImageView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotBlurHDescKey {
    src_view: vk::ImageView,
    dst_temp_view: vk::ImageView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotFilmGradeDescKey {
    in_view: vk::ImageView,
    blur_view: vk::ImageView,
    out_view: vk::ImageView,
    lut_view: vk::ImageView,
    ubo_buffer: vk::Buffer,
    adv_color_buffer: vk::Buffer,
}

impl PreviewPipeline {
    unsafe fn write_ycbcr_descriptors(
        &mut self,
        ahb_view: vk::ImageView,
        external_format: u64,
    ) -> Result<(), String> {
        let slot = self.current_frame;
        let ycbcr_set = self.ycbcr_descriptor_sets[slot];
        if ycbcr_set == vk::DescriptorSet::null() {
            return Err("Persistent YCbCr descriptor set is uninitialized".to_string());
        }
        let sampler = if external_format != 0 {
            self.ycbcr_sampler
        } else {
            self.common.lut_sampler
        };
        let out_view = self.ycbcr_rgba_images[slot].view;
        let key = SlotYcbcrDescKey {
            ahb_view,
            sampler,
            out_view,
        };
        if self.cached_slot_ycbcr_descs[slot] == Some(key) {
            return Ok(());
        }
        let out_already_bound =
            self.cached_slot_ycbcr_descs[slot].is_some_and(|prev| prev.out_view == out_view);
        // SAFETY: Fence for `slot` has signaled; persistent YCbCr set and views are valid.
        unsafe {
            let ycbcr_input_info =
                [desc_img(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, ahb_view).sampler(sampler)];
            if out_already_bound {
                self.common.device.update_descriptor_sets(
                    &[write_img_desc(
                        ycbcr_set,
                        0,
                        vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                        &ycbcr_input_info,
                    )],
                    &[],
                );
            } else {
                let ycbcr_output_info = [desc_img(vk::ImageLayout::GENERAL, out_view)];
                self.common.device.update_descriptor_sets(
                    &[
                        write_img_desc(
                            ycbcr_set,
                            0,
                            vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                            &ycbcr_input_info,
                        ),
                        write_img_desc(
                            ycbcr_set,
                            1,
                            vk::DescriptorType::STORAGE_IMAGE,
                            &ycbcr_output_info,
                        ),
                    ],
                    &[],
                );
            }
            self.cached_slot_ycbcr_descs[slot] = Some(key);
            Ok(())
        }
    }

    pub(super) fn update_current_film_sim_uniform_buffer(
        &mut self,
        recipe: &crate::recipe::FilmRecipe,
        (recipe_gen, lut_gen): (u64, u64),
        (render_width, render_height): (u32, u32),
        thermal_throttled: bool,
    ) -> Result<vk::Buffer, String> {
        let slot = self.current_frame;
        if self.film_sim_buffers[slot].is_none() {
            self.film_sim_buffers[slot] = Some(
                self.common
                    .allocate_film_sim_uniform_buffer(&self.instance, self.pdevice)?,
            );
            self.cached_slot_ubo_keys[slot] = None;
            self.cached_slot_fg_descs[slot] = None;
        }
        let film_sim_buffer = self.film_sim_buffers[slot]
            .as_ref()
            .ok_or_else(|| "Missing persistently mapped film_sim_buffer for slot".to_string())?;
        let lut_ptr = self
            .active_lut_source
            .as_ref()
            .map_or(0, |lut| std::sync::Arc::as_ptr(&lut.floats) as usize);
        let ubo_key = SlotUboCacheKey {
            recipe_gen,
            lut_gen,
            render_width,
            render_height,
            lut_ptr,
            thermal_throttled,
        };
        if self.cached_slot_ubo_keys[slot] == Some(ubo_key) {
            return Ok(film_sim_buffer.buffer);
        }
        let mut ubo = FilmSimUniforms::for_live_preview_surface(
            recipe,
            (render_width, render_height),
            recipe.film_stock,
        );
        if let Some(active_lut) = &self.active_lut_source
            && let Ok(dim) = u32::try_from(SHADER_BUFFER_LUT_DIM)
        {
            ubo = ubo.with_lut_config(
                dim,
                active_lut.color_space,
                cube_lut::LutInterpolationMode::Tetrahedral,
            );
        }
        self.common
            .update_film_sim_uniform_buffer(film_sim_buffer, &ubo)?;
        self.cached_slot_ubo_keys[slot] = Some(ubo_key);
        Ok(film_sim_buffer.buffer)
    }

    pub(super) fn update_current_adv_color_buffer(
        &mut self,
        recipe: &crate::recipe::FilmRecipe,
        recipe_gen: u64,
        thermal_throttled: bool,
    ) -> Result<vk::Buffer, String> {
        let slot = self.current_frame;
        let cache_tag = (recipe_gen << 1) | u64::from(thermal_throttled);
        if self.cached_slot_adv_color_gens[slot] == Some(cache_tag)
            && let Some(ref existing) = self.adv_color_buffers[slot]
        {
            return Ok(existing.buffer);
        }
        let needs_repack = self
            .cached_packed_adv_color
            .as_ref()
            .is_none_or(|(tag, _)| *tag != cache_tag);
        if needs_repack {
            let packed = crate::web_preview::plan::pack_live_preview_adv_color_words(
                recipe,
                !thermal_throttled,
            );
            self.cached_packed_adv_color = Some((cache_tag, packed));
        }
        let words = self
            .cached_packed_adv_color
            .as_ref()
            .map_or(&[][..], |(_, w)| w.as_slice());
        let needed_bytes = size_of_val(words) as u64;
        let needs_alloc = self.adv_color_buffers[slot]
            .as_ref()
            .is_none_or(|buf| buf.size < needed_bytes);
        if needs_alloc {
            let new_buf = super::init::allocate_adv_color_storage_buffer(
                &self.instance,
                self.pdevice,
                &self.common.device,
                words,
            )?;
            let vk_handle = new_buf.buffer;
            if let Some(old_buf) = self.adv_color_buffers[slot].replace(new_buf) {
                old_buf.destroy(&self.common.device);
            }
            self.cached_slot_fg_descs[slot] = None;
            self.cached_slot_adv_color_gens[slot] = Some(cache_tag);
            return Ok(vk_handle);
        }
        let buf = self.adv_color_buffers[slot]
            .as_ref()
            .ok_or_else(|| "Missing persistently mapped adv_color_buffer for slot".to_string())?;
        buf.write_data(&self.common.device, words)
            .map_err(|e| format!("Failed writing adv_color_buffer: {e}"))?;
        self.cached_slot_adv_color_gens[slot] = Some(cache_tag);
        Ok(buf.buffer)
    }

    unsafe fn ensure_preview_blur_view(
        &mut self,
        direct_input_view: vk::ImageView,
        render_width: u32,
        render_height: u32,
        use_half_res_blit: bool,
    ) -> Result<vk::ImageView, String> {
        let (target_w, target_h) = if use_half_res_blit {
            half_res_blur_dims(render_width, render_height)
        } else {
            (render_width, render_height)
        };
        let needs_recreate = match self.blur_resources.as_ref() {
            Some(res) => {
                res.width != target_w
                    || res.height != target_h
                    || res.uses_half_res_blit != use_half_res_blit
            }
            None => true,
        };
        if needs_recreate {
            // SAFETY: Wait for device idle before destroying previous instance-owned blur images.
            unsafe {
                if let Some(old_blur) = self.blur_resources.take() {
                    if let Err(e) = self.common.device.device_wait_idle() {
                        Self::android_log_warn(&format!("Vulkan: blur recreate wait_idle: {e:?}"));
                    }
                    old_blur.destroy(&self.common.device, self.common.descriptor_pool);
                }
                let vk_preview_compile_guard =
                    crate::workload_priority::VulkanPreviewCompileGuard::enter();
                let compile_guard = self
                    .pipeline_compile_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                self.blur_resources = Some(PreviewBlurResources::create(
                    &self.instance,
                    self.pdevice,
                    &self.common,
                    target_w,
                    target_h,
                    use_half_res_blit,
                )?);
                drop(compile_guard);
                drop(vk_preview_compile_guard);
                self.cached_slot_fg_descs.fill(None);
                self.cached_slot_blur_h_descs.fill(None);
            }
        }
        let slot = self.current_frame;
        let res = self
            .blur_resources
            .as_ref()
            .ok_or_else(|| "Preview blur resources missing after init".to_string())?;
        if !use_half_res_blit {
            let dst_temp_view = res.frames[slot].temp.view;
            let blur_key = SlotBlurHDescKey {
                src_view: direct_input_view,
                dst_temp_view,
            };
            if self.cached_slot_blur_h_descs[slot] != Some(blur_key) {
                let src_info = [desc_img(
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    direct_input_view,
                )];
                let dst_temp_info = [desc_img(vk::ImageLayout::GENERAL, dst_temp_view)];
                // SAFETY: Fence for `slot` has signaled before rewriting its private H-blur set.
                unsafe {
                    self.common.device.update_descriptor_sets(
                        &[
                            write_img_desc(
                                res.h_sets[slot],
                                BLUR_INPUT_BINDING,
                                vk::DescriptorType::SAMPLED_IMAGE,
                                &src_info,
                            ),
                            write_img_desc(
                                res.h_sets[slot],
                                BLUR_OUTPUT_BINDING,
                                vk::DescriptorType::STORAGE_IMAGE,
                                &dst_temp_info,
                            ),
                        ],
                        &[],
                    );
                }
                self.cached_slot_blur_h_descs[slot] = Some(blur_key);
            }
        }
        Ok(res.frames[slot].blurred.view)
    }

    pub(super) unsafe fn write_frame_descriptors(
        &mut self,
        submit: &PinnedFrameSubmit<'_>,
        lut_view: vk::ImageView,
    ) -> Result<(), String> {
        use crate::vulkan::shader_bindings::film_grade_image_preview as fg;
        let slot = self.current_frame;
        let dst = self.film_grade_descriptor_sets[slot];
        if dst == vk::DescriptorSet::null() {
            return Err("Persistent film_grade descriptor set is uninitialized".to_string());
        }
        // SAFETY: Fence for `slot` has signaled; persistent sets, views, and UBO handle are valid.
        unsafe {
            if submit.use_resample_pass {
                self.write_ycbcr_descriptors(submit.ahb.view, submit.external_format)?;
            }

            let in_view = if submit.use_resample_pass {
                self.ycbcr_rgba_images[slot].view
            } else {
                submit.ahb.view
            };
            let blur_view = submit.blurred_override_view.unwrap_or(in_view);
            let out_view = self.intermediate_images[slot].view;
            let fg_key = SlotFilmGradeDescKey {
                in_view,
                blur_view,
                out_view,
                lut_view,
                ubo_buffer: submit.film_sim_vk_buffer,
                adv_color_buffer: submit.adv_color_vk_buffer,
            };
            if self.cached_slot_fg_descs[slot] == Some(fg_key) {
                return Ok(());
            }
            let input_info = [desc_img(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, in_view)];
            let blur_info = [desc_img(
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                blur_view,
            )];
            let out_info = [desc_img(vk::ImageLayout::GENERAL, out_view)];
            let lut_info = [desc_img(
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                lut_view,
            )];
            let samp_info = [vk::DescriptorImageInfo::default().sampler(self.common.lut_sampler)];
            let ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(submit.film_sim_vk_buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)];
            let adv_color_info = [vk::DescriptorBufferInfo::default()
                .buffer(submit.adv_color_vk_buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)];

            let writes = [
                write_img_desc(
                    dst,
                    fg::INPUT_TEX,
                    vk::DescriptorType::SAMPLED_IMAGE,
                    &input_info,
                ),
                write_img_desc(
                    dst,
                    fg::OUTPUT_TEX,
                    vk::DescriptorType::STORAGE_IMAGE,
                    &out_info,
                ),
                write_img_desc(
                    dst,
                    fg::LUT_TEX,
                    vk::DescriptorType::SAMPLED_IMAGE,
                    &lut_info,
                ),
                write_img_desc(dst, fg::LUT_SAMP, vk::DescriptorType::SAMPLER, &samp_info),
                write_img_desc(
                    dst,
                    fg::BLURRED_TEX,
                    vk::DescriptorType::SAMPLED_IMAGE,
                    &blur_info,
                ),
                write_img_desc(dst, fg::INPUT_SAMP, vk::DescriptorType::SAMPLER, &samp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(dst)
                    .dst_binding(fg::FILM_SIM)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&ubo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(dst)
                    .dst_binding(fg::ADV_COLOR_WORDS)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&adv_color_info),
            ];
            self.common.device.update_descriptor_sets(&writes, &[]);
            self.cached_slot_fg_descs[slot] = Some(fg_key);
            Ok(())
        }
    }

    pub(super) unsafe fn prepare_blur_for_current_frame(
        &mut self,
        recipe: &crate::recipe::FilmRecipe,
        use_resample_pass: bool,
        ahb: CachedAhbHandles,
        (render_width, render_height): (u32, u32),
        thermal_throttled: bool,
    ) -> Result<(bool, Option<vk::ImageView>), String> {
        let needs_blur = crate::web_preview::plan::recipe_needs_blur(recipe);
        let blur_active = !thermal_throttled && needs_blur;
        let direct_blur_view = if use_resample_pass {
            self.ycbcr_rgba_images[self.current_frame].view
        } else {
            ahb.view
        };
        let use_half_res_blit = use_resample_pass || ahb.supports_blit_src;
        // SAFETY: Caller waited on `self.current_frame`'s fence before updating blur descriptors.
        let blurred_override_view = unsafe {
            blur_active
                .then(|| {
                    self.ensure_preview_blur_view(
                        direct_blur_view,
                        render_width,
                        render_height,
                        use_half_res_blit,
                    )
                })
                .transpose()?
        };
        Ok((blur_active, blurred_override_view))
    }
}
