        // A switch inside a per-invocation loop cannot synchronize a workgroup:
        // lanes that take different branches hit BAR in different iterations.
        // For linear sequences of barriers, converge outside the loop instead.
        if phases.is_some() {
            let repeat = Self::uniform_rounds(program);
            let mut start = 0;
            for (k, (pc, insns)) in blocks.iter().enumerate() {
                if insns[0].1.name() != "bar" { continue; }
                let rounds=repeat.filter(|&(end,_)|end==*pc).map(|(_,n)|n);
                for _ in 0..rounds.unwrap_or(1) {
                    let entry=self.u(start as u32);
                    self.b.store(pc_var,entry,None,[])?;
                    if k > start { self.dispatch_range(pc_var, &blocks[start..k], start)?; }
                    self.insn(*pc, &insns[0].1)?;
                }
                // The known uniform back edge is now fully unrolled.
                start = k + 1 + usize::from(rounds.is_some());
                let resume = self.u(start as u32);
                self.b.store(pc_var, resume, None, [])?;
            }
            return self.dispatch_range(pc_var, &blocks[start..], start);
        }
        self.dispatch_default(program, pc_var, &blocks)
    }

    // The two FFT kernels count stages in a register initialized to zero,
    // incremented before comparing against an immediate. The lane-dependent
    // SYNC inside the butterfly must converge before every workgroup barrier.
    fn uniform_rounds(program:&Program)->Option<(u32,u32)> {
        let word=|pc|program.insns.get(&pc).map(|i|i.word);
        let cmp=program.insns.get(&0xa8)?;
        let n=cmp.simm20();
        if !(1..=16).contains(&n) || cmp.word & !(0x7ffff<<20) != 0x366d03800007050f
            || word(0x18)!=Some(0x5c9807800ff70005) || word(0x90)!=Some(0x1c00000000170505)
            || word(0x290)!=Some(0xe2400fffdf89000f)
            || !program.leaders.contains(&0x298)
            || program.insns.range(..0x290).any(|(&pc,i)| {
                (i.rd()==5 && !matches!(pc,0x18|0x90)) ||
                (i.name()=="bar" && !matches!(pc,0x88|0x288)) ||
                matches!(i.name(),"bra"|"brx"|"exit"|"brk"|"cal")
            }) {return None}
        if program.insns.get(&0x88)?.name()!="bar" || program.insns.get(&0x288)?.name()!="bar" {return None}
        Some((0x288,n as u32))
    }

    fn barrier_phases(program: &Program) -> Option<Program> {
        let bars: Vec<_> = program.insns.iter().filter(|(_, i)| i.name() == "bar")
            .map(|(&pc, _)| pc).collect();
        let last = *bars.last()?;
        let repeat=Self::uniform_rounds(program);
        let phase = |pc| bars.partition_point(|&b| b < pc);
        for (&pc, i) in &program.insns {
            match i.name() {
                "bar" if i.guard() != (PT, false) || !program.insns.contains_key(&cfg::next(pc)) => return None,
                "exit" if pc < last => return None,
                "bra" if repeat.is_some() && pc==cfg::next(last) => {}
                "brx" if !program.brx.get(&pc).is_some_and(|targets|
                    !targets.is_empty() && targets.iter().all(|t|phase(*t)==phase(pc))) => return None,
                // A stack target can be prepared in the straight-line prologue.
                "pbk" if !i.bit(5) && pc < bars[0] && phase(i.branch_target(pc)) == 1
                    && !program.insns.range(..bars[0]).any(|(_, op)| op.name() == "brk") => {}
                "bra" | "ssy" | "pbk" if i.bit(5) || phase(pc) != phase(i.branch_target(pc)) => return None,
                _ => {}
            }
        }
        let mut split = program.clone();
        for b in bars {
            split.leaders.extend([b, cfg::next(b)]);
        }
        Some(split)
    }

    fn dispatch_default(&mut self, program: &Program, pc_var: Word, blocks: &[(u32, Vec<(u32, Insn)>)]) -> R {
