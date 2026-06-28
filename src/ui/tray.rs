use std::sync::mpsc::Sender;
use std::sync::Mutex;
use once_cell::sync::Lazy;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, PostQuitMessage, RegisterClassW, TrackPopupMenu,
    HMENU, MSG, MF_STRING, TPM_LEFTALIGN, WM_DESTROY, WM_RBUTTONUP, WM_USER, WNDCLASSW,
    IDI_APPLICATION, LoadIconW, TranslateMessage
};

use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, NIF_ICON, NIF_MESSAGE, NIF_TIP
};
use tracing::{info, error};

const WM_TRAYICON: u32 = WM_USER + 101;
const ID_TRAY_SETTINGS: usize = 2001;
const ID_TRAY_BENCHMARK: usize = 2002;
const ID_TRAY_CLEAR_LOGS: usize = 2003;
const ID_TRAY_EXIT: usize = 2004;

pub struct TrayIcon {
    hwnd: HWND,
    nid: NOTIFYICONDATAW,
}

pub enum TrayEvent {
    OpenSettings,
    RunBenchmark,
    ExitApp,
}

static TRAY_CALLBACK_TX: Lazy<Mutex<Option<Sender<TrayEvent>>>> = Lazy::new(|| {
    Mutex::new(None)
});

impl TrayIcon {
    pub fn create(tx: Sender<TrayEvent>) -> Result<Self, String> {
        let (hwnd_tx, hwnd_rx) = std::sync::mpsc::channel::<isize>();
        
        // Spawn dedicated tray loop thread
        std::thread::spawn(move || {
            unsafe {
                let class_name = windows::core::w!("SoundToTextTrayClass");
                let wnd_class = WNDCLASSW {
                    lpfnWndProc: Some(tray_wnd_proc),
                    hInstance: windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default().into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };

                let _ = RegisterClassW(&wnd_class);

                // Invisible background window to catch message pump notifications
                let hwnd = CreateWindowExW(
                    windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                    class_name,
                    windows::core::w!("SoundToTextTrayWindow"),
                    windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0),
                    0, 0, 0, 0,
                    HWND(std::ptr::null_mut()),
                    HMENU(std::ptr::null_mut()),
                    wnd_class.hInstance,
                    None
                ).unwrap_or_default();

                if hwnd.0.is_null() {
                    error!("Failed to create background window for tray!");
                    return;
                }

                // Expose callback channel to WndProc in a thread-safe way
                if let Ok(mut guard) = TRAY_CALLBACK_TX.lock() {
                    *guard = Some(tx);
                }

                let _ = hwnd_tx.send(hwnd.0 as isize);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });

        let hwnd_raw = hwnd_rx.recv().map_err(|e| e.to_string())?;
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);

        unsafe {
            // Load application icon (standard fallback or embedded resource)
            let h_icon = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
            
            let mut tip_bytes = [0u16; 128];
            let tip_str = "Ryzen STT (Ryzen AI NPU Active)\0";
            let tip_wide: Vec<u16> = tip_str.encode_utf16().collect();
            tip_bytes[..tip_wide.len()].copy_from_slice(&tip_wide);

            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_TRAYICON,
                hIcon: h_icon,
                szTip: tip_bytes,
                ..Default::default()
            };

            if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                return Err("Failed to register shell notify tray icon".to_string());
            }

            info!("System Tray registered successfully.");
            Ok(TrayIcon { hwnd, nid })
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            let _ = DestroyWindow(self.hwnd);
            info!("System Tray unregistered and cleaned.");
        }
    }
}

// System Tray Window Procedure handler
unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let tray_event = lparam.0 as u32;
            if tray_event == WM_RBUTTONUP {
                // Render custom Win32 context menu at mouse cursor position
                let mut cursor = windows::Win32::Foundation::POINT::default();
                let _ = GetCursorPos(&mut cursor);
                
                let h_menu = CreatePopupMenu().unwrap();
                
                let settings_str: Vec<u16> = "Settings Panel\0".encode_utf16().collect();
                let benchmark_str: Vec<u16> = "Inference Benchmarking\0".encode_utf16().collect();
                let clear_logs_str: Vec<u16> = "Clear Log Cache\0".encode_utf16().collect();
                let exit_str: Vec<u16> = "Shutdown App\0".encode_utf16().collect();

                let _ = AppendMenuW(h_menu, MF_STRING, ID_TRAY_SETTINGS, PCWSTR(settings_str.as_ptr()));
                let _ = AppendMenuW(h_menu, MF_STRING, ID_TRAY_BENCHMARK, PCWSTR(benchmark_str.as_ptr()));
                let _ = AppendMenuW(h_menu, MF_STRING, ID_TRAY_CLEAR_LOGS, PCWSTR(clear_logs_str.as_ptr()));
                let _ = AppendMenuW(h_menu, MF_STRING, ID_TRAY_EXIT, PCWSTR(exit_str.as_ptr()));

                // Set foreground window to correctly dismiss menu when clicking away
                let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
                
                let selection = TrackPopupMenu(
                    h_menu,
                    TPM_LEFTALIGN,
                    cursor.x,
                    cursor.y,
                    0,
                    hwnd,
                    None
                );

                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyMenu(h_menu);
                
                if selection.as_bool() {
                    // Handled inside WM_COMMAND
                }
            } else if tray_event == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK {
                if let Ok(guard) = TRAY_CALLBACK_TX.lock() {
                    if let Some(ref tx) = *guard {
                        let _ = tx.send(TrayEvent::OpenSettings);
                    }
                }
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_COMMAND => {
            let command_id = wparam.0 as usize;
            if let Ok(guard) = TRAY_CALLBACK_TX.lock() {
                if let Some(ref tx) = *guard {
                    match command_id {
                        ID_TRAY_SETTINGS => {
                            let _ = tx.send(TrayEvent::OpenSettings);
                        }
                        ID_TRAY_BENCHMARK => {
                            let _ = tx.send(TrayEvent::RunBenchmark);
                        }
                        ID_TRAY_CLEAR_LOGS => {
                            let _ = crate::utils::logger::clear_logs();
                            info!("Logs cleared via system tray context option.");
                        }
                        ID_TRAY_EXIT => {
                            let _ = tx.send(TrayEvent::ExitApp);
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
