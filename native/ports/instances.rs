// Collect adjacent draws only within a single pushbuffer. The command
// processor flushes before any state change, upload, clear or report.
#[derive(Default)]
pub(super) struct Instances(Option<(Draw,u32)>);

impl Instances {
    fn append(&mut self, d:Draw)->bool {
        let Some((first,n))=&mut self.0 else {return false};
        if first.instance.checked_add(*n)!=Some(d.instance) ||
            first.topology!=d.topology || first.first!=d.first ||
            first.index_size!=d.index_size || first.count!=d.count || *n>=4096 {
            return false
        }
        *n+=1;
        true
    }
}

impl Gpu {
    pub(super) fn flush_instances(&self,mem:&GuestMemory,e:&mut Engines) {
        if let Some((d,n))=e.threed.instances.0.take() {
            let regs=&e.regs[&super::CLASS_3D];
            let cbs=&e.threed.constant_buffers;
            let stream=address(regs,reg::VERTEX_STREAM+5);
            let bytes=48*u64::from(n);
            if n>1 && !self.pieces(stream,bytes).is_some_and(|p|p.len()==1 && mem.is_mapped(p[0].0,bytes)) {
                // ring_guest consumes a contiguous span. Keep separate fetches
                // when consecutive instances cross guest allocations.
                for instance in 0..n {self.draw(mem,regs,cbs,Draw{instance,..d});}
            } else {
                self.draw_many(mem,regs,cbs,d,n);
            }
        }
    }

    fn indexed_instance(&self,mem:&GuestMemory,e:&mut Engines,d:Draw) {
        if e.threed.instances.append(d) {return}
        self.flush_instances(mem,e);
        let regs=&e.regs[&super::CLASS_3D];
        let program=address(regs,reg::PROGRAM_REGION);
        let vs=program+regs[reg::PIPELINE+17] as u64;
        let fs=program+regs[reg::PIPELINE+81] as u64;
        // The game's foliage program can move between allocations. Restrict
        // batching to this shader layout and unconditional indexed triangles.
        if d.instance==0 && d.index_size.is_some() && d.topology==4 &&
            fs==vs+0x2800 && matches!(d.count,48|96|144|240) &&
            regs[reg::PIPELINE+80]&1!=0 && regs[reg::RENDER_ENABLE+2]&7==1 &&
            regs[reg::RENDER_ENABLE_OVERRIDE]&3==0 &&
            regs[0x621]&1==1 && regs[0x704]&0xfff==48 && regs[0x707]==1 &&
            regs[0x620..0x630].iter().enumerate().all(|(i,v)|i==1 || v&1==0) &&
            !trace() && !crate::nvn::exec::CHECK.load(Ordering::Relaxed) &&
            !crate::nvn::shadow::ON.load(Ordering::Relaxed) &&
            !crate::nvn::encode::ON.load(Ordering::Relaxed) &&
            crate::env_var!("HOPES_SINGLE_DRAWS").is_none() {
            e.threed.instances.0=Some((d,1));
        } else {
            self.draw(mem,regs,&e.threed.constant_buffers,d);
        }
    }
}

#[cfg(test)]
#[test]
fn adjacent_instances_only() {
    let d=Draw{topology:4,first:10,count:48,index_size:Some(2),instance:0};
    let mut batch=Instances(Some((d,1)));
    assert!(!batch.append(d));
    assert!(!batch.append(Draw{instance:2,..d}));
    assert!(!batch.append(Draw{instance:1,count:96,..d}));
    assert!(!batch.append(Draw{instance:1,first:9,..d}));
    assert!(!batch.append(Draw{instance:1,index_size:None,..d}));
    assert!(batch.append(Draw{instance:1,..d}));
    assert!(batch.append(Draw{instance:2,..d}));
    assert_eq!(batch.0.unwrap().1,3);
}
