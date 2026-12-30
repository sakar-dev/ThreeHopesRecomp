// Only inline short, unconditional leaf functions. A CAL's predicate field
// is reserved; the ordinary per-instruction predicate guard does not apply.
fn compute_leaf(code: &[u8], mut pc: u32) -> Option<Vec<Insn>> {
    let mut body = Vec::new();
    if !pc.is_multiple_of(8) { return None; }
    for _ in 0..=4 {
        let at = pc as usize;
        let op = Insn::decode(u64::from_le_bytes(code.get(at..at+8)?.try_into().ok()?))?;
        if op.guard() != (PT, false) { return None; }
        match op.name() {
            "ret" if cfg::unconditional(&op) => return Some(body),
            "shr" | "tlds" | "nop" => body.push(op),
            _ => return None,
        }
        pc = cfg::next(pc);
    }
    None
}

#[test]
fn counted_barrier_loop_converges_each_round() {
    use rspirv::spirv::Op;
    // Synthetic loop: no texture accesses, just a counter and synchronization.
    let mut words = vec![0x50b0000000070f00u64; 0x2a0 / 8];
    for (pc, op) in [
        (0x18, 0x5c9807800ff70005), (0x88, 0xf0a81b8000070000),
        (0x90, 0x1c00000000170505), (0x98, 0xe29000001c000000),
        (0xa8, 0x366d038000a7050f), (0xb0, 0xf0f800000000000f),
        (0x258, 0xf0f800000007000f), (0x288, 0xf0a81b8000070000),
        (0x290, 0xe2400fffdf89000f), (0x298, 0xe30000000007000f),
    ] { words[pc / 8] = op; }
    let mut code = vec![0; sph::SIZE];
    code.extend(words.into_iter().flat_map(u64::to_le_bytes));
    let opts = Options::new(Stage::Compute, 0);
    let shader = translate(&code, &opts, &NoEnv).unwrap();
    assert!(shader.unsupported.is_empty());
    let module = rspirv::dr::load_words(shader.spirv).unwrap();
    assert_eq!(module.all_inst_iter().filter(|i| i.class.opcode == Op::ControlBarrier).count(), 11);
    // A second write to the loop counter invalidates the proof.
    code[sph::SIZE+0xb8..sph::SIZE+0xc0].copy_from_slice(&0x1c00000000170505u64.to_le_bytes());
    assert!(Translator::barrier_phases(&cfg::scan(&code[sph::SIZE..])).is_none());
}

#[test]
fn direct_compute_leaf_requires_a_complete_return() {
    let mut code = vec![0; sph::SIZE];
    for w in [0u64, 0xe260000000800040, 0xe30000000007000f, 0xe32000000007000f] {
        code.extend(w.to_le_bytes());
    }
    let opts = Options::new(Stage::Compute, 0);
    assert!(translate(&code, &opts, &NoEnv).unwrap().unsupported.is_empty());
    code.pop();
    assert!(translate(&code, &opts, &NoEnv).unwrap().unsupported.contains(&"cal"));
}

#[test]
fn storage_pointer_through_shared_slot() {
    let mut code = vec![0; sph::SIZE];
    // Compute a storage address, spill its low word to shared memory,
    // reload it into a different register and issue a scalar store.
    for w in [0u64, 0x4c1881000c471012, 0xef5c000000470112, 0xef4c10000047011e,
              0, 0xeedc200000071e0a, 0xe30000000007000f] {
        code.extend(w.to_le_bytes());
    }
    let mut opts = Options::new(Stage::Compute, 0);
    opts.shared_memory = 128;
    let shader = translate(&code, &opts, &NoEnv).unwrap();
    assert!(shader.unsupported.is_empty());
    assert_eq!(shader.storage_offsets, vec![0x310]);
    assert_eq!(shader.storage_written, 1);
    code[sph::SIZE+18] = 0; // A conditional store is insufficient proof.
    assert!(translate(&code, &opts, &NoEnv).unwrap().unsupported.contains(&"stg (unknown buffer)"));
}
