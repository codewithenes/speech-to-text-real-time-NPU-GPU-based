use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use once_cell::sync::Lazy;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT, VK_SPACE, VK_OEM_102, VK_F8, VK_OEM_5
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN
};
use tracing::{info, error};

#[derive(Copy, Clone)]
struct SafeHhook(HHOOK);
unsafe impl Send for SafeHhook {}
unsafe impl Sync for SafeHhook {}

static HOOK: Lazy<Mutex<Option<SafeHhook>>> = Lazy::new(|| {
    Mutex::new(None)
});
static HOTKEY_CALLBACK_TX: Lazy<Mutex<Option<Sender<HotkeyEvent>>>> = Lazy::new(|| {
    Mutex::new(None)
});

// States to track
static CTRL_PRESSED: AtomicBool = AtomicBool::new(false);
static ALT_PRESSED: AtomicBool = AtomicBool::new(false);
static SHIFT_PRESSED: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub enum HotkeyEvent {
    Triggered,
}

pub struct HotkeyHookManager;

impl HotkeyHookManager {
    pub fn start(tx: Sender<HotkeyEvent>, shortcut_str: String) {
        if let Ok(mut guard) = HOTKEY_CALLBACK_TX.lock() {
            *guard = Some(tx);
        }
        
        let parsed_vk = parse_shortcut_to_vk(&shortcut_str);
        let parsed_modifiers = parse_shortcut_modifiers(&shortcut_str);
        
        info!("Parsed global hotkey: {:?} with modifiers {:?}", parsed_vk, parsed_modifiers);

        std::thread::spawn(move || {
            unsafe {
                let hinstance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                    .unwrap_or_default();
                
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(low_level_keyboard_proc),
                    hinstance,
                    0
                ).unwrap_or_default();

                if hook.is_invalid() {
                    error!("Failed to register low-level keyboard hook!");
                    return;
                }
                
                if let Ok(mut guard) = HOOK.lock() {
                    *guard = Some(SafeHhook(hook));
                }
                info!("Registered Win32 keyboard hook successfully.");

                // Start Win32 message pump for this thread to process hooks
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                // Clean up when message loop exits
                let h_opt = if let Ok(guard) = HOOK.lock() {
                    *guard
                } else {
                    None
                };
                if let Some(SafeHhook(h)) = h_opt {
                    let _ = UnhookWindowsHookEx(h);
                }
            }
        });
    }

    pub fn stop() {
        let h_opt = if let Ok(mut guard) = HOOK.lock() {
            let h = *guard;
            *guard = None;
            h
        } else {
            None
        };
        if let Some(SafeHhook(h)) = h_opt {
            unsafe {
                let _ = UnhookWindowsHookEx(h);
            }
            info!("Win32 keyboard hook unregistered.");
        }
    }
}

// Low-level keyboard hook callback procedure
unsafe extern "system" fn low_level_keyboard_proc(
    ncode: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ncode >= 0 {
        let event_type = wparam.0 as u32;
        let kb_struct = *(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk_code = kb_struct.vkCode;
        
        let is_keydown = event_type == WM_KEYDOWN || event_type == WM_SYSKEYDOWN;
        
        // Track modifier keys
        if vk_code == 162 || vk_code == 163 { // VK_LCONTROL / VK_RCONTROL
            CTRL_PRESSED.store(is_keydown, Ordering::Relaxed);
        }
        if vk_code == 164 || vk_code == 165 { // VK_LMENU / VK_RMENU (Alt)
            ALT_PRESSED.store(is_keydown, Ordering::Relaxed);
        }
        if vk_code == 160 || vk_code == 161 { // VK_LSHIFT / VK_RSHIFT
            SHIFT_PRESSED.store(is_keydown, Ordering::Relaxed);
        }

        if is_keydown {
            // Get shortcut details from global configurations
            let shortcut_str = crate::utils::config::APP_CONFIG.read().ok()
                .map(|c| c.hotkeys.current_shortcut.clone())
                .unwrap_or_else(|| "ctrl+<".to_string());
                
            let target_vk = parse_shortcut_to_vk(&shortcut_str);
            let needs_ctrl = shortcut_str.contains("ctrl");
            let needs_alt = shortcut_str.contains("alt");
            let needs_shift = shortcut_str.contains("shift");

            let ctrl_ok = !needs_ctrl || CTRL_PRESSED.load(Ordering::Relaxed) || GetKeyState(VK_CONTROL.0 as i32) < 0;
            let alt_ok = !needs_alt || ALT_PRESSED.load(Ordering::Relaxed) || GetKeyState(VK_MENU.0 as i32) < 0;
            let shift_ok = !needs_shift || SHIFT_PRESSED.load(Ordering::Relaxed) || GetKeyState(VK_SHIFT.0 as i32) < 0;

            if ctrl_ok && alt_ok && shift_ok {
                let pressed_vk = VIRTUAL_KEY(vk_code as u16);
                
                // Check if pressed key matches target
                let is_match = match target_vk {
                    VK_OEM_102 => pressed_vk == VK_OEM_102 || pressed_vk == VK_OEM_5 || pressed_vk.0 == 226 || pressed_vk.0 == 220, // Handle OEM_102/5 (< key)
                    other => pressed_vk == other
                };

                if is_match {
                    if let Ok(guard) = HOTKEY_CALLBACK_TX.lock() {
                        if let Some(ref tx) = *guard {
                            let _ = tx.send(HotkeyEvent::Triggered);
                            // Consume the key stroke to prevent default behaviors in target apps
                            return LRESULT(1); 
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(None, ncode, wparam, lparam)
}

fn parse_shortcut_to_vk(shortcut: &str) -> VIRTUAL_KEY {
    let lower = shortcut.to_lowercase();
    let parts: Vec<&str> = lower.split('+').collect();
    let last = parts.last().cloned().unwrap_or("");
    
    match last {
        "space" => VK_SPACE,
        "<" => VK_OEM_102,
        "f8" => VK_F8,
        "q" => VIRTUAL_KEY(0x51), // VK_Q
        "z" => VIRTUAL_KEY(0x5A), // VK_Z
        "x" => VIRTUAL_KEY(0x58), // VK_X
        _ => VK_OEM_102, // default fallback
    }
}

fn parse_shortcut_modifiers(shortcut: &str) -> (bool, bool, bool) {
    let lower = shortcut.to_lowercase();
    (
        lower.contains("ctrl"),
        lower.contains("alt"),
        lower.contains("shift")
    )
}
