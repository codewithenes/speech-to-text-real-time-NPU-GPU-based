use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetMessageW, PostQuitMessage,
    RegisterClassW, SetTimer, ShowWindow, WM_CREATE, WM_DESTROY, WM_TIMER, WM_COMMAND,
    HMENU, MSG, SW_SHOW, WNDCLASSW, WS_CAPTION, WS_SYSMENU,
    WM_PAINT, WM_CTLCOLORSTATIC, WM_CTLCOLORBTN, TranslateMessage, DispatchMessageW
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, CreateSolidBrush, SetBkMode, SetTextColor, PAINTSTRUCT,
    HBRUSH, TRANSPARENT, SetBkColor
};
use tracing::{info, error};
use crate::utils::diagnostics::DIAGNOSTICS;

static mut SETTINGS_HWND: HWND = HWND(std::ptr::null_mut());
static mut ACTIVE_TAB: usize = 0;

// Tab indexes:
// 0: General, 1: Hotkeys, 2: Microphone, 3: VAD, 4: Whisper, 5: Performance, 6: Output, 7: Diagnostics, 8: Plugins
const TABS: [&str; 9] = [
    "General / Profiles",
    "Global Hotkeys",
    "Microphone Settings",
    "Voice Detection",
    "Whisper Inference",
    "Performance Modes",
    "Output Routing",
    "AI Diagnostics",
    "Plugin Manager",
];

pub struct SettingsWindow;

impl SettingsWindow {
    pub fn show_window() {
        if unsafe { !SETTINGS_HWND.0.is_null() } {
            // If already open, bring to focus
            unsafe {
                let _ = ShowWindow(SETTINGS_HWND, SW_SHOW);
                let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(SETTINGS_HWND);
            }
            return;
        }

        std::thread::spawn(|| {
            unsafe {
                let class_name = windows::core::w!("SoundToTextSettingsClass");
                let window_name = windows::core::w!("Sound-to-Text Controller Dashboard");

                let wnd_class = WNDCLASSW {
                    style: windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0),
                    lpfnWndProc: Some(settings_wnd_proc),
                    hInstance: windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default().into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };

                let _ = RegisterClassW(&wnd_class);

                // Explicit dialog size: 850 width, 550 height
                let hwnd = CreateWindowExW(
                    windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                    class_name,
                    window_name,
                    WS_CAPTION | WS_SYSMENU,
                    150, 150, 850, 550,
                    HWND(std::ptr::null_mut()),
                    HMENU(std::ptr::null_mut()),
                    wnd_class.hInstance,
                    None
                ).unwrap_or_default();

                if hwnd.0.is_null() {
                    error!("Failed to create Win32 settings window.");
                    return;
                }

                SETTINGS_HWND = hwnd;

                // Apply DWM styling properties (Rounded Corners, dark title bar)
                let dark_theme = 1; // True
                let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                    hwnd,
                    windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dark_theme as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32
                );

                let corner_preference = 2; // DWMWCP_ROUND
                let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                    hwnd,
                    windows::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner_preference as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32
                );

                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetTimer(hwnd, 1, 500, None); // Refresh performance statistics every 500ms

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
    }
}

// Windows Procedure Callback for Settings Dashboard
unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    static mut BG_BRUSH: Option<HBRUSH> = None;
    static mut SIDEBAR_BRUSH: Option<HBRUSH> = None;
    
    match msg {
        WM_CREATE => {
            BG_BRUSH = Some(CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x1A1A1A))); // Dark gray background
            SIDEBAR_BRUSH = Some(CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x242424))); // Sidebar panel background
            
            LRESULT(0)
        }
        WM_TIMER => {
            // Timer fired: recalculate CPU/RAM/inference metrics and trigger redraw
            if let Ok(mut diag) = DIAGNOSTICS.write() {
                diag.refresh_system_metrics();
            }
            
            // Refresh content view area
            let rect = RECT { left: 240, top: 0, right: 850, bottom: 550 };
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, Some(&rect), true);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            
            // 1. Draw Left Sidebar Panel Backdrop
            let sidebar_rect = RECT { left: 0, top: 0, right: 220, bottom: 550 };
            let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &sidebar_rect, SIDEBAR_BRUSH.unwrap());

            // 2. Draw Content Area Backdrop
            let content_rect = RECT { left: 220, top: 0, right: 850, bottom: 550 };
            let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &content_rect, BG_BRUSH.unwrap());

            // 3. Draw Tab Menu Options
            let _ = SetBkMode(hdc, TRANSPARENT);
            
            for (idx, &tab_name) in TABS.iter().enumerate() {
                let wide_tab: Vec<u16> = tab_name.encode_utf16().collect();
                
                if idx == ACTIVE_TAB {
                    SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0xE0BBFF)); // Neon purple active text color
                } else {
                    SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0xCCCCCC)); // Gray passive text color
                }
                
                let y = 30 + (idx as i32 * 45);
                let _ = windows::Win32::Graphics::Gdi::TextOutW(hdc, 20, y, &wide_tab);
            }

            // 4. Render Active Tab Content Panels (simulated labels / indicators)
            render_tab_graphics(hdc, ACTIVE_TAB);

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            // Custom dark-mode styling for static labels inside dialogs
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut std::ffi::c_void);
            let _ = SetBkMode(hdc, TRANSPARENT);
            let _ = SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0xFFFFFF));
            let _ = SetBkColor(hdc, windows::Win32::Foundation::COLORREF(0x1A1A1A));
            LRESULT(BG_BRUSH.unwrap().0 as isize)
        }
        WM_CTLCOLORBTN => {
            LRESULT(SIDEBAR_BRUSH.unwrap().0 as isize)
        }
        WM_COMMAND => {
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16;
            
            // Click inside Sidebar area check
            if x > 0 && x < 220 {
                let clicked_tab = ((y - 20) / 45) as usize;
                if clicked_tab < TABS.len() {
                    ACTIVE_TAB = clicked_tab;
                    info!("Settings panel switched to tab: {}", TABS[clicked_tab]);
                    
                    // Repaint and reload controls
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, true);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, 1);
            SETTINGS_HWND = HWND(std::ptr::null_mut());
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// Renders diagnostic labels and metrics inside the paint scope
unsafe fn render_tab_graphics(hdc: windows::Win32::Graphics::Gdi::HDC, tab: usize) {
    let _ = SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0xFFFFFF));
    
    // Draw Section Header Title
    let header_title = format!("{} Panel Details", TABS[tab]);
    let wide_header: Vec<u16> = header_title.encode_utf16().collect();
    let _ = windows::Win32::Graphics::Gdi::TextOutW(hdc, 250, 25, &wide_header);

    // Fetch config path
    let config_path = crate::utils::config::AppConfig::get_config_path();
    let footer_text = format!("Config File: {}", config_path.to_string_lossy());
    let wide_footer: Vec<u16> = footer_text.encode_utf16().collect();
    SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x888888));
    let _ = windows::Win32::Graphics::Gdi::TextOutW(hdc, 250, 480, &wide_footer);

    SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0xFFFFFF));

    let config_opt = crate::utils::config::APP_CONFIG.read().ok();

    if let Some(config) = config_opt {
        let lines = match tab {
            0 => { // General
                vec![
                    format!("Active Preset Profile: {}", config.active_profile),
                    "Available Preset Profiles:".to_string(),
                    "  - General (Inference optimized for everyday speech)".to_string(),
                    "  - Coding (High-precision code symbol vocabulary)".to_string(),
                    "  - Meeting (Optimized for multiple speaker dialogue)".to_string(),
                    "  - Gaming (Ultra-low latency VAD / high responsiveness)".to_string(),
                    "  - English / Turkish / Medical / Legal / Custom".to_string(),
                ]
            }
            1 => { // Hotkeys
                vec![
                    format!("Default Key Combination: {}", config.hotkeys.default_shortcut),
                    format!("Current Active Shortcut: {}", config.hotkeys.current_shortcut),
                    "Press this global shortcut to manually trigger or stop recording.".to_string(),
                ]
            }
            2 => { // Microphone
                vec![
                    format!("Selected Capture Device: {}", config.audio.selected_device),
                    format!("Audio Sample Rate: {} Hz (Default)", config.audio.sample_rate),
                    format!("Noise Suppression Filter: {}", if config.audio.noise_suppression { "ON" } else { "OFF" }),
                    format!("Echo Cancellation Filter: {}", if config.audio.echo_cancellation { "ON" } else { "OFF" }),
                    format!("Microphone Capture Gain Control: {:.1}", config.audio.gain_control),
                ]
            }
            3 => { // VAD
                vec![
                    format!("Auto-Silence Timeout Limit: {} ms", config.vad.silence_timeout_ms),
                    format!("Voice Speech Sensitivity Threshold: {:.2}", config.vad.speech_sensitivity),
                    format!("Minimum Speech Pulse Duration: {} ms", config.vad.min_speech_duration_ms),
                    format!("Pre-Recording Buffer Window: {} ms", config.vad.pre_buffer_ms),
                    format!("Post-Recording Buffer Window: {} ms", config.vad.post_buffer_ms),
                ]
            }
            4 => { // Whisper
                let dictionary_str = config.custom_dictionary.join(", ");
                let mut auto_replace_lines = vec![
                    format!("Active Whisper Model Size: {}", config.whisper.model_size),
                    format!("Language Target: {}", config.whisper.language),
                    format!("Inference Decoding Mode: {}", config.whisper.decoding_mode),
                    format!("Beam Search Width: {}", config.whisper.beam_size),
                    format!("Custom Dictionary (Hotwords): {}", if dictionary_str.is_empty() { "None".to_string() } else { dictionary_str }),
                    "Active Auto-Replace Rules:".to_string(),
                ];
                for (k, v) in config.auto_replace.iter().take(3) {
                    auto_replace_lines.push(format!("  - \"{}\" -> \"{}\"", k, v));
                }
                auto_replace_lines
            }
            5 => { // Performance
                vec![
                    format!("Model Loading Strategy: {}", config.performance_mode),
                    "  - ModeA: Keep models permanently in NPU memory for instant triggers".to_string(),
                    "  - ModeB: Auto-unload models after inactivity to release NPU/RAM".to_string(),
                    format!("Auto-Unload Timeout Duration: {} mins", config.unload_timeout_mins),
                ]
            }
            6 => { // Output
                vec![
                    format!("Speech Output Dispatch Mode: {}", config.output.mode),
                    "  - Clipboard: Copy translated text to system clipboard".to_string(),
                    "  - AutoPaste: Automatically paste to active application (Ctrl+V)".to_string(),
                    "  - SendInput: Emulate physical key strokes character by character".to_string(),
                    format!("Press Enter after dispatch: {}", if config.output.press_enter_after { "Yes" } else { "No" }),
                ]
            }
            7 => { // Diagnostics
                let diag_guard = DIAGNOSTICS.read().unwrap();
                vec![
                    format!("Active Engine Provider: {}", diag_guard.provider_name),
                    format!("Hardware Inference Device: {}", diag_guard.inference_device),
                    format!("Process CPU Utilization: {:.1}%", diag_guard.cpu_usage),
                    format!("System RAM Usage: {:.1} MB / Peak: {:.1} MB", diag_guard.ram_usage_mb, diag_guard.peak_ram_mb),
                    format!("Last Whisper Latency: {} ms", diag_guard.inference_time_ms),
                    format!("ASR Token Output Speed: {:.2} tokens/sec", diag_guard.tokens_per_sec),
                    format!("Active Model Path: {}", diag_guard.current_model),
                ]
            }
            8 => { // Plugins
                vec![
                    "Plugin Support Status: Active".to_string(),
                    "Installed Models:".to_string(),
                    "  - Gemma 2B (Local SLM translation / formatting model) - Loaded".to_string(),
                    "  - Moonshine (Alternative speech recognition engine) - Available".to_string(),
                    "  - SenseVoice (Turkish/English fast speech parser) - Available".to_string(),
                ]
            }
            _ => vec![],
        };

        for (i, line) in lines.iter().enumerate() {
            let wide_line: Vec<u16> = line.encode_utf16().collect();
            let _ = windows::Win32::Graphics::Gdi::TextOutW(hdc, 270, 80 + (i as i32 * 35), &wide_line);
        }
    }
}
