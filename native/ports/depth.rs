// The guest's screen-space passes sample depth at its native pixel centers.
// Vulkan blits only permit nearest filtering for depth, which moves samples
// periodically on slopes when using a fractional render scale.
impl Renderer {
    fn depth_filter(&self,layout:vk::PipelineLayout)->Option<vk::Pipeline> {
        let d=&self.device;
        let mut modules=Vec::new();
        let result=(|| {
            for bytes in [include_bytes!("../../../../../../fsr/depth.vert.spv").as_slice(),
                          include_bytes!("../../../../../../fsr/depth.frag.spv").as_slice()] {
                let ws=ash::util::read_spv(&mut std::io::Cursor::new(bytes)).ok()?;
                modules.push(unsafe{d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&ws),None)}.ok()?);
            }
            let stages=[vk::ShaderStageFlags::VERTEX,vk::ShaderStageFlags::FRAGMENT].into_iter()
                .zip(&modules).map(|(s,&m)|vk::PipelineShaderStageCreateInfo::default().stage(s).module(m).name(c"main")).collect::<Vec<_>>();
            let vi=vk::PipelineVertexInputStateCreateInfo::default();
            let ia=vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let vp=vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
            let rs=vk::PipelineRasterizationStateCreateInfo::default().line_width(1.);
            let ms=vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let ds=vk::PipelineDepthStencilStateCreateInfo::default().depth_test_enable(true)
                .depth_compare_op(vk::CompareOp::ALWAYS).depth_write_enable(true);
            let dyns=vk::PipelineDynamicStateCreateInfo::default()
                .dynamic_states(&[vk::DynamicState::VIEWPORT,vk::DynamicState::SCISSOR]);
            let mut rendering=vk::PipelineRenderingCreateInfo::default().depth_attachment_format(vk::Format::D24_UNORM_S8_UINT);
            let info=vk::GraphicsPipelineCreateInfo::default().stages(&stages).vertex_input_state(&vi)
                .input_assembly_state(&ia).viewport_state(&vp).rasterization_state(&rs).multisample_state(&ms)
                .depth_stencil_state(&ds).dynamic_state(&dyns).layout(layout).push_next(&mut rendering);
            match unsafe{d.create_graphics_pipelines(self.pipeline_cache,&[info],None)} {
                Ok(p)=>Some(p[0]),
                Err((partial,_))=>{for p in partial {unsafe{d.destroy_pipeline(p,None)}} None}
            }
        })();
        for m in modules {unsafe{d.destroy_shader_module(m,None)}}
        result
    }

    fn resolve_depth(&mut self,src:ImageKey,dst:ImageKey)->bool {
        use super::{descriptors::Descriptor,images::IDENTITY,DrawScratch};
        if self.scene.filter_failed {return false}
        let (set,layout)=self.layout(&[(0,vk::DescriptorType::SAMPLED_IMAGE)],vk::ShaderStageFlags::ALL_GRAPHICS);
        if self.scene.filter.is_none() {
            self.scene.filter=self.depth_filter(layout);
        }
        let Some(p)=self.scene.filter else {
            self.scene.filter_failed=true;
            eprintln!("Three Hopes: using nearest depth resolve");
            return false;
        };
        let input=self.view(src,src.format,IDENTITY);
        let output=self.view(dst,dst.format,IDENTITY);
        let point=vk::PipelineBindPoint::GRAPHICS;
        if self.bind_descriptors(point,set,layout,&[Descriptor::Image(0,input)],&mut DrawScratch::default()).is_err() {return false}
        let (width,height)=self.scene.guest;
        let (w,h)=self.scene.host;
        let params:Vec<_>=[w,h,width,height].into_iter().flat_map(|v|(v as f32).to_ne_bytes()).collect();
        let rect=vk::Rect2D::default().extent(vk::Extent2D{width,height});
        let vp=vk::Viewport::default().width(width as f32).height(height as f32).max_depth(1.);
        let depth=vk::RenderingAttachmentInfo::default().image_view(output).image_layout(vk::ImageLayout::GENERAL)
            .load_op(vk::AttachmentLoadOp::LOAD).store_op(vk::AttachmentStoreOp::STORE);
        let info=vk::RenderingInfo::default().render_area(rect).layer_count(1).depth_attachment(&depth);
        unsafe {
            let d=&self.device;
            d.cmd_begin_rendering(self.cmd,&info);
            d.cmd_bind_pipeline(self.cmd,point,p);
            d.cmd_set_viewport(self.cmd,0,&[vp]);
            d.cmd_set_scissor(self.cmd,0,&[rect]);
            d.cmd_push_constants(self.cmd,layout,vk::ShaderStageFlags::VERTEX|vk::ShaderStageFlags::FRAGMENT,0,&params);
            d.cmd_draw(self.cmd,3,1,0,0);
            d.cmd_end_rendering(self.cmd);
        }
        self.bound=Default::default();
        self.barrier();
        true
    }
}
