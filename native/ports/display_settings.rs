use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

// Each entry is a scene resolution. The first one leaves the game in charge.
pub(crate) const SIZES: &[(u32,u32)] = &[
    (0,0), (1920,1080), (2560,1440), (3840,2160),
    (2560,1080), (3440,1440), (3840,1600), (5120,2160),
];
pub(crate) const MODES: &[&str] = &["Windowed","Borderless Fullscreen","Fullscreen"];
pub(crate) const DYNAMIC: &[&str] = &["Game default","None","NVIDIA DLSS (unavailable)","AMD FSR 1.0"];
pub(crate) const FILTERS: &[&str] = &["Game default","2x","4x","8x","16x"];
pub(crate) const AA: &[&str] = &["Off","Edge smoothing • Low","Edge smoothing • High","FXAA"];
pub(crate) const SHADOWS:&[&str]=&["Game default","High • 3072 × 3072","Ultra • 4096 × 4096"];
pub(crate) const SHADOW_LABELS:&[&str]=&["Game default","High • 3072 px","Ultra • 4096 px"];
pub(crate) const PCF:&[&str]=&["Game default","Soft • 5 taps"];
pub(crate) static AF_LIMIT: AtomicU32 = AtomicU32::new(1);
pub(crate) static FSR_READY: AtomicBool = AtomicBool::new(false);
pub(crate) static LAST_WIDE: AtomicBool = AtomicBool::new(false);
pub(crate) static HDR_READY: AtomicBool = AtomicBool::new(false);
pub(crate) static HDR_PEAK: AtomicU32 = AtomicU32::new(0);
static CHOICE: AtomicU64 = AtomicU64::new(0);
// Only the paused overlay previews pending values. Never persist a preview.
static PREVIEW: AtomicU64 = AtomicU64::new(0);

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub struct Hdr {
    pub enabled: bool,
    pub peak: u32,
    pub white: u32,
    pub shadows: i32,
}
impl Default for Hdr {
    fn default()->Self { Self{enabled:false,peak:400,white:160,shadows:0} }
}
impl Hdr {
    // Gain at the first nonzero sRGB code. Give displays with a very low
    // black floor fine steps near zero, then up to 3 stops for brighter rooms.
    pub fn shadow_gain(self)->f32 {
        let x=self.shadows as f32/10.;
        if x<=0. {(1.+x)*(1.+x)} else {(3.*x).exp2()}
    }
    pub fn adjust(&mut self, step:i32, row:usize) {
        match row {
            0=>self.peak=(self.peak as i32+step*25).clamp(250,4000) as u32,
            1=>self.white=(self.white as i32+step*10).clamp(80,350) as u32,
            _=>self.shadows=(self.shadows+step).clamp(-10,10),
        }
        self.white=self.white.min(self.peak-50);
    }
    pub fn preview(self, page:usize) {
        PREVIEW.store(self.bits() | (page as u64)<<59,Ordering::Release);
    }
    pub fn clear_preview() { PREVIEW.store(0,Ordering::Release); }
    pub fn commit(self) {
        // Low 32 bits belong to the window configuration; preserve any
        // simultaneous change such as an exclusive-mode fallback.
        let _=CHOICE.try_update(Ordering::AcqRel,Ordering::Acquire,
            |old|Some((old & u32::MAX as u64) | self.bits()));
    }
    pub fn output()->(Self,u32) {
        let v=PREVIEW.load(Ordering::Acquire);
        if v==0 {(Settings::current().hdr,0)} else {(Self::from_bits(v),(v>>59) as u32)}
    }
    fn bits(self)->u64 {
        (self.enabled as u64)<<32 | (self.peak as u64)<<33 | (self.white as u64)<<45 |
            ((self.shadows+10) as u64)<<54
    }
    fn from_bits(v:u64)->Self {
        if v>>32==0 {return Self::default()}
        Self{enabled:v>>32&1!=0,peak:((v>>33)&4095) as u32,white:((v>>45)&511) as u32,
            shadows:((v>>54)&31) as i32-10}
    }
}

#[test]
fn shadow_calibration_spans_black_to_visible() {
    let mut hdr=Hdr::default();
    assert_eq!(hdr.shadow_gain(),1.);
    hdr.adjust(-11,2);
    assert_eq!(hdr.shadow_gain(),0.);
    for _ in 0..20 {
        let before=hdr.shadow_gain();
        hdr.adjust(1,2);
        assert!(hdr.shadow_gain()>before);
    }
    hdr.adjust(1,2);
    assert_eq!(hdr.shadow_gain(),8.);
}

pub const FPS_POS:[&str;7]=["None","Top left","Top center","Top right","Bottom left","Bottom center","Bottom right"];
pub const FPS_DETAIL:[&str;4]=["FPS only","FPS + graph","System summary","Full details"];
#[derive(Clone,Copy,Default,PartialEq,Eq,Debug)]
pub struct Settings { pub mode: usize, pub size: usize, pub dynamic: usize, pub filter:usize, pub aa:usize, pub shadows:usize, pub pcf:usize, pub hdr:Hdr, pub fps:usize, pub detail:usize, pub indirect:usize }
pub(crate) const INDIRECT:&[&str]=&["Off","Ambient occlusion","AO + screen-space GI"];

impl Settings {
    pub fn current() -> Self {
        Self::unpack(CHOICE.load(Ordering::Acquire))
    }
    pub fn needs_window_change(self, active:Self)->bool {
        (self.mode,self.size)!=(active.mode,active.size)
    }
    fn unpack(v:u64)->Self {
        Self {indirect:((v>>59)&3).min(2) as usize,mode:(v&255) as usize,size:((v>>8)&255) as usize,dynamic:((v>>16)&3) as usize,fps:((v>>18)&7) as usize,detail:((v>>21)&3) as usize,filter:((v>>24)&7) as usize,pcf:((v>>27)&1) as usize,aa:((v>>28)&3) as usize,shadows:((v>>30)&3) as usize,hdr:Hdr::from_bits(v)}
    }
    pub fn extent(self) -> (u32,u32) {
        if self.size==0 { (1920,1080) } else { SIZES[self.size] }
    }
    pub fn aspect_scale(self) -> f32 {
        let (w,h) = self.extent();
        (16*h) as f32 / (9*w) as f32
    }
    pub fn raster(self, w:u32, h:u32) -> (u32,u32) {
        let (x,y)=self.extent();
        match self.dynamic {
            1 => (x,y),
            // FSR consumes the actual variable-sized scene. Reducing depth
            // underneath the game's deferred lighting pass produces striping.
            3 => (w,h),
            _ if self.size==0 => (w,h),
            _ => ((x*w+960)/1920,(y*h+540)/1080),
        }
    }
    fn path() -> std::path::PathBuf {
        std::env::var_os("KIRIKAE_SAVES").map(std::path::PathBuf::from)
            .and_then(|p| p.parent().map(|v|v.join("settings.ini")))
            .unwrap_or_else(|| std::path::PathBuf::from("recompdata/settings.ini"))
    }
    fn parse(s:&str) -> Option<Self> {
        let field=|name:&str| s.lines().find_map(|l|l.strip_prefix(name));
        let mode=MODES.iter().position(|&v| Some(v)==field("screen="))?;
        let size=SIZES.iter().position(|(x,y)| Some(format!("{x}x{y}").as_str())==field("resolution="))?;
        let dynamic=DYNAMIC.iter().position(|&v| v==field("dynamic=").unwrap_or("None"))?;
        let filter=FILTERS.iter().position(|&v|v==field("filter=").unwrap_or(FILTERS[0]))?;
        let aa=AA.iter().position(|&v|v==field("aa=").unwrap_or(AA[0]))?;
        let shadows=SHADOWS.iter().position(|&v|v==field("shadows=").unwrap_or(SHADOWS[0]))?;
        let pcf=PCF.iter().position(|&v|v==field("pcf=").unwrap_or(PCF[0]))?;
        let mut hdr=Hdr::default();
        hdr.enabled=field("hdr=")==Some("On");
        let number=|key,low,high|field(key)?.parse::<u32>().ok().filter(|v|(low..=high).contains(v));
        hdr.peak=number("peak=",250,4000).unwrap_or(hdr.peak);
        hdr.white=number("white=",80,350).unwrap_or(hdr.white).min(hdr.peak-50);
        hdr.shadows=field("hdr_shadows=").and_then(|v|v.parse::<i32>().ok()).unwrap_or(0).clamp(-10,10);
        let fps=FPS_POS.iter().position(|&v|Some(v)==field("fps=")).unwrap_or_default();
        let detail=FPS_DETAIL.iter().position(|&v|Some(v)==field("fps_detail=")).unwrap_or_default();
        let indirect=INDIRECT.iter().position(|&v|Some(v)==field("indirect=")).unwrap_or_default();
        (dynamic!=2).then_some(Self{mode,size,dynamic,filter,aa,shadows,pcf,hdr,fps,detail,indirect})
    }
    pub fn store(self) -> std::io::Result<()> {
        let (x,y)=SIZES[self.size];
        let file=Self::path();
        let tmp=file.with_extension("ini.tmp");
        let hdr=self.hdr;
        std::fs::write(&tmp,format!("screen={}\nresolution={x}x{y}\ndynamic={}\nfilter={}\naa={}\nshadows={}\npcf={}\nfps={}\nfps_detail={}\nindirect={}\nhdr={}\npeak={}\nwhite={}\nhdr_shadows={}\n",MODES[self.mode],DYNAMIC[self.dynamic],FILTERS[self.filter],AA[self.aa],SHADOWS[self.shadows],PCF[self.pcf],FPS_POS[self.fps],FPS_DETAIL[self.detail],INDIRECT[self.indirect],
            if hdr.enabled {"On"} else {"Off"},hdr.peak,hdr.white,hdr.shadows))?;
        std::fs::rename(tmp,file)
    }
    fn packed(self)->u64 {
        (self.mode | self.size<<8 | self.dynamic<<16 | self.fps<<18 | self.detail<<21 | self.filter<<24 | self.pcf<<27 | self.aa<<28 | self.shadows<<30) as u64 | self.hdr.bits() | (self.indirect as u64)<<59
    }
    pub fn publish(self) {
        CHOICE.store(self.packed(),Ordering::Release);
        eprintln!("Three Hopes: display {:?}, {:?}, {}",MODES[self.mode],SIZES[self.size],DYNAMIC[self.dynamic]);
        eprintln!("Video: shadow resolution {}, filtering {}",SHADOW_LABELS[self.shadows],PCF[self.pcf]);
    }
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|s|Self::parse(&s))
            .unwrap_or(Self{dynamic:1,..Self::default()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reduced_resolution_requires_a_choice(){
        let base="screen=Windowed\nresolution=2560x1440";
        let fixed=Settings::parse(base).unwrap();
        assert_eq!(fixed.raster(1440,810),(2560,1440));
        for i in [0,1,3] {
            let s=Settings::parse(&format!("{base}\ndynamic={}",DYNAMIC[i])).unwrap();
            assert_eq!(s.dynamic,i);
            assert_eq!(s.raster(1440,810),[(1920,1080),(2560,1440),(0,0),(1440,810)][i]);
        }
    }
    #[test]
    fn fps_settings_are_optional_and_independent(){
        let base="screen=Windowed\nresolution=3440x1440\ndynamic=None\nhdr=On";
        let initial=Settings::parse(base).unwrap();
        assert_eq!((initial.fps,initial.detail),(0,0));
        for (fps,pos) in FPS_POS.iter().enumerate(){
            for (detail,name) in FPS_DETAIL.iter().enumerate(){
                let s=Settings::parse(&format!("{base}\nfps={pos}\nfps_detail={name}")).unwrap();
                assert_eq!(s,Settings{fps,detail,..initial});
                assert_eq!(Settings::unpack(s.packed()),s);
                assert!(!s.needs_window_change(initial));
            }
        }
    }
    #[test]
    fn shadow_changes_apply_without_a_window_event() {
        let current=Settings{mode:1,size:5,..Default::default()};
        for shadows in 0..SHADOWS.len() {for pcf in 0..PCF.len() {
            let choice=Settings{shadows,pcf,..current};
            assert!(!choice.needs_window_change(current));
            assert!(Settings{mode:0,..choice}.needs_window_change(current));
            assert!(Settings{size:2,..choice}.needs_window_change(current));
        }}
    }
    #[test]
    fn indirect_lighting_round_trip(){
        for (i,name) in INDIRECT.iter().enumerate(){
            let s=Settings::parse(&format!("screen=Windowed\nresolution=2560x1440\nindirect={name}\nhdr=On\nfps=Top left\nfps_detail=Full details")).unwrap();
            assert_eq!(s.indirect,i);
            assert_eq!(Settings::unpack(s.packed()),s);
        }
    }
    #[test]
    fn filtering_and_shadow_choices_do_not_overlap(){
        for filter in 0..FILTERS.len(){for pcf in 0..PCF.len(){
            for aa in 0..AA.len(){for shadows in 0..SHADOWS.len(){
                let s=Settings{mode:2,size:7,dynamic:3,filter,pcf,aa,shadows,..Default::default()};
                assert_eq!(Settings::unpack(s.packed()),s);
            }}
        }}
    }
    #[test]
    fn hdr_configuration() {
        let base="screen=Windowed\nresolution=3440x1440\ndynamic=None";
        assert_eq!(Settings::parse(base).unwrap().hdr,Hdr::default());
        let mut s=Settings::parse(&format!("{base}\nhdr=On\npeak=250\nwhite=350\nhdr_shadows=-100")).unwrap();
        assert_eq!(s.hdr,Hdr{enabled:true,peak:250,white:200,shadows:-10});
        s.shadows=2;
        for _ in 0..160 {
            for row in 0..3 {s.hdr.adjust(1,row);}
            assert_eq!(Settings::unpack(s.packed()),s);
        }
        assert_eq!(s.hdr,Hdr{enabled:true,peak:4000,white:350,shadows:10});
        s.hdr.preview(3);
        assert_eq!(Hdr::output(),(s.hdr,3));
        Hdr::clear_preview();
    }
    #[test]
    fn settings_are_checked() {
        assert_eq!(Settings::parse("screen=Windowed\nresolution=3440x1440\ndynamic=None").unwrap().raster(1651,928),(3440,1440));
        assert!(Settings::parse("screen=Fullscreen\nresolution=1x1\ndynamic=None").is_none());
        assert!(Settings::parse("screen=Windowed\nresolution=1920x1080\ndynamic=NVIDIA DLSS (unavailable)").is_none());
        assert_eq!(Settings::default().raster(1651,928),(1651,928));
        assert_eq!(Settings{size:4,dynamic:3,..Default::default()}.raster(1440,810),(1440,810));
        let base="screen=Windowed\nresolution=0x0\ndynamic=Game default";
        assert_eq!(Settings::parse(base).unwrap().filter,0);
        assert_eq!(Settings::parse(base).unwrap().aa,0);
        assert_eq!(Settings::parse(base).unwrap().shadows,0);
        for (i,v) in SHADOWS.iter().enumerate(){
            assert_eq!(Settings::parse(&format!("{base}\nshadows={v}")).unwrap().shadows,i);
        }
        assert_eq!(Settings::parse(&format!("{base}\naa={}",AA[2])).unwrap().aa,2);
        assert_eq!(Settings::parse(&format!("{base}\nfilter=16x")).unwrap().filter,4);
        assert!(Settings::parse(&format!("{base}\nfilter=32x")).is_none());
        for size in 1..SIZES.len() {
            let s=Settings{size,..Default::default()};
            assert_eq!(s.raster(1920,1080),s.extent());
            assert!((0.7..=1.0).contains(&s.aspect_scale()));
        }
    }
}
