    // The SPIR-V fetch path returns float components bitcast to guest
    // registers. Preserve the bit patterns of 32-bit integer buffer lanes.
    fn hopes_buffer(&mut self, gpu: &Gpu, mem: &GuestMemory, h: &TextureHeader)
        -> Result<(vk::ImageView, vk::Sampler), String> {
        let cpu = gpu.translate(h.address).ok_or("unmapped texel buffer")?;
        let f = formats::texture(h.components, h.data_type, false).ok_or("texel buffer format")?;
        use vk::Format as F;
        let format = match f.vk {
            F::R32_UINT | F::R32_SINT => F::R32_SFLOAT,
            F::R32G32_UINT | F::R32G32_SINT => F::R32G32_SFLOAT,
            F::R32G32B32A32_UINT | F::R32G32B32A32_SINT => F::R32G32B32A32_SFLOAT,
            other if f.block_w == 1 && f.block_h == 1 && f.block_bytes != 12 => other,
            _ => return Err("unsupported texel buffer format".into()),
        };
        let width = h.width.min(4096);
        let height = h.width.div_ceil(4096);
        let size = u64::from(h.width) * u64::from(f.block_bytes);
        if size > super::descriptors::MAX_STORAGE || height > 16384 {
            return Err("texel buffer exceeds upload limit".into());
        }
        // Derived image keys never alias a normal guest render target.
        let key = ImageKey { cpu: cpu | CROP | TWIN, format, width, height };
        let frame = crate::display::FRAMES.load(std::sync::atomic::Ordering::Relaxed);
        let previous = self.images.get(&key).and_then(|i| i.texels);
        // Lighting is computed into storage and fetched as texels in the
        // same batch. Host memory still contains a previous frame here.
        let offset = self.pending_in_ring(cpu, size, u64::from(f.block_bytes).max(4));
        if crate::gpu::trace() {
            eprintln!("gpu: texel buffer {:#x} count {} {:?} ring {:?}", h.address, h.width, f.vk, offset);
        }
        if let Some(offset) = offset {
            let source = TexelSource::Compute {
                serial: self.serial, dispatch: self.stats.dispatches, offset, size,
            };
            if previous != Some(source) {
                if !self.images.contains_key(&key) {
                    self.create_image(key, 1, 1).map_err(|e| format!("texel buffer: {e:?}"))?;
                }
                self.begin();
                self.end_rendering();
                self.barrier();
                let image = self.images[&key].image;
                let regions = hopes_texel_regions(offset, h.width, f.block_bytes);
                unsafe { self.device.cmd_copy_buffer_to_image(self.cmd, self.ring.buffer, image,
                    vk::ImageLayout::GENERAL, &regions) };
                self.barrier();
                self.clock += 1;
                let img = self.images.get_mut(&key).unwrap();
                img.stamp = self.clock;
                img.texels = Some(source);
            }
        } else if !matches!(previous, Some(TexelSource::Host { frame: t, size: n, .. }) if t == frame && n == size) {
            self.resolve_submitted(cpu, size);
            let mut data = gpu.read(mem, h.address, size).ok_or("unreadable texel buffer")?;
            let hash = hash64(&data);
            if !matches!(previous, Some(TexelSource::Host { hash: old, size: n, .. }) if old == hash && n == size) {
                if !self.images.contains_key(&key) {
                    self.create_image(key, 1, 1).map_err(|e| format!("texel buffer: {e:?}"))?;
                }
                data.resize((width * height * f.block_bytes) as usize, 0);
                self.upload(key, &[(width, height, data)]);
            }
            self.images.get_mut(&key).unwrap().texels = Some(TexelSource::Host { frame, size, hash });
        }
        let view = self.view_of(key, format, swizzle(h), vk::ImageViewType::TYPE_2D);
        Ok((view, self.sampler(&tic::Sampler::default())))
    }
