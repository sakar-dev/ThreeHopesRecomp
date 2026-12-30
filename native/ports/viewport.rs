        // Select the shader variant before requesting the pipeline. Preserve the
        // game's original FragCoord math for unscaled lighting and post effects.
        let settings=crate::display::display_settings::Settings::current();
        let read=|i| f32::from_bits(regs[reg::VIEWPORT_SCALE+i]);
        let guest=((read(0)*2.).round() as u32,(read(1).abs()*2.).round() as u32);
        let overlay=matches!(shader_va(1),0x100010030|0x100810000..=0x10083ffff);
        let scene=!overlay && extent==(1920,1080) && depth.is_some() && regs[0x4b3]&1!=0 &&
            (640..=1920).contains(&guest.0) && (360..=1080).contains(&guest.1) &&
            (guest.0*9).abs_diff(guest.1*16)<32 &&
            (read(3)-read(0)).abs()<0.1 && (read(4)-read(1).abs()).abs()<0.1;
        let fixed=settings.dynamic==1 && extent==(1920,1080) && guest==extent && targets.len()==1;
        let destination=targets.first().and_then(|t|t.map(|(k,_)|k.cpu));
        if fixed && matches!(shader_va(5),0x101c04c30|0x1016f3830) {
            self.scene.lighting=destination;
        }
        let grade=fixed && self.scene.lighting.is_some() && matches!(shader_va(5),0x101da2e30|0x101da4730);
        let fixed_pass=fixed && (grade || matches!(shader_va(5),0x101d84d30|0x101d85030|0x101d85330) ||
            self.scene.lighting.is_some_and(|cpu|Some(cpu)==destination));
        let final_layer=extent==(1920,1080) && guest==extent && targets.len()==1 &&
            targets[0].is_some_and(|(k,_)| self.scene.composite==Some(k.cpu));
        let host=if final_layer {settings.extent()} else {settings.raster(guest.0.min(1920),guest.1.min(1080))};
        let scale_fragments=(scene || final_layer || fixed_pass) && host!=guest;
