        // During a pause the game replays the same scene through the final
        // color pass but stops submitting geometry. Track that input explicitly.
        let wide_mode=settings.aspect_scale()<0.99;
        if !wide_mode {self.scene.wide_source=None;}
        if draw.count==3 && guest==(1920,1080) && extent==guest && targets.len()==1 &&
            !overlay && !scene && let Some(src)=self.scene.frame_source &&
            let Some((dst,_))=targets[0] && dst.cpu!=src &&
            (self.scene.wide || self.scene.wide_source==Some(src) || vs.va==0x101d94030 || grade) {
            if self.scene.wide {self.scene.wide_source=Some(src);}
            self.scene.wide |= wide_mode && self.scene.wide_source==Some(src);
            self.scene.composite=Some(dst.cpu);
            if grade && self.scene.lighting==Some(src) {self.scene.graded=Some(dst.cpu);}
            if settings.hdr.enabled && (vs.va==0x101d94030 || grade) && dst.format==vk::Format::R8G8B8A8_SRGB {
                let light=super::ImageKey{cpu:src,width:1920,height:1080,format:vk::Format::B10G11R11_UFLOAT_PACK32};
                self.hdr.scene=self.images.get(&light).map(|i|(dst.cpu,light,i.stamp));
                self.hdr.reference=None;
            }
        }
        if (settings.dynamic==3 || settings.aa!=0 || self.scene.graded.is_some()) && vs.va==0x100010030 && fs.as_ref().is_some_and(|f|f.va==0x100010730)
            && draw.count==6 && targets.len()==1
            && let Some((src,dst,rect))=self.upscaler.pending
            && self.scene.frame_source==Some(src.cpu) && targets[0].is_some_and(|(k,_)|k==dst) {
            self.upscaler.pending=None;
            self.resolve_scene();
            // The original enlargement still requests the 75% crop after
            // view creation switches to 100%. Use the complete graded frame.
            let native=settings.dynamic==1 && self.scene.graded==Some(dst.cpu);
            let input=if native {self.scene.full_output(dst,self.images[&dst].stamp,settings.extent()).unwrap_or(dst)}else{src};
            let dims=if native {(input.width,input.height)}else{rect};
            if native && frame%120==0 && crate::env_var!("KIRIKAE_STATS").is_some(){
                eprintln!("Video: fixed pre-HUD {dims:?} AA={}",settings.aa);
            }
            if native && settings.aa==0 {
                if let Some((cpu,_,_))=self.hdr.scene && cpu==dst.cpu {
                    self.hdr.reference=Some((src,self.images[&src].stamp,(1920,1080),(1920,1080)));
                }
            }
            if self.fsr_scene(input,dst,dims,settings).is_some() || (native && settings.aa==0) {
                self.scene.composite=Some(dst.cpu);
                scratch.targets=targets;
                scratch.sizes=sizes;
                scratch.streams=streams;
                scratch.descriptors=descriptors;
                scratch.vertex_buffers=vertex_buffers;
                self.scratch=scratch;
                return Ok(());
            }
        }
        let scaled=if scale_fragments {
            self.scene_targets(targets.iter().flatten().map(|&(k,_)|k).chain(depth),guest,host,settings.extent())
        } else {self.resolve_scene();false};
        if scaled {
            self.scene.depth_dirty |= regs[0x4ba]&1!=0;
            self.scene.stencil_dirty |= regs[0x4e0]&1!=0 &&
                (regs[0x4e7]&255!=0 || (regs[0x565]&1!=0 && regs[0x3d6]&255!=0));
        }
        let atlas=self.scene.shadow_atlas.filter(|(k,_)|depth==Some(*k)&&targets.is_empty());
        let depth=atlas.map(|(_,a)|a).or(depth);
        let (extent,rx,ry)=if let Some((k,a))=atlas {
            ((a.width,a.height),a.width as f32/k.width as f32,a.height as f32/k.height as f32)
        } else if scaled {
            (host,host.0 as f32/guest.0 as f32,host.1 as f32/guest.1 as f32)
        } else {(extent,1.,1.)};
        // UI uses two coordinate systems: pixel batches and local sprites
        // transformed by the vertex shader's c3 matrix palette.
        self.scene.wide |= scene && wide_mode;
        let canvas=wide_mode && (final_layer || extent==(1920,1080)) && overlay && !self.scene.samples_frame;
        let flat=canvas && !self.scene.wide && destination.is_some();
        let mut ui=canvas && (self.scene.wide || (flat && self.scene.flat_ui==destination));
        let mut world_label=false;
        let mut anchor=0.;
        let stride=u64::from(regs[reg::VERTEX_STREAM]&0xfff);
        if (ui || (flat && draw.count==6 && stride==44)) && guest==(1920,1080) && streams.contains(&0) && matches!(stride,24|44)
            && let Some((lo,hi))=range && hi>=lo && hi-lo<8192
            && let Some(bytes)=gpu.read(mem,address(regs,reg::VERTEX_STREAM+1)+stride*u64::from(lo),stride*u64::from(hi-lo+1))
            && let Some(bounds)=super::scene::hud_bounds(&bytes,stride as usize) {
            let [l,t,r,b]=bounds;
            if stride==24 && vs.va==0x100010030 {
                if draw.count==6 && l<=0. && t<=0. && r>=1920. && b>=1080. {
                    ui=false;
                } else if !flat {
                    anchor=super::scene::anchor(bounds);
                }
            }else if stride==44 {
                world_label=super::scene::world_label(vs.va,bounds);
                if draw.count==6 && super::scene::screen_quad(&bytes) {
                    if flat && vs.va==0x100823730 {self.scene.flat_ui=destination;}
                    ui=false;
                } else if vs.va==0x100823730 && l<=-960. && r>=960. && t<=-540. && b>=540. && draw.count==12 {
                    // The radial menu combines two overlapping backdrop sprites.
                    ui=false;
                } else if !flat && let Some((addr,len))=cbufs[0][3] && len>=144 &&
                    let Some(cb)=gpu.read(mem,addr,144) {
                    let value=|i:usize|f32::from_le_bytes(cb[4*i..4*i+4].try_into().unwrap());
                    let (x,y)=(value(27),value(31));
                    if x.is_finite() && y.is_finite() && (value(8)-1.358).abs()<0.02 {
                        anchor=super::scene::sprite_anchor(vs.va,bounds,x,y);
                    }
                }
            }
        }
        let clip_x=if (scene && draw.count>3) || ui {settings.aspect_scale()} else {1.0};
        let ui_shift=anchor*extent.0 as f32*(1.-clip_x)*0.5;
