use super::display_settings::*;
use std::sync::{Mutex,atomic::{AtomicBool,AtomicU64,Ordering}};
use winit::window::{Window,Fullscreen};
use winit::keyboard::KeyCode;
use crate::input::button as b;

static OPEN:AtomicBool=AtomicBool::new(false);
pub(crate) static PAUSED:AtomicBool=AtomicBool::new(false);
static HELD:AtomicBool=AtomicBool::new(false);
static RELEASE:AtomicBool=AtomicBool::new(false);
static BUTTONS:AtomicU64=AtomicU64::new(0);
static REMOVED:AtomicU64=AtomicU64::new(0);
static FROZEN:AtomicU64=AtomicU64::new(u64::MAX);
static KEYS:Mutex<Vec<KeyCode>>=Mutex::new(Vec::new());
static TYPING:AtomicBool=AtomicBool::new(false);
static INPUT:Mutex<Vec<(KeyCode,String)>>=Mutex::new(Vec::new());
pub(super) fn typing(code:KeyCode,pressed:bool,text:Option<&str>)->bool {
    if !TYPING.load(Ordering::Acquire){return false}
    if pressed {INPUT.lock().unwrap().push((code,text.unwrap_or("").to_owned()));}
    true
}
struct Entry {
    label:String,value:String,max:usize,focus:usize,upper:bool,selected:bool
}
impl Entry {
    fn key(&self,i:usize)->String {
        if i>=46 {return ["Shift","Space","Delete","OK"][i-46].into()}
        let c=b"1234567890qwertyuiopasdfghjkl'zxcvbnm-.,!?@#&_"[i] as char;
        if self.upper {c.to_ascii_uppercase()}else{c}.to_string()
    }
    fn insert(&mut self,t:&str) {
        if t.is_empty() || t.chars().any(char::is_control){return}
        let len=if self.selected {0}else{self.value.encode_utf16().count()};
        if len+t.encode_utf16().count()>self.max {return}
        if self.selected {self.value.clear();self.selected=false;}
        self.value.push_str(t);
        self.upper=false;
    }
}
#[test]
fn draw_overlays(){
    let entry=Entry{value:"Shez".into(),label:"Enter a name".into(),max:8,upper:true,focus:20,selected:true};
    for (file,editor) in [("keyboard.png",Some(&entry)),("video.png",None)] {
        let settings=Settings{size:5,dynamic:1,aa:3,filter:4,shadows:2,pcf:1,..Default::default()};
        let pixels=paint(None,settings,6,"",1920,editor).unwrap();
        assert_eq!(pixels.len(),1920*1080);
        if let Some(dir)=std::env::var_os("HOPES_MENU_CAPTURE"){
            super::write_png(&std::path::PathBuf::from(dir).join(file),1920,1080,&pixels).unwrap();
        }
    }
}
#[test]
fn name_keys(){
    let mut e=Entry{label:String::new(),value:"Shez".into(),max:4,focus:0,upper:true,selected:true};
    for i in 0..50 {assert!(!e.key(i).is_empty());}
    e.insert(&e.key(20));e.insert("é");e.insert("🌙");e.insert("x");
    assert_eq!(e.value,"Aé🌙");
}
pub(crate) fn name_entry(p:&crate::process::Process,initial:&str,label:&str,min:usize,max:usize)->Option<String>{
    use KeyCode::*;
    if PAUSED.swap(true,Ordering::AcqRel){return None}
    let start=p.menu_time();
    FROZEN.store(start,Ordering::Release);
    crate::input::release_all();
    INPUT.lock().unwrap().clear();
    TYPING.store(true,Ordering::Release);
    controller(crate::input::raw_state());
    let mut prev=BUTTONS.load(Ordering::Acquire);
    let mut e=Entry{value:initial.into(),label:label.into(),max,upper:true,focus:20,selected:true};
    let mut error="";
    let mut dirty=true;
    let mut result=None;
    'editor: while !p.sched.exiting.load(Ordering::Acquire) {
        controller(crate::input::raw_state());
        let now=BUTTONS.load(Ordering::Acquire);
        let pressed=now&!prev;
        prev=now;
        let mut events=std::mem::take(&mut *INPUT.lock().unwrap());
        for (button,key) in [(b::UP,ArrowUp),(b::DOWN,ArrowDown),(b::LEFT,ArrowLeft),(b::RIGHT,ArrowRight),
            (b::A,F13),(b::B,Backspace),(b::X,CapsLock),(b::Y,Space),(b::PLUS,Enter),(b::MINUS,Escape)] {
            if pressed&button!=0 {events.push((key,String::new()));}
        }
        for (mut key,mut text) in events {
            dirty=true;
            error="";
            if key==F13 {
                key=match e.focus {46=>CapsLock,47=>Space,48=>Backspace,49=>Enter,_=>{text=e.key(e.focus);F13}};
            }
            match key {
                ArrowUp=>e.focus=(e.focus+40)%50,ArrowDown=>e.focus=(e.focus+10)%50,
                ArrowLeft=>e.focus=e.focus/10*10+(e.focus+9)%10,
                ArrowRight=>e.focus=e.focus/10*10+(e.focus+1)%10,
                CapsLock=>e.upper=!e.upper,
                Backspace|Delete=>{if e.selected {e.value.clear();e.selected=false;}else{e.value.pop();}},
                Space=>e.insert(" "),
                Escape=>break 'editor,
                Enter|NumpadEnter=>{
                    if !e.value.trim().is_empty() && (min..=max).contains(&e.value.encode_utf16().count()){
                        result=Some(e.value.clone());break 'editor
                    }
                    error="Enter a valid name before confirming.";
                },
                _=>e.insert(&text),
            }
        }
        if dirty {
            let Some(pixels)=paint(None,Settings::current(),0,error,1920,Some(&e)) else {break};
            if p.gpu.present_pixels(1920,1080,&pixels)!=crate::gpu::vulkan::Presented::Shown {break}
            dirty=false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    RELEASE.store(true,Ordering::Release);
    TYPING.store(false,Ordering::Release);
    crate::input::release_all();
    REMOVED.fetch_add(p.menu_time().saturating_sub(start),Ordering::Release);
    FROZEN.store(u64::MAX,Ordering::Release);
    PAUSED.store(false,Ordering::Release);
    result
}

pub(crate) fn elapsed(ns:u64)->u64 {
    ns.min(FROZEN.load(Ordering::Acquire)).saturating_sub(REMOVED.load(Ordering::Acquire))
}
pub(crate) fn controller(pad:crate::input::PadState)->bool {
    let mask=b::PLUS|b::MINUS;
    let combo=pad.buttons&mask==mask;
    if !HELD.swap(combo,Ordering::Relaxed) && combo && !TYPING.load(Ordering::Acquire) {OPEN.fetch_xor(true,Ordering::AcqRel);}
    let buttons=pad.buttons | ((pad.buttons>>4)&(b::UP|b::DOWN|b::LEFT|b::RIGHT));
    BUTTONS.store(buttons,Ordering::Release);
    if RELEASE.load(Ordering::Acquire) {
        if buttons&(b::A|b::B|mask|b::UP|b::DOWN|b::LEFT|b::RIGHT)==0 {RELEASE.store(false,Ordering::Release);}
        return true
    }
    combo || OPEN.load(Ordering::Acquire) || PAUSED.load(Ordering::Acquire)
}
pub(super) fn keyboard(code:KeyCode,pressed:bool,repeat:bool)->bool {
    if code==KeyCode::F1 {
        if pressed && !repeat {OPEN.fetch_xor(true,Ordering::AcqRel);}
        return true
    }
    if !OPEN.load(Ordering::Acquire) && !PAUSED.load(Ordering::Acquire) {return false}
    if pressed && !repeat {KEYS.lock().unwrap().push(code);}
    true
}
#[link(name="user32")]
unsafe extern "system" {
    fn SetWindowPos(h:isize,after:isize,x:i32,y:i32,w:i32,height:i32,flags:u32)->i32;
    fn GetForegroundWindow()->isize;
    fn EnumDisplaySettingsW(device:*const u16,mode:u32,dm:*mut u32)->i32;
    fn ChangeDisplaySettingsExW(device:*const u16,dm:*const u32,hwnd:isize,flags:u32,param:isize)->i32;
}
fn can_switch(m:&winit::monitor::MonitorHandle,refresh:u32)->bool {
    // winit asserts on a rejected ChangeDisplaySettingsExW. Check the actual
    // target mode with CDS_TEST and avoid display changes on inactive desktops.
    let Some(super::WindowHandle::Win32{hwnd,..})=super::window_handle() else {return false};
    if unsafe{GetForegroundWindow()}!=hwnd {return false}
    let Some(name)=m.name() else {return false};
    let device:Vec<u16>=name.encode_utf16().chain([0]).collect();
    let mut dm=[0u32;55];
    for i in 0..4096 {
        dm[17]=220;
        if unsafe{EnumDisplaySettingsW(device.as_ptr(),i,dm.as_mut_ptr())}==0 {break}
        if dm[43]==m.size().width && dm[44]==m.size().height && dm[46]==refresh/1000 && dm[42]==32 {
            return unsafe{ChangeDisplaySettingsExW(device.as_ptr(),dm.as_ptr(),0,2,0)}==0
        }
    }
    false
}
pub(super) fn apply(w:&Window,mut s:Settings) {
    let monitor=w.current_monitor().or_else(||w.primary_monitor());
    let exact=monitor.as_ref().and_then(|m|m.video_modes().filter(|v|v.size()==m.size())
        .max_by_key(|v|(v.refresh_rate_millihertz(),v.bit_depth())));
    if s.mode==2 && exact.as_ref().is_none_or(|v|!can_switch(&v.monitor(),v.refresh_rate_millihertz())) {
        s.mode=1;
        eprintln!("Video: exclusive mode unavailable; using borderless");
    }
    let fullscreen=match s.mode {
        2=>exact.map(Fullscreen::Exclusive),
        1=>Some(Fullscreen::Borderless(monitor.clone())),
        _=>None
    };
    if w.fullscreen()!=fullscreen {w.set_fullscreen(fullscreen);}
    w.set_decorations(s.mode==0);
    if let Some(m)=monitor {
        let origin=m.position();
        let size=m.size();
        if s.mode==1 {
            // Cover the monitor's physical bounds, including the taskbar area.
            if let Some(super::WindowHandle::Win32{hwnd,..})=super::window_handle() {
                unsafe {SetWindowPos(hwnd,0,origin.x,origin.y,size.width as i32,size.height as i32,0x20|0x10);}
            }
        } else if s.mode==0 {
            let (x,y)=if s.size==0 {(1280,720)} else {s.extent()};
            let scale=(size.width.saturating_sub(32) as f64/x as f64)
                .min(size.height.saturating_sub(96) as f64/y as f64).clamp(0.1,1.0);
            let target=winit::dpi::PhysicalSize::new((x as f64*scale).round() as u32,(y as f64*scale).round() as u32);
            let _=w.request_inner_size(target);
            w.set_outer_position(winit::dpi::PhysicalPosition::new(origin.x+size.width.saturating_sub(target.width) as i32/2,
                origin.y+size.height.saturating_sub(target.height) as i32/4));
        }
    }
    super::set_window_size(w.inner_size());
    s.publish();
    eprintln!("Video: client {:?}, filter {}",w.inner_size(),FILTERS[s.filter]);
}

fn change(s:&mut Settings,row:usize,step:i32) {
    if row==7 { s.hdr.enabled=!s.hdr.enabled; return }
    if row==8 { return }
    let (value,count)=match row {
        11=>(&mut s.indirect,INDIRECT.len()),
        9=>(&mut s.fps,FPS_POS.len()),10=>(&mut s.detail,FPS_DETAIL.len()),
        0=>(&mut s.mode,MODES.len()),1=>(&mut s.size,SIZES.len()),
        2=>(&mut s.dynamic,DYNAMIC.len()),3=>(&mut s.filter,FILTERS.len()),4=>(&mut s.aa,AA.len()),
        5=>(&mut s.shadows,SHADOWS.len()),_=>(&mut s.pcf,PCF.len())
    };
    *value=(*value as i32+step).rem_euclid(count as i32) as usize;
}
pub(crate) fn requested()->bool { OPEN.load(Ordering::Acquire) }

pub(crate) fn run(p:&crate::process::Process,frame:Option<super::Frame>) {
    use KeyCode::*;
    if PAUSED.swap(true,Ordering::AcqRel){return}
    let start=p.menu_time();
    FROZEN.store(start,Ordering::Release);
    crate::input::release_all();
    controller(crate::input::raw_state());
    let mut previous=BUTTONS.load(Ordering::Acquire);
    let mut s=Settings::current();
    let mut row=0;
    let mut calibration=None;
    let mut page=0;
    let mut error="";
    let mut dirty=true;
    let mut last_size=None;
    let mut index=0;
    eprintln!("Video: paused at frame {}",super::FRAMES.load(Ordering::Relaxed));
    while requested() && !p.sched.exiting.load(Ordering::Relaxed) {
        controller(crate::input::raw_state());
        let now=BUTTONS.load(Ordering::Acquire);
        let pressed=now & !previous;
        previous=now;
        let mut keys=std::mem::take(&mut *KEYS.lock().unwrap());
        for (button,key) in [(b::UP,ArrowUp),(b::DOWN,ArrowDown),(b::LEFT,ArrowLeft),(b::RIGHT,ArrowRight),(b::A,Enter),(b::B,Escape)] {
            if pressed&button!=0 {keys.push(key);}
        }
        for key in keys {
            dirty=true;
            error="";
            if let Some(saved)=calibration {
                match key {
                    ArrowUp|KeyW=>page=(page+2)%3,
                    ArrowDown|KeyS=>page=(page+1)%3,
                    ArrowLeft|KeyA=>s.hdr.adjust(-1,page),
                    ArrowRight|KeyD=>s.hdr.adjust(1,page),
                    Escape|KeyX=>{s.hdr=saved;calibration=None;}
                    Enter|Space|KeyZ if page<2=>page+=1,
                    Enter|Space|KeyZ=>{calibration=None;row=7;}
                    _=>{}
                }
                continue
            }
            match key {
                ArrowUp|KeyW=>row=(row+11)%12,
                ArrowDown|KeyS=>row=(row+1)%12,
                ArrowLeft|KeyA=>change(&mut s,row,-1),
                ArrowRight|KeyD=>change(&mut s,row,1),
                Escape|KeyX=>{OPEN.store(false,Ordering::Release);break}
                Enter|Space|KeyZ if row==8=>{
                    if !HDR_READY.load(Ordering::Acquire) {error="Enable Windows HDR on a compatible display first.";}
                    else if !s.hdr.enabled {error="Set HDR to On first.";}
                    else {calibration=Some(s.hdr);page=0;}
                }
                Enter|Space|KeyZ=>{
                    error=if s.dynamic==2 {"DLSS is unavailable. Choose another dynamic resolution mode."}
                    else if s.hdr.enabled && !Settings::current().hdr.enabled && !HDR_READY.load(Ordering::Acquire) {"Enable Windows HDR on a compatible display first."}
                    else if s.dynamic==3 && !FSR_READY.load(Ordering::Acquire) {"FSR is unavailable on this device."}
                    else if s.aa!=0 && !FSR_READY.load(Ordering::Acquire) {"Edge smoothing is unavailable on this device."}
                    else if (1u32<<s.filter)>AF_LIMIT.load(Ordering::Acquire) {"This device does not support that filtering level."}
                    else if s.store().is_err() {"Could not save settings.ini."}
                    else if !s.needs_window_change(Settings::current()) {
                        // Publish while the guest is paused. In particular the
                        // next shadow clear and its consumers see one choice.
                        s.publish();
                        OPEN.store(false,Ordering::Release);
                        break
                    }
                    else if let Some(Some(proxy))=super::PROXY.get() {
                        if proxy.lock().unwrap().send_event(super::Shown::Reconfigure(s)).is_err() {
                            error="Window unavailable.";
                            continue
                        }
                        // The window thread may still be resizing on the next
                        // present. Keep the preview's color space across Apply.
                        s.hdr.commit();
                        OPEN.store(false,Ordering::Release);
                        break
                    } else {"Window unavailable."};
                }
                _=>{}
            }
        }
        if !requested(){break}
        if dirty || last_size!=super::window_size() {
            last_size=super::window_size();
            let width=if LAST_WIDE.load(Ordering::Acquire) {
                let (w,h)=Settings::current().extent();
                (1080*w/h).clamp(1920,2880)
            } else {1920};
            let stage=if calibration.is_some(){page+1}else{0};
            s.hdr.preview(stage);
            let Some(pixels)=paint(frame.as_ref(),s,if stage>0 {11+stage}else{row},error,width as usize,None) else {break};
            if let Some(dir)=crate::env_var!("HOPES_MENU_CAPTURE") {
                let _=super::write_png(&std::path::Path::new(dir).join(format!("menu{index:02}.png")),width,1080,&pixels);
                index+=1;
            }
            if p.gpu.present_pixels(width,1080,&pixels)!=crate::gpu::vulkan::Presented::Shown {break}
            if stage>0 && !HDR_READY.load(Ordering::Acquire) {
                s.hdr=calibration.take().unwrap();
                error="HDR output unavailable. Check Windows HDR.";
                continue
            }
            dirty=false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Hdr::clear_preview();
    OPEN.store(false,Ordering::Release);
    RELEASE.store(true,Ordering::Release);
    KEYS.lock().unwrap().clear();
    crate::input::release_all();
    let duration=p.menu_time().saturating_sub(start);
    REMOVED.fetch_add(duration,Ordering::Release);
    FROZEN.store(u64::MAX,Ordering::Release);
    *super::LAST_FRAME.lock().unwrap()=None;
    PAUSED.store(false,Ordering::Release);
    eprintln!("Video: resumed at frame {} after {} ms",super::FRAMES.load(Ordering::Relaxed),duration/1_000_000);
}

#[test]
fn video_choices_wrap_independently(){
    let mut s=Settings::default();
    for i in 0..12 {change(&mut s,i,-1);}
    assert_eq!(s.indirect,2);
    assert_eq!((s.fps,s.detail),(6,3));
    assert!(s.hdr.enabled);
    assert_eq!(s.pcf,1);
    assert_eq!(s.shadows,2);
    assert_eq!(s.aa,3);
    assert_eq!((s.mode,s.size,s.dynamic,s.filter),(2,7,3,4));
    for i in 0..12 {change(&mut s,i,1);}
    assert_eq!(s,Settings::default());
}

// Rasterize only on navigation. The resulting BGRA pixels go to the game's
// existing Vulkan swapchain; no child window, focus transfer or dialog loop.
#[link(name="gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc:isize)->isize;
    fn CreateDIBSection(dc:isize,info:*const u32,usage:u32,bits:*mut *mut u32,section:isize,offset:u32)->isize;
    fn SelectObject(dc:isize,obj:isize)->isize;
    fn DeleteObject(obj:isize)->i32;
    fn DeleteDC(dc:isize)->i32;
    fn SetBkMode(dc:isize,mode:i32)->i32;
    fn SetTextColor(dc:isize,color:u32)->u32;
    fn CreateFontW(h:i32,w:i32,esc:i32,orientation:i32,weight:i32,italic:u32,underline:u32,strike:u32,
        charset:u32,out:u32,clip:u32,quality:u32,pitch:u32,name:*const u16)->isize;
    fn TextOutW(dc:isize,x:i32,y:i32,text:*const u16,len:i32)->i32;
    fn GdiFlush()->i32;
}
fn paint(frame:Option<&super::Frame>,s:Settings,row:usize,error:&str,width:usize,entry:Option<&Entry>)->Option<Vec<u32>> {
    let calibrating=row>=12;
    let row=if calibrating {row-3}else{row};
    const GOLD:u32=0xeccc87;
    const WHITE:u32=0xf6f3eb;
    const MUTED:u32=0xc0cce1;
    let mut bits=std::ptr::null_mut();
    let pad=(width-1920)/2;
    // Keep the calibration chart and keyboard centered at their authored size.
    // The settings panel can use the full display with fixed outer margins.
    let extra=if !calibrating && entry.is_none(){pad*2}else{0};
    let inset=pad-extra/2;
    let info=[40u32,width as u32,(-1080i32) as u32,0x200001,0,0,0,0,0,0];
    unsafe {
        let dc=CreateCompatibleDC(0);
        if dc==0{return None}
        let bitmap=CreateDIBSection(dc,info.as_ptr(),0,&mut bits,0,0);
        if bitmap==0 {DeleteDC(dc);return None}
        let old=SelectObject(dc,bitmap);
        {
            let data=std::slice::from_raw_parts_mut(bits,width*1080);
            for (i,c) in data.iter_mut().enumerate(){
                let px=frame.and_then(|f|f.pixels.get((i/width*f.height as usize/1080)*f.width as usize+i%width*f.width as usize/width)).copied().unwrap_or(0);
                *c=((px&0xfcfcfc)>>2)+0x070b19;
            }
            if calibrating {data.fill(0x080d17);}
            let mut rect=|x:usize,y:usize,w:usize,h:usize,color| {
                let w=if w>=1100 {w+extra}else{w};
                for j in y..y+h {data[j*width+inset+x..j*width+inset+x+w].fill(color);}
            };
            rect(174,150,1572,780,0x0e1628);
            rect(174,150,1572,3,GOLD);
            rect(174,927,1572,3,GOLD);
            rect(174,279,1572,1,0x53617a);
            if let Some(e)=entry {
                rect(240,304,1440,78,if e.selected {0x384c73}else{0x19253d});
                for i in 0..50 {
                    let x=240+i%10*145;
                    let y=410+i/10*80;
                    rect(x,y,135,70,if i==e.focus {GOLD}else{0x233450});
                }
            } else if calibrating {
                rect(174,150,1572,780,0x080d17);
                rect(174,150,1572,3,GOLD);
                rect(174,927,1572,3,GOLD);
                // Preview in captures. The HDR shader draws the actual pattern in nits.
                for j in 0..6 {for i in 0..10 {
                    let bright=(i+j)%2==0;
                    let gray=match row {9=>if bright {255}else{220},10=>255,_=>if bright {s.hdr.shadow_gain().round() as u32}else{0}};
                    rect(660+i*60,300+j*60,60,60,gray*0x010101);
                }}
            } else {
            rect(515,280,1,560,0x39455d);
            rect(204,324,281,80,0x34476c);
            rect(204,324,6,80,GOLD);
            for i in 0..12 {
                let y=285+40*i;
                rect(557,y,1142,38,if row==i {0x384c73}else{0x19253d});
                if row==i {rect(557,y,5,38,GOLD);}
            }
            }
            rect(204,840,1495,1,0x53617a);
        }
        SetBkMode(dc,1);
        let text=|x,y,size,weight,color:u32,value:&str| {
            let face:Vec<u16>=if size>45 {"Georgia"}else{"Segoe UI"}.encode_utf16().chain([0]).collect();
            let font=CreateFontW(-size,0,0,0,weight,0,0,0,1,0,0,4,0,face.as_ptr());
            let save=SelectObject(dc,font);
            SetTextColor(dc,(color&0xff00)|((color&255)<<16)|(color>>16));
            let value:Vec<u16>=value.encode_utf16().collect();
            let offset=inset+if x>=1000 {extra}else{0};
            TextOutW(dc,x+offset as i32,y,value.as_ptr(),value.len() as i32);
            SelectObject(dc,save);
            DeleteObject(font);
        };
        if let Some(e)=entry {
            text(240,185,48,500,WHITE,if e.label.is_empty() {"Enter a name"}else{&e.label});
            text(262,316,42,600,WHITE,&e.value);
            text(1490,326,28,500,GOLD,&format!("{} / {}",e.value.encode_utf16().count(),e.max));
            for i in 0..50 {
                let key=e.key(i);
                let x=240+(i%10) as i32*145+67-key.chars().count() as i32*9;
                text(x,424+(i/10) as i32*80,30,600,if e.focus==i {0x101729}else{WHITE},&key);
            }
            text(240,862,26,500,if error.is_empty(){MUTED}else{GOLD},if error.is_empty(){
                "A  Select     B  Delete     X  Shift     Y  Space     + / Enter  Confirm     − / Esc  Cancel"
            }else{error});
        } else if calibrating {
            let (title,value,help)=match row {
                9=>("Peak brightness",format!("{} nits",s.hdr.peak),"Raise until the squares blend together. If they stay visible, use the display’s rated peak."),
                10=>("Paper white",format!("{} nits",s.hdr.white),"Choose a comfortable white for text and menus in your usual room lighting."),
                _=>("Shadow detail",format!("{:+}",s.hdr.shadows),"Press ← until the box is solid black. Then press → until you can just see the squares."),
            };
            text(225,187,50,500,WHITE,title);
            text(1420,202,28,600,GOLD,&format!("HDR    {} / 3",row-8));
            let reported=HDR_PEAK.load(Ordering::Acquire);
            if row==9 && reported!=0 {
                text(790,206,26,500,MUTED,&format!("Windows reports {reported} nits"));
            }
            text(838,683,36,600,GOLD,&format!("‹   {value}   ›"));
            text(400,765,29,400,MUTED,help);
            text(225,863,27,500,MUTED,"↑ ↓   Step      ← →   Adjust");
            text(1000,863,27,600,WHITE,if row==11 {"A / Enter   Keep"}else{"A / Enter   Next"});
            text(1380,863,27,600,WHITE,"B / Esc   Cancel");
        } else {
        text(224,183,56,400,WHITE,"Settings");
        text(1512,200,25,600,GOLD,"P A U S E D");
        text(246,341,36,600,WHITE,"Video");
        let (w,h)=SIZES[s.size];
        let resolution=if w==0 {"Game default".into()} else {
            format!("{w} × {h}    {}",if w*9==h*16 {"16:9"}else{"21:9"})
        };
        let ready=HDR_READY.load(Ordering::Acquire);
        let hdr=match (s.hdr.enabled,ready) {(false,_)=>"Off",(true,true)=>"On",_=>"On • SDR fallback"};
        let levels=format!("{} / {} nits",s.hdr.peak,s.hdr.white);
        for (i,(label,value)) in [("Screen mode",MODES[s.mode]),("Render resolution",&resolution),
            ("Dynamic resolution",DYNAMIC[s.dynamic]),("Anisotropic filtering",FILTERS[s.filter]),("Anti-aliasing",AA[s.aa]),
            ("Shadow resolution",SHADOW_LABELS[s.shadows]),("Shadow filtering",PCF[s.pcf]),
            ("HDR",hdr),("Calibrate HDR",&levels),("Show FPS",FPS_POS[s.fps]),
            ("FPS detail",FPS_DETAIL[s.detail]),("Indirect lighting",INDIRECT[s.indirect])].iter().enumerate() {
            let y=287+i as i32*40;
            text(595,y,30,500,if row==i {WHITE}else{MUTED},label);
            text(1150,y,30,600,if row==i {GOLD}else{WHITE},value);
            if row==i && i!=8 {
                text(1090,y-5,40,600,GOLD,"‹");
                text(1640,y-5,40,600,GOLD,"›");
            }
        }
        let help=["Borderless fills the monitor. A narrower image keeps its original aspect ratio.",
            "Sets the 3D render size. Ultrawide keeps the interface centered.",
            "None uses the selected resolution. FSR upscales before the HUD.",
            "Anisotropic filtering sharpens textures viewed at an angle, such as roads.",
            "Smooths edges before the HUD. FXAA adjusts filter width to the scene.",
            "Higher values sharpen outdoor shadow edges. Applies when you resume.",
            "Soft smooths the edges of outdoor shadows. Applies when you resume.",
            if ready {"Uses Windows HDR. Calibrate for your display before applying."}else{"HDR unavailable. Check Windows HDR and Vulkan scRGB support."},
            "Adjust peak brightness, paper white and near-black detail.",
            "Choose where to display the frame rate. None hides the overlay.",
            ["Show the current frame rate.","Add a graph and the lowest and highest FPS over the last 10 seconds.",
             "Add CPU, GPU and memory usage.","Add frame times, 1% low FPS and dedicated GPU memory usage."][s.detail],
             "Contact shadows and bounced color. Requires Dynamic resolution: None."][row];
        text(560,782,27,400,if error.is_empty(){MUTED}else{0xffb895},if error.is_empty(){help}else{error});
        text(225,863,27,500,MUTED,"↑ ↓  Select      ← →  Change");
        text(1040,863,27,600,WHITE,if row==8 {"A / Enter   Calibrate"}else{"A / Enter   Apply"});
        text(1380,863,27,600,WHITE,"B / Esc   Cancel");
        }
        GdiFlush();
        let pixels=std::slice::from_raw_parts(bits,width*1080).to_vec();
        SelectObject(dc,old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        Some(pixels)
    }
}
