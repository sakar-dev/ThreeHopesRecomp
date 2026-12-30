use ash::vk;
use super::{Renderer, ImageKey, DrawScratch, descriptors::Descriptor, images::IDENTITY};
use crate::display::display_settings::{Settings,FSR_READY};
use std::sync::atomic::Ordering;

#[derive(Default)]
pub(super) struct Upscaler {
    pub(super) depth:Option<ImageKey>,
    outline:Option<ImageKey>,
    pub(super) stages: Vec<vk::Pipeline>,
    images: Vec<ImageKey>,
    pub(super) pending: Option<(ImageKey,ImageKey,(u32,u32))>,
}

impl Renderer {
    pub(super) fn prepare_fsr(&mut self) {
        let props=unsafe { self.instance.get_physical_device_format_properties(self.physical,vk::Format::R8G8B8A8_UNORM) };
        if !props.optimal_tiling_features.contains(vk::FormatFeatureFlags::STORAGE_IMAGE | vk::FormatFeatureFlags::BLIT_SRC | vk::FormatFeatureFlags::SAMPLED_IMAGE) {return}
        let (_,layout)=self.fsr_layout();
        for bytes in [include_bytes!("../../../../../../fsr/easu.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/rcas.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/edge.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/edge_high.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/fxaa.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/indirect.comp.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/bounce.spv").as_slice(),
                      include_bytes!("../../../../../../fsr/outline.comp.spv").as_slice()] {
            let layout=if matches!(self.upscaler.stages.len(),5|6) {self.indirect_layout().1}else{layout};
            let Ok(words)=ash::util::read_spv(&mut std::io::Cursor::new(bytes)) else {return};
            let Ok(module)=(unsafe{self.device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words),None)}) else{return};
            let info=vk::ComputePipelineCreateInfo::default().layout(layout).stage(
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(c"main"));
            let pipeline=unsafe{self.device.create_compute_pipelines(self.pipeline_cache,&[info],None)};
            unsafe{self.device.destroy_shader_module(module,None)};
            match pipeline {
                Ok(v)=>self.upscaler.stages.push(v[0]),
                Err((partial,e))=>{
                    for p in partial {unsafe{self.device.destroy_pipeline(p,None)}}
                    eprintln!("Three Hopes: AMD FSR pipeline unavailable: {e:?}");
                    return;
                }
            }
        }
        FSR_READY.store(true,Ordering::Release);
    }
    pub(super) fn smooth_outline(&mut self,src:ImageKey)->Option<ImageKey>{
        let pipeline=*self.upscaler.stages.get(7)?;
        let props=unsafe{self.instance.get_physical_device_format_properties(self.physical,src.format)};
        if !props.optimal_tiling_features.contains(vk::FormatFeatureFlags::STORAGE_IMAGE){return None}
        let out=ImageKey{cpu:super::textures::TWIN | (1<<56) | 3,..src};
        self.end_rendering();
        if self.upscaler.outline!=Some(out) {
            if let Some(old)=self.upscaler.outline.take(){self.destroy_image(old);}
            self.create_image(out,1,1).ok()?;
            self.upscaler.outline=Some(out);
        }
        let (set,layout)=self.fsr_layout();
        let input=self.view(src,src.format,IDENTITY);
        let output=self.view(out,out.format,IDENTITY);
        let sampler=self.sampler(&super::tic::Sampler{address:[2;3],..Default::default()});
        self.barrier();
        unsafe{self.device.cmd_bind_pipeline(self.cmd,vk::PipelineBindPoint::COMPUTE,pipeline);}
        self.bind_descriptors(vk::PipelineBindPoint::COMPUTE,set,layout,
            &[Descriptor::Image(0,input),Descriptor::Sampler(1,sampler),Descriptor::StorageImage(2,output)],&mut DrawScratch::default()).ok()?;
        unsafe{self.device.cmd_dispatch(self.cmd,src.width.div_ceil(8),src.height.div_ceil(8),1);}
        self.barrier();
        Some(out)
    }
    fn indirect_layout(&mut self)->(vk::DescriptorSetLayout,vk::PipelineLayout) {
        self.layout(&[(0,vk::DescriptorType::SAMPLED_IMAGE),(1,vk::DescriptorType::SAMPLER),
            (2,vk::DescriptorType::STORAGE_IMAGE),(3,vk::DescriptorType::SAMPLED_IMAGE)],vk::ShaderStageFlags::COMPUTE)
    }
    fn fsr_layout(&mut self)->(vk::DescriptorSetLayout,vk::PipelineLayout) {
        self.layout(&[(0,vk::DescriptorType::SAMPLED_IMAGE),(1,vk::DescriptorType::SAMPLER),
            (2,vk::DescriptorType::STORAGE_IMAGE)],vk::ShaderStageFlags::COMPUTE)
    }
    // Replace the game's point-copy / textured-quad enlargement before HUD
    // composition. The source is a subrectangle of a larger sRGB render target.
    pub(super) fn fsr_scene(&mut self,src:ImageKey,dst:ImageKey,rect:(u32,u32),s:Settings)->Option<()>{
        use vk::Format as F;
        if self.upscaler.stages.len()<7 || (s.dynamic!=3 && s.aa==0 && s.indirect==0) || src.format!=F::R8G8B8A8_SRGB
            || src.format!=dst.format || !self.images.contains_key(&src) {return None}
        let (width,height)=s.extent();
        let (iw,ih)=rect;
        self.end_rendering();
        if self.upscaler.images.first().is_some_and(|k|(k.width,k.height)!=(width,height)) {
            for k in std::mem::take(&mut self.upscaler.images){self.destroy_image(k);}
        }
        if self.upscaler.images.get(2).is_some_and(|k|(k.width,k.height)!=rect) {
            let old=self.upscaler.images[2];
            let new=ImageKey{width:iw,height:ih,..old};
            self.create_image(new,1,1).ok()?;
            self.upscaler.images[2]=new;
            self.destroy_image(old);
        }
        while self.upscaler.images.len()<3 {
            let i=self.upscaler.images.len();
            let (w,h,format)=match i {
                2=>(iw,ih,src.format),
                _=>(width,height,F::R8G8B8A8_UNORM),
            };
            let k=ImageKey{cpu:super::textures::TWIN | (1<<56) | i as u64,format,width:w,height:h};
            self.create_image(k,1,1).ok()?;
            self.upscaler.images.push(k);
            if i==2 {eprintln!("Three Hopes: pre-HUD FSR={} AA={} {iw}x{ih} -> {width}x{height}",s.dynamic==3,s.aa);}
        }
        let cropped=self.upscaler.images[2];
        self.barrier();
        let sub=vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let crop=vk::ImageCopy::default().src_subresource(sub).dst_subresource(sub)
            .extent(vk::Extent3D{width:iw,height:ih,depth:1});
        unsafe {self.device.cmd_copy_image(self.cmd,self.images[&src].image,vk::ImageLayout::GENERAL,
            self.images[&cropped].image,vk::ImageLayout::GENERAL,&[crop]);}
        self.barrier();
        let (set,layout)=self.fsr_layout();
        let sampler=self.sampler(&super::tic::Sampler{address:[2;3],min_linear:true,mag_linear:true,..Default::default()});
        // Use a UNORM view to preserve perceptual RGB in both compute stages.
        let mut input=self.view(cropped,F::R8G8B8A8_UNORM,IDENTITY);
        let mut scratch=DrawScratch::default();
        let mut output_key=cropped;
        if s.indirect!=0 && s.dynamic==1 && self.scene.graded==Some(dst.cpu) && (iw,ih)==(width,height)
            && let Some(z)=self.upscaler.depth.take().filter(|k|self.images.contains_key(k) && (k.width,k.height)==rect) {
            let (set,layout)=self.indirect_layout();
            let k=self.upscaler.images[1];
            let output=self.view(k,k.format,IDENTITY);
            let depth=self.view(z,z.format,IDENTITY);
            let point=self.sampler(&super::tic::Sampler{address:[2;3],..Default::default()});
            if crate::display::FRAMES.load(Ordering::Relaxed)%120==0 && crate::env_var!("KIRIKAE_STATS").is_some(){
                eprintln!("Video: indirect {} {width}x{height}",s.indirect);
            }
            unsafe{self.device.cmd_bind_pipeline(self.cmd,vk::PipelineBindPoint::COMPUTE,self.upscaler.stages[4+s.indirect]);}
            self.bind_descriptors(vk::PipelineBindPoint::COMPUTE,set,layout,
                &[Descriptor::Image(0,input),Descriptor::Sampler(1,point),Descriptor::StorageImage(2,output),Descriptor::Image(3,depth)],&mut scratch).ok()?;
            unsafe{self.device.cmd_dispatch(self.cmd,width.div_ceil(8),height.div_ceil(8),1);}
            self.barrier();
            input=output;
            output_key=k;
        }
        let stages=(0..if s.dynamic==3 {2}else{0}).chain((s.aa!=0).then_some(1+s.aa));
        for i in stages {
            let k=self.upscaler.images[usize::from(i==1)];
            output_key=k;
            let output=self.view(k,k.format,IDENTITY);
            unsafe{self.device.cmd_bind_pipeline(self.cmd,vk::PipelineBindPoint::COMPUTE,self.upscaler.stages[i]);}
            self.bind_descriptors(vk::PipelineBindPoint::COMPUTE,set,layout,
                &[Descriptor::Image(0,input),Descriptor::Sampler(1,sampler),Descriptor::StorageImage(2,output)],&mut scratch).ok()?;
            unsafe{self.device.cmd_dispatch(self.cmd,width.div_ceil(8),height.div_ceil(8),1);}
            self.barrier();
            input=output;
        }
        if output_key==cropped{return None}
        let output=output_key;
        // Preserve RCAS pixels in a full-size sRGB color attachment. The guest
        // copy is resolved separately for feedback and CPU reads.
        if (width,height)!=(dst.width,dst.height) &&
            !self.scene_targets(std::iter::once(dst),(dst.width,dst.height),(width,height),(width,height)) {
            return None
        }
        let target=self.scene.attachment(dst);
        let copy=vk::ImageCopy::default().src_subresource(sub).dst_subresource(sub)
            .extent(vk::Extent3D{width,height,depth:1});
        unsafe {self.device.cmd_copy_image(self.cmd,self.images[&output].image,vk::ImageLayout::GENERAL,
            self.images[&target].image,vk::ImageLayout::GENERAL,&[copy]);}
        self.barrier();
        self.touch(dst);
        if self.hdr.scene.is_some_and(|(cpu,_,_)|cpu==dst.cpu) {
            let light_size=if self.scene.graded==Some(dst.cpu) {(1920,1080)}else{rect};
            self.hdr.reference=Some((output,self.images[&output].stamp,light_size,(width,height)));
        }
        Some(())
    }
}
