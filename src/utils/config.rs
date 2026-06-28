use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;

use std::sync::{Arc, RwLock};
use once_cell::sync::Lazy;
use tracing::{info, error};

// Singleton configuration accessor
pub static APP_CONFIG: Lazy<Arc<RwLock<AppConfig>>> = Lazy::new(|| {
    Arc::new(RwLock::new(AppConfig::load_or_create()))
});

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AppConfig {
    pub active_profile: String,
    pub performance_mode: String, // "ModeA" (Keep loaded), "ModeB" (Unload after timeout)
    pub unload_timeout_mins: u64,
    pub log_enabled: bool,
    pub log_level: String,
    
    pub hotkeys: HotkeyConfig,
    pub audio: AudioConfig,
    pub vad: VadConfig,
    pub whisper: WhisperConfig,
    pub output: OutputConfig,
    pub overlay: OverlayConfig,
    
    pub custom_dictionary: Vec<String>,
    pub auto_replace: HashMap<String, String>,
    pub profiles: HashMap<String, ProfilePreset>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct HotkeyConfig {
    pub default_shortcut: String,
    pub current_shortcut: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AudioConfig {
    pub selected_device: String,
    pub sample_rate: u32,
    pub noise_suppression: bool,
    pub echo_cancellation: bool,
    pub gain_control: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct VadConfig {
    pub silence_timeout_ms: u64,
    pub speech_sensitivity: f32,
    pub min_speech_duration_ms: u64,
    pub max_recording_duration_ms: u64,
    pub pre_buffer_ms: u64,
    pub post_buffer_ms: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WhisperConfig {
    pub model_size: String, // "Tiny", "Base", "Small", "Custom"
    pub custom_model_path: Option<String>,
    pub language: String, // "auto", "tr", "en"
    pub decoding_mode: String, // "Greedy", "BeamSearch", "TemperatureSampling"
    pub beam_size: u32,
    pub length_penalty: f32,
    pub no_speech_threshold: f32,
    pub compression_ratio_threshold: f32,
    pub auto_punctuation: bool,
    pub remove_filler_words: bool,
    pub capitalization: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OutputConfig {
    pub mode: String, // "Clipboard", "AutoPaste", "SendInput"
    pub press_enter_after: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OverlayConfig {
    pub show_live_transcript: bool,
    pub show_waveform: bool,
    pub position: String, // "BottomCenter", "TopCenter", "Center"
    pub opacity: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ProfilePreset {
    pub silence_timeout_ms: u64,
    pub speech_sensitivity: f32,
    pub model_size: String,
    pub decoding_mode: String,
    pub language: String,
    pub dictionary_extend: Vec<String>,
}

impl AppConfig {
    pub fn get_config_path() -> PathBuf {
        let mut path = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
        path.push(".sound-to-text-real-time");
        if !path.exists() {
            let _ = fs::create_dir_all(&path);
        }
        path.push("config.json");
        path
    }

    pub fn load_or_create() -> Self {
        let config_path = Self::get_config_path();
        if config_path.exists() {
            if let Ok(mut file) = File::open(&config_path) {
                let mut content = String::new();
                if file.read_to_string(&mut content).is_ok() {
                    if let Ok(config) = serde_json::from_str::<AppConfig>(&content) {
                        return config;
                    }
                }
            }
        }
        
        let default_config = Self::default_settings();
        default_config.save();
        default_config
    }

    pub fn save(&self) {
        let config_path = Self::get_config_path();
        if let Ok(content) = serde_json::to_string_pretty(self) {
            if let Ok(mut file) = File::create(&config_path) {
                let _ = file.write_all(content.as_bytes());
            }
        }
    }

    pub fn apply_profile(&mut self, profile_name: &str) {
        if let Some(preset) = self.profiles.get(profile_name) {
            self.active_profile = profile_name.to_string();
            self.vad.silence_timeout_ms = preset.silence_timeout_ms;
            self.vad.speech_sensitivity = preset.speech_sensitivity;
            self.whisper.model_size = preset.model_size.clone();
            self.whisper.decoding_mode = preset.decoding_mode.clone();
            self.whisper.language = preset.language.clone();
            
            // Inject profile specific words
            for word in &preset.dictionary_extend {
                if !self.custom_dictionary.contains(word) {
                    self.custom_dictionary.push(word.clone());
                }
            }
            self.save();
            info!("Applied profile preset: {}", profile_name);
        } else {
            error!("Preset profile not found: {}", profile_name);
        }
    }

    pub fn default_settings() -> Self {
        let mut auto_replace = HashMap::new();
        auto_replace.insert("teşekür".to_string(), "teşekkür".to_string());
        auto_replace.insert("ryzen ay".to_string(), "Ryzen AI".to_string());
        auto_replace.insert("chatgpt".to_string(), "ChatGPT".to_string());
        auto_replace.insert("ort".to_string(), "ONNX Runtime".to_string());
        
        let mut profiles = HashMap::new();
        profiles.insert(
            "General".to_string(),
            ProfilePreset {
                silence_timeout_ms: 1500,
                speech_sensitivity: 0.5,
                model_size: "Base".to_string(),
                decoding_mode: "Greedy".to_string(),
                language: "auto".to_string(),
                dictionary_extend: vec![],
            },
        );
        profiles.insert(
            "Coding".to_string(),
            ProfilePreset {
                silence_timeout_ms: 1200,
                speech_sensitivity: 0.45,
                model_size: "Base".to_string(),
                decoding_mode: "Greedy".to_string(),
                language: "en".to_string(),
                dictionary_extend: vec![
                    "Rust".to_string(),
                    "Ryzen".to_string(),
                    "ONNX".to_string(),
                    "cargo".to_string(),
                    "GitHub".to_string(),
                ],
            },
        );
        profiles.insert(
            "Meeting".to_string(),
            ProfilePreset {
                silence_timeout_ms: 2200,
                speech_sensitivity: 0.5,
                model_size: "Small".to_string(),
                decoding_mode: "BeamSearch".to_string(),
                language: "tr".to_string(),
                dictionary_extend: vec![],
            },
        );
        profiles.insert(
            "Gaming".to_string(),
            ProfilePreset {
                silence_timeout_ms: 1000,
                speech_sensitivity: 0.6,
                model_size: "Tiny".to_string(),
                decoding_mode: "Greedy".to_string(),
                language: "auto".to_string(),
                dictionary_extend: vec![],
            },
        );

        AppConfig {
            active_profile: "General".to_string(),
            performance_mode: "ModeA".to_string(),
            unload_timeout_mins: 5,
            log_enabled: true,
            log_level: "info".to_string(),
            hotkeys: HotkeyConfig {
                default_shortcut: "ctrl+<".to_string(),
                current_shortcut: "ctrl+<".to_string(),
            },
            audio: AudioConfig {
                selected_device: "Default".to_string(),
                sample_rate: 16000,
                noise_suppression: true,
                echo_cancellation: false,
                gain_control: 1.0,
            },
            vad: VadConfig {
                silence_timeout_ms: 1500,
                speech_sensitivity: 0.5,
                min_speech_duration_ms: 250,
                max_recording_duration_ms: 30000,
                pre_buffer_ms: 500,
                post_buffer_ms: 500,
            },
            whisper: WhisperConfig {
                model_size: "Base".to_string(),
                custom_model_path: None,
                language: "auto".to_string(),
                decoding_mode: "Greedy".to_string(),
                beam_size: 5,
                length_penalty: 1.0,
                no_speech_threshold: 0.6,
                compression_ratio_threshold: 2.4,
                auto_punctuation: true,
                remove_filler_words: true,
                capitalization: true,
            },
            output: OutputConfig {
                mode: "Clipboard".to_string(),
                press_enter_after: false,
            },
            overlay: OverlayConfig {
                show_live_transcript: true,
                show_waveform: true,
                position: "BottomCenter".to_string(),
                opacity: 0.9,
            },
            custom_dictionary: vec![
                "ChatGPT".to_string(),
                "Ryzen".to_string(),
                "ONNX".to_string(),
                "Rust".to_string(),
                "Kırıkkale".to_string(),
                "SellyGuide".to_string(),
                "Enes".to_string(),
            ],
            auto_replace,
            profiles,
        }
    }
}

// Spawns a background thread to watch for changes to config.json and reload
pub fn start_config_watcher() {
    std::thread::spawn(move || {
        use notify::{Watcher, RecursiveMode, Event};
        let path = AppConfig::get_config_path();
        let (tx, rx) = std::sync::mpsc::channel();
        
        let mut watcher = match notify::recommended_watcher(move |res| {
            if let Ok(event) = res {
                let _ = tx.send(event);
            }
        }) {
            Ok(w) => w,
            Err(e) => {
                error!("Failed to create config file watcher: {:?}", e);
                return;
            }
        };

        if let Some(parent) = path.parent() {
            let _ = watcher.watch(parent, RecursiveMode::NonRecursive);
            info!("Config file hot-reload watcher started on {:?}", parent);
            
            for event in rx {
                if let Event { kind: notify::EventKind::Modify(_), paths, .. } = event {
                    if paths.iter().any(|p| p == &path) {
                        // Reload configuration
                        match File::open(&path) {
                            Ok(mut file) => {
                                let mut content = String::new();
                                if file.read_to_string(&mut content).is_ok() {
                                    if let Ok(new_config) = serde_json::from_str::<AppConfig>(&content) {
                                        if let Ok(mut config) = APP_CONFIG.write() {
                                            *config = new_config;
                                            info!("Config file hot-reloaded successfully.");
                                        }
                                    }
                                }
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
        }
    });
}
