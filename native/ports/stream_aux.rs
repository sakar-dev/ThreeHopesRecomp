// REV9 auxiliary effects on dialogue and stereo stream submixes.
// Each ring has a client cache line, a renderer cache line and four PCM blocks.
struct StreamAux {
    mix: usize,
    channels: usize,
    send: u64,
    ret: u64,
    enabled: bool,
}

impl StreamAux {
    fn parse(p: &[u8]) -> Option<Self> {
        if p.len() != 0xc0 || p[2] > 1 { return None; }
        let mix = u32_at(p, 4) as usize;
        let channels=match mix {
            10..=12=>1,
            13..=16=>2,
            _=>return None,
        };
        let indices=&[0,1][..channels];
        let capacity=960*channels as u32;
        let stride=128+4*u64::from(capacity);
        let send = u64_at(p, 0x60);
        let ret = u64_at(p, 0x70);
        if byte_at(p, 0) != 2
            || &p[0x20..0x20+channels]!=indices || &p[0x38..0x38+channels]!=indices
            || u32_at(p, 0x50) != channels as u32 || u32_at(p, 0x54) != 48000
            || u32_at(p, 0x58) != capacity || u32_at(p, 0x88) != 240
            || send == 0 || send & 63 != 0 || send.checked_add(2*stride).is_none()
            || u64_at(p, 0x68) != send + 128 || ret != send + stride
            || u64_at(p, 0x78) != ret + 128 {
            return None;
        }
        Some(Self {mix,channels,send,ret,enabled:byte_at(p,2)!=0})
    }

    fn process(&self, mem: &dyn Mem, samples: &mut [f32]) {
        let step=240*self.channels as u32;
        let capacity=4*step;
        if samples.len()!=step as usize {return}
        let Some(s) = mem.read(self.send,128) else {return};
        let Some(r) = mem.read(self.ret,128) else {return};
        if !self.enabled {
            mem.write_aux(self.send+64,&[0;12]);
            mem.write_aux(self.ret+64,&[0;12]);
            return;
        }
        let w=u32_at(&s,68);
        let rd=u32_at(&r,64);
        if [w, rd, u32_at(&s,0), u32_at(&r,4)].iter().any(|x| *x>=capacity || *x%step!=0) {return}
        let Some(data)=mem.read(self.ret+128+4*u64::from(rd),4*u64::from(step)) else {return};
        let mut storage=[0;1920];
        let bytes=&mut storage[..samples.len()*4];
        for (b,x) in bytes.chunks_exact_mut(4).zip(samples.iter()) {
            b.copy_from_slice(&(*x as i32).to_le_bytes());
        }
        if !mem.write_aux(self.send+128+4*u64::from(w),bytes) {return}
        let mut next=[0;12];
        next[4..8].copy_from_slice(&((w+step)%capacity).to_le_bytes());
        next[8..].copy_from_slice(&u32_at(&s,72).wrapping_add(step).to_le_bytes());
        if !mem.write_aux(self.send+64,&next) { return; }
        next[..4].copy_from_slice(&((rd+step)%capacity).to_le_bytes());
        next[4..8].fill(0);
        next[8..].copy_from_slice(&u32_at(&r,72).wrapping_add(step).to_le_bytes());
        if !mem.write_aux(self.ret+64,&next) { return; }
        // Until the client has filled the ring, a slot may contain samples
        // left by an earlier activation of this mix.
        if u32_at(&r,72) < capacity {
            samples.fill(0.0);
            return;
        }
        for (i,x) in samples.iter_mut().enumerate() {
            *x=i32_at(&data,i*4) as f32;
        }
    }
}

#[cfg(test)]
mod aux_tests {
    use super::*;
    use std::cell::RefCell;
    struct Ram(RefCell<Vec<u8>>);
    impl Mem for Ram {
        fn read(&self, addr:u64, len:u64)->Option<Vec<u8>> {
            self.0.borrow().get(addr as usize..(addr+len) as usize).map(<[u8]>::to_vec)
        }
        fn write_aux(&self, addr:u64, bytes:&[u8])->bool {
            let mut b=self.0.borrow_mut();
            let Some(dst)=b.get_mut(addr as usize..addr as usize+bytes.len()) else {return false};
            dst.copy_from_slice(bytes);
            true
        }
    }
    fn descriptor() -> [u8;0xc0] {
        let mut p=[0;0xc0];
        for (at,v) in [(0,0x10002u32),(4,10),(0x50,1),(0x54,48000),(0x58,960),
                       (0x60,0x100),(0x68,0x180),(0x70,0x1080),(0x78,0x1100),(0x88,240)] {
            p[at..at+4].copy_from_slice(&v.to_le_bytes());
        }
        p
    }
    #[test]
    fn wrap_and_reset_mono_aux() {
        let mem=Ram(RefCell::new(vec![0;0x2000]));
        let mut a=StreamAux::parse(&descriptor()).unwrap();
        for i in 0..8 {
            let pos=i%4*240;
            mem.write_aux(a.ret+128+pos*4,&(-72i32).to_le_bytes());
            let mut pcm=[31.0;240];
            a.process(&mem,&mut pcm);
            assert_eq!(pcm[0], if i<4 {0.0} else {-72.0});
            let b=mem.0.borrow();
            assert_eq!(i32_at(&b,0x180+pos as usize*4),31);
            for at in [0x144,0x10c0] {assert_eq!(u32_at(&b,at),((i+1)%4*240) as u32);}
            for at in [0x148,0x10c8] {assert_eq!(u32_at(&b,at),((i+1)*240) as u32);}
        }
        a.enabled=false;
        let mut pcm=[7.0;240];
        a.process(&mem,&mut pcm);
        assert_eq!(pcm,[7.0;240]);
        for at in [0x140,0x10c0] {assert_eq!(&mem.0.borrow()[at..at+12],&[0;12]);}
    }
    #[test]
    fn stereo_aux_wraps_planar_channels_together() {
        let mut p=descriptor();
        for (at,v) in [(4,13u32),(0x50,2),(0x58,1920),(0x70,0x1f80),(0x78,0x2000)] {
            p[at..at+4].copy_from_slice(&v.to_le_bytes());
        }
        assert!(StreamAux::parse(&p).is_none());
        p[0x21]=1;
        p[0x39]=1;
        let a=StreamAux::parse(&p).unwrap();
        let mem=Ram(RefCell::new(vec![0;0x3e00]));
        for i in 0..8 {
            let pos=i%4*1920;
            mem.write_aux(0x2000+pos,&123i32.to_le_bytes());
            mem.write_aux(0x2000+pos+960,&(-17i32).to_le_bytes());
            let mut pcm=[8.;480];
            pcm[240]=-9.;
            a.process(&mem,&mut pcm);
            let b=mem.0.borrow();
            assert_eq!(i32_at(&b,0x180+pos as usize),8);
            assert_eq!(i32_at(&b,0x180+pos as usize+960),-9);
            assert_eq!((pcm[0],pcm[240]),if i<4 {(0.,0.)}else{(123.,-17.)});
            assert_eq!(u32_at(&b,0x144),((i+1)%4*480) as u32);
            assert_eq!(u32_at(&b,0x1fc0),u32_at(&b,0x144));
        }
    }
    #[test]
    fn aux_guards_and_revision() {
        let p=descriptor();
        assert!(StreamAux::parse(&p[..0x90]).is_none());
        for at in [0,2,4,0x38,0x50,0x54,0x58,0x60,0x68,0x70,0x78,0x88] {
            let mut bad=p;
            bad[at]=255;
            assert!(StreamAux::parse(&bad).is_none());
        }
        let mut state=State::new(Sizes{sample_count:240,sample_rate:48000,revision:9,..Sizes::default()});
        state.note_effects(&p,1);
        assert_eq!(state.aux.len(),1);
        state.sizes.revision=11;
        state.note_effects(&p,1);
        assert!(state.aux.is_empty());
        let a=StreamAux::parse(&p).unwrap();
        for (at,v) in [(0x144,960u32),(0x10c0,1),(0x100,0xffff)] {
            let mem=Ram(RefCell::new(vec![0;0x2000]));
            mem.write_aux(at,&v.to_le_bytes());
            let before=mem.0.borrow().clone();
            let mut pcm=[1.0;240];
            a.process(&mem,&mut pcm);
            assert_eq!(*mem.0.borrow(),before);
            assert_eq!(pcm,[1.0;240]);
        }
    }
}
