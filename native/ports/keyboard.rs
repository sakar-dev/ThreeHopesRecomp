// Switchbrew Software Keyboard: foreground SwkbdConfig and output storage.
use std::sync::Mutex;

#[derive(Default)]
pub(super) struct Keyboard {
    buffers: Mutex<Vec<Vec<u8>>>,
}

fn word(b: &[u8], at: usize) -> usize {
    b.get(at..at+4).map(|s| u32::from_le_bytes(s.try_into().unwrap()) as usize).unwrap_or(0)
}

fn wide(b: &[u8]) -> String {
    let units: Vec<_> = b.chunks_exact(2)
        .map(|v| u16::from_le_bytes([v[0], v[1]])).take_while(|v| *v != 0).collect();
    String::from_utf16_lossy(&units)
}

struct Prompt {
    initial: String,
    label: String,
    min: usize,
    max: usize,
    utf8: bool,
    result: Option<String>,
}

impl Prompt {
    fn parse(buffers: &[Vec<u8>]) -> Self {
        let index = buffers.iter().position(|s| s.len() >= 0x3d0);
        let cfg = index.map(|i| buffers[i].as_slice()).unwrap_or(&[]);
        let work = index.and_then(|i| buffers.get(i+1)).map(Vec::as_slice).unwrap_or(&[]);
        let pos = word(cfg, 0x3c0);
        let size = word(cfg, 0x3c4).min(500) * 2;
        let initial = wide(work.get(pos..pos+size).unwrap_or(&[]));
        let label = wide(cfg.get(0x24..0xa6).unwrap_or(&[]));
        let max = match word(cfg, 0x3ac) { 0 => 8, v => v.min(500) };
        let min = word(cfg, 0x3b0).clamp(1, max);
        let utf8 = cfg.get(0x3bd).is_none_or(|v| *v != 0);
        Self { initial, label, min, max, utf8, result: None }
    }

    fn valid(&self, s: &str) -> bool {
        (self.min..=self.max).contains(&s.encode_utf16().count()) &&
            !s.trim().is_empty() && !s.chars().any(char::is_control)
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = vec![0; 0x7d8];
        match &self.result {
            None => out[0] = 1, // Cancel. Never silently overwrite a name.
            Some(s) if self.utf8 => out[4..4+s.len()].copy_from_slice(s.as_bytes()),
            Some(s) => {
                for (pair, unit) in out[4..].chunks_exact_mut(2).zip(s.encode_utf16()) {
                    pair.copy_from_slice(&unit.to_le_bytes());
                }
            }
        }
        out
    }
}

impl Keyboard {
    pub(super) fn push(&self, bytes: Vec<u8>) {
        let mut args = self.buffers.lock().unwrap();
        if args.len() < 4 { args.push(bytes); }
    }

    pub(super) fn output(&self,process:&crate::process::Process) -> Vec<u8> {
        let mut p = Prompt::parse(&self.buffers.lock().unwrap());
        eprintln!("Three Hopes: name entry, {}..{} characters, UTF-8={}, initial={}",
                  p.min, p.max, p.utf8, !p.initial.is_empty());
        if cfg!(test) || crate::display::headless() {
            // Unattended tests never show a window or touch the player's data.
            if p.valid(&p.initial) { p.result = Some(p.initial.clone()); }
        } else {
            p.result=crate::display::recomp_menu::name_entry(process,&p.initial,&p.label,p.min,p.max)
                .filter(|v|p.valid(v));
        }
        p.encode()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_and_utf16_names() {
        let mut cfg=vec![0;0x400];
        cfg[0x3ac]=5;
        cfg[0x3bd]=1;
        cfg[0x3c4]=3;
        let mut p=Prompt::parse(&[vec![0;32],cfg,b"R\0e\0n\0".to_vec()]);
        assert_eq!(p.initial,"Ren");
        assert!(p.valid("Renée"));
        assert!(!p.valid("Renée!"));
        assert!(!p.valid(" "));
        assert_eq!(p.encode()[0],1);
        p.result=Some("Renée".into());
        assert_eq!(&p.encode()[4..11],"Renée\0".as_bytes());
        p.utf8=false;
        assert_eq!(wide(&p.encode()[4..]),"Renée");
    }
}
