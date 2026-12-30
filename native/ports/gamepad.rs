// Windows player-one input for Kirikae. SDL's gamepad buttons are named by
// physical position, independent of the face labels printed by each vendor.
use super::{PadState, STICK_MAX, button};
use std::ffi::{CStr, c_char, c_void};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadType {
    SwitchPro,
    Xbox,
    DualSense,
    Default,
}

fn get_gamepad_type(name: &str) -> GamepadType {
    if name.contains("Switch Pro") || name.contains("Switch") {
        GamepadType::SwitchPro
    } else if name.contains("Xbox") || name.contains("Xinput") {
        GamepadType::Xbox
    } else if name.contains("DualSense") || name.contains("DualShock") {
        GamepadType::DualSense
    } else {
        GamepadType::Default
    }
}

type Handle = *mut c_void;
#[link(name = "SDL3", kind = "raw-dylib")]
unsafe extern "C" {
    fn SDL_SetHint(name: *const c_char, value: *const c_char) -> bool;
    fn SDL_InitSubSystem(flags: u32) -> bool;
    fn SDL_GetError() -> *const c_char;
    fn SDL_PumpEvents();
    fn SDL_SetGamepadEventsEnabled(enabled: bool);
    fn SDL_SetJoystickEventsEnabled(enabled: bool);
    fn SDL_UpdateGamepads();
    fn SDL_GetGamepads(count: *mut i32) -> *mut u32;
    fn SDL_free(p: Handle);
    fn SDL_OpenGamepad(id: u32) -> Handle;
    fn SDL_CloseGamepad(p: Handle);
    fn SDL_GetGamepadName(p: Handle) -> *const c_char;
    fn SDL_GamepadConnected(p: Handle) -> bool;
    fn SDL_GetGamepadButton(p: Handle, button: i32) -> bool;
    fn SDL_GetGamepadAxis(p: Handle, axis: i32) -> i16;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> isize;
}

static START: Once = Once::new();
static SAMPLE: Mutex<PadState> = Mutex::new(PadState { buttons: 0, left: (0, 0), right: (0, 0) });

fn convert(pressed: u32, axes: [i16; 6]) -> PadState {
    // SDL 0..14: south/east/west/north, back/guide/start, LS/RS,
    // shoulders, D-pad up/down/left/right. Guide belongs to the OS.
    // SDL already normalizes each controller family to the same positions.
    let buttons = [
        button::B, button::A, button::Y, button::X,
        button::MINUS, 0, button::PLUS, button::STICK_L, button::STICK_R,
        button::L, button::R, button::UP, button::DOWN, button::LEFT, button::RIGHT,
    ];

    let mut state = PadState::default();
    for (i, b) in buttons.into_iter().enumerate() {
        if pressed & (1 << i) != 0 {
            state.buttons |= b;
        }
    }
    
    // Triggers
    if axes[4] > 3855 { state.buttons |= button::ZL; }
    if axes[5] > 3855 { state.buttons |= button::ZR; }
    
    let axis = |v: i16| {
        let v = i32::from(v).clamp(-STICK_MAX, STICK_MAX);
        if v.abs() < 5500 { 0 } else { v }
    };
    state.left = (axis(axes[0]), -axis(axes[1]));
    state.right = (axis(axes[2]), -axis(axes[3]));
    state
}

fn worker() {
    // All SDL operations, including event pumping, stay on the initializing
    // thread. The guest receives a copy of the most recent sample.
    unsafe {
        for name in [
            c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS",
            c"SDL_JOYSTICK_HIDAPI_PS3",
            c"SDL_JOYSTICK_HIDAPI_PS3_SIXAXIS_DRIVER",
            c"SDL_JOYSTICK_HIDAPI_PS4",
            c"SDL_JOYSTICK_HIDAPI_PS5",
            c"SDL_JOYSTICK_HIDAPI_SWITCH",
            c"SDL_JOYSTICK_HIDAPI_SWITCH2",
            c"SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS",
        ] {
            SDL_SetHint(name.as_ptr(), c"1".as_ptr());
        }
        if !SDL_InitSubSystem(0x2000) {
            eprintln!("Three Hopes: SDL gamepad setup failed: {:?}", CStr::from_ptr(SDL_GetError()));
            return;
        }
        SDL_SetGamepadEventsEnabled(false);
        SDL_SetJoystickEventsEnabled(false);
        let mut pads: Vec<(u32, Handle, PadState)> = Vec::new();
        let mut scan = Instant::now();
        let mut active = None;
        loop {
            SDL_PumpEvents();
            SDL_UpdateGamepads();
            pads.retain(|&(_, pad, _)| {
                if SDL_GamepadConnected(pad) { return true; }
                SDL_CloseGamepad(pad);
                false
            });
            if Instant::now() >= scan {
                scan = Instant::now() + Duration::from_millis(800);
                let mut count = 0;
                let ids = SDL_GetGamepads(&mut count);
                if !ids.is_null() {
                    for index in 0..count {
                        let id = *ids.add(index as usize);
                        if pads.iter().any(|v| v.0 == id) { continue; }
                        let pad = SDL_OpenGamepad(id);
                        if pad.is_null() { continue; }
                        let name = SDL_GetGamepadName(pad);
                        if !name.is_null() {
                            let name = CStr::from_ptr(name).to_string_lossy();
                            eprintln!("Three Hopes: SDL controller {id}: {name} ({:?})", get_gamepad_type(&name));
                        }
                        pads.push((id, pad, PadState::default()));
                    }
                    SDL_free(ids.cast());
                }
            }
            for (id, pad, previous) in &mut pads {
                let mut pressed = 0;
                for i in 0..15 {
                    if SDL_GetGamepadButton(*pad, i) { pressed |= 1 << i; }
                }
                let axes = std::array::from_fn(|i| SDL_GetGamepadAxis(*pad, i as i32));
                let state = convert(pressed, axes);
                if state.buttons & !previous.buttons != 0 ||
                    (state != PadState::default() && *previous == PadState::default()) {
                    active = Some(*id);
                }
                *previous = state;
            }
            let selected = pads.iter().find(|p| Some(p.0) == active).or_else(|| pads.first());
            *SAMPLE.lock().unwrap() = selected.map(|p| p.2).unwrap_or_default();
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

pub fn poll() -> Option<PadState> {
    if crate::display::headless() { return None; }
    START.call_once(|| { std::thread::spawn(worker); });
    let crate::display::WindowHandle::Win32 { hwnd, .. } = crate::display::window_handle()? else {
        return None;
    };
    // Don't pass background controller activity to the game or a name dialog.
    if unsafe { GetForegroundWindow() } != hwnd { return None; }
    Some(*SAMPLE.lock().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pro_layout() {
        for (i, bit) in [1, 0, 3, 2, 11, 64, 10, 4, 5, 6, 7, 13, 15, 12, 14].into_iter().enumerate() {
            assert_eq!(convert(1 << i, [0;6]).buttons, 1u64.checked_shl(bit).unwrap_or(0));
        }
        let p = convert(0, [-32768, -32768, 32767, 32767, 32767, 32767]);
        assert_eq!(p.left, (-32767, 32767));
        assert_eq!(p.right, (32767, -32767));
        assert_eq!(p.buttons, button::ZL | button::ZR);
        assert_eq!(convert(0, [3500;6]), PadState::default());
    }
}
