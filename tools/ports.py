"""Local source adaptations for the pinned Kirikae checkout. No game data."""
from pathlib import Path
import hashlib
import shutil


def apply(root):
    kit = root / "local/kirikae/crates"
    original = root / "local/upstream"
    source = root / "native/ports"
    rt = kit / "rt/src"

    def edit(path, digest, replacements):
        pristine = original / path.relative_to(kit)
        if not pristine.exists():
            pristine.parent.mkdir(parents=True, exist_ok=True)
            if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
                raise ValueError(f"Unexpected Kirikae source {path}")
            shutil.copyfile(path, pristine)
        if hashlib.sha256(pristine.read_bytes()).hexdigest() != digest:
            raise ValueError(f"Unexpected original {path}")
        text = pristine.read_text(encoding="utf-8")
        for before, after in replacements:
            if text.count(before) != 1:
                raise ValueError(f"Missing or ambiguous marker {before!r} in {path}")
            text = text.replace(before, after)
        if text != path.read_text(encoding="utf-8"):
            path.write_text(text, encoding="utf-8", newline="\n")

    def port(name):
        return (source / (name + ".rs")).read_text(encoding="utf-8")

    # As for count_op, skip the shared histogram lock when only gathering
    # aggregate statistics. Otherwise timing itself serializes SIMD helpers.
    edit(rt / "prof.rs", "48df25dbc6a0228aeb978ce5c84a39bee7fbbc9a62f4d4bbfe30119942c4220f", [
        ("        if let Some(h) = &mut *SIMD_HIST.lock().unwrap() {",
         "        if SIMD_HIST_ON.load(Ordering::Relaxed) && let Some(h) = &mut *SIMD_HIST.lock().unwrap() {"),
    ])
    edit(rt / "display.rs", "9a9af588fbe6154e8e0e1cd8d14f9e42a19cc7c22bf172599f993b01a98a0e34", [
        ("        LONGEST.fetch_max((now - last).as_nanos() as u64, Ordering::Relaxed);", """        LONGEST.fetch_max((now - last).as_nanos() as u64, Ordering::Relaxed);
        if crate::env_var!("HOPES_FRAME_TIMES").is_some() {
            static WINDOW: Mutex<Vec<u64>> = Mutex::new(Vec::new());
            let mut samples = WINDOW.lock().unwrap();
            samples.push((now-last).as_micros() as u64);
            if samples.len()==180 {
                samples.sort_unstable();
                let duration=samples.iter().sum::<u64>() as f64;
                eprintln!("Three Hopes: frame {} last 180: {:.2} fps, p50/p95/p99/max us {}/{}/{}/{}",
                    FRAMES.load(Ordering::Relaxed),180e6/duration,samples[89],samples[170],samples[178],samples[179]);
                samples.clear();
            }
        }"""),
        ("pub enum Shown {", "pub(crate) mod display_settings {\n" + port("display_settings") + "\n}\npub enum Shown {\n    #[cfg(windows)] Reconfigure(display_settings::Settings),"),
        ("        set_window_size(window.inner_size());", """        #[cfg(windows)]
        recomp_menu::apply(&window, display_settings::Settings::load());
        set_window_size(window.inner_size());"""),
        ("        match shown {", """        match shown {
            #[cfg(windows)]
            Shown::Reconfigure(s) => if let Some(w)=&self.window {recomp_menu::apply(w,s);},"""),
        ("struct App {", "#[cfg(windows)]\npub(crate) mod recomp_menu {\n" + port("menu") + "\npub(crate) mod fps {\n"+port("fps")+"\n}\n}\nstruct App {"),
        ("                    crate::input::key(code, event.state.is_pressed());", """                    #[cfg(windows)]
                    if recomp_menu::typing(code,event.state.is_pressed(),event.text.as_deref()) || recomp_menu::keyboard(code,event.state.is_pressed(),event.repeat) {return}
                    crate::input::key(code, event.state.is_pressed());"""),
    ])
    start = "#[cfg(windows)]\nmod gamepad {"
    edit(rt / "input.rs", "b4547ef770cea3aace695e178f099021983c016bbbfdd62e8b77dac9f68717c8", [
        ("pub fn state() -> PadState {", """pub fn state() -> PadState {
    let pad=raw_state();
    #[cfg(windows)]
    if crate::display::recomp_menu::controller(pad) {return PadState::default()}
    pad
}
pub(crate) fn raw_state() -> PadState {"""),
        (start, "#[cfg(windows)]\nmod gamepad {\n" + port("gamepad") + "\n}\n#[cfg(any())]\nmod xinput_original {"),
    ])
    edit(rt / "services/vi.rs", "f1629d7c48b4c3c41efa92e08b3ee7c7c0f7031670da60b6cee8706a4f64c0cf", [
        ("        display::presented(p, frame.as_ref());", """        display::presented(p, frame.as_ref());
        #[cfg(windows)]
        if display::recomp_menu::requested() {
            display::recomp_menu::run(p,frame.or_else(||read_back(p)));
        }"""),
    ])
    edit(rt / "sched.rs","2bb642ca69ef333801214e3026cfd0c389dabda764e6f98929ad3c52eeb293ad",[
        ("pub fn yield_now(c: &mut Cpu) -> bool {", """pub fn yield_now(c: &mut Cpu) -> bool {
    #[cfg(windows)]
    if crate::display::recomp_menu::PAUSED.load(Ordering::Acquire) {
        let kernel=kernel_exit();
        while crate::display::recomp_menu::PAUSED.load(Ordering::Acquire) &&
            !c.process().sched.exiting.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(4));
        }
        if kernel {kernel_enter(c);}
    }"""),
    ])
    audio = rt / "services/audio"
    edit(audio / "mod.rs", "d747ed6fccc21f8703a1ae21f61ab09856efe2aea198977a84bbcda029f52f65", [
        ("            if !r.started.load(Ordering::Relaxed) {", """            #[cfg(windows)]
            if crate::display::recomp_menu::PAUSED.load(Ordering::Acquire) {continue}
            if !r.started.load(Ordering::Relaxed) {"""),
        ("        let (low, high) = (rate as usize / 25, rate as usize / 12);",
         """        // Limit already-mixed speech after a guest voice stop. Keep at
        // least two renderer periods in reserve for Windows audio callbacks.
        let low = (rate as usize / 50).max(2 * frame as usize);
        let high = (rate as usize / 30).max(low + frame as usize);"""),
    ])
    edit(audio / "mixer.rs", "4d7fa60232766ce9c7f22b899e584f91342df34736955e923b86627096e18d66", [
        ("            voice.data_source = u64_at(p, 0x48);", """            // A newly initialized stream may begin at any slot of the
            // four-entry ring. Subsequent descriptors can lag the DSP cursor.
            if is_new {voice.index=voice.base_index;}
            voice.data_source = u64_at(p, 0x48);"""),
        ("            self.buffers[slot].pending = false;", """            // Position and history belong to the flushed wave buffer.
            self.offset=0;
            self.loops=0;
            self.fraction=0.;
            self.history=Default::default();
            self.adpcm=Default::default();
            self.buffers[slot].pending = false;"""),
        ("        if !voice.in_use || voice.queued == 0 {","""        if !voice.in_use {return}
        if voice.queued==0 && (voice.play==Play::Stopping || voice.flush>0) {
            voice.prepare();
        }
        if voice.queued == 0 {"""),
        ("    fn pcm_voice_plays_through_the_final_mix_and_reports_consumption() {","""    fn stream_starts_at_advertised_ring_slot_and_stops_even_when_empty() {
        for i in 1..WAVE_BUFFERS {
            let mut s=State::new(sizes());
            graph(&mut s);
            let mem=Fake(HashMap::from([(BUFFER,vec![64;4000])]));
            let mut out=vec![0;VOICE_OUT];
            let mut frame=Vec::new();
            let mut v=voice(true,false,2000,0);
            v[0x60..0x60+WAVE_BUFFERS*WAVE_BUFFER_IN].rotate_right(i*WAVE_BUFFER_IN);
            put_u32(&mut v,0x40,i as u32);
            s.update_voices(&v,&mut out);
            s.render(&mem,&mut frame);
            assert_eq!(s.voices[0].played,240);
            assert!(frame.iter().any(|p|p[0]!=0.0));
            let mut stop=voice(false,true,2000,1);
            put_u32(&mut stop,0x3c,0);
            s.update_voices(&stop,&mut out);
            s.render(&mem,&mut frame);
            assert!(s.voices[0].valid.iter().all(|v|!*v));
            assert_eq!(s.voices[0].offset,0);
        }
    }

    #[test]
    fn pcm_voice_plays_through_the_final_mix_and_reports_consumption() {"""),
        ("pub trait Mem {", """pub trait Mem {
    fn write_aux(&self, _addr: u64, _bytes: &[u8]) -> bool { false }"""),
        ("impl Mem for crate::mem::GuestMemory {", """impl Mem for crate::mem::GuestMemory {
    fn write_aux(&self, addr: u64, bytes: &[u8]) -> bool { self.write(addr, bytes) }"""),
        ("pub struct State {", port("stream_aux") + "\npub struct State {\n    aux: Vec<StreamAux>,"),
        ("            voices: vec![Voice::default(); sizes.voices],",
         "            aux: Vec::new(),\n            voices: vec![Voice::default(); sizes.voices],"),
        ("pub fn note_effects(&self, d: &[u8], count: usize) {", """pub fn note_effects(&mut self, d: &[u8], count: usize) {
        self.aux.clear();
        if self.sizes.revision == 9 && self.sizes.sample_count == 240 && self.sizes.sample_rate == 48000
            && count.checked_mul(0xc0) == Some(d.len()) {
            self.aux.extend(d.chunks_exact(0xc0).filter_map(StreamAux::parse));
        }"""),
        ('trace_once(format!("audio: effect {i} type {kind} enabled {enabled} (passed through)"));',
         '''let path = if size == 0xc0 && let Some(a)=StreamAux::parse(&d[i*size..(i+1)*size])
                    && self.aux.iter().any(|b| b.send == a.send) {
                    if a.channels==2 {"stereo aux"} else {"mono aux"}
                } else { "passed through" };
                trace_once(format!("audio: effect {i} type {kind} enabled {enabled} ({path})"));'''),
        ("        self.render_mixes();", """        for a in &self.aux {
            if let Some(m) = self.mixes.get(a.mix).filter(|m| m.used && m.buffer_count == 6)
                && let Some(samples) = self.buffers.get_mut(m.offset*n..(m.offset+a.channels)*n) {
                a.process(mem, samples);
            }
        }
        self.render_mixes();"""),
        ("    fn stopping_a_voice_drops_its_queued_buffers() {", """    fn stopped_speech_is_silent_on_the_next_mix() {
        let mut s = State::new(sizes());
        graph(&mut s);
        let mem = Fake(HashMap::from([(BUFFER, vec![64; 4000])]));
        let mut out = vec![0u8; VOICE_OUT];
        let mut frame = Vec::new();
        s.update_voices(&voice(true, false, 2000, 0), &mut out);
        s.render(&mem, &mut frame);
        assert!(frame.iter().any(|p| p[0] != 0.0));
        s.update_voices(&voice(false, true, 2000, 1), &mut out);
        s.render(&mem, &mut frame);
        assert!(frame.iter().all(|p| *p == [0.0; 2]));
    }

    #[test]
    fn stopping_a_voice_drops_its_queued_buffers() {"""),
    ])
    # Forward the configuration and work buffers only for the keyboard applet.
    marker = "pub trait Service: Send + Sync {"
    edit(rt / "services/mod.rs", "a30a10478e08f9e23abcb6af342ecb5118136aa5ada5e354d6b80233f0224aad", [
        (marker, marker + """
    fn applet_bytes(&self, _c: &Cpu) -> Option<Vec<u8>> { None }
    fn applet_input(&self, _c: &Cpu, _source: &dyn Service) {}"""),
    ])
    marker = "    let mut reply = object.call(c, req);"
    edit(rt / "ipc.rs", "75007e1ccaac3f2043b5f2103540e4fd14e45413ea7af2b6a6348efe927d9c64", [
        (marker, """    if req.cmd == 100 && let Some(session) = domain {
        for id in &req.objects {
            if let Some(source) = session.domain_object(*id) {
                object.applet_input(c, source.as_ref());
            }
        }
    }
""" + marker),
    ])
    am = rt / "services/am"
    marker = "impl Service for Storage {"
    edit(am / "storage.rs", "56a4e0f6ffd2f11a10426941a044805f1e65bfce9c17cf4cd7cc0780ceb87437", [
        (marker, marker + """
    fn applet_bytes(&self, c: &Cpu) -> Option<Vec<u8>> {
        match &self.backing {
            Backing::Bytes { bytes: Bytes::Owned(b), .. } =>
                Some(b.lock().unwrap().iter().take(0x10000).copied().collect()),
            Backing::Bytes { bytes: Bytes::Mapped { addr, size }, .. } |
            Backing::Handle { object: KObject::TransferMemory { addr, size }, .. } =>
                c.process().memory.read(*addr, (*size).min(0x10000)).map(|s| s.to_vec()),
            _ => None,
        }
    }"""),
    ])
    marker = "impl Service for LibraryAppletAccessor {"
    keyboard = """            APPLET_SOFTWARE_KEYBOARD => {
                let mut out = vec![0u8; KEYBOARD_OUTPUT_SIZE];
                for (i, unit) in KEYBOARD_TEXT.encode_utf16().enumerate() {
                    out[4 + i * 2..6 + i * 2].copy_from_slice(&unit.to_le_bytes());
                }
                Some(out)
            }"""
    edit(am / "library.rs", "e88b6aff59e7d3f8a7f5ca9088e02c3f953aee9be1d30a96f0c9261096b0fda2", [
        ("struct LibraryAppletAccessor {", "mod keyboard {\n" + port("keyboard") +
         "\n}\nstruct LibraryAppletAccessor {\n    keyboard: keyboard::Keyboard,"),
        ("            state_event: p.create_event(false),",
         "            keyboard: Default::default(),\n            state_event: p.create_event(false),"),
        (marker, marker + """
    fn applet_input(&self, c: &Cpu, source: &dyn Service) {
        if self.id == APPLET_SOFTWARE_KEYBOARD && let Some(bytes) = source.applet_bytes(c) {
            self.keyboard.push(bytes);
        }
    }"""),
        ("fn output(&self) -> Option<Vec<u8>>", "fn output(&self, process:&crate::process::Process) -> Option<Vec<u8>>"),
        ("if let Some(bytes) = self.output() {","if let Some(bytes) = self.output(p) {"),
        (keyboard, "            APPLET_SOFTWARE_KEYBOARD => Some(self.keyboard.output(process)),"),
        ('const KEYBOARD_TEXT: &str = "Kirikae";', ''),
        ("const KEYBOARD_OUTPUT_SIZE:", "#[cfg(test)]\nconst KEYBOARD_OUTPUT_SIZE:"),
        ("""let expected: Vec<u8> = KEYBOARD_TEXT
                    .encode_utf16()
                    .flat_map(|u| u.to_le_bytes())
                    .collect();
                text = u64::from(bytes[4..4 + expected.len()] == expected);""",
         "text = u64::from(bytes[4..].iter().all(|b| *b == 0));"),
        ("                0x7d8,\n                0,", "                0x7d8,\n                1,"),
    ])
    marker = "    fn tlds(&mut self, i: &Insn) -> R {"
    edit(kit / "maxwell/src/translate.rs", "79851b197b3c7930fe80b5cbc5e84e6e7ec6fc45426457319c533753d71b61a2", [
        ("    brx: BTreeMap<u32, Vec<u32>>,", "    leaves: BTreeMap<u32, Vec<Insn>>,\n    brx: BTreeMap<u32, Vec<u32>>,"),
        ("            brx: BTreeMap::new(),", "            leaves: BTreeMap::new(),\n            brx: BTreeMap::new(),"),
        ("    t.brx = program.brx.clone();", """    t.brx = program.brx.clone();
    if opts.stage == Stage::Compute {
        for (&pc, op) in &program.insns {
            if op.name() == "cal" && op.bits(0,20)==0x40 {
                let dest = op.branch_target(pc);
                if !t.leaves.contains_key(&dest) && let Some(ops) = compute_leaf(code, dest) {
                    t.leaves.insert(dest, ops);
                }
            }
        }
    }"""),
        ('            "brx" => self.brx(pc, i),', '''            "brx" => self.brx(pc, i),
            "cal" if i.bits(0,20)==0x40 => {
                let dest = i.branch_target(pc);
                if let Some(body) = self.leaves.get(&dest).cloned() {
                    for op in body { self.insn(pc, &op)?; }
                } else {
                    self.unsupported.push("cal");
                }
                Ok(())
            }'''),
        ("        let mut sources = vec![def.ra()];", """        // Follow an address spilled to a per-thread shared-memory slot.
        // Require a single matching unconditional scalar store, a stable base
        // register, and an unambiguous storage descriptor for the whole shader.
        if def.op.value == 0xef48000000000000 && self.opts.stage == Stage::Compute {
            if def.ra()==RZ || def.guard()!=(PT,false) || Self::word_count(def)!=Some(1) {
                return None;
            }
            let mut stores=self.insns.range(..def_pc).filter(|(_,s)|s.op.value==0xef58000000000000
                && s.ra()==def.ra() && s.bits(20,24)==def.bits(20,24));
            let (&at,s)=stores.next()?;
            if stores.next().is_some() || s.guard()!=(PT,false) || Self::word_count(s)!=Some(1)
                || self.insns.range(at..def_pc).any(|(_,op)|op.rd()==def.ra() && !NO_RD.contains(&op.name())) {
                return None;
            }
            let offset=self.storage_source(at,s.rd(),depth-1)?;
            let ambiguous=self.insns.values().any(|op| {
                if op.form()!=Form::Cbuf {return false}
                let (cb,o)=op.cbuf();
                cb==0 && window.contains(&o) && o%16==0 && o!=offset
            });
            return (!ambiguous).then_some(offset);
        }
        let mut sources = vec![def.ra()];"""),
        ("    shader.spirv = t.b.module().assemble();", """    // rspirv interns identical array and block types across buffer slots.
    // Each layout decoration must appear just once per type.
    let mut module=t.b.module();
    let mut unique=std::collections::HashSet::new();
    module.annotations.retain(|op|unique.insert(op.clone()));
    shader.spirv=module.assemble();"""),
        ("            let mut c = self.cast_i(c)?;\n            if let Some(packed) = offset {", """            let mut c = self.cast_i(c)?;
            // Only pixel-aligned deferred inputs rebound at host size use
            // physical fragment coordinates. Leave material fetches alone.
            if self.opts.stage==Stage::Fragment && self.opts.scene_coordinates && dim==TexDim::D2 &&
                k<2 && matches!(handle,8|10|12|14|16|18|20|22|24) {
                let f=self.scene_param(3)?;
                let mask=self.cast_u(f)?;
                let (bit,zero)=(self.u(1<<handle),self.u(0));
                let m=self.b.bitwise_and(self.t.u32,None,mask,bit)?;
                let yes=self.b.i_not_equal(self.t.bool,None,m,zero)?;
                let var=self.builtin(BuiltIn::FragCoord,self.t.v4f,false);
                let raw=self.component(var,Kind::Float,StorageClass::Input,k as u32)?;
                let raw=self.cast_f(raw)?;
                let pos=self.b.convert_f_to_s(i32t,None,raw)?;
                c=self.b.select(i32t,None,yes,pos,c)?;
            }
            if let Some(packed) = offset {"""),
        ("    pub exact_texel_rounding: bool,", "    pub soft_shadows: bool,\n    pub scene_coordinates: bool,\n    pub exact_texel_rounding: bool,"),
        ("            exact_texel_rounding: false,", "            soft_shadows:false,\n            scene_coordinates: false,\n            exact_texel_rounding: false,"),
        ("""            let v = if explicit {
                self.b.image_sample_dref_explicit_lod(self.t.f32, None, image, coord, df, ops.unwrap(), extra)?
            } else {
                self.b.image_sample_dref_implicit_lod(self.t.f32, None, image, coord, df, ops, extra)?
            };""", """            let mut tap=|delta:Option<(i32,i32)>|->R<Word>{
                let mut args=extra.clone();
                let mut flags=ops;
                if let Some((x,y))=delta {
                    let ty=self.b.type_vector(self.t.i32,2);
                    let pair=[x,y].map(|n|self.b.constant_bit32(self.t.i32,n as u32));
                    args.push(Operand::IdRef(self.b.constant_composite(ty,pair)));
                    flags=Some(flags.unwrap_or_else(ImageOperands::empty)|ImageOperands::CONST_OFFSET);
                }
                Ok(if explicit {
                    self.b.image_sample_dref_explicit_lod(self.t.f32,None,image,coord,df,flags.unwrap(),args)?
                }else{
                    self.b.image_sample_dref_implicit_lod(self.t.f32,None,image,coord,df,flags,args)?
                })
            };
            let center=tap(None)?;
            let v=if self.opts.soft_shadows && matches!(handle,8|12) && dim==TexDim::D2 && !array {
                let taps=[tap(Some((-1,0)))?,tap(Some((1,0)))?,tap(Some((0,-1)))?,tap(Some((0,1)))?];
                let mut sum=center;
                for t in taps {sum=self.b.f_add(self.t.f32,None,sum,t)?;}
                let weight=self.f(0.2);
                self.b.f_mul(self.t.f32,None,sum,weight)?
            }else{center};"""),
        ("    subgroups: bool,", "    budget: Word,\n    scene_params: Option<Word>,\n    subgroups: bool,"),
        ("            subgroups: false,", "            budget: 0,\n            scene_params: None,\n            subgroups: false,"),
        ("        self.pc_var = Some(pc_var);", """        self.pc_var = Some(pc_var);
        self.budget = self.b.variable(self.t.fn_u32, None, StorageClass::Function, None);"""),
        ("    fn attribute_read(&mut self, addr: u32, _output: bool) -> R<Word> {", """    fn scene_param(&mut self, channel:u32) -> R<Word> {
        let var = if let Some(var)=self.scene_params { var } else {
            let block=self.b.type_struct([self.t.v4f]);
            self.b.decorate(block,Decoration::Block,[]);
            self.b.member_decorate(block,0,Decoration::Offset,[Operand::LiteralBit32(0)]);
            let ty=self.b.type_pointer(None,StorageClass::PushConstant,block);
            let var=self.global(ty,StorageClass::PushConstant);
            self.scene_params=Some(var);
            var
        };
        let ty=self.b.type_pointer(None,StorageClass::PushConstant,self.t.f32);
        let (zero,index)=(self.u(0),self.u(channel));
        let ptr=self.b.access_chain(ty,None,var,[zero,index])?;
        Ok(self.b.load(self.t.f32,None,ptr,None,[])?)
    }

    fn guest_frag_coord(&mut self,var:Word,index:u32)->R<Word> {
        let v=self.component(var,Kind::Float,StorageClass::Input,index)?;
        if !self.opts.scene_coordinates || index>=2 {return Ok(v)}
        let f=self.cast_f(v)?;
        let ratio=self.scene_param(index+1)?;
        let scaled=self.b.f_mul(self.t.f32,None,f,ratio)?;
        self.exact(scaled);
        self.cast_u(scaled)
    }

    fn attribute_read(&mut self, addr: u32, _output: bool) -> R<Word> {"""),
        ("self.component(var, Kind::Float, StorageClass::Input, (addr - attr::POSITION) / 4)\n", "self.guest_frag_coord(var,(addr - attr::POSITION)/4)\n"),
        ("self.component(var, Kind::Float, StorageClass::Input, (addr - attr::POSITION) / 4)?", "self.guest_frag_coord(var,(addr - attr::POSITION)/4)?"),
        ("        if self.opts.stage == Stage::Vertex && (self.opts.depth_transform", """        if self.opts.stage == Stage::Vertex && self.opts.scene_coordinates {
            let size=self.builtin(BuiltIn::PointSize,self.t.f32,true);
            let one=self.f(1.);
            self.b.store(size,one,None,[])?;
            let position=self.builtin(BuiltIn::Position,self.t.v4f,true);
            let ty=self.b.type_pointer(None,StorageClass::Output,self.t.f32);
            let zero=self.u(0);
            let ptr=self.b.access_chain(ty,None,position,[zero])?;
            let x=self.b.load(self.t.f32,None,ptr,None,[])?;
            let scale=self.scene_param(0)?;
            let x=self.b.f_mul(self.t.f32,None,x,scale)?;
            self.b.store(ptr,x,None,[])?;
        }
        if self.opts.stage == Stage::Vertex && (self.opts.depth_transform"""),
        ("impl<'a> Translator<'a> {", port("compute_leaf") + """\n#[test]
fn workgroup_barrier_is_outside_the_dispatch_loop() {
    use rspirv::spirv::Op;
    // A synthetic conditional back edge, then a whole-workgroup barrier and EXIT.
    let mut code = vec![0; sph::SIZE];
    for word in [0u64, 0xe2400fffff80000f, 0xf0a81b8000070000, 0xe30000000007000f] {
        code.extend(word.to_le_bytes());
    }
    let opts = Options::new(Stage::Compute, 0);
    let shader = translate(&code, &opts, &NoEnv).unwrap();
    let module = rspirv::dr::load_words(shader.spirv).unwrap();
    let flow: Vec<_> = module.all_inst_iter().map(|i| i.class.opcode)
        .filter(|op| matches!(op, Op::LoopMerge | Op::ControlBarrier)).collect();
    assert_eq!(flow, [Op::LoopMerge, Op::ControlBarrier, Op::LoopMerge]);
    assert_eq!(module.all_inst_iter().filter(|i| i.class.opcode==Op::ISub).count(),2);
    // A branch over the barrier cannot use this transformation.
    code[sph::SIZE+8..sph::SIZE+16].copy_from_slice(&0xe24000000080000fu64.to_le_bytes());
    assert!(Translator::barrier_phases(&cfg::scan(&code[sph::SIZE..])).is_none());
}

impl<'a> Translator<'a> {"""),
        ("        let blocks = program.blocks();", """        let phases = (self.opts.stage == Stage::Compute).then(|| Self::barrier_phases(program)).flatten();
        if self.opts.stage==Stage::Compute && phases.is_none() && program.insns.values().any(|i|i.name()=="bar") {
            self.unsupported.push("nonuniform workgroup barrier");
        }
        let blocks = phases.as_ref().unwrap_or(program).blocks();"""),
        ("        if program.forward_only(STACK_DEPTH as usize) {", port("barriers") + """
        if program.forward_only(STACK_DEPTH as usize) {"""),
        ("        let (header, body, cont, merge) = (self.b.id(), self.b.id(), self.b.id(), self.b.id());",
         """        self.dispatch_range(pc_var, blocks, 0)
    }

    fn dispatch_range(&mut self, pc_var: Word, blocks: &[(u32, Vec<(u32, Insn)>)], start: usize) -> R {
        // Bound translated back edges, including loops with a guest-supplied
        // trip count. Reset the per-invocation counter at each barrier.
        let limit=self.u(if self.opts.stage==Stage::Compute {8192} else {2048});
        self.b.store(self.budget,limit,None,[])?;
        let (header, body, cont, merge) = (self.b.id(), self.b.id(), self.b.id(), self.b.id());"""),
        ("Operand::LiteralBit32(k as u32), l", "Operand::LiteralBit32((start + k) as u32), l"),
        ("""        let exit = self.u(EXIT_BLOCK);
        let more = self.b.i_not_equal(self.t.bool, None, pc, exit)?;""", """        let end = self.u((start + blocks.len()) as u32);
        let first = self.u(start as u32);
        let lower = self.b.u_greater_than_equal(self.t.bool, None, pc, first)?;
        let upper = self.b.u_less_than(self.t.bool, None, pc, end)?;
        let in_range=self.b.logical_and(self.t.bool, None, lower, upper)?;
        let left=self.b.load(self.t.u32,None,self.budget,None,[])?;
        let one=self.u(1);
        let next=self.b.i_sub(self.t.u32,None,left,one)?;
        self.b.store(self.budget,next,None,[])?;
        let remaining=self.b.u_greater_than(self.t.bool,None,left,one)?;
        let more=self.b.logical_and(self.t.bool,None,in_range,remaining)?;"""),
        ('            "tlds" => self.tlds(i),', '            "tld" => self.hopes_tld(i),\n            "tlds" => self.tlds(i),'),
        (marker, port("tld") + "\n" + marker),
        ("""                dim = TexDim::D1;
                vec![self.r(ra)?]""", """                // Flatten the game's TLDS.LZ buffer reads into 4096-wide
                // rows to address buffers larger than Vulkan's 1D limit.
                let index = self.r(ra)?;
                let mask = self.u(4095);
                let shift = self.u(12);
                vec![self.b.bitwise_and(self.t.u32, None, index, mask)?,
                     self.b.shift_right_logical(self.t.u32, None, index, shift)?]"""),
    ])
    edit(rt / "gpu/threed.rs", "1a1a0c85234922f9a0eacba3124f8a70c78a89e62397df40a0bf159067100002", [
        ("    pub draw: DrawTracker,", "    pub draw: DrawTracker,\n    pub(super) instances: Instances,"),
        ("                    let cbs = e.threed.constant_buffers;\n                    self.draw(mem, &e.regs[&super::CLASS_3D], &cbs, draw);",
         "                    self.indexed_instance(mem,e,draw);"),
        ("; 5], mut draw: Draw) {", """; 5], draw: Draw) {
        self.draw_many(mem,regs,cbs,draw,1);
    }
    fn draw_many(&self,mem:&GuestMemory,regs:&[u32],cbs:&[[Option<(u64,u32)>;CB_SLOTS];5],mut draw:Draw,instances:u32) {"""),
        ("self.stats.draws.fetch_add(1,", "self.stats.draws.fetch_add(instances as u64,"),
        ("r.draw(self, mem, regs, cbs, draw)", "r.draw(self, mem, regs, cbs, draw, instances)"),
        ("pub struct PendingMacro {",port("instances")+"\npub struct PendingMacro {"),
    ])
    edit(rt / "gpu/mod.rs", "30a2e01af4d6d8b269bea655b4494e3e1cef3f13ec8152e1ec28aaf3c25b96c3", [
        ("        self.flush_cb_upload(mem, eng);\n    }","        self.flush_instances(mem,eng);\n        self.flush_cb_upload(mem, eng);\n    }"),
        ("        let class = eng.classes[sub as usize];\n        if !eng.cb_upload", """        let class = eng.classes[sub as usize];
        if class!=CLASS_3D || !matches!(m,threed::reg::BEGIN|threed::reg::DRAW_INDEX_BUFFER|threed::reg::END) {
            self.flush_instances(mem,eng);
        }
        if !eng.cb_upload"""),
        ("        mem.read(self.translate(va)?, len)", """        // A contiguous GPU texture may span several guest allocations.
        va.checked_add(len)?;
        if len == 0 { return Some(Vec::new()); }
        let pieces = self.pieces(va, len)?;
        if let [(cpu, n)] = pieces.as_slice() {
            return mem.read(*cpu, *n);
        }
        let mut data = Vec::new();
        data.try_reserve_exact(len as usize).ok()?;
        for (cpu, n) in pieces {
            data.extend_from_slice(mem.bytes(cpu, n)?);
        }
        Some(data)"""),
        ("        assert!(!gpu.write(&mem, 0x5_0000_1ff0, &[0xaa; 0x20]));", """        assert!(!gpu.write(&mem, 0x5_0000_1ff0, &[0xaa; 0x20]));
        assert!(mem.write(0x2000_0000, &[0xbb; 16]));
        let data = gpu.read(&mem, 0x5_0000_0ff0, 32).unwrap();
        assert_eq!(&data[..16], &[0xaa; 16]);
        assert_eq!(&data[16..], &[0xbb; 16]);
        assert!(gpu.read(&mem, 0x5_0000_1ff0, 32).is_none());"""),
    ])
    # NVIDIA clb097tex.h: the buffer header has a byte address and
    # split width. NVB097_TEXSAMP2 is word two, not word three.
    edit(rt / "gpu/tic.rs", "01fd6720bfea6911f41709b196baf42ac17e8f723d8f940d62dfb86f099fb307", [
        ("    let address = match layout {", """    let address = match layout {
        Layout::Buffer => w[1] as u64 | (bits(w, 64, 16) as u64) << 32,"""),
        ("        width: bits(w, 128, 16) + 1,", """        width: if layout == Layout::Buffer {
            (bits(w, 96, 16) << 16 | bits(w, 128, 16)).saturating_add(1)
        } else { bits(w, 128, 16) + 1 },"""),
        ("min_lod: bits(w, 96, 12)", "min_lod: bits(w, 64, 12)"),
        ("max_lod: bits(w, 108, 12)", "max_lod: bits(w, 76, 12)"),
        ("    fn block_linear_header() {", """    fn full_texel_buffer_range() {
        let w = [0, 0x05466764, 2, 6, (6 << 23) | 0x5a3f, 0, 0, 0];
        let h = texture_header(&w);
        assert_eq!(h.address, 0x205466764);
        assert_eq!(h.width * 4, 0x196900);
    }

    #[test]
    fn sampler_lod_clamps() {
        let s = sampler(&[0, 0, (0xf00 << 12) | 0x180, 0, 0, 0, 0, 0]);
        assert_eq!((s.min_lod, s.max_lod), (384, 3840));
    }

    #[test]
    fn block_linear_header() {"""),
    ])
    vk = rt / "gpu/vulkan"
    for name, digest in [
        ("edge.spv","a8cb26ffb6df26359a2d25657559ccb7361f73c47ab305c6b7cb35fbe3298ede"),
        ("edge_high.spv","fb6b386d82c400376d781a365c6c2e5f8ebc00bfbfedfbd1e3a45ad04ca4c12d"),
        ("fxaa.spv","b3707e19f38a5fac83b230fd33f8add5714159aed5f43048e4f8828cb13c9251"),
        ("indirect.comp.spv","8565fe532e22bf2ceb0134bb584f7546cd8dcdfeb7597586f44b4fdffddc3a31"),
        ("bounce.spv","2f7336a316553561bfba7660cc165237f2ad614b52f06652759d6da845babb8f"),
        ("outline.comp.spv","3931dbfba717f8912c8de3e8028998ee5fe6e09c2252aaab9b439800ee18b94a"),
        ("easu.spv", "bdd7918b236ae737a989eeb5e840dee6cea9f291ddfdaca25499a5373763b76d"),
        ("rcas.spv", "60a61619d87ef0214ae8f816e1db04adc0da7204464e2b990cb964bab4245d0d"),
        ("depth.vert.spv", "9302f1b4f15fb2f52d20a0ce5d4bb66fdd98f8c6e4dfc330c1da077ae6ede8e9"),
        ("depth.frag.spv", "840660dba4cc847d321a7c7b774bb7c53cb1e278a72bc0f9908a74ebae625807"),
        ("hdr.comp.spv", "f48823def8d24223a2b107f39fbd293b2e8867fcb84e7a1a867f65c73bcdbb6c"),
        ("license.txt", "db089274ce766da70f5b7d791029c3486f9f9e27c8c79c652689603d3192e802"),
    ]:
        path = root / "local/fsr" / name
        if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f"Missing or unexpected {name}. Run python tools/fsr.py")
    edit(vk / "mod.rs", "fd5d4f12fba1e744659a02b307116d7eb88f3d5e0a6f0f46cb7791b900b41b09", [
        ("""    for c in data.chunks(8) {
        let mut w = [0u8; 8];
        w[..c.len()].copy_from_slice(c);""","""    let (whole,tail)=data.as_chunks::<8>();
    for w in whole {
        h=(h^u64::from_le_bytes(*w)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    if !tail.is_empty() {
        let mut w=[0u8;8];
        w[..tail.len()].copy_from_slice(tail);"""),
        ("        let supported = unsafe { instance.get_physical_device_features(physical) };","""        let supported = unsafe { instance.get_physical_device_features(physical) };
        crate::display::display_settings::AF_LIMIT.store(if supported.sampler_anisotropy==vk::TRUE {
            props.limits.max_sampler_anisotropy.min(16.) as u32
        } else {1},std::sync::atomic::Ordering::Release);"""),
        ("    limits: vk::PhysicalDeviceLimits,", "    limits: vk::PhysicalDeviceLimits,\n    max_push: usize,"),
        ("            limits: props.limits,", "            limits: props.limits,\n            max_push,"),
        ("        if push_supported {", """        let mut max_push=0;
        if push_supported {
            let mut limits=vk::PhysicalDevicePushDescriptorPropertiesKHR::default();
            unsafe {instance.get_physical_device_properties2(physical,
                &mut vk::PhysicalDeviceProperties2::default().push_next(&mut limits))};
            max_push=limits.max_push_descriptors as usize;"""),
        ("        let sizes = [\n            vk::DescriptorPoolSize", """        let sizes = [
            vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_IMAGE, descriptor_count: 4096 },
            vk::DescriptorPoolSize"""),
        ("            instance_extensions.extend(platforms.iter().map(|n| n.as_ptr()));", """            instance_extensions.extend(platforms.iter().map(|n| n.as_ptr()));
            if instance_has(ash::ext::swapchain_colorspace::NAME) {
                instance_extensions.push(ash::ext::swapchain_colorspace::NAME.as_ptr());
            }"""),
        ("mod present;", "mod present;\nmod hdr {\n" + port("hdr") + "\n}\n#[cfg(windows)] mod hdr_monitor {\n" + port("hdr_monitor") + "\n}\nmod fsr {\n" + port("fsr") + "\n}\nmod scene {\n" + port("scene") + "\n" + port("depth") + "\n}"),
        ("    swapchain: Option<Swapchain>,", "    swapchain: Option<Swapchain>,\n    hdr: hdr::Output,\n    upscaler: fsr::Upscaler,\n    scene: scene::Scene,"),
        ("            swapchain: None,", "            swapchain: None,\n            hdr: Default::default(),\n            upscaler: Default::default(),\n            scene: Default::default(),"),
        ("            d.destroy_pipeline_cache(self.pipeline_cache, None);", """            for p in self.upscaler.stages.drain(..) { d.destroy_pipeline(p,None); }
            if let Some(p)=self.scene.filter {d.destroy_pipeline(p,None);}
            if let Some(p)=self.hdr.pipeline {d.destroy_pipeline(p,None);}
            d.destroy_pipeline_cache(self.pipeline_cache, None);"""),
        ("unsafe { Self::create().map_err(|e| format!(\"{e:?}\")) }", """let mut renderer = unsafe { Self::create().map_err(|e| format!("{e:?}"))? };
        if !crate::display::headless() { renderer.prepare_fsr(); renderer.prepare_hdr(); }
        Ok(renderer)"""),
        ("        let features = vk::PhysicalDeviceFeatures::default()", """        let mut caps = vk::PhysicalDeviceVulkan13Features::default();
        unsafe { instance.get_physical_device_features2(physical,
            &mut vk::PhysicalDeviceFeatures2::default().push_next(&mut caps)) };
        // Bound accesses in translated shader code to the descriptor range.
        let features = vk::PhysicalDeviceFeatures::default()
            .robust_buffer_access(supported.robust_buffer_access == vk::TRUE)
            .image_cube_array(supported.image_cube_array == vk::TRUE)"""),
        ("::default().dynamic_rendering(true);", "::default().dynamic_rendering(true).robust_image_access(caps.robust_image_access == vk::TRUE);"),
    ])
    edit(vk / "present.rs", "6307509714557b1dd7dd535ace798f1531c2d371c464739fa426aafd6ec6d536", [
        ("        let source = self.images[&key].image;", """        let source = self.images[&key].image;
        #[cfg(windows)]
        let panel = {
            let format=self.swapchain.as_ref().unwrap().format;
            let rgba=matches!(format,vk::Format::R8G8B8A8_SRGB|vk::Format::R8G8B8A8_UNORM);
            crate::display::recomp_menu::fps::frame(settings,extent.width,extent.height,dx,
                format==super::hdr::FORMAT,rgba,guest_cpu==PRESENT,|bytes,x,y,w,spans|{
                let stride=if format==super::hdr::FORMAT {8}else{4};
                // In a cleared pillarbox, all empty pixels already match black.
                if x+w<=dx || x>=extent.width-dx {
                    let height=bytes.len() as u32/w/stride as u32;
                    return self.ring_copy(bytes,16).map(|offset|vec![vk::BufferImageCopy::default()
                        .buffer_offset(offset).image_subresource(sub)
                        .image_offset(vk::Offset3D{x:x as i32,y:y as i32,z:0})
                        .image_extent(vk::Extent3D{width:w,height,depth:1})]);
                }
                self.ring_copy(bytes,16).map(|offset|spans.iter().map(|&(left,row,len)|vk::BufferImageCopy::default()
                    .buffer_offset(offset+u64::from(row*w+left)*stride).image_subresource(sub)
                    .image_offset(vk::Offset3D{x:(x+left) as i32,y:(y+row) as i32,z:0})
                    .image_extent(vk::Extent3D{width:len,height:1,depth:1})).collect::<Vec<_>>())
            })
        };"""),
        ("            if let Some(buffer) = readback {", """            #[cfg(windows)]
            if let Some(copy)=panel.filter(|v|!v.is_empty()) {
                let order=[vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
                d.cmd_pipeline_barrier(self.cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::TRANSFER,vk::DependencyFlags::empty(),&order,&[],&[]);
                d.cmd_copy_buffer_to_image(self.cmd,self.ring.buffer,target,vk::ImageLayout::TRANSFER_DST_OPTIMAL,&copy);
            }
            if let Some(buffer) = readback {"""),
        ("        let srgb = matches!(key.format,", """        self.resolve_scene();
        let settings = crate::display::display_settings::Settings::current();
        let wide=if key.cpu==PRESENT {width*9>height*16} else {
            let wide=std::mem::take(&mut self.scene.wide) || self.scene.flat_ui==Some(key.cpu);
            crate::display::display_settings::LAST_WIDE.store(wide,std::sync::atomic::Ordering::Release);
            wide
        };
        self.scene.composite=None;
        self.scene.flat_ui=None;
        self.scene.lighting=None;
        self.scene.graded=None;
        self.upscaler.pending=None;
        self.upscaler.depth=None;
        let (key,width,height)=if let Some(full)=self.scene.full_output(key,self.images[&key].stamp,settings.extent()) {
            (full,full.width,full.height)
        } else {(key,width,height)};
        if crate::env_var!("KIRIKAE_STATS").is_some() && self.stats.presents.is_multiple_of(60) {
            eprintln!("Three Hopes: output {}x{} wide={wide} at {}",width,height,self.stats.presents);
        }
        let srgb = matches!(key.format,"""),
        ("        let (key,width,height)=if let Some(full)", "        let guest_cpu=key.cpu;\n        let (key,width,height)=if let Some(full)"),
        ("let dump = crate::env_var!(\"KIRIKAE_PRESENT_DUMP\").filter(|_| self.stats.presents.is_multiple_of(60));",
         """let hdr=self.hdr_frame(key,guest_cpu);
        self.hdr.requested=hdr.is_some();
        let dump = crate::env_var!("KIRIKAE_PRESENT_DUMP").filter(|_| self.stats.presents.is_multiple_of(60) ||
            crate::display::display_settings::Hdr::output().1!=0);"""),
        ("        let readback = match (&dump, &self.swapchain) {", """        let previous_extent=self.swapchain.as_ref().map(|s|(s.extent,s.format));
        let readback = match (&dump, &self.swapchain) {"""),
        ("sc.extent.height as u64 * 4","sc.extent.height as u64 * if sc.format==super::hdr::FORMAT {8}else{4}"),
        ("sc.readable && sc.extent == extent","sc.readable && previous_extent == Some((extent,sc.format))"),
        ("        let (target, extent, done)", """        let key=if sc.format==super::hdr::FORMAT {hdr.expect("scRGB requires converted pixels")} else {key};
        let (target, extent, done)"""),
        ("(extent.width * extent.height * 4) as usize", "extent.width as usize * extent.height as usize * if format==super::hdr::FORMAT {8}else{4}"),
        ("if let Some(pixels) = decode_pixels(format, bytes) {", """let pixels=if format==super::hdr::FORMAT {Some(super::hdr::preview(bytes,extent))}else{decode_pixels(format,bytes)};
                if let Some(pixels) = pixels {"""),
        ("sc.extent == extent && sc.srgb == srgb", """sc.extent == extent && (sc.format==super::hdr::FORMAT)==self.hdr.requested
            && (self.hdr.requested || sc.srgb == srgb)"""),
        ("""        let format = wanted
            .iter()
            .find_map(|w| formats.iter().find(|f| f.format == *w))
            .or_else(|| formats.iter().find(|f| blit_dst(f.format)))
            .copied()?;""", """        let scrgb=formats.iter().find(|f|f.format==super::hdr::FORMAT &&
            f.color_space==vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT && blit_dst(f.format));
        self.hdr.supported=scrgb.is_some();
        self.hdr.ready();
        let sdr=|f:&&vk::SurfaceFormatKHR| f.color_space==vk::ColorSpaceKHR::SRGB_NONLINEAR &&
            matches!(f.format,vk::Format::B8G8R8A8_SRGB|vk::Format::B8G8R8A8_UNORM|vk::Format::R8G8B8A8_SRGB|vk::Format::R8G8B8A8_UNORM)
            && blit_dst(f.format);
        let format=scrgb.filter(|_|self.hdr.requested)
            .or_else(||wanted.iter().find_map(|w|formats.iter().filter(sdr).find(|f|f.format==*w)))
            .or_else(||formats.iter().find(sdr)).copied()?;"""),
        ("            Ok(h) => h,", """            Ok(h) => h,
            Err(e) if format.format==super::hdr::FORMAT=>{
                eprintln!("Video: scRGB swapchain failed ({e:?}); reverting to SDR");
                self.hdr.requested=false;
                self.hdr.supported=false;
                if let Some(p)=self.hdr.pipeline.take() {unsafe {self.device.destroy_pipeline(p,None)}}
                self.hdr.ready();
                self.drop_swapchain(false);
                return self.prepare_swapchain(srgb)
            }"""),
        ("        if crate::gpu::trace() || self.stats.presents == 0 {", """        eprintln!("Video: swapchain {:?} {:?}",format.format,format.color_space);
        if crate::gpu::trace() || self.stats.presents == 0 {"""),
        ("""        let (x0, x1) = if flip_h { (extent.width as i32, 0) } else { (0, extent.width as i32) };
        let (y0, y1) = if flip_v { (extent.height as i32, 0) } else { (0, extent.height as i32) };""",
         """        let (aw,ah)=if wide {settings.extent()} else {(16,9)};
        let scale=(extent.width as f64/aw as f64).min(extent.height as f64/ah as f64);
        let dx=(extent.width-(scale*aw as f64).round() as u32)/2;
        let dy=(extent.height-(scale*ah as f64).round() as u32)/2;
        let axis=|pad:u32,end:u32,flip:bool|{
            let (a,b)=(pad as i32,(end-pad) as i32);
            if flip {(b,a)} else {(a,b)}
        };
        let (x0,x1)=axis(dx,extent.width,flip_h);
        let (y0,y1)=axis(dy,extent.height,flip_v);"""),
        ("            d.cmd_blit_image(self.cmd, source,", """            if dx!=0 || dy!=0 {
                d.cmd_clear_color_image(self.cmd,target,vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &vk::ClearColorValue{float32:[0.,0.,0.,1.]},&[range]);
                let order=[vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
                d.cmd_pipeline_barrier(self.cmd,vk::PipelineStageFlags::TRANSFER,vk::PipelineStageFlags::TRANSFER,vk::DependencyFlags::empty(),&order,&[],&[]);
            }
            d.cmd_blit_image(self.cmd, source,"""),
    ])
    edit(vk / "pipeline.rs", "9f4af4edb90c4da15a129b2074f84bf0b39e05919d918eb5c7d83b0b5596d270", [
        ("        unsafe { device.create_graphics_pipelines(cache, &[info], None) }.map(|p| p[0]).map_err(|(_, e)| e)", """        let started=std::time::Instant::now();
        let result=unsafe { device.create_graphics_pipelines(cache, &[info], None) }.map(|p| p[0]).map_err(|(_, e)| e);
        if started.elapsed().as_millis()>=8 && crate::env_var!("HOPES_FRAME_TIMES").is_some() {
            eprintln!("Video: frame {} graphics pipeline {} us",crate::display::FRAMES.load(std::sync::atomic::Ordering::Relaxed),started.elapsed().as_micros());
        }
        result"""),
        ("        self.stats.shader_time += start.elapsed();","""        if start.elapsed().as_millis()>=8 && crate::env_var!("HOPES_FRAME_TIMES").is_some() {
            eprintln!("Video: frame {} translation {va:x} {} us",crate::display::FRAMES.load(std::sync::atomic::Ordering::Relaxed),start.elapsed().as_micros());
        }
        self.stats.shader_time += start.elapsed();"""),
        ("let flags = if self.push.is_some()", "let flags = if super::descriptors::can_push(bindings.len(),self.max_push)"),
        ("    pub(super) bindings: Vec<(u32, u32)>,","    pub(super) bindings: Vec<(u32, u32, bool)>,"),
        ("map(|&(b, stride)| vk::VertexInputBindingDescription { binding: b, stride, input_rate: vk::VertexInputRate::VERTEX })",
         "map(|&(b, stride, instance)| vk::VertexInputBindingDescription { binding: b, stride, input_rate: if instance {vk::VertexInputRate::INSTANCE} else {vk::VertexInputRate::VERTEX} })"),
        ("    pub(super) types: u64,", "    pub(super) types: u64,\n    scene_coordinates: bool,\n    soft_shadows:bool,"),
        ("        let mut size = 0x10000u64;", """        // These two compute kernels have leaf routines beyond the first 64 KiB.
        let mut size = if compute.is_some() && matches!(va,0x100182c00|0x10019fa00) {0x20000u64} else {0x10000u64};"""),
        ("        compute: Option<&crate::gpu::compute::Qmd>,", "        compute: Option<&crate::gpu::compute::Qmd>,\n        scene_coordinates: bool,"),
        ("let key = ShaderKey { va, hash: head, stage: stage as u8, types };", "let soft_shadows=stage==Stage::Fragment && crate::display::display_settings::Settings::current().pcf==1;\n        let key = ShaderKey { va, hash: head, stage: stage as u8, types, scene_coordinates,soft_shadows };"),
        ("            depth_transform: depth,", "            scene_coordinates,soft_shadows,\n            depth_transform: depth,"),
        ("        let layout = unsafe { self.device.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&sets), None).unwrap() };",
         """        let range=[vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::VERTEX|vk::ShaderStageFlags::FRAGMENT).size(16)];
        let info=vk::PipelineLayoutCreateInfo::default().set_layouts(&sets);
        let compute=[vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::COMPUTE).size(32)];
        let info=if stages==vk::ShaderStageFlags::ALL_GRAPHICS {info.push_constant_ranges(&range)} else {info.push_constant_ranges(&compute)};
        let layout=unsafe{self.device.create_pipeline_layout(&info,None).unwrap()};"""),
        ('if crate::env_var!("KIRIKAE_SYNC_PIPELINES").is_some() {',
         '''// Some passes generate reflection maps only once during loading.
        // Skipping the first draw leaves their contents undefined.
        if std::env::var_os("KIRIKAE_SYNC_PIPELINES").is_none_or(|v| v != "0") {'''),
    ])
    edit(vk / "submit.rs", "171c90ce53c237054c5ca36749b9d05597f0ac156aa592d9e06ae8de508948b9", [
        ("    pub fn flush(&mut self) {","    pub fn flush(&mut self) {\n        self.resolve_scene();"),
    ])
    edit(vk / "descriptors.rs", "4b50d3aa579ab1c09836ad23950011a268faedc169c2a76025094ad8a8ad2150", [
        ("            let (buffer, offset) = self.guest_buffer(gpu, mem, addr, size, ubo_align, buffer_cache::Kind::Constant)?;", """            // Geometry uses a wider horizontal projection. Reconstruct the
            // same world position from depth in the receiver and lighting passes.
            let replacement=if slot==3 && stage==Stage::Fragment && self.scene.wide &&
                let Some(first)=super::scene::inverse_column(s.va) &&
                let Some(mut data)=gpu.read(mem,addr,size) &&
                super::scene::widen_inverse(&mut data,first,crate::display::display_settings::Settings::current().aspect_scale()) {
                self.ring_copy(&data,ubo_align).map(|offset|(self.ring.buffer,offset))
            }else{None};
            let (buffer, offset) = match replacement {
                Some(b)=>b,
                None=>self.guest_buffer(gpu, mem, addr, size, ubo_align, buffer_cache::Kind::Constant)?,
            };"""),
        ("pub(super) const MAX_CBUF:", """// Every shader binding here has descriptorCount == 1. Use the same
// limit for layout creation and writes, including the optional probe.
pub(super) fn can_push(count:usize,limit:usize)->bool {
    count>0 && count<=limit
}

#[test]
fn oversized_layout_uses_a_pool() {
    assert!(can_push(32,32));
    assert!(!can_push(51,32));
    assert!(!can_push(1,0));
}

pub(super) const MAX_CBUF:"""),
        ("""scratch: &mut DrawScratch) {
        if descriptors.is_empty() {
            return;
        }
        if point == vk::PipelineBindPoint::GRAPHICS && self.push.is_some() {""", """scratch: &mut DrawScratch) -> Result<(),String> {
        if descriptors.is_empty() {
            return Ok(());
        }
        let push=self.push.as_ref().filter(|_|can_push(descriptors.len(),self.max_push));
        if point == vk::PipelineBindPoint::GRAPHICS {"""),
        ("self.stats.pushes_reused += 1;\n                return;", "self.stats.pushes_reused += 1;\n                return Ok(());"),
        ("let set = if self.push.is_some()", "let set = if push.is_some()"),
        ("                Err(_) => return,", """                Err(e) => {
                    self.bound.descriptors=None;
                    return Err(format!("descriptor allocation: {e:?}"))
                }"""),
        ("            match &self.push {", "            match push {"),
        ("        writes.clear();\n    }", "        writes.clear();\n        Ok(())\n    }"),
    ])
    edit(vk / "buffers.rs", "8f4f06aa2a01caa23162842f65d84cfc590644df54db2f53296e4e6cb44ff79f", [
        ("streams: &[u32], draw: Draw, range:", "streams: &[u32], draw: Draw, instances:u32, range:"),
        ("                let va = address(regs, base + 1) + element * stride;", """                let va = address(regs, base + 1) + element * stride;
                // Batches start at instance zero and use divisor one.
                let stride = stride * u64::from(instances);"""),
    ])
    edit(vk / "draw.rs", "5d287486ea48df84a925b515d0abffa6dd1d5b14718f1f6c39c2e84042a3bde0", [
        ("                self.compute_pipelines.insert((cs.module, layout), p);","""                if start.elapsed().as_millis()>=8 && crate::env_var!("HOPES_FRAME_TIMES").is_some(){
                    eprintln!("Video: frame {} compute pipeline {} us",crate::display::FRAMES.load(std::sync::atomic::Ordering::Relaxed),start.elapsed().as_micros());
                }
                self.compute_pipelines.insert((cs.module, layout), p);"""),
        ("pub(super) struct Bound {","pub(super) struct Bound {\n    pub(super) scene_params: Option<[u8;16]>,"),
        ("&streams, draw, range, &mut vertex_buffers", "&streams, draw, instances, range, &mut vertex_buffers"),
        ("                vk_bindings.push((binding, stride));", """                let instance = instances>1 && !inactive && instanced_stream(regs,stream);
                let stride = if instance {regs[reg::VERTEX_STREAM + 4 * stream as usize] & 0xfff} else {stride};
                vk_bindings.push((binding, stride, instance));"""),
        ("; 5], draw: Draw) -> bool {","; 5], draw: Draw, instances:u32) -> bool {"),
        ("; 5], draw: Draw) -> Result<(), String> {","; 5], draw: Draw, instances:u32) -> Result<(), String> {"),
        ("self.try_draw(gpu, mem, regs, cbufs, draw)", "self.try_draw(gpu, mem, regs, cbufs, draw, instances)"),
        ("d.cmd_draw_indexed(cmd, count, 1,", "d.cmd_draw_indexed(cmd, count, instances,"),
        ("        let vs = self.shader(", port("viewport") + "\n        let vs = self.shader("),
        ("[Kind::Float; 8], Some(qmd))?", "[Kind::Float; 8], Some(qmd), false)?"),
        ("Stage::Vertex, cbufs[0], attribute_types, output_types, None)?", "Stage::Vertex, cbufs[0], attribute_types, output_types, None, true)?"),
        ("Stage::Fragment, cbufs[4], attribute_types, output_types, None)?", "Stage::Fragment, cbufs[4], attribute_types, output_types, None, scale_fragments)?"),
        ("COMPUTE, set_layout, layout, &descriptors, &mut scratch);","COMPUTE, set_layout, layout, &descriptors, &mut scratch)?;"),
        ("GRAPHICS, set_layout, layout, &descriptors, &mut scratch);","GRAPHICS, set_layout, layout, &descriptors, &mut scratch)?;"),
        ("if stencil_test && changed(&mut b.stencil,", "if changed(&mut b.stencil,"),
        ("let values = [regs[0x55b], regs[0x56f], regs[0x61f]];", "let values = super::scene::depth_bias_words(regs);"),
        ("                f(0x55b),\n                f(0x56f),", "                f(0x56f),\n                f(0x55b),"),
        ("                if bias {\n                    let [units, factor, clamp]", "                if bias || was.is_none() {\n                    let [units, factor, clamp]"),
        ("        let cs = self.shader(", "        self.resolve_scene();\n        let cs = self.shader("),
        ("""        let mut views = std::mem::take(&mut scratch.views);
        views.clear();
        for t in &targets {
            views.push(match *t {
                Some((k, f)) => (self.view(k, f.vk, IDENTITY), f.vk),
                None => (vk::ImageView::null(), vk::Format::UNDEFINED),
            });
        }
        let depth_view = depth.map(|k| (self.view(k, k.format, IDENTITY), k.format));""",
         "        self.scene.samples_frame=false;\n        self.scene.frame_source=None;"),
        ("        let described = self.descriptors(", "        self.scene.ui_bind=overlay;\n        self.scene.screen_fs=if fixed_pass {shader_va(5)}else{0};\n        self.scene.screen_mask=0;\n        let described = self.descriptors("),
        ("        described?;", "        self.scene.ui_bind=false;\n        self.scene.screen_fs=0;\n        described?;"),
        ("        let lowest = range.map_or(0, |r| r.0);", port("raster") + """
        let mut views = std::mem::take(&mut scratch.views);
        views.clear();
        for t in &targets {
            views.push(match *t {
                Some((k, f)) => (self.view(self.scene.attachment(k), f.vk, IDENTITY), f.vk),
                None => (vk::ImageView::null(), vk::Format::UNDEFINED),
            });
        }
        let depth_view = depth.map(|k| (self.view(self.scene.attachment(k), k.format, IDENTITY), k.format));
        let lowest = range.map_or(0, |r| r.0);"""),
        ("            if changed(&mut b.scissor,", """            let mut scissor=scissor;
            if scene && draw.count>3 && clip_x<0.99 && draw.index_size.is_some() && regs[reg::SCISSOR]&1!=0 {
                let span=if scaled {host.0}else{guest.0};
                (scissor.offset.x,scissor.extent.width)=super::scene::object_scissor(scissor.offset.x,scissor.extent.width,span,clip_x);
            }
            if ui && !(world_label && scissor.offset.x==0 && scissor.extent.width==extent.0) {
                let x=scissor.offset.x as f32;
                let mid=extent.0 as f32*0.5;
                let center=|v:f32| (mid+(v-mid)*clip_x+ui_shift).round().clamp(0.,extent.0 as f32) as i32;
                scissor.offset.x=center(x);
                scissor.extent.width=(center(x+scissor.extent.width as f32)-scissor.offset.x) as u32;
            }
            if changed(&mut b.scissor,"""),
        ("            if changed(&mut b.viewport,", """            let viewport=vk::Viewport{x:viewport.x*rx+ui_shift,y:viewport.y*ry,width:viewport.width*rx,height:viewport.height*ry,..viewport};
            let mut params=[0u8;16];
            for (slot,value) in params.chunks_exact_mut(4).zip([clip_x,1.0/rx,1.0/ry,f32::from_bits(self.scene.screen_mask)]) {slot.copy_from_slice(&value.to_ne_bytes());}
            // All graphics layouts declare the same 16-byte range. Bound
            // resets on command buffer begin and after the depth filter.
            if changed(&mut b.scene_params,params) {
                d.cmd_push_constants(cmd,layout,vk::ShaderStageFlags::VERTEX|vk::ShaderStageFlags::FRAGMENT,0,&params);
            }
            if changed(&mut b.viewport,"""),
        ("            let scissor = if regs[reg::SCISSOR] & 1 == 1 {", """            let scissor = if scaled || atlas.is_some() {
                let axis=|reg:u32,f:f32,max:u32| {
                    if regs[reg::SCISSOR]&1==0 {return (0,max)}
                    let x=((reg&65535) as f32*f).round() as u32;
                    let end=((reg>>16) as f32*f).round() as u32;
                    (x.min(max) as i32,end.min(max).saturating_sub(x))
                };
                let (x,width)=axis(regs[reg::SCISSOR+1],rx,extent.0);
                let (y,height)=axis(regs[reg::SCISSOR+2],ry,extent.1);
                vk::Rect2D{offset:vk::Offset2D{x,y},extent:vk::Extent2D{width,height}}
            } else if regs[reg::SCISSOR] & 1 == 1 {"""),
    ])
    marker = "        if image.dim != TexDim::D2 || image.array || !matches!(header.texture_type, 1 | 7) {"
    edit(vk / "images.rs", "200e43996d286a969b6851833944ab60f9cfba4639fbe5a82745e0c9b618a567", [
        ("        let depth = f32::from_bits(regs[0x364]).clamp(0.0, 1.0);",
         "        let (key,area)=self.shadow_clear(key,area);\n        let depth = f32::from_bits(regs[0x364]).clamp(0.0, 1.0);"),
        ("        let format = self.depth_format(regs[0x3fa])?;", """        // Format support is immutable for the lifetime of this device.
        let zt=regs[0x3fa] as usize;
        let format=match *self.scene.depth_formats.get(zt)? {
            Some(format)=>format,
            None=>{
                let format=self.depth_format(zt as u32)?;
                self.scene.depth_formats[zt]=Some(format);
                format
            }
        };"""),
        ("        let v = unsafe { device.create_image_view(&info, None).unwrap() };", """        // An sRGB alias of a UNORM storage target must not inherit STORAGE.
        let mut usage=vk::ImageViewUsageCreateInfo::default()
            .usage(vk::ImageUsageFlags::SAMPLED|vk::ImageUsageFlags::COLOR_ATTACHMENT);
        let info=if matches!((key.format,format),
            (vk::Format::R8G8B8A8_UNORM,vk::Format::R8G8B8A8_SRGB) |
            (vk::Format::B8G8R8A8_UNORM,vk::Format::B8G8R8A8_SRGB)) {info.push_next(&mut usage)} else {info};
        let v = unsafe { device.create_image_view(&info, None).unwrap() };"""),
        ("    pub(super) fn destroy_image(&mut self, key: ImageKey) {","    pub(super) fn destroy_image(&mut self, key: ImageKey) {\n        self.resolve_scene();\n        self.scene.forget(key);"),
        ("        let value = match fmt.kind {","        let full_scene_clear=area.is_none() && (key.width,key.height)==(1920,1080) && fmt.vk==key.format;\n        let value = match fmt.kind {"),
        ("    }\n\n    #[allow(clippy::too_many_arguments)]\n    pub fn blit",
         """        if full_scene_clear {self.scene.clears.insert(key,(self.images[&key].stamp,value));}
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit"""),
        ("        let Some(key) = self.depth_target(gpu, regs) else { return };","        self.resolve_scene();\n        let Some(key) = self.depth_target(gpu, regs) else { return };"),
        ("        let Some((key, fmt)) = self.surface_image(gpu, mem, s, false)", "        self.resolve_scene();\n        let Some((key, fmt)) = self.surface_image(gpu, mem, s, false)"),
        ("    pub(super) source: Option<Source>,", """    pub(super) source: Option<Source>,
    pub(super) texels: Option<super::textures::TexelSource>,"""),
        ("source: None, drawn: None", "source: None, texels: None, drawn: None"),
        ("        let depth_src = gpu.translate(src.va).and_then(|cpu| {",
         """        self.resolve_scene();
        if !linear && src.format == dst.format && src.format == 0xd5
            && let (Some(from), Some(to)) = (gpu.translate(src.va), gpu.translate(dst.va))
            && from != to
            && let Some(sk) = self.find_image(from, src.width, src.height, vk::Format::R8G8B8A8_UNORM)
            && matches!(sk.format, vk::Format::R8G8B8A8_SRGB | vk::Format::R8G8B8A8_UNORM)
            && self.images[&sk].gpu_dirty
            && let Some(copy) = hopes_point_copy(src_rect, dst_rect, src, dst)
            && let Some((dk, _)) = self.target_image(to, sk.format, dst.width, dst.height) {
            // NVN reads the framebuffer through an unorm alias. Preserve
            // the encoded bytes, including when the latest writer was sRGB.
            let mut copy=copy;
            if self.scene.graded==Some(sk.cpu) && (sk.width,sk.height)==(1920,1080) &&
                (dk.width,dk.height)==(1920,1080) && copy.src_offset==vk::Offset3D::default() &&
                copy.dst_offset==vk::Offset3D::default() &&
                matches!((copy.extent.width,copy.extent.height),(1439,809)|(1440,810)) {
                copy.extent.width=1920;
                copy.extent.height=1080;
            }
            self.begin();
            self.end_rendering();
            self.barrier();
            unsafe { self.device.cmd_copy_image(self.cmd, self.images[&sk].image, vk::ImageLayout::GENERAL,
                self.images[&dk].image, vk::ImageLayout::GENERAL, &[copy]) };
            self.barrier();
            self.touch(dk);
            if (sk.width,sk.height)==(1920,1080) && (dk.width,dk.height)==(1920,1080)
                && copy.src_offset==vk::Offset3D::default() && copy.dst_offset==vk::Offset3D::default()
                && (640..=1920).contains(&copy.extent.width) && (360..=1080).contains(&copy.extent.height)
                && (copy.extent.width*9).abs_diff(copy.extent.height*16)<32 {
                self.upscaler.pending=Some((dk,sk,(copy.extent.width,copy.extent.height)));
                if self.hdr.scene.is_some_and(|(cpu,_,_)|cpu==sk.cpu) && dk.format==vk::Format::R8G8B8A8_SRGB {
                    let size=(copy.extent.width,copy.extent.height);
                    self.hdr.reference=Some((dk,self.images[&dk].stamp,size,size));
                }
            }
            return true;
        }
        let depth_src = gpu.translate(src.va).and_then(|cpu| {"""),
        ("pub(super) const IDENTITY:", port("point_copy") + "\npub(super) const IDENTITY:"),
        (marker, """        if image.dim == TexDim::D3 && !image.array && header.texture_type == 2 && image.raw == 0 {
            let format = formats::texture(header.components, header.data_type, header.srgb)
                .ok_or("unknown 3D storage format")?;
            let cpu = gpu.translate(header.address).ok_or("3D storage not mapped")?;
            if !self.hopes_storage_supported(format.vk) || header.min_level != 0 {
                return Err(format!("unsupported 3D storage {:?} level {}", format.vk, header.min_level));
            }
            if crate::gpu::trace() {
                eprintln!("gpu: 3D storage {:#x}: {}x{}x{} {:?}", header.address,
                    header.width, header.height, header.depth, format.vk);
            }
            // Storage views require identity components. Sampling must see
            // the very same Vulkan image after the dispatch's memory barrier.
            self.volume(gpu, mem, cpu, &header, &format)?;
            return self.hopes_volume_view((cpu, format.vk), IDENTITY, &format);
        }
""" + marker),
    ])
    marker = "    pub(super) fn create_volume("
    edit(vk / "volumes.rs", "dc45bcda1466241730413a085ec563e19ccdeee63940d1c00c78e6795a80f25a", [
        ("        if let Some(found) = self.containing_image(cpu, header, format, levels) {", """        // Standalone compressed mip chains need the normal source hash and
        // refresh path. Preserve views into actual multi-layer images.
        if format.block_w > 1 && layers == 1 {
            return Ok(self.containing_image(cpu, header, format, levels)
                .filter(|(k,_)| self.images[k].layers > 1));
        }
        if let Some(found) = self.containing_image(cpu, header, format, levels) {"""),
        ("        let swizzle = swizzle(header);", """        self.hopes_volume_view(key, swizzle(header), format)
    }

    pub(super) fn hopes_volume_view(&mut self, key: (u64, vk::Format), swizzle: [vk::ComponentSwizzle; 4], format: &TexFormat) -> Result<vk::ImageView, String> {"""),
        (marker, """    pub(super) fn hopes_storage_supported(&self, format: vk::Format) -> bool {
        let props = unsafe { self.instance.get_physical_device_format_properties(self.physical, format) };
        props.optimal_tiling_features.contains(vk::FormatFeatureFlags::STORAGE_IMAGE)
    }

""" + marker),
        (".usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)",
         """.usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST |
                if self.hopes_storage_supported(format) { vk::ImageUsageFlags::STORAGE } else { vk::ImageUsageFlags::empty() })"""),
    ])
    edit(vk / "textures.rs", "950c7999deef2b211d4920189c3687c28b7d4baf9b43d19975c7e4f9fbfc3311", [
        ("Source { hash, checked: frame, volatile: false }","""Source {
                    hash,
                    // Spread the first recheck of a scene's textures across 16 frames.
                    // The next checks retain the 30-frame ceiling and volatile policy.
                    checked: frame.saturating_sub((key.cpu >> 9).wrapping_mul(0x9e3779b97f4a7c15) >> 60),
                    volatile: false
                }"""),
        ("pub(super) struct TexKey {","pub(super) struct TexKey {\n    cpu:u64,\n    filter:u32,"),
        ("        if !due {\n            return;\n        }\n        let levels = img.levels;", """        let atlas=self.scene.ui_bind && format.block_w>1 && layers==1 &&
            (key.width,key.height)==(header.width,header.height);
        let returned=if atlas {
            atlas_returned(self.scene.atlas_frames.insert(key,frame),frame)
        } else {
            self.scene.atlas_frames.remove(&key);
            false
        };
        if !due && !returned {return}
        let levels = img.levels;"""),
        ("        let changed = hash != src.hash;", """        let changed = hash != src.hash;
        if changed && returned && crate::env_var!("KIRIKAE_STATS").is_some() {
            eprintln!("Three Hopes: refreshed returning UI atlas {key:?} at frame {frame}, early={}",!due);
        }"""),
        (".max_anisotropy(s.max_anisotropy.min(16) as f32)",".max_anisotropy((s.max_anisotropy.clamp(1,16) as f32).min(self.limits.max_sampler_anisotropy.max(1.)))"),
        ("        let tex_key = TexKey { tic, tsc, dim, array, shadow };", """        // Unused shadow slots in battle use 1x1 RGBA dummy textures.
        // Vulkan Dref instructions still require depth-comparable image views.
        if shadow && (header.width,header.height)==(1,1) && format.vk==vk::Format::R8G8B8A8_UNORM {
            let k=ImageKey{cpu:u64::MAX-32,format:vk::Format::D16_UNORM,width:1,height:1};
            if !self.images.contains_key(&k) {
                self.create_image(k,1,6).map_err(|e|format!("shadow dummy: {e:?}"))?;
                self.barrier();
                let range=vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::DEPTH)
                    .level_count(1).layer_count(6);
                unsafe { self.device.cmd_clear_depth_stencil_image(self.cmd,self.images[&k].image,
                    vk::ImageLayout::GENERAL,&vk::ClearDepthStencilValue{depth:1.,stencil:0},&[range]); }
                self.barrier();
            }
            return Ok((self.view_of(k,k.format,IDENTITY,view_type),self.sampler(&sampler_state)));
        }
        if (shadow || sampler_state.compare.is_some()) && crate::env_var!("HOPES_SHADOW_TRACE").is_some(){
            let bound=ImageKey{cpu,width:header.width,height:header.height,format:format.vk};
            let drawn=self.images.get(&bound).is_some_and(|i|i.drawn.is_some());
            if self.scene.shadow_bindings.insert((bound,handle,drawn)){
                eprintln!("Video: shadow binding {handle} {bound:?} layers={layers} drawn={drawn} comparison={shadow}");
            }
        }
        if shadow && view_type==vk::ImageViewType::TYPE_2D && format.vk==vk::Format::D16_UNORM
            && let Some((k,a))=self.scene.shadow_atlas
            && (cpu,header.width,header.height)==(k.cpu,k.width,k.height) {
            if !self.scene.shadow_reported && self.images[&a].drawn.is_some() {
                self.scene.shadow_reported=true;
                eprintln!("Video: sampling rendered {}x{} shadow atlas",a.width,a.height);
            }
            return Ok((self.view_of(a,a.format,IDENTITY,view_type),self.sampler(&sampler_state)));
        }
        // Keep point-sampled data, shadow maps, UI and single-level surfaces intact.
        let filter=crate::display::display_settings::Settings::current().filter;
        if filter!=0 && self.anisotropy && !shadow && dim==TexDim::D2 && header.levels>1
            && header.max_level>header.min_level && sampler_state.mip!=1
            && sampler_state.min_linear && sampler_state.mag_linear && sampler_state.reduction==0 {
            sampler_state.max_anisotropy=sampler_state.max_anisotropy.max(1u32<<filter);
        }
        let tex_key = TexKey { tic, tsc, dim, array, shadow, filter:sampler_state.max_anisotropy };"""),
        ("        let tex_key = TexKey { tic, tsc, dim, array, shadow, filter:sampler_state.max_anisotropy };", """        if (header.width,header.height)==(1920,1080) {
            self.scene.samples_frame=true;
            self.scene.frame_source=Some(cpu);
            if self.scene.reads(cpu) { self.resolve_scene(); }
            let outline=self.scene.screen_fs==0x100010730 && handle==8 && format.vk==vk::Format::R16G16B16A16_SFLOAT;
            if outline && !array && !shadow && dim==TexDim::D2 &&
                crate::display::display_settings::Settings::current().extent()==(1920,1080) &&
                crate::display::display_settings::Settings::current().aa==3 &&
                let Some(k)=self.find_image(cpu,1920,1080,format.vk) &&
                let Some(filtered)=self.smooth_outline(k) {
                return Ok((self.view(filtered,filtered.format,swizzle(&header)),self.sampler(&sampler_state)));
            }
            if handle==16 && format.vk==vk::Format::D24_UNORM_S8_UINT && self.upscaler.depth.is_none()
                && matches!(self.scene.screen_fs,0x101c04c30|0x1016f3830)
                && crate::display::display_settings::Settings::current().extent()==(1920,1080)
                && crate::display::display_settings::Settings::current().indirect!=0
                && let Some(k)=self.find_image(cpu,1920,1080,format.vk) {
                self.upscaler.depth=self.feedback(k).ok();
            }
            let fixed=(outline || self.scene.screen_input(handle)) && crate::display::display_settings::Settings::current().extent()!=(1920,1080);
            if fixed && !array && !shadow && dim==TexDim::D2 &&
                let Some(k)=self.find_image(cpu,1920,1080,format.vk) &&
                let Some(full)=self.scene.full_output(k,self.images[&k].stamp,crate::display::display_settings::Settings::current().extent()) {
                let sampled=if self.draw_targets.contains(&k) {
                    self.feedbacks.remove(&full);
                    self.feedback(full)?
                }else{full};
                let sampled=if outline && crate::display::display_settings::Settings::current().aa==3 {
                    self.smooth_outline(sampled).unwrap_or(sampled)
                }else{sampled};
                let mut sw=swizzle(&header);
                if outline {
                    sampler_state.min_linear=true;
                    sampler_state.mag_linear=true;
                    if crate::display::FRAMES.load(std::sync::atomic::Ordering::Relaxed)%120==0 && crate::env_var!("KIRIKAE_STATS").is_some(){
                        eprintln!("Video: native outline {}x{}",full.width,full.height);
                    }
                }
                if sampled.format==vk::Format::D24_UNORM_S8_UINT {
                    if handle==16 && matches!(self.scene.screen_fs,0x101c04c30|0x1016f3830) && self.upscaler.depth.is_none()
                        && crate::display::display_settings::Settings::current().indirect!=0 {
                        self.feedbacks.remove(&full);
                        self.upscaler.depth=self.feedback(full).ok();
                    }
                    sw=sw.map(|c|match c {vk::ComponentSwizzle::G|vk::ComponentSwizzle::B=>vk::ComponentSwizzle::R,_=>c});
                }
                self.scene.screen_mask|=1<<handle;
                return Ok((self.view(sampled,sampled.format,sw),self.sampler(&sampler_state)));
            }
            // A guest array can be bound before any of its slices are drawn.
            // Never cache that initial upload as the completed G-buffer.
            if view_type==vk::ImageViewType::TYPE_2D_ARRAY &&
                hopes_lighting_array(header.width,header.height,layers,header.levels,format.vk) {
                if let Some(stride)=layer_size(&header,&format,1)
                    && (1..layers).any(|l|self.scene.reads(cpu+u64::from(l)*stride)) {
                    self.resolve_scene();
                }
                let k=self.gather(gpu,mem,cpu,&header,&format,format.vk,layers)?;
                let k=if fixed && let Some(stride)=layer_size(&header,&format,1) {
                    let large=self.fixed_layers(k,stride,layers)?;
                    self.scene.screen_mask|=1<<handle;
                    large
                }else{k};
                return Ok((self.view_of(k,k.format,swizzle(&header),view_type),self.sampler(&sampler_state)));
            }
        }
        let tex_key = TexKey { cpu, tic, tsc, dim, array, shadow, filter:sampler_state.max_anisotropy };"""),
        ("k.format == like && self.images[k].layers == 1 && k.width >= w && k.height >= h",
         "k.format == like && (self.images[k].layers == 1 || (l==0 && hopes_lighting_array(w,h,layers,levels,like))) && k.width >= w && k.height >= h"),
        ("impl Renderer {", port("texture_alias") + "\nimpl Renderer {\n" + port("buffer")),
        ("let key = match layered.map(|(k, _)| k).or_else(|| self.find_image(cpu, header.width, header.height, format.vk)) {",
         """let key = match layered.map(|(k, _)| k).or_else(|| {
            let existing = self.find_image(cpu, header.width, header.height, format.vk);
            let matched = hopes_texture_alias(existing, header.width, header.height, &format);
            if existing != matched && crate::gpu::trace() {
                eprintln!("gpu: separate texture {:?} {}x{} from {:?}", format.vk, header.width, header.height, existing);
            }
            matched
        }) {"""),
        ("(TexDim::D2, true, 1 | 5 | 7)", "(TexDim::D2, true, 1 | 3 | 5 | 7 | 8)"),
        ("(TexDim::D3, false, 2 | 5) =>", """// The transition uses a single 8x8 RGBA plane as a unit-depth volume.
            (TexDim::D3, false, 1) if header.depth == 1 && header.levels == 1
                && matches!(header.layout, Layout::BlockLinear { .. }) => vk::ImageViewType::TYPE_3D,
            (TexDim::D3, false, 2 | 5) =>"""),
        ("if header.texture_type == 5 { self.array_volume", "if matches!(header.texture_type, 1 | 5) { self.array_volume"),
        ("        let view_type = match (dim, array, header.texture_type) {",
         """        if dim == TexDim::D2 && !array && header.texture_type == 6 && header.layout == Layout::Buffer {
            return self.hopes_buffer(gpu, mem, &header);
        }
        let view_type = match (dim, array, header.texture_type) {"""),
    ])
