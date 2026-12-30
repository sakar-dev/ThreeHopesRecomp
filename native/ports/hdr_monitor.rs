// The Vulkan surface format list alone also advertises scRGB on SDR desktops.
// Ask DXGI which colour space Windows actually uses for the game's monitor.
use std::ffi::c_void;
type Ptr = *mut c_void;

#[link(name="user32")]
unsafe extern "system" {
    fn MonitorFromWindow(window:isize, flags:u32)->isize;
}
#[link(name="dxgi")]
unsafe extern "system" {
    fn CreateDXGIFactory1(id:*const u32, result:*mut Ptr)->i32;
}
// IID_IDXGIFactory1 and IID_IDXGIOutput6 in Windows GUID memory order.
const FACTORY:[u32;4]=[0x770aae78,0x4dba_f26f,0x3c25_29a8,0x87b3_d183];
const OUTPUT:[u32;4]=[0x068346e8,0x4b84_aaec,0x7f13_d7ad,0xa177_3f51];
#[repr(C)]
#[derive(Default)]
struct Desc {
    name:[u16;32], rect:[i32;4], attached:i32, rotation:u32, monitor:isize,
    bits:u32, space:u32, primaries:[f32;8], min:f32, max:f32, full:f32,
}
struct Com(Ptr);
impl Com {
    unsafe fn slot(&self,n:usize)->Ptr {
        unsafe { *(*(self.0 as *const *const Ptr)).add(n) }
    }
    // IDXGIFactory1::EnumAdapters1 and IDXGIAdapter::EnumOutputs.
    unsafe fn item(&self,slot:usize,index:u32)->Option<Com> {
        let mut p=std::ptr::null_mut();
        let f:unsafe extern "system" fn(Ptr,u32,*mut Ptr)->i32=unsafe {std::mem::transmute(self.slot(slot))};
        (unsafe {f(self.0,index,&mut p)}>=0).then(||Com(p))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let release:unsafe extern "system" fn(Ptr)->u32=std::mem::transmute(self.slot(2));
            release(self.0);
        }
    }
}
pub(super) fn monitor()->isize {
    let Some(crate::display::WindowHandle::Win32{hwnd,..})=crate::display::window_handle() else {return 0};
    unsafe {MonitorFromWindow(hwnd,2)}
}
pub(super) fn peak(monitor:isize)->Option<u32> {
    if monitor==0 {return None}
    unsafe {
        let mut p=std::ptr::null_mut();
        if CreateDXGIFactory1(FACTORY.as_ptr(),&mut p)<0 {return None}
        let factory=Com(p);
        for i in 0.. {
            let Some(adapter)=factory.item(12,i) else {break};
            for j in 0.. {
                let Some(output)=adapter.item(7,j) else {break};
                let query:unsafe extern "system" fn(Ptr,*const u32,*mut Ptr)->i32=std::mem::transmute(output.slot(0));
                if query(output.0,OUTPUT.as_ptr(),&mut p)<0 {continue}
                let output6=Com(p);
                let desc:unsafe extern "system" fn(Ptr,*mut Desc)->i32=std::mem::transmute(output6.slot(27));
                let mut d=Desc::default();
                if desc(output6.0,&mut d)>=0 && d.monitor==monitor && d.attached!=0 {
                    // DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020.
                    return (d.space==12).then_some(d.max.round() as u32)
                }
            }
        }
    }
    None
}
