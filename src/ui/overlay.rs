use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE
};
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_SIZE_U, D2D1_COLOR_F};

use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassW,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, HMENU, MSG, SW_HIDE, SW_SHOW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WNDCLASSW,
    SetWindowPos, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, TranslateMessage,
    DispatchMessageW, PeekMessageW, PM_REMOVE
};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use tracing::error;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum OverlayState {
    Idle,
    Listening,
    Processing,
    Done,
    Error,
}

pub struct OverlayWindow {
    hwnd: HWND,
    state: Arc<Mutex<OverlayState>>,
    amplitude: Arc<Mutex<f32>>,
    is_visible: Arc<AtomicBool>,
}

unsafe impl Send for OverlayWindow {}
unsafe impl Sync for OverlayWindow {}

impl OverlayWindow {
    pub fn new() -> Self {
        OverlayWindow {
            hwnd: HWND(std::ptr::null_mut()),
            state: Arc::new(Mutex::new(OverlayState::Listening)),
            amplitude: Arc::new(Mutex::new(0.0)),
            is_visible: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        let state_clone = Arc::clone(&self.state);
        let amp_clone = Arc::clone(&self.amplitude);
        let is_visible_clone = Arc::clone(&self.is_visible);
        
        let (tx, rx) = std::sync::mpsc::channel::<isize>();

        std::thread::spawn(move || {
            unsafe {
                let class_name = windows::core::w!("SoundToTextOverlayClass");
                let window_name = windows::core::w!("SoundToTextOverlay");

                let wnd_class = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(overlay_wnd_proc),
                    hInstance: windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default().into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };

                let _ = RegisterClassW(&wnd_class);

                // Screen resolution measurements for positioning (bottom center overlay)
                let screen_width = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                    windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN
                );
                let screen_height = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                    windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN
                );

                let width = 450;
                let height = 110;
                let x = (screen_width - width) / 2;
                let y = screen_height - height - 120; // 120px padding from the bottom taskbar

                // WS_EX_TOOLWINDOW hides the window from the Alt-Tab dialog list
                let hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                    class_name,
                    window_name,
                    WS_POPUP,
                    x,
                    y,
                    width,
                    height,
                    HWND(std::ptr::null_mut()),
                    HMENU(std::ptr::null_mut()),
                    wnd_class.hInstance,
                    None
                ).unwrap_or_default();

                if hwnd.0.is_null() {
                    error!("Failed to create Win32 overlay window!");
                    return;
                }

                // Apply Layered Attributes for transparent window (background black is keyed transparent)
                // Color key: 0x00000000 (black key), alpha: 255 (solid UI elements), flags: 0x2 (LWA_ALPHA)
                let _ = windows::Win32::UI::WindowsAndMessaging::SetLayeredWindowAttributes(
                    hwnd,
                    windows::Win32::Foundation::COLORREF(0),
                    240, // 94% transparency
                    windows::Win32::UI::WindowsAndMessaging::LWA_ALPHA
                );

                // Try applying Acrylic/Mica Backdrop using modern Windows 11 DWM APIs
                let backdrop_type = 3; // DWMSBT_TRANSIENTWINDOW (Acrylic)
                let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                    hwnd,
                    windows::Win32::Graphics::Dwm::DWMWA_SYSTEMBACKDROP_TYPE,
                    &backdrop_type as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32
                );

                // Set rounded corners (DWMWCP_ROUND)
                let corner_preference = 2; // DWMWCP_ROUND
                let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                    hwnd,
                    windows::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner_preference as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<i32>() as u32
                );

                // Create Direct2D Factory and Render Target
                let factory: windows::Win32::Graphics::Direct2D::ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let render_target = factory.CreateHwndRenderTarget(
                    &D2D1_RENDER_TARGET_PROPERTIES::default(),
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                        hwnd,
                        pixelSize: D2D_SIZE_U { width: width as u32, height: height as u32 },
                        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                    }
                ).unwrap();

                // Send HWND handle back
                let _ = tx.send(hwnd.0 as isize);

                // Simple 60Hz rendering loop synced via thread sleep with PeekMessage message dispatch
                let mut frame_count = 0u64;
                let mut msg = MSG::default();
                
                while msg.message != windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    // Process all pending window messages
                    while PeekMessageW(
                        &mut msg,
                        HWND(std::ptr::null_mut()),
                        0,
                        0,
                        PM_REMOVE
                    ).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    if is_visible_clone.load(Ordering::Relaxed) {
                        render_target.BeginDraw();
                        
                        // Dark theme background acrylic simulation
                        render_target.Clear(Some(&D2D1_COLOR_F { r: 0.08, g: 0.08, b: 0.08, a: 1.0 }));
                        
                        let active_state = *state_clone.lock().unwrap();
                        let current_amp = *amp_clone.lock().unwrap();

                        // Render UI elements based on state
                        draw_overlay_graphics(&render_target, active_state, current_amp, frame_count, width as f32, height as f32);
                        
                        let _ = render_target.EndDraw(None, None);
                        
                        frame_count += 1;
                        std::thread::sleep(std::time::Duration::from_millis(16)); // Target ~60FPS
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(100)); // Sleep longer when hidden
                    }
                }
            }
        });

        let hwnd_raw = rx.recv().map_err(|e| e.to_string())?;
        self.hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        Ok(())
    }

    pub fn show(&self) {
        unsafe {
            self.is_visible.store(true, Ordering::SeqCst);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            let _ = UpdateWindow(self.hwnd);
        }
    }

    pub fn hide(&self) {
        unsafe {
            self.is_visible.store(false, Ordering::SeqCst);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn set_state(&self, new_state: OverlayState) {
        let mut state = self.state.lock().unwrap();
        *state = new_state;
    }

    pub fn update_amplitude(&self, amp: f32) {
        let mut amplitude = self.amplitude.lock().unwrap();
        *amplitude = amp;
    }
}

// Windows procedure callback for overlay
unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => {
            windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// Direct2D Render Target Drawing Methods
unsafe fn draw_overlay_graphics(
    rt: &ID2D1HwndRenderTarget,
    state: OverlayState,
    amp: f32,
    frame: u64,
    w: f32,
    h: f32,
) {
    use windows::core::Interface;
    let rt_base: windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = rt.cast().unwrap();

    // 1. Draw glowing accent borders (Raycast/Fluent style)
    let border_color = match state {
        OverlayState::Idle => D2D1_COLOR_F { r: 0.1, g: 0.1, b: 0.1, a: 1.0 },
        OverlayState::Listening => D2D1_COLOR_F { r: 0.35, g: 0.15, b: 0.85, a: 1.0 }, // Violet glowing border
        OverlayState::Processing => D2D1_COLOR_F { r: 0.1, g: 0.6, b: 0.9, a: 1.0 },   // Cyan border
        OverlayState::Done => D2D1_COLOR_F { r: 0.1, g: 0.8, b: 0.3, a: 1.0 },         // Green border
        OverlayState::Error => D2D1_COLOR_F { r: 0.9, g: 0.1, b: 0.2, a: 1.0 },        // Red border
    };
    
    let brush = rt_base.CreateSolidColorBrush(&border_color, None).unwrap();
    
    // Draw top thin accent line
    rt_base.DrawLine(
        D2D_POINT_2F { x: 0.0, y: 0.0 },
        D2D_POINT_2F { x: w, y: 0.0 },
        &brush,
        2.0,
        None
    );

    // 2. Draw live Waveform on the right side if Listening
    if state == OverlayState::Listening {
        draw_waveform_visualizer(&rt_base, &brush, amp, frame, w, h);
    }

    // 3. Draw text status on the left
    let _status_text = match state {
        OverlayState::Idle => "Idle",
        OverlayState::Listening => "Listening...",
        OverlayState::Processing => "Transcribing...",
        OverlayState::Done => "Copied & Pasted!",
        OverlayState::Error => "Error! Check NPU settings.",
    };

    let indicator_brush = rt_base.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.9, g: 0.9, b: 0.9, a: 1.0 }, None).unwrap();
    
    // Draw a small indicator status block
    let rect_indicator = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
        left: 20.0,
        top: h / 2.0 - 5.0,
        right: 30.0,
        bottom: h / 2.0 + 5.0,
    };
    let _ = rt_base.FillRectangle(&rect_indicator, &indicator_brush);

    if state == OverlayState::Processing {
        let angle = (frame % 360) as f32 * (std::f32::consts::PI / 180.0);
        let center_x = 40.0;
        let center_y = h / 2.0;
        let radius = 12.0;
        
        let start = D2D_POINT_2F {
            x: center_x + radius * angle.cos(),
            y: center_y + radius * angle.sin(),
        };
        let end = D2D_POINT_2F {
            x: center_x - radius * angle.cos(),
            y: center_y - radius * angle.sin(),
        };
        rt_base.DrawLine(start, end, &brush, 3.0, None);
    }
}

// Renders the real-time sine/bar waveform visualizer based on volume amplitude
unsafe fn draw_waveform_visualizer(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    amp: f32,
    frame: u64,
    w: f32,
    h: f32,
) {
    let center_y = h / 2.0;
    let wave_width = 250.0;
    let wave_start_x = w - wave_width - 30.0;
    
    let bars_count = 35;
    let bar_spacing = wave_width / bars_count as f32;
    
    // Draw multiple vertical bars fluctuating with amplitude
    for i in 0..bars_count {
        let x = wave_start_x + (i as f32 * bar_spacing);
        
        // Use sine wave scaling for smooth wave shape
        let phase = (i as f32 / bars_count as f32) * std::f32::consts::PI;
        let sine_multiplier = phase.sin();
        
        // Add frequency animation
        let anim = ((frame as f32 * 0.15) + (i as f32 * 0.4)).cos().abs();
        
        // Compute bar height
        let max_height = 45.0;
        let height = (amp * max_height * sine_multiplier * anim).max(3.0); // minimum 3px height
        
        rt.DrawLine(
            D2D_POINT_2F { x, y: center_y - (height / 2.0) },
            D2D_POINT_2F { x, y: center_y + (height / 2.0) },
            brush,
            3.0,
            None
        );
    }
}

