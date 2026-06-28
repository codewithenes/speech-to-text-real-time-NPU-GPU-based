use std::mem::size_of;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY, VK_CONTROL, VK_RETURN
};
use tracing::{info, error};

pub fn copy_to_clipboard(text: &str) -> Result<(), &'static str> {
    unsafe {
        if OpenClipboard(HWND(std::ptr::null_mut())).is_err() {
            return Err("Failed to open clipboard");
        }
        
        let _ = EmptyClipboard();

        
        // Convert to wide UTF-16 string with null-terminator
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let size = utf16.len() * size_of::<u16>();
        
        // Allocate global memory
        let h_global = windows::Win32::System::Memory::GlobalAlloc(
            windows::Win32::System::Memory::GMEM_MOVEABLE,
            size
        ).map_err(|_| "Failed to allocate global memory")?;
        
        let ptr = windows::Win32::System::Memory::GlobalLock(h_global);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err("Failed to lock global memory");
        }
        
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr as *mut u16, utf16.len());
        let _ = windows::Win32::System::Memory::GlobalUnlock(h_global);
        
        // 13 represents CF_UNICODETEXT
        if SetClipboardData(13, HANDLE(h_global.0)).is_err() {
            let _ = CloseClipboard();
            return Err("Failed to set clipboard data");
        }
        
        let _ = CloseClipboard();
        info!("Copied text to clipboard successfully.");
        Ok(())
    }
}

pub fn simulate_paste() {
    unsafe {
        // Prepare Ctrl+V keyboard inputs
        let mut inputs = [INPUT::default(); 4];
        
        // 1. Ctrl Down
        inputs[0].r#type = INPUT_KEYBOARD;
        inputs[0].Anonymous.ki = KEYBDINPUT {
            wVk: VK_CONTROL,
            wScan: 0,
            dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
            time: 0,
            dwExtraInfo: 0,
        };
        
        // 2. V Down (VK_V is 0x56)
        inputs[1].r#type = INPUT_KEYBOARD;
        inputs[1].Anonymous.ki = KEYBDINPUT {
            wVk: VIRTUAL_KEY(0x56), 
            wScan: 0,
            dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
            time: 0,
            dwExtraInfo: 0,
        };
        
        // 3. V Up
        inputs[2].r#type = INPUT_KEYBOARD;
        inputs[2].Anonymous.ki = KEYBDINPUT {
            wVk: VIRTUAL_KEY(0x56),
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
        
        // 4. Ctrl Up
        inputs[3].r#type = INPUT_KEYBOARD;
        inputs[3].Anonymous.ki = KEYBDINPUT {
            wVk: VK_CONTROL,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
        
        let sent = SendInput(&inputs, size_of::<INPUT>() as i32);
        if sent != 4 {
            error!("Failed to send simulated Ctrl+V input. Sent only {} events.", sent);
        }
    }
}

pub fn simulate_typing(text: &str) {
    unsafe {
        let mut inputs = Vec::new();
        
        for c in text.chars() {
            // Check if char is return/enter
            if c == '\n' {
                let mut down = INPUT::default();
                down.r#type = INPUT_KEYBOARD;
                down.Anonymous.ki = KEYBDINPUT {
                    wVk: VK_RETURN,
                    wScan: 0,
                    dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                };
                
                let mut up = INPUT::default();
                up.r#type = INPUT_KEYBOARD;
                up.Anonymous.ki = KEYBDINPUT {
                    wVk: VK_RETURN,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                };
                
                inputs.push(down);
                inputs.push(up);
                continue;
            }

            // Encode characters via Unicode SendInput events (avoids layout problems)
            let mut utf16_buf = [0u16; 2];
            let encoded = c.encode_utf16(&mut utf16_buf);
            
            for &wchar in encoded.iter() {
                let mut down = INPUT::default();
                down.r#type = INPUT_KEYBOARD;
                down.Anonymous.ki = KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: wchar,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                };
                
                let mut up = INPUT::default();
                up.r#type = INPUT_KEYBOARD;
                up.Anonymous.ki = KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: wchar,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                };
                
                inputs.push(down);
                inputs.push(up);
            }
        }
        
        let sent = SendInput(&inputs, size_of::<INPUT>() as i32);
        if sent != inputs.len() as u32 {
            error!("Typing simulation sent only {} of {} inputs", sent, inputs.len());
        }
    }
}

pub fn simulate_enter() {
    unsafe {
        let mut inputs = [INPUT::default(); 2];
        inputs[0].r#type = INPUT_KEYBOARD;
        inputs[0].Anonymous.ki = KEYBDINPUT {
            wVk: VK_RETURN,
            wScan: 0,
            dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0),
            time: 0,
            dwExtraInfo: 0,
        };
        inputs[1].r#type = INPUT_KEYBOARD;
        inputs[1].Anonymous.ki = KEYBDINPUT {
            wVk: VK_RETURN,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}
