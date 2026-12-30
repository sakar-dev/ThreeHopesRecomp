use super::{Renderer,ImageKey,images::aspect_of};
use ash::vk;

type Size=(u32,u32);
// Fragment c3 indices multiplied by interpolated clip X, in float words.
pub(super) fn inverse_column(fs:u64)->Option<usize>{
    match fs {
        0x101d85330|0x101d85030|0x101d84d30=>Some(196),
        0x101c04c30|0x1016f3830=>Some(92),
        _=>None,
    }
}
pub(super) fn widen_inverse(data:&mut [u8],first:usize,ratio:f32)->bool {
    if !(0.4..0.999).contains(&ratio){return false}
    let Some(column)=data.get_mut(first*4..first*4+16) else{return false};
    for word in column.chunks_exact_mut(4){
        let x=f32::from_le_bytes(word[..].try_into().unwrap());
        word.copy_from_slice(&(x/ratio).to_le_bytes());
    }
    true
}
#[test]
fn receiver_undoes_horizontal_projection_only(){
    for fs in [0x101d85330,0x101d84d30,0x101d85030,0x1016f3830,0x101c04c30] {
        let start=inverse_column(fs).unwrap();
        let mut block=vec![0u8;1024];
        let column=[-0.36796f32,0.,0.42285,0.];
        for (i,value) in column.iter().enumerate(){
            block[4*(start+i)..4*(start+i+1)].copy_from_slice(&value.to_le_bytes());
        }
        let original=block.clone();
        let ratio=2560./3440.;
        assert!(!widen_inverse(&mut block,start,1.));
        assert!(widen_inverse(&mut block,start,ratio));
        for (i,value) in column.iter().enumerate(){
            let x=f32::from_le_bytes(block[4*(start+i)..4*(start+i+1)].try_into().unwrap());
            assert!((x*ratio-value).abs()<1e-6);
        }
        assert_eq!(&block[4*start+16..],&original[4*start+16..]);
        assert_eq!(&block[..4*start],&original[..4*start]);
    }
    assert!(inverse_column(0x100010730).is_none());
}
impl Renderer {
    // Change sizes at a clear boundary, before either atlas region is drawn.
    pub(super) fn shadow_clear(&mut self,key:ImageKey,area:Option<vk::Rect2D>)->(ImageKey,Option<vk::Rect2D>){
        if key.format!=vk::Format::D16_UNORM || !matches!((key.width,key.height),(1024|2048,2048)){return (key,area)}
        let choice=crate::display::display_settings::Settings::current().shadows;
        if area.is_some() && self.scene.shadow_atlas.is_some_and(|(old,_)|old!=key){return (key,area)}
        if choice==0 {self.scene.shadow_atlas=None;return (key,area)}
        let side=[2048,3072,4096][choice];
        let atlas=ImageKey{cpu:super::textures::TWIN|(1<<54)|key.cpu,width:key.width*side/2048,height:side,..key};
        if self.scene.shadow_atlas!=Some((key,atlas)){
            if !self.images.contains_key(&atlas) && self.create_image(atlas,1,1).is_err(){
                self.scene.shadow_atlas=None;
                return (key,area)
            }
            if let Some(old)=self.scene.shadow_storage.replace(atlas) && old!=atlas {self.destroy_image(old);}
            // Some passes clear one cascade at a time. Initialize the border
            // and untouched region to far depth before the first partial clear.
            if area.is_some(){
                let range=vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::DEPTH)
                    .level_count(1).layer_count(1);
                self.barrier();
                unsafe {self.device.cmd_clear_depth_stencil_image(self.cmd,self.images[&atlas].image,
                    vk::ImageLayout::GENERAL,&vk::ClearDepthStencilValue{depth:1.,stencil:0},&[range]);}
                self.barrier();
            }
            self.scene.shadow_atlas=Some((key,atlas));
            self.scene.shadow_reported=false;
            eprintln!("Video: shadow atlas {}x{side} at {:#x}",atlas.width,key.cpu);
        }
        let scale=|x:i32|(x*side as i32+1024)/2048;
        (atlas,area.map(|mut r|{
            r.extent.width=(scale(r.offset.x+r.extent.width as i32)-scale(r.offset.x)) as u32;
            r.extent.height=(scale(r.offset.y+r.extent.height as i32)-scale(r.offset.y)) as u32;
            r.offset.x=scale(r.offset.x);r.offset.y=scale(r.offset.y);r
        }))
    }
}
// NVIDIA Maxwell B, clb197.h: method byte offsets, indexed here as words.
// Preserve the renderer's existing constant-unit conversion at Vulkan submit.
pub(super) fn depth_bias_words(regs:&[u32])->[u32;3] {
    [regs[0x15bc/4],regs[0x156c/4],regs[0x187c/4]]
}
#[test]
fn shadow_bias_uses_constant_then_slope_then_clamp(){
    let mut regs=[0u32;0x620];
    regs[0x55b]=1f32.to_bits();
    regs[0x56f]=196.605f32.to_bits();
    regs[0x61f]=0.125f32.to_bits();
    assert_eq!(depth_bias_words(&regs).map(f32::from_bits),[196.605,1.,0.125]);
    regs[0x56f]=0;
    assert_eq!(depth_bias_words(&regs).map(f32::from_bits),[0.,1.,0.125]);
}
// Guest object scissors are calculated before the host adjusts projection.
// Preserve open viewport edges, but include the shifted visible region.
pub(super) fn object_scissor(x:i32,width:u32,viewport:u32,scale:f32)->(i32,u32) {
    if width==0 || x<0 || !(0.0..1.0).contains(&scale) {return (x,width)}
    let right=(x as u32).saturating_add(width);
    if right>viewport {return (x,width)}
    let center=viewport as f32*0.5;
    let project=|p:f32|center+(p-center)*scale;
    let start=x.min(project(x as f32).floor() as i32);
    let end=right.max(project(right as f32).ceil() as u32);
    (start,end-start as u32)
}
#[test]
fn projected_scissors_preserve_frustum_edges(){
    assert_eq!(object_scissor(0,3440,3440,0.75),(0,3440));
    assert_eq!(object_scissor(0,80,3440,0.75),(0,490));
    assert_eq!(object_scissor(3360,80,3440,0.75),(2950,490));
    assert_eq!(object_scissor(0,0,3440,0.75),(0,0));
    assert_eq!(object_scissor(100,200,1920,1.),(100,200));
}
pub(super) fn screen_quad(data:&[u8])->bool {
    if data.len()!=176 {return false}
    let coord=|i:usize|f32::from_le_bytes(data[i..i+4].try_into().unwrap());
    let w=-coord(0);
    (w==960. || w==990.) && [(-w,540.),(w,540.),(-w,-540.),(w,-540.)]
        .into_iter().enumerate().all(|(i,(x,y))|coord(44*i)==x && coord(44*i+4)==y)
}
// The immediate-mode UI stream uses top-left pixel coordinates. Move an
// entire batch together; moving individual characters would split labels.
pub(super) fn hud_bounds(data:&[u8],stride:usize)->Option<[f32;4]>{
    if !matches!(stride,24|44) || data.len()<stride*3 || data.len()%stride!=0{return None}
    let mut bounds=[f32::INFINITY,f32::INFINITY,f32::NEG_INFINITY,f32::NEG_INFINITY];
    for v in data.chunks_exact(stride){
        for j in 0..2 {
            let x=f32::from_le_bytes(v[4*j..4*j+4].try_into().ok()?);
            if !x.is_finite() || x.abs()>8192.{return None}
            bounds[j]=bounds[j].min(x);
            bounds[j+2]=bounds[j+2].max(x);
        }
    }
    Some(bounds)
}
pub(super) fn anchor([left,top,right,_bottom]:[f32;4])->f32 {
    if top>=1000. && left>=560. {return 1.}
    if left>=1200. {return 1.}
    if right<=720. {return -1.}
    0.
}
pub(super) fn world_label(vs:u64,[l,t,r,b]:[f32;4])->bool {
    vs==0x10081e630 && (r-l==340. || r-l==1600.) ||
        vs==0x100823730 && (l== -58. && t== -70. || l== -72. && b==34.)
}
pub(super) fn sprite_anchor(vs:u64,[l,t,r,b]:[f32;4],x:f32,y:f32)->f32 {
    // The tutorial frame is a batch of decorative corners around a centered
    // card. Its first transform is the top-left corner, not the card origin.
    if r-l>=1200. && b-t<=1080. {return 0.}
    // Pad prompts are drawn as separate backplates, glyphs and captions.
    if vs==0x10081e230 && y<=-480. && x>=-540. {return 1.}
    if vs==0x10081e230 && (r-l==700. || r-l==600.) && x<=-250. {return -1.}
    // Speech bubbles and NPC name plates follow projected world positions.
    if world_label(vs,[l,t,r,b]) {return 0.}
    if x.abs()>=490. {return x.signum()}
    0.
}
#[test]
fn hud_groups_preserve_alignment(){
    assert_eq!(anchor([1424.,30.,1884.,490.]),1.);
    assert_eq!(anchor([600.,1036.,638.,1074.]),1.);
    assert_eq!(anchor([890.,43.,909.,88.]),0.);
    assert_eq!(anchor([60.,50.,400.,90.]),-1.);
    assert_eq!(anchor([0.,0.,1920.,1080.]),0.);
}
#[test]
fn screen_quad_requires_all_four_corners() {
    let mut data=[0u8;176];
    for (i,(x,y)) in [(-960f32,540f32),(960.,540.),(-960.,-540.),(960.,-540.)].into_iter().enumerate() {
        data[44*i..44*i+4].copy_from_slice(&x.to_le_bytes());
        data[44*i+4..44*i+8].copy_from_slice(&y.to_le_bytes());
    }
    assert!(screen_quad(&data));
    data[132..136].fill(0);
    assert!(!screen_quad(&data));
    assert!(!screen_quad(&data[..100]));
}
#[derive(PartialEq,Eq,Debug,Clone,Copy)]
struct AttachmentVersion {
    source:ImageKey,
    scaled:ImageKey,
    stamp:u64,
    guest:Size,
    host:Size,
}
#[derive(Default)]
pub(super) struct Scene {
    pub(super) flat_ui:Option<u64>,
    pub(super) lighting:Option<u64>,
    pub(super) graded:Option<u64>,
    pub(super) screen_fs:u64,
    pub(super) screen_mask:u32,
    pub(super) layer_pool:Vec<ImageKey>,
    pub(super) shadow_bindings:std::collections::HashSet<(ImageKey,u32,bool)>,
    shadow_storage:Option<ImageKey>,
    pub(super) shadow_reported:bool,
    pub(super) shadow_atlas:Option<(ImageKey,ImageKey)>,
    pub(super) ui_bind:bool,
    pub(super) atlas_frames:std::collections::HashMap<ImageKey,u64>,
    pub(super) wide: bool,
    pub(super) wide_source: Option<u64>,
    pub(super) composite: Option<u64>,
    pub(super) samples_frame: bool,
    pub(super) frame_source: Option<u64>,
    // Keys for scaled color/depth attachments are kept out of guest VA space.
    pool: Vec<ImageKey>,
    active: Vec<(ImageKey,ImageKey)>,
    guest: Size,
    host: Size,
    last_report: Option<(Size,Size)>,
    versions: std::collections::HashMap<ImageKey,AttachmentVersion>,
    pub(super) depth_dirty: bool,
    pub(super) stencil_dirty: bool,
    pub(super) clears: std::collections::HashMap<ImageKey,(u64,vk::ClearColorValue)>,
    pub(super) depth_formats: [Option<vk::Format>;32],
    pub(super) filter: Option<vk::Pipeline>,
    filter_failed: bool,
}
impl Scene {
    pub(super) fn screen_input(&self,handle:u32)->bool {
        match self.screen_fs {
            0x101d84d30|0x101d85030|0x101d85330=>matches!(handle,14|16),
            0x101c04c30|0x1016f3830=>matches!(handle,16|18|20|22|24),
            0x101081030|0x100f7ab30=>matches!(handle,10|12),
            0x101da2430|0x101da2730|0x101da2e30|0x101da4730=>handle==8,
            _=>false,
        }
    }
    // Only present a full-size replica of the exact guest image being shown.
    // Writes through another path invalidate it via the guest image stamp.
    pub(super) fn full_output(&self,key:ImageKey,stamp:u64,size:Size)->Option<ImageKey> {
        self.versions.values().find(|v|v.source==key && v.stamp==stamp &&
            v.guest==(key.width,key.height) && v.host==size &&
            (v.scaled.width,v.scaled.height)==size).map(|v|v.scaled)
    }
    fn reusable(&self,source:ImageKey,scaled:ImageKey,stamp:u64,guest:Size,host:Size)->bool {
        self.versions.get(&scaled)==Some(&AttachmentVersion{source,scaled,stamp,guest,host})
    }
    pub(super) fn forget(&mut self,key:ImageKey) {
        if self.shadow_atlas.is_some_and(|(a,b)|a==key||b==key){self.shadow_atlas=None;}
        self.atlas_frames.remove(&key);
        if self.wide_source==Some(key.cpu) {self.wide_source=None;}
        self.clears.remove(&key);
        self.versions.remove(&key);
        self.versions.retain(|_,v|v.source!=key);
    }
    pub(super) fn reads(&self,cpu:u64)->bool {
        self.active.iter().any(|(a,_)|a.cpu==cpu)
    }
    pub(super) fn attachment(&self,key:ImageKey)->ImageKey {
        self.active.iter().find(|(a,_)|*a==key).map_or(key,|(_,b)|*b)
    }
}
impl Renderer {
    pub(super) fn scene_copy(&self,src:ImageKey,dst:ImageKey,a:Size,b:Size,aspects:vk::ImageAspectFlags) {
        let offsets=|(x,y):Size|[vk::Offset3D::default(),vk::Offset3D{x:x as i32,y:y as i32,z:1}];
        for mask in [vk::ImageAspectFlags::COLOR,vk::ImageAspectFlags::DEPTH,vk::ImageAspectFlags::STENCIL] {
            if !aspects.contains(mask) {continue}
            let sub=vk::ImageSubresourceLayers::default().aspect_mask(mask).layer_count(1);
            let region=vk::ImageBlit::default().src_subresource(sub).dst_subresource(sub)
                .src_offsets(offsets(a)).dst_offsets(offsets(b));
            let filter=if mask==vk::ImageAspectFlags::COLOR {vk::Filter::LINEAR} else {vk::Filter::NEAREST};
            unsafe {self.device.cmd_blit_image(self.cmd,self.images[&src].image,vk::ImageLayout::GENERAL,
                self.images[&dst].image,vk::ImageLayout::GENERAL,&[region],filter);}
        }
    }
    // Return the rendered viewport to the guest surfaces before post-processing,
    // texture feedback, or any non-graphics access. Keep original pitches and VAs.
    pub(super) fn resolve_scene(&mut self) {
        if self.scene.active.is_empty(){return}
        self.end_rendering();
        self.barrier();
        let mut depth_pair=None;
        for &(guest,host) in &self.scene.active {
            let mut aspects=aspect_of(guest.format);
            if aspects.contains(vk::ImageAspectFlags::DEPTH) {
                // A depth-tested transparent pass must not resample the original
                // guest depth. Track writes across every draw in this batch.
                if self.scene.depth_dirty {
                    if host.format==vk::Format::D24_UNORM_S8_UINT {
                        depth_pair=Some((host,guest));
                        aspects &= !vk::ImageAspectFlags::DEPTH;
                    }
                }
                else {aspects &= !vk::ImageAspectFlags::DEPTH;}
                if !self.scene.stencil_dirty {aspects &= !vk::ImageAspectFlags::STENCIL;}
            }
            self.scene.versions.insert(host,AttachmentVersion{source:guest,scaled:host,stamp:self.images[&guest].stamp,
                guest:self.scene.guest,host:self.scene.host});
            self.scene_copy(host,guest,self.scene.host,self.scene.guest,aspects);
        }
        self.scene.depth_dirty=false;
        self.scene.stencil_dirty=false;
        self.barrier();
        self.scene.active.clear();
        if let Some((src,dst))=depth_pair && !self.resolve_depth(src,dst) {
            self.scene_copy(src,dst,self.scene.host,self.scene.guest,vk::ImageAspectFlags::DEPTH);
            self.barrier();
        }
    }
    pub(super) fn scene_targets(&mut self,keys:impl Iterator<Item=ImageKey>+Clone,guest:Size,host:Size,capacity:Size)->bool {
        if self.scene.guest==guest && self.scene.host==host && !self.scene.active.is_empty()
            && self.scene.active.first().is_some_and(|(_,k)|(k.width,k.height)==capacity) {
            // The geometry pass unbinds its sixth output halfway through.
            // Keep its contents pending alongside the other five. Sampling
            // any pending image still resolves the group before the read.
            if self.scene.active.iter().map(|p|p.0).eq(keys.clone()) ||
                keys.clone().all(|k|self.scene.active.iter().any(|p|p.0==k)) {return true}
        }
        self.resolve_scene();
        if guest==host || guest.0==0 || guest.1==0 || host.0==0 || host.1==0 ||
            host.0>capacity.0 || host.1>capacity.1 {return false}
        for k in keys.clone() {
            // Renderer::view binds layer zero as TYPE_2D, even when the same
            // allocation also serves as a sampled array. The blits above copy
            // precisely that layer. Rejecting the five-layer G-buffer here
            // split terrain shading from its already scaled depth prepass.
            if (k.width,k.height)!=(1920,1080) {return false}
            let props=unsafe{self.instance.get_physical_device_format_properties(self.physical,k.format)};
            let mut flags=vk::FormatFeatureFlags::BLIT_SRC|vk::FormatFeatureFlags::BLIT_DST;
            if aspect_of(k.format)==vk::ImageAspectFlags::COLOR {
                flags|=vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
            }
            if !props.optimal_tiling_features.contains(flags) {return false}
        }
        self.begin();
        self.end_rendering();
        if self.scene.pool.first().is_some_and(|k|(k.width,k.height)!=capacity) {
            self.scene.versions.clear();
            for k in std::mem::take(&mut self.scene.pool) {self.destroy_image(k);}
        }
        let mut pairs=Vec::new();
        for (i,k) in keys.enumerate() {
            // The same depth attachment can follow different numbers of colors.
            let i=if aspect_of(k.format).contains(vk::ImageAspectFlags::DEPTH) {8} else {i};
            let scaled=ImageKey{cpu:super::textures::TWIN|(1<<55)|i as u64,format:k.format,width:capacity.0,height:capacity.1};
            if !self.images.contains_key(&scaled) {
                self.scene.versions.remove(&scaled);
                if let Err(e)=self.create_image(scaled,1,1) {
                    eprintln!("Three Hopes: scene allocation failed: {e:?}");
                    return false;
                }
                self.scene.pool.push(scaled);
            }
            pairs.push((k,scaled));
        }
        self.barrier();
        for &(k,scaled) in &pairs {
            // Resampling depth twice between the depth prepass and shading
            // loses coverage on sloped surfaces, producing horizontal stripes.
            // Clears, uploads and native draws invalidate the stamp.
            // Keep high-resolution color across feedback reads too. Reloading
            // its downsampled copy for every actor progressively blurs the scene.
            if self.scene.reusable(k,scaled,self.images[&k].stamp,guest,host) {continue}
            // A uniform clear has no detail to resample. Use the same native
            // format and value until the next write changes the guest stamp.
            if let Some((stamp,value))=self.scene.clears.get(&k) && *stamp==self.images[&k].stamp {
                let range=vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR)
                    .level_count(1).layer_count(1);
                unsafe {self.device.cmd_clear_color_image(self.cmd,self.images[&scaled].image,
                    vk::ImageLayout::GENERAL,value,&[range])};
                continue
            }
            self.scene_copy(k,scaled,guest,host,aspect_of(k.format));
        }
        self.barrier();
        self.scene.active=pairs;
        self.scene.guest=guest;
        self.scene.host=host;
        if self.scene.last_report!=Some((guest,host)) && crate::env_var!("KIRIKAE_STATS").is_some() {
            eprintln!("Three Hopes: scene viewport {}x{} -> {}x{}",guest.0,guest.1,host.0,host.1);
            self.scene.last_report=Some((guest,host));
        }
        true
    }
}

#[test]
fn only_screen_aligned_inputs_use_physical_texels(){
    let mut scene=Scene::default();
    assert!(!scene.screen_input(8));
    scene.screen_fs=0x101d85330;
    assert!(scene.screen_input(14) && scene.screen_input(16));
    assert!(!scene.screen_input(8) && !scene.screen_input(12));
    scene.screen_fs=0x101c04c30;
    assert!([16,18,20,22,24].into_iter().all(|i|scene.screen_input(i)));
    assert!(!scene.screen_input(14));
    scene.screen_fs=0x101da2e30;
    assert!(scene.screen_input(8) && !scene.screen_input(10));
}

#[test]
fn scaled_feedback_requires_unchanged_contents_and_viewport() {
    let mut scene=Scene::default();
    let source=ImageKey{cpu:1,format:vk::Format::R8G8B8A8_UNORM,width:1920,height:1080};
    let scaled=ImageKey{cpu:9,width:3840,height:2160,..source};
    let guest=(1440,810);
    let host=(2880,1620);
    let v=AttachmentVersion{source,scaled,stamp:7,guest,host};
    scene.versions.insert(scaled,v);
    assert!(scene.reusable(source,scaled,7,guest,host));
    assert!(!scene.reusable(source,scaled,8,guest,host));
    assert!(!scene.reusable(source,scaled,7,(1439,809),host));
    assert_eq!(scene.full_output(source,7,(3840,2160)),None);
    scene.versions.insert(scaled,AttachmentVersion{guest:(1920,1080),host:(3840,2160),..v});
    assert_eq!(scene.full_output(source,7,(3840,2160)),Some(scaled));
    assert_eq!(scene.full_output(source,8,(3840,2160)),None);
    assert_eq!(scene.full_output(source,7,(3440,1440)),None);
    scene.versions.insert(scaled,v);
    assert!(!scene.reusable(source,scaled,7,guest,(2560,1440)));
    assert!(!scene.reusable(ImageKey{cpu:2,..source},scaled,7,guest,host));
    scene.forget(source);
    assert!(!scene.reusable(source,scaled,7,guest,host));
    scene.versions.insert(scaled,v);
    scene.forget(scaled);
    assert!(!scene.reusable(source,scaled,7,guest,host));
}
