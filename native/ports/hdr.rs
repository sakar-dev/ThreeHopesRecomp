use ash::vk;
use super::{Renderer, ImageKey, DrawScratch, descriptors::Descriptor, images::IDENTITY};
use crate::display::display_settings::{Hdr,HDR_READY,HDR_PEAK};
use std::sync::atomic::Ordering;

pub(super) const FORMAT:vk::Format=vk::Format::R16G16B16A16_SFLOAT;
type Size=(u32,u32);

#[derive(Default)]
pub(super) struct Output {
    pub(super) pipeline:Option<vk::Pipeline>,
    pub(super) supported:bool,
    pub(super) requested:bool,
    monitor:isize,
    checked:Option<std::time::Instant>,
    peak:Option<u32>,
    buffer:Option<ImageKey>,
    // Destination CPU address links the graded frame to this specific present.
    pub(super) scene:Option<(u64,ImageKey,u64)>,
    pub(super) reference:Option<(ImageKey,u64,Size,Size)>,
}

impl Output {
    pub(super) fn ready(&mut self)->bool {
        #[cfg(windows)]
        if self.pipeline.is_some() {
            let monitor=super::hdr_monitor::monitor();
            if self.monitor!=monitor || self.checked.is_none_or(|t|t.elapsed().as_secs()>=2) {
                let peak=super::hdr_monitor::peak(monitor);
                if self.peak!=peak || self.monitor!=monitor {
                    eprintln!("Video: Windows HDR peak {peak:?} nits");
                }
                self.monitor=monitor;
                self.checked=Some(std::time::Instant::now());
                self.peak=peak;
                HDR_PEAK.store(peak.unwrap_or(0),Ordering::Release);
            }
        }
        let ready=self.supported && self.peak.is_some() && self.pipeline.is_some();
        HDR_READY.store(ready,Ordering::Release);
        ready
    }
}

impl Renderer {
    fn hdr_layout(&mut self)->(vk::DescriptorSetLayout,vk::PipelineLayout) {
        use vk::DescriptorType as D;
        self.layout(&[(0,D::SAMPLED_IMAGE),(1,D::SAMPLER),(2,D::STORAGE_IMAGE),
            (3,D::SAMPLED_IMAGE),(4,D::SAMPLED_IMAGE)],vk::ShaderStageFlags::COMPUTE)
    }
    pub(super) fn prepare_hdr(&mut self) {
        let props=unsafe {self.instance.get_physical_device_format_properties(self.physical,FORMAT)};
        use vk::FormatFeatureFlags as F;
        if !props.optimal_tiling_features.contains(F::STORAGE_IMAGE|F::BLIT_SRC|F::BLIT_DST|F::SAMPLED_IMAGE_FILTER_LINEAR) {return}
        let (_,layout)=self.hdr_layout();
        let bytes=include_bytes!("../../../../../../fsr/hdr.comp.spv");
        let Ok(words)=ash::util::read_spv(&mut std::io::Cursor::new(bytes)) else {return};
        unsafe {
            let Ok(module)=self.device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words),None) else {return};
            let info=vk::ComputePipelineCreateInfo::default().layout(layout).stage(
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(c"main"));
            let result=self.device.create_compute_pipelines(self.pipeline_cache,&[info],None);
            self.device.destroy_shader_module(module,None);
            match result {
                Ok(v)=>self.hdr.pipeline=Some(v[0]),
                Err((partial,e))=>{
                    for p in partial {self.device.destroy_pipeline(p,None)}
                    eprintln!("Video: HDR pipeline unavailable: {e:?}");
                }
            }
        }
    }

    // Bind only this frame's scene, and only while both versions are current.
    // Menus, movies and unmatched frames stay at calibrated paper white.
    pub(super) fn hdr_frame(&mut self,source:ImageKey,cpu:u64)->Option<ImageKey> {
        let scene=self.hdr.scene.take();
        let reference=self.hdr.reference.take();
        let (cfg,page)=Hdr::output();
        if !cfg.enabled && cpu!=super::present::PRESENT {
            if let Some(old)=self.hdr.buffer.take() {self.destroy_image(old);}
            return None
        }
        if !self.hdr.ready() || !cfg.enabled {return None}
        let pipeline=self.hdr.pipeline?;
        let format=match source.format {
            vk::Format::B8G8R8A8_UNORM=>vk::Format::B8G8R8A8_SRGB,
            vk::Format::R8G8B8A8_UNORM=>vk::Format::R8G8B8A8_SRGB,
            other=>other,
        };
        let out=ImageKey{cpu:super::textures::TWIN|(1<<53),format:FORMAT,..source};
        self.begin();
        self.end_rendering();
        if self.hdr.buffer!=Some(out) {
            self.create_image(out,1,1).ok()?;
            if let Some(old)=self.hdr.buffer.replace(out) {self.destroy_image(old);}
        }
        self.barrier();
        let input=self.view(source,format,IDENTITY);
        let output=self.view(out,FORMAT,IDENTITY);
        let (mut before,mut light)=(input,input);
        let mut dims=[0.;4];
        if let (Some((dst,k,stamp)),Some((r,version,(w,h),(rw,rh))))=(scene,reference)
            && dst==cpu && self.images.get(&k).is_some_and(|v|v.stamp==stamp)
            && self.images.get(&r).is_some_and(|v|v.stamp==version)
        {
            before=self.view(r,vk::Format::R8G8B8A8_SRGB,IDENTITY);
            light=self.view(k,k.format,IDENTITY);
            dims=[w as f32,h as f32,rw as f32,rh as f32];
        }
        let sampler=self.sampler(&super::tic::Sampler{address:[2;3],min_linear:true,mag_linear:true,..Default::default()});
        let (set,layout)=self.hdr_layout();
        let mut scratch=DrawScratch::default();
        self.bind_descriptors(vk::PipelineBindPoint::COMPUTE,set,layout,&[
            Descriptor::Image(0,input),Descriptor::Sampler(1,sampler),Descriptor::StorageImage(2,output),
            Descriptor::Image(3,before),Descriptor::Image(4,light)],&mut scratch).ok()?;
        let mut params=[0u8;32];
        let values=[cfg.peak as f32,cfg.white as f32,cfg.shadow_gain(),page as f32];
        for (slot,value) in params.chunks_exact_mut(4).zip(values.into_iter().chain(dims)) {
            slot.copy_from_slice(&value.to_ne_bytes());
        }
        unsafe {
            self.device.cmd_bind_pipeline(self.cmd,vk::PipelineBindPoint::COMPUTE,pipeline);
            self.device.cmd_push_constants(self.cmd,layout,vk::ShaderStageFlags::COMPUTE,0,&params);
            self.device.cmd_dispatch(self.cmd,out.width.div_ceil(8),out.height.div_ceil(8),1);
        }
        self.barrier();
        if crate::env_var!("KIRIKAE_STATS").is_some() && (page!=0 || self.stats.presents.is_multiple_of(60)) {
            eprintln!("Video: HDR {} peak {} white {} page {page} scene {dims:?}",self.stats.presents,cfg.peak,cfg.white);
        }
        Some(out)
    }
}

// Only used for explicit swapchain dumps. Report actual linear levels before
// mapping the preview back to an SDR PNG; never interpret half floats as BGRA8.
pub(super) fn preview(bytes:&[u8],extent:vk::Extent2D)->Vec<u32> {
    let (cfg,page)=Hdr::output();
    if page!=0 {
        let (w,h)=(extent.width as usize,extent.height as usize);
        let step=(h.min(w*9/16)/36).max(1);
        let sample=|x:usize|{
            let i=8*((h/2+step).min(h-1)*w+x.min(w-1));
            super::readback::half_to_f32(u16::from_le_bytes([bytes[i],bytes[i+1]]))*80.
        };
        eprintln!("Video: checker {page} {:.4} / {:.4} nits",sample((w/2).saturating_sub(step)),sample(w/2+step));
        if page==3 {
            eprintln!("Video: shadow surround {:.4} nits",sample(w/2+12*step));
        }
    }
    let mut lut=vec![0u32;65536];
    for (i,v) in lut.iter_mut().enumerate() {
        let x=super::readback::half_to_f32(i as u16)*80./cfg.white as f32;
        let y=if x<=0.0031308 {12.92*x}else{1.055*x.powf(1./2.4)-0.055};
        *v=(255.*y.clamp(0.,1.)+0.5) as u32;
    }
    let mut peak=0;
    let mut highlights=0;
    let pixels=bytes.chunks_exact(8).map(|p|{
        let c=|i:usize|u16::from_le_bytes([p[i],p[i+1]]);
        let (r,g,b)=(c(0),c(2),c(4));
        let m=r.max(g).max(b);
        peak=peak.max(m);
        if super::readback::half_to_f32(m)*80.>cfg.white as f32+0.5 {highlights+=1;}
        lut[r as usize]<<16 | lut[g as usize]<<8 | lut[b as usize]
    }).collect();
    eprintln!("Video: scRGB sample page={page} max={:.2} nits above_white={highlights}",super::readback::half_to_f32(peak)*80.);
    pixels
}
