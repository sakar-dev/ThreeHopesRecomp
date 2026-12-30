use super::*;
use std::{collections::VecDeque, time::{Duration,Instant}, sync::mpsc};

// Measure intervals between game presents, excluding menu and calibration draws.
#[derive(Default)]
struct Meter {
    last: Option<Instant>,
    samples: VecDeque<(Instant,f64)>,
    rendered: Option<Instant>,
    key: (usize,u32,bool,bool,u32),
    pixels: Vec<u8>,
    spans: Vec<(u32,u32,u32)>,
    counters: Option<mpsc::Receiver<String>>,
    hardware: String,
}

fn origin(pos:usize,dx:u32,dy:u32)->(u32,u32){
    let pad=12.min(dx/2).min(dy/2);
    (match (pos-1)%3 {0=>pad,1=>dx/2,_=>dx-pad},if pos<=3 {pad}else{dy-pad})
}

thread_local! {static METER:std::cell::RefCell<Meter>=Default::default();}

pub(crate) fn frame<T>(s:Settings,w:u32,h:u32,bar:u32,hdr:bool,rgba:bool,menu:bool,
    upload:impl FnOnce(&[u8],u32,u32,u32,&[(u32,u32,u32)])->Option<T>)->Option<T>{
    METER.with_borrow_mut(|m|{
        if s.fps==0 || menu || PAUSED.load(Ordering::Acquire) {
            if m.last.is_some(){*m=Meter::default()}
            return None
        }
        let now=Instant::now();
        if let Some(last)=m.last.replace(now){
            m.samples.push_back((now,(now-last).as_secs_f64()*1000.));
        }
        while m.samples.front().is_some_and(|(t,_)|now-*t>Duration::from_secs(10)){
            m.samples.pop_front();
        }
        let cols=if s.detail==0 {6}else{22};
        let mut unit=(h/54).clamp(15,36);
        if (s.fps-1)%3!=1 && bar>=cols*10+12 {unit=unit.min((bar-12)/cols);}
        let width=unit*cols;
        let height=unit*[3,7,10,14][s.detail]/2;
        if w<width || h<height{return None}
        let key=(s.detail,unit,hdr,rgba,s.hdr.white);
        if m.key!=key || m.rendered.is_none_or(|t|(now-t).as_millis()>=250){
            if s.detail>=2 {
                let rx=m.counters.get_or_insert_with(start_counters);
                if let Some(line)=rx.try_iter().last(){m.hardware=line}
            } else {m.counters=None;}
            let pixels=m.draw(width,height,unit,now,s.detail)?;
            // Presentation is a transfer, so skip empty runs instead of
            // copying zero-alpha pixels over the game.
            m.spans.clear();
            for (y,row) in pixels.chunks_exact(width as usize).enumerate(){
                let mut x=0;
                while x<row.len(){
                    if row[x]==0 {x+=1;continue}
                    let start=x;
                    while x<row.len() && row[x]!=0 {x+=1}
                    m.spans.push((start as u32,y as u32,(x-start) as u32));
                }
            }
            m.pixels=encode(pixels,hdr,rgba,s.hdr.white);
            m.key=key;
            m.rendered=Some(now);
        }
        let (x,y)=origin(s.fps,w-width,h-height);
        upload(&m.pixels,x,y,width,&m.spans)
    })
}

fn encode(pixels:Vec<u32>,hdr:bool,rgba:bool,white:u32)->Vec<u8>{
    let mut out=Vec::with_capacity(pixels.len()*if hdr {8}else{4});
    if hdr {
        // scRGB uses 80 nits per unit. All panel colors are normal FP16 values or zero.
        let lut:[u16;256]=std::array::from_fn(|i|{
            let c=i as f32/255.;
            let linear=if c<=0.04045 {c/12.92}else{((c+0.055)/1.055).powf(2.4)};
            (((linear*white as f32/80.).to_bits()+4096).saturating_sub(112<<23)>>13) as u16
        });
        for p in pixels {
            for shift in [16,8,0]{out.extend(lut[((p>>shift)&255) as usize].to_le_bytes())}
            out.extend(0x3c00u16.to_le_bytes());
        }
    }else{
        for p in pixels {
            let [b,g,r,_]=p.to_le_bytes();
            out.extend(if rgba {[r,g,b,255]}else{[b,g,r,255]});
        }
    }
    out
}

impl Meter{
    fn draw(&self,w:u32,h:u32,u:u32,now:Instant,detail:usize)->Option<Vec<u32>>{
        let mut times:Vec<_>=self.samples.iter().map(|v|v.1).collect();
        let recent:Vec<_>=self.samples.iter().rev().take_while(|(t,_)|now-*t<Duration::from_secs(1)).map(|v|v.1).collect();
        let avg=recent.iter().sum::<f64>()/recent.len().max(1) as f64;
        let rate=|ms:f64|if ms>0. {format!("{:.0}",1000./ms)}else{"--".into()};
        let mut bits=std::ptr::null_mut();
        let info=[40,w,(-(h as i32)) as u32,0x200001,0,0,0,0,0,0];
        unsafe{
            let dc=CreateCompatibleDC(0);
            if dc==0{return None}
            let bmp=CreateDIBSection(dc,info.as_ptr(),0,&mut bits,0,0);
            if bmp==0 {DeleteDC(dc);return None}
            let old=SelectObject(dc,bmp);
            let data=std::slice::from_raw_parts_mut(bits,(w*h) as usize);
            data.fill(0);
            if detail>0 {
                let span=w-u;
                let top=u*3/2;
                let base=3*u;
                for row in [top,(top+base)/2,base] {
                    let left=(row*w+u/2) as usize;
                    data[left..left+span as usize].fill(0x273846);
                }
                let peak=times.iter().copied().fold(33.34,f64::max);
                let mut prev=None;
                for &(t,ms) in &self.samples{
                    let x=w-u/2-1-((now-t).as_secs_f64()*span as f64/10.) as u32;
                    let y=base-((base-top) as f64*ms/peak) as u32;
                    let (px,py)=prev.unwrap_or((x,y));
                    for i in px..=x{
                        let j=py as i32+(y as i32-py as i32)*(i-px) as i32/(x-px).max(1) as i32;
                        let next=if i==x {y as i32}else{py as i32+(y as i32-py as i32)*(i+1-px) as i32/(x-px).max(1) as i32};
                        for row in j.min(next)..=j.max(next){data[row as usize*w as usize+i as usize]=0x72e6ab;}
                    }
                    if px==x {for j in py.min(y)..=py.max(y){data[(j*w+x) as usize]=0x72e6ab;}}
                    prev=Some((x,y));
                }
                times.sort_unstable_by(f64::total_cmp);
            }
            SetBkMode(dc,1);
            let face:Vec<_>="Consolas".encode_utf16().chain([0]).collect();
            let text=|x:u32,y:u32,size:u32,color:u32,line:&str|{
                let font=CreateFontW(-(size as i32),0,0,0,600,0,0,0,1,0,0,4,0,face.as_ptr());
                let save=SelectObject(dc,font);
                SetTextColor(dc,color.swap_bytes()>>8);
                let chars:Vec<_>=line.encode_utf16().collect();
                TextOutW(dc,x as i32,y as i32,chars.as_ptr(),chars.len() as i32);
                SelectObject(dc,save);
                DeleteObject(font);
            };
            text(u/2,u/5,u,0x91f5ab,&format!("{} FPS",rate(avg)));
            if detail>0{
                text(6*u,u/4,u*9/10,0xe1edf6,&format!("MIN {}  MAX {}  {:.1} ms",
                    rate(*times.last().unwrap_or(&0.)),rate(*times.first().unwrap_or(&0.)),avg));
            }
            if detail>=2{
                let mut lines=self.hardware.lines();
                text(u/2,7*u/2,u*9/10,0x8cd5ff,lines.next().unwrap_or("CPU --   GPU --   RAM --"));
                if detail==3{
                    let tail=&times[times.len()-times.len().div_ceil(100)..];
                    let low=rate(tail.iter().sum::<f64>()/tail.len().max(1) as f64);
                    text(u/2,9*u/2,u*9/10,0xffcd82,&format!("1% LOW {} FPS   PEAK {:.1} ms",low,times.last().unwrap_or(&0.)));
                    text(u/2,11*u/2,u*9/10,0xe1edf6,lines.next().unwrap_or("VRAM --"));
                }
            }
            GdiFlush();
            let result=std::slice::from_raw_parts(bits,(w*h) as usize).to_vec();
            SelectObject(dc,old);
            DeleteObject(bmp);
            DeleteDC(dc);
            Some(result)
        }
    }
}

// Windows counters can block during discovery. Keep them off the presentation thread.
#[link(name="pdh")]
unsafe extern "system" {
    fn PdhOpenQueryW(source:*const u16,user:usize,q:*mut isize)->u32;
    fn PdhAddEnglishCounterW(q:isize,path:*const u16,user:usize,c:*mut isize)->u32;
    fn PdhCollectQueryData(q:isize)->u32;
    fn PdhGetFormattedCounterValue(c:isize,fmt:u32,ty:*mut u32,value:*mut Value)->u32;
    fn PdhGetFormattedCounterArrayW(c:isize,fmt:u32,size:*mut u32,count:*mut u32,items:*mut Item)->u32;
    fn PdhCloseQuery(q:isize)->u32;
}
#[repr(C)]
#[derive(Default)]
struct Value{status:u32,number:f64}
#[repr(C)]
struct Item{name:*const u16,value:Value}

fn gpu(c:isize,prefix:&[u16],sum:bool)->Option<f64>{
    unsafe{
        let (mut size,mut count)=(0,0);
        let fmt=0x200|0x8000; // PDH_FMT_DOUBLE | PDH_FMT_NOCAP100
        if PdhGetFormattedCounterArrayW(c,fmt,&mut size,&mut count,std::ptr::null_mut())!=0x800007d2{return None}
        let mut storage=vec![0u64;size.div_ceil(8) as usize];
        let ptr=storage.as_mut_ptr().cast::<Item>();
        if PdhGetFormattedCounterArrayW(c,fmt,&mut size,&mut count,ptr)!=0{return None}
        std::slice::from_raw_parts(ptr,count as usize).iter()
            .filter(|i|i.value.status<=1 && !i.name.is_null() && prefix.iter().enumerate().all(|(j,v)|*i.name.add(j)==*v))
            .map(|i|i.value.number).reduce(|a,b|if sum {a+b}else{a.max(b)})
    }
}

fn start_counters()->mpsc::Receiver<String>{
    let (tx,rx)=mpsc::sync_channel(1);
    let _=std::thread::Builder::new().name("FPS counters".into()).spawn(move||unsafe{
        let mut q=0;
        if PdhOpenQueryW(std::ptr::null(),0,&mut q)!=0{return}
        let counter=|path:&str|{
            let mut c=0;
            let name:Vec<_>=path.encode_utf16().chain([0]).collect();
            PdhAddEnglishCounterW(q,name.as_ptr(),0,&mut c);
            c
        };
        let cpu=counter(r"\Processor(_Total)\% Processor Time");
        let engines=counter(r"\GPU Engine(*)\Utilization Percentage");
        let memory=counter(r"\GPU Process Memory(*)\Dedicated Usage");
        let pid=std::process::id();
        #[cfg(test)]
        let pid=std::env::var("HOPES_TEST_PID").ok().and_then(|p|p.parse().ok()).unwrap_or(pid);
        let prefix:Vec<_>=format!("pid_{pid}_").encode_utf16().collect();
        unsafe extern "system" {fn GlobalMemoryStatusEx(info:*mut u64)->i32;}
        loop{
            PdhCollectQueryData(q);
            let mut v=Value::default();
            let cpu=if PdhGetFormattedCounterValue(cpu,0x200,std::ptr::null_mut(),&mut v)==0 && v.status<=1{
                format!("{:.0}%",v.number)
            }else{"--".into()};
            let load=gpu(engines,&prefix,false).map(|x|format!("{:.0}%",x.min(100.))).unwrap_or("--".into());
            let vram=gpu(memory,&prefix,true).map(|x|format!("{:.2} GiB",x/1073741824.)).unwrap_or("--".into());
            let mut mem=[0u64;8];
            mem[0]=64;
            let ram=if GlobalMemoryStatusEx(mem.as_mut_ptr())!=0{
                format!("{:.1}/{:.0} GiB",(mem[1]-mem[2]) as f64/1073741824.,mem[1] as f64/1073741824.)
            }else{"--".into()};
            if tx.send(format!("CPU {cpu}  GPU {load}  RAM {ram}\nVRAM {vram}   FRAME TIME / 10s")).is_err(){break}
            std::thread::sleep(Duration::from_secs(1));
        }
        PdhCloseQuery(q);
    });
    rx
}

#[test]
fn render_fps_levels(){
    let now=Instant::now();
    let mut m=Meter{hardware:"CPU 100%  GPU 100%  RAM 31.2/32 GiB\nVRAM 10.25 GiB   FRAME TIME / 10s".into(),..Default::default()};
    for i in (0..600).rev(){
        m.samples.push_back((now-Duration::from_millis(i*16),if i%90==0 {37.}else{16.5}));
    }
    if std::env::var_os("HOPES_TEST_COUNTERS").is_some(){
        let rx=start_counters();
        for _ in 0..2 {eprintln!("{}",rx.recv_timeout(Duration::from_secs(8)).unwrap());}
    }
    for detail in 0..4{
        let w=if detail==0 {120}else{440};
        let h=[30,70,100,140][detail];
        let p=m.draw(w,h,20,now,detail).unwrap();
        assert!(p.iter().any(|v|v&0xffffff==0x91f5ab));
        if let Some(path)=std::env::var_os("HOPES_TEST_PANEL"){
            super::super::write_png(&std::path::Path::new(&path).join(format!("level{detail}.png")),w,h,&p).unwrap();
        }
    }
}

#[test]
fn pillarbox_and_transparent_runs(){
    for fps in [1,3,4,6] {
        for detail in 0..4 {
            let s=Settings{fps,detail,..Default::default()};
            frame(s,3440,1440,440,true,false,false,|_,x,_,w,runs|{
                assert!(x+w<=440 || x>=3000);
                assert!(!runs.is_empty());
                assert!(runs.iter().all(|&(l,_,len)|l+len<=w && len<w));
                Some(())
            }).unwrap();
        }
    }
}
#[test]
fn overlay_positions_and_formats(){
    for i in 1..=6 {assert_eq!(origin(i,100,60),([12,50,88][(i-1)%3],if i<=3 {12}else{48}));}
    assert_eq!(encode(vec![0x123456],false,true,160),[18,52,86,255]);
    assert_eq!(encode(vec![0x123456],false,false,160),[86,52,18,255]);
    assert_eq!(encode(vec![0xffffff],true,false,160),[0,64,0,64,0,64,0,60]);
}
