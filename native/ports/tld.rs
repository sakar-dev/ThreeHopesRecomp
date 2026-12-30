    // Maxwell TLD.LZ with an immediate texture handle. A 2D array uses
    // consecutive registers for the layer, x and y; enabled result channels
    // are written contiguously, even when the channel mask starts at G.
    fn hopes_tld(&mut self, i: &Insn) -> R {
        if i.op.value != 0xdc38000000000000 || i.bit(55) || i.bit(54) ||
            i.bit(50) || i.bit(35) || i.bits(29, 2) != 1 {
            self.unsupported.push("tld (unsupported texture mode)");
            return Ok(());
        }
        let mut reg = i.ra();
        let mut next = |t: &mut Self| -> R<Word> {
            let r = reg;
            reg = reg.saturating_add(1);
            t.r(r)
        };
        let array = i.bit(28);
        let layer = if array {
            let value = next(self)?;
            let mask = self.u(0xffff);
            Some(self.b.bitwise_and(self.t.u32, None, value, mask)?)
        } else { None };
        let coords = vec![next(self)?, next(self)?];
        let result = self.fetch(i.bits(36, 13) as u32, TexDim::D2, array, coords, layer, None, None)?;
        let mut dst = i.rd();
        for (index, &value) in result.iter().enumerate() {
            if i.bit(31 + index as u32) && dst != RZ {
                self.set(dst, value)?;
                dst += 1;
            }
        }
        Ok(())
    }
