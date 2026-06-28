use std::sync::{Arc, RwLock};
use std::time::Duration;
use once_cell::sync::Lazy;
use sysinfo::{System, Pid};
pub static DIAGNOSTICS: Lazy<Arc<RwLock<DiagnosticsTracker>>> = Lazy::new(|| {
    Arc::new(RwLock::new(DiagnosticsTracker::new()))
});

#[derive(Debug, serde::Serialize)]
pub struct DiagnosticsTracker {
    pub current_provider: String,
    pub provider_name: String,
    pub inference_device: String,
    
    pub cpu_usage: f32,
    pub gpu_usage: f32,
    pub npu_usage: f32,
    
    pub ram_usage_mb: f64,
    pub peak_ram_mb: f64,
    pub avg_ram_mb: f64,
    
    pub model_load_time_ms: u64,
    pub inference_time_ms: u64,
    pub tokens_per_sec: f32,
    pub audio_length_sec: f32,
    
    pub current_model: String,
    pub active_mode: String,
    pub active_profile: String,
    
    // Internal counters
    #[serde(skip)]
    ram_samples: Vec<f64>,
    #[serde(skip)]
    sys: System,
    #[serde(skip)]
    pid: Pid,
}

impl DiagnosticsTracker {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let pid = Pid::from(std::process::id() as usize);
        
        DiagnosticsTracker {
            current_provider: "None".to_string(),
            provider_name: "None".to_string(),
            inference_device: "None".to_string(),
            cpu_usage: 0.0,
            gpu_usage: 0.0,
            npu_usage: 0.0,
            ram_usage_mb: 0.0,
            peak_ram_mb: 0.0,
            avg_ram_mb: 0.0,
            model_load_time_ms: 0,
            inference_time_ms: 0,
            tokens_per_sec: 0.0,
            audio_length_sec: 0.0,
            current_model: "None".to_string(),
            active_mode: "ModeA".to_string(),
            active_profile: "General".to_string(),
            ram_samples: Vec::new(),
            sys,
            pid,
        }
    }

    pub fn refresh_system_metrics(&mut self) {
        self.sys.refresh_process(self.pid);
        self.sys.refresh_cpu();
        
        // Process RAM usage (Resident Set Size)
        if let Some(process) = self.sys.process(self.pid) {
            let memory_bytes = process.memory(); // in bytes
            let memory_mb = memory_bytes as f64 / 1024.0 / 1024.0;
            self.ram_usage_mb = memory_mb;
            
            if memory_mb > self.peak_ram_mb {
                self.peak_ram_mb = memory_mb;
            }
            
            self.ram_samples.push(memory_mb);
            if self.ram_samples.len() > 100 {
                self.ram_samples.remove(0);
            }
            
            let sum: f64 = self.ram_samples.iter().sum();
            self.avg_ram_mb = sum / self.ram_samples.len() as f64;
            
            // CPU usage of this process
            self.cpu_usage = process.cpu_usage();
        }
        
        // In a true Win32 environment, NPU/GPU usage is queried via DXGI adapters 
        // or Windows performance counters. For local simulation, we can query 
        // fallback DirectML adapter metrics or set placeholders if drivers are blocked.
        self.gpu_usage = 0.0;
        self.npu_usage = 0.0;
    }

    pub fn record_inference(&mut self, duration: Duration, tokens_count: usize, audio_len: f32) {
        let ms = duration.as_millis() as u64;
        self.inference_time_ms = ms;
        self.audio_length_sec = audio_len;
        
        if ms > 0 {
            self.tokens_per_sec = (tokens_count as f32) / (duration.as_secs_f32());
        } else {
            self.tokens_per_sec = 0.0;
        }
    }

    pub fn record_model_load(&mut self, duration: Duration, model_name: &str) {
        self.model_load_time_ms = duration.as_millis() as u64;
        self.current_model = model_name.to_string();
    }
}
