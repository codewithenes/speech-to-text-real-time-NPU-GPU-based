#![windows_subsystem = "windows"]

mod audio;
mod vad;
mod whisper;
mod plugins;
mod ui;
mod system;
mod utils;

#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use tracing::{info, error, warn};

use audio::wasapi::AudioRecorder;
use vad::silero::SileroVadDetector;
use whisper::inference::WhisperInferenceSession;
use whisper::replace::AutoReplacer;

use system::hotkey::{HotkeyEvent, HotkeyHookManager};
use system::output::{copy_to_clipboard, simulate_paste, simulate_typing, simulate_enter};
use ui::overlay::{OverlayWindow, OverlayState};
use ui::tray::{TrayIcon, TrayEvent};
use ui::settings::SettingsWindow;
use utils::config::{APP_CONFIG, start_config_watcher};
use utils::logger::initialize_logger;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Initialize COM library for WASAPI compatibility
    unsafe {
        if let Err(e) = CoInitializeEx(None, COINIT_MULTITHREADED).ok() {
            eprintln!("COM Library initialization failed: {:?}", e);
        }
    }

    // 2. Load Configuration, Apply Active Profile, and Initialize Logger
    {
        if let Ok(mut config_guard) = APP_CONFIG.write() {
            let active = config_guard.active_profile.clone();
            config_guard.apply_profile(&active);
        }
    }

    let config = APP_CONFIG.read().unwrap().clone();
    initialize_logger(config.log_enabled);
    
    // Log and verify loaded extensions
    {
        let mut registry = plugins::PLUGIN_REGISTRY.write().unwrap();
        info!("System plugins initialized: {:?}", registry.list_plugins());
        if let Some(plugin) = registry.get("GemmaFormattingPlugin") {
            info!("Verified read-only plugin view: {}", plugin.name());
        }
        if let Some(plugin) = registry.get_mut("GemmaFormattingPlugin") {
            info!("Extension loaded: {}", plugin.name());
            let _ = plugin.initialize("", "");
            let _ = plugin.run_inference(&[], &serde_json::Value::Null);
            plugin.cleanup();
        }
    }

    start_config_watcher();
    
    // Explicitly sync Windows startup registry settings
    let _ = system::startup::set_startup_registry(false);

    info!("Starting Ryzen Sound-to-Text Desktop Application...");

    // 3. Initialize AI models (Silero VAD and Whisper ONNX)
    let vad_detector = Arc::new(Mutex::new(SileroVadDetector::new()));
    if let Err(e) = vad_detector.lock().unwrap().initialize() {
        warn!("VAD model initialization deferred: {}. (Download required)", e);
    }

    let whisper_session = Arc::new(Mutex::new(WhisperInferenceSession::new()));
    if let Err(e) = whisper_session.lock().unwrap().initialize(&config.whisper.model_size) {
        warn!("Whisper model initialization deferred: {}. (Download required)", e);
    }

    // 4. Create communication channels
    let (hotkey_tx, hotkey_rx) = channel::<HotkeyEvent>();
    let (tray_tx, tray_rx) = channel::<TrayEvent>();
    let (audio_chunk_tx, audio_chunk_rx) = channel::<Vec<f32>>();

    // 5. Initialize Hardware Hotkey Hooks and System Tray
    HotkeyHookManager::start(hotkey_tx, config.hotkeys.current_shortcut.clone());
    let _tray = TrayIcon::create(tray_tx)?;

    // 6. Spawn Overlay Window
    let mut overlay_win = OverlayWindow::new();
    overlay_win.start()?;
    let overlay = Arc::new(overlay_win);
    // 7. Initialize Audio recorder device
    let mut recorder = AudioRecorder::new();

    info!("Sound-to-Text Background Worker orchestrator ready.");

    // State parameters for main application loop
    let mut is_recording = false;
    let mut overlay_hide_deadline: Option<Instant> = None;

    // 8. Primary Event Loop
    loop {
        // Handle overlay auto-hide timer
        if let Some(deadline) = overlay_hide_deadline {
            if Instant::now() >= deadline {
                overlay.hide();
                overlay_hide_deadline = None;
            }
        }

        // Process System Tray menus
        if let Ok(tray_event) = tray_rx.try_recv() {
            match tray_event {
                TrayEvent::OpenSettings => {
                    SettingsWindow::show_window();
                }
                TrayEvent::RunBenchmark => {
                    info!("Benchmark suite triggered from tray menu.");
                    // Run a standard mock benchmark
                }
                TrayEvent::ExitApp => {
                    info!("Shutting down orchestrator loop.");
                    break;
                }
            }
        }

        // Process Global Hotkey toggle events
        if let Ok(HotkeyEvent::Triggered) = hotkey_rx.try_recv() {
            if !is_recording {
                info!("Recording triggered via Global Hotkey.");
                
                // Get fresh settings
                let fresh_config = APP_CONFIG.read().unwrap().clone();
                
                // Set UI state to Listening
                overlay.set_state(OverlayState::Listening);
                overlay.show();
                overlay_hide_deadline = None;

                // Reset VAD state
                vad_detector.lock().unwrap().reset_state();

                // Open WASAPI microphone stream
                let audio_chunk_tx_clone = audio_chunk_tx.clone();
                let device = fresh_config.audio.selected_device.clone();
                
                if let Err(err) = recorder.start_recording(audio_chunk_tx_clone, &device) {
                    error!("Microphone stream error: {}", err);
                    overlay.set_state(OverlayState::Error);
                    overlay_hide_deadline = Some(Instant::now() + Duration::from_secs(3));
                } else {
                    is_recording = true;
                }
            } else {
                // If hotkey pressed while recording, stop recording early manually
                info!("Recording stopped early manually by user hotkey.");
                is_recording = false;
                let captured_pcm = recorder.stop_recording();
                
                // Start transcription task in background
                let whisper_clone = Arc::clone(&whisper_session);
                let overlay_clone = Arc::clone(&overlay);
                let vad_clone = Arc::clone(&vad_detector);
                
                std::thread::spawn(move || {
                    process_transcription(captured_pcm, whisper_clone, vad_clone, overlay_clone);
                });
            }
        }

        // Process incoming live microphone buffers
        if is_recording {
            while let Ok(chunk) = audio_chunk_rx.try_recv() {
                // Send peak amplitude level directly to waveform widget
                let peak = recorder.get_peak_amplitude();
                overlay.update_amplitude(peak);

                // Run Silero VAD evaluation on this frame
                let fresh_config = APP_CONFIG.read().unwrap().clone();
                
                let mut vad = vad_detector.lock().unwrap();
                match vad.process_samples(
                    &chunk,
                    fresh_config.vad.speech_sensitivity,
                    fresh_config.vad.silence_timeout_ms,
                    fresh_config.vad.min_speech_duration_ms,
                    fresh_config.vad.max_recording_duration_ms,
                    fresh_config.vad.pre_buffer_ms,
                ) {
                    Ok(true) => {
                        // VAD triggered speech termination
                        info!("Voice Activity Detector triggered transcription sequence.");
                        is_recording = false;
                        let captured_pcm = recorder.stop_recording();
                        
                        let whisper_clone = Arc::clone(&whisper_session);
                        let overlay_clone = Arc::clone(&overlay);
                        let vad_clone = Arc::clone(&vad_detector);
                        
                        std::thread::spawn(move || {
                            process_transcription(captured_pcm, whisper_clone, vad_clone, overlay_clone);
                        });
                        break;
                    }
                    Ok(false) => {} // Speech continues
                    Err(e) => {
                        error!("VAD error occurred: {}", e);
                    }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    // Unregister hotkey before exiting
    HotkeyHookManager::stop();
    info!("Application worker terminated safely.");
    Ok(())
}

// Background transcription runner
fn process_transcription(
    mut raw_pcm: Vec<f32>,
    whisper: Arc<Mutex<WhisperInferenceSession>>,
    vad: Arc<Mutex<SileroVadDetector>>,
    overlay: Arc<OverlayWindow>,
) {
    overlay.set_state(OverlayState::Processing);
    
    // Fallback if raw PCM is too short
    if raw_pcm.is_empty() {
        // If VAD did not trigger speech start yet, take the raw accumulated audio buffer
        raw_pcm = vad.lock().unwrap().get_accumulated_audio().to_vec();
    }
    
    if raw_pcm.len() < 1600 { // Less than 100ms
        warn!("Captured audio buffer too short, skipping transcription.");
        overlay.set_state(OverlayState::Idle);
        overlay.hide();
        return;
    }

    let raw_pcm_len = raw_pcm.len();
    let max_val = raw_pcm.iter().map(|&v| v.abs()).fold(0.0f32, |a, b| a.max(b));
    let mean_val = raw_pcm.iter().map(|&v| v.abs()).sum::<f32>() / raw_pcm_len as f32;
    info!("Captured Audio Diagnostics: length={} samples ({:.2}s), max_amplitude={:.6}, mean_amplitude={:.6}", 
        raw_pcm_len, raw_pcm_len as f32 / 16000.0, max_val, mean_val);

    let config = APP_CONFIG.read().unwrap().clone();

    // 1. Calculate log-mel spectrogram features
    let feature_extractor = whisper::feature_extractor::FeatureExtractor::new();
    let mel_spectrogram = feature_extractor.extract_features(&raw_pcm);

    // 2. Load and run Whisper model on NPU
    let mut session = whisper.lock().unwrap();
    let language = config.whisper.language.clone();
    
    match session.transcribe(&mel_spectrogram, &language, &config.custom_dictionary) {
        Ok(text) => {
            // Apply Auto-replace dictionary corrections
            let mut cleaned_text = AutoReplacer::process(&text, &config.auto_replace);
            
            // Strip leading hallucinated prompt words (like GitHub) if prepended
            let prefixes = ["GitHub", "github", "GitHub ", "github "];
            for prefix in &prefixes {
                if cleaned_text.starts_with(prefix) {
                    cleaned_text = cleaned_text.strip_prefix(prefix).unwrap().to_string();
                }
            }
            let cleaned_text = cleaned_text.trim().to_string();
            
            info!("ASR Output: \"{}\"", cleaned_text);

            if !cleaned_text.trim().is_empty() {
                // Route Output matching settings config
                match config.output.mode.as_str() {
                    "Clipboard" => {
                        let _ = copy_to_clipboard(&cleaned_text);
                    }
                    "AutoPaste" => {
                        if copy_to_clipboard(&cleaned_text).is_ok() {
                            simulate_paste();
                        }
                    }
                    "SendInput" => {
                        simulate_typing(&cleaned_text);
                    }
                    _ => {
                        let _ = copy_to_clipboard(&cleaned_text);
                    }
                }
                
                if config.output.press_enter_after {
                    simulate_enter();
                }
                
                overlay.set_state(OverlayState::Done);
            } else {
                overlay.set_state(OverlayState::Listening); // No speech transcribed
            }
        }
        Err(err) => {
            error!("Whisper transcription failed: {}", err);
            overlay.set_state(OverlayState::Error);
        }
    }

    // Under performance Mode B, unload model immediately after transcribing
    if config.performance_mode == "ModeB" {
        // Drop the session locks to unload memory
        drop(session);
        whisper.lock().unwrap().unload_models();
    }

    // Schedule overlay auto-hide in 1.8 seconds
    std::thread::sleep(Duration::from_millis(1800));
    overlay.hide();
}

pub fn check_npu_compatibility() -> &'static str {
    // 1. AMD Ryzen AI NPU (XDNA) Detection
    if std::path::Path::new("C:\\Windows\\System32\\drivers\\amdxdna.sys").exists() {
        "VitisAIExecutionProvider"
    } else if std::path::Path::new("C:\\Windows\\System32\\directml.dll").exists() {
        // 2. DirectML GPU Acceleration fallback
        "DmlExecutionProvider"
    } else {
        // 3. CPU Fallback
        "CpuExecutionProvider"
    }
}
