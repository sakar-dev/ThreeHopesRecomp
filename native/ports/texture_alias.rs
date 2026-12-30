impl Renderer {
    // Preserve each live full-size G-buffer slice. Missing slices still
    // come from the guest array, including its cleared/unused channels.
    fn fixed_layers(&mut self,k:ImageKey,stride:u64,layers:u32)->Result<ImageKey,String>{
        let size=crate::display::display_settings::Settings::current().extent();
        if self.scene.layer_pool.first().is_some_and(|p|(p.width,p.height)!=size){
            for old in std::mem::take(&mut self.scene.layer_pool){self.destroy_image(old);}
        }
        let large=ImageKey{cpu:k.cpu|TWIN,width:size.0,height:size.1,..k};
        if !self.images.contains_key(&large){
            self.create_image(large,1,layers).map_err(|e|format!("lighting array: {e:?}"))?;
            self.scene.layer_pool.push(large);
        }
        self.end_rendering();
        self.barrier();
        for l in 0..layers {
            let full=self.find_image((k.cpu & !GATHER)+stride*u64::from(l),1920,1080,k.format)
                .and_then(|a|self.scene.full_output(a,self.images[&a].stamp,size));
            let src=full.unwrap_or(k);
            let sub=vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
            let ends=|(x,y):(u32,u32)|[vk::Offset3D::default(),vk::Offset3D{x:x as i32,y:y as i32,z:1}];
            let r=vk::ImageBlit::default().src_subresource(sub.base_array_layer(if full.is_some(){0}else{l}))
                .dst_subresource(sub.base_array_layer(l)).src_offsets(ends((src.width,src.height))).dst_offsets(ends(size));
            unsafe {self.device.cmd_blit_image(self.cmd,self.images[&src].image,vk::ImageLayout::GENERAL,
                self.images[&large].image,vk::ImageLayout::GENERAL,&[r],vk::Filter::NEAREST);}
        }
        self.barrier();
        Ok(large)
    }
}

// Deferred lighting samples adjacent render targets as arrays. Layer 3
// of the RGBA array contains the projected shadow mask. The packed
// lighting array also gets a separate write at layer 1.
fn hopes_lighting_array(width:u32,height:u32,layers:u32,levels:u32,format:vk::Format)->bool {
    (width,height,levels)==(1920,1080,1) && matches!((layers,format),
        (5,vk::Format::R8G8B8A8_UNORM)|(3,vk::Format::B10G11R11_UFLOAT_PACK32))
}

#[test]
fn lighting_array_excludes_material_and_depth_textures(){
    use vk::Format as F;
    assert!(hopes_lighting_array(1920,1080,5,1,F::R8G8B8A8_UNORM));
    assert!(hopes_lighting_array(1920,1080,3,1,F::B10G11R11_UFLOAT_PACK32));
    assert!(!hopes_lighting_array(1920,1080,3,1,F::R8G8B8A8_UNORM));
    assert!(!hopes_lighting_array(1920,1080,1,1,F::R8G8B8A8_UNORM));
    assert!(!hopes_lighting_array(1920,1080,5,2,F::R8G8B8A8_UNORM));
    assert!(!hopes_lighting_array(512,512,4,1,F::D32_SFLOAT));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TexelSource {
    Host { frame: u64, size: u64, hash: u64 },
    Compute { serial: u64, dispatch: u64, offset: u64, size: u64 },
}

fn hopes_texel_regions(offset: u64, count: u32, bytes: u32) -> Vec<vk::BufferImageCopy> {
    let width = count.min(4096);
    let region = |row, w, rows| vk::BufferImageCopy::default()
        .buffer_offset(offset + u64::from(row) * u64::from(width) * u64::from(bytes))
        .image_subresource(vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
        .image_offset(vk::Offset3D { x: 0, y: row as i32, z: 0 })
        .image_extent(vk::Extent3D { width: w, height: rows, depth: 1 });
    let rows = count / width;
    let mut regions = vec![region(0, width, rows)];
    if count % width != 0 {
        regions.push(region(rows, count % width, 1));
    }
    regions
}

#[test]
fn texel_copy_ends_at_the_last_valid_byte() {
    for (count, bytes) in [(64, 4), (4096, 16), (4097, 8), (416320, 4), (524288, 4)] {
        let mut end = 128;
        for r in hopes_texel_regions(128, count, bytes) {
            assert_eq!(r.buffer_offset, end);
            assert_eq!(r.image_offset.y as u64 * 4096 * bytes as u64, end - 128);
            end += u64::from(r.image_extent.width * r.image_extent.height * bytes);
        }
        assert_eq!(end, 128 + u64::from(count * bytes));
    }
}

// Character model and UI atlases can occupy the same memory in successive
// scenes. Recheck a compressed UI image on its first bind after an absence.
fn atlas_returned(previous:Option<u64>,frame:u64)->bool {
    previous.is_none_or(|last|frame.saturating_sub(last)>1)
}

#[test]
fn atlas_checks_are_per_return() {
    assert!(atlas_returned(None,7));
    assert!(!atlas_returned(Some(7),7));
    assert!(!atlas_returned(Some(7),8));
    assert!(atlas_returned(Some(7),9));
}

// A reused guest address is not sufficient to identify a sampled texture.
// Never upload BC blocks into an old color target or crop an unrelated BC
// allocation: its row pitch and the number of bytes per block can differ.
fn hopes_texture_alias(existing: Option<ImageKey>, width: u32, height: u32, f: &TexFormat)
    -> Option<ImageKey> {
    existing.filter(|k| {
        let bc = (vk::Format::BC1_RGB_UNORM_BLOCK.as_raw()..=vk::Format::BC7_SRGB_BLOCK.as_raw())
            .contains(&k.format.as_raw());
        if bc || f.block_w > 1 || f.block_h > 1 {
            (k.width, k.height) == (width, height) && same_class(k.format, f.vk)
        } else if aspect_of(k.format) == vk::ImageAspectFlags::COLOR
            && aspect_of(f.vk) == vk::ImageAspectFlags::COLOR {
            // The game also recycles R8 allocations for RGBA reflection
            // arrays. Gathering RGBA into R8 discards three of four lanes.
            same_class(k.format, f.vk)
        } else {
            // Leave depth/color reinterpretation to the depth view path.
            true
        }
    })
}

#[test]
fn compressed_ui_rejects_unrelated_images_at_the_same_address() {
    use vk::Format as F;
    let color = ImageKey { cpu: 1, format: F::R8G8B8A8_SRGB, width: 1918, height: 935 };
    let portrait = ImageKey { cpu: 1, format: F::BC1_RGBA_SRGB_BLOCK, width: 512, height: 512 };
    let bc1 = formats::texture(0x24, 2, true).unwrap();
    let bc3 = formats::texture(0x26, 2, true).unwrap();
    let rgba = formats::texture(8, 2, true).unwrap();
    let mask = ImageKey { format: F::R8_UNORM, width: 1280, height: 720, ..color };
    assert_eq!(hopes_texture_alias(Some(mask), 128, 128, &rgba), None);
    let unorm = ImageKey { format: F::R8G8B8A8_UNORM, ..color };
    assert_eq!(hopes_texture_alias(Some(unorm), 128, 128, &rgba), Some(unorm));
    assert_eq!(hopes_texture_alias(Some(color), 512, 512, &bc1), None);
    assert_eq!(hopes_texture_alias(Some(portrait), 512, 512, &bc3), None);
    assert_eq!(hopes_texture_alias(Some(portrait), 256, 256, &bc1), None);
    assert_eq!(hopes_texture_alias(Some(portrait), 512, 512, &rgba), None);
    assert_eq!(hopes_texture_alias(Some(portrait), 512, 512, &bc1), Some(portrait));
    assert_eq!(hopes_texture_alias(Some(color), 512, 512, &rgba), Some(color));
}
