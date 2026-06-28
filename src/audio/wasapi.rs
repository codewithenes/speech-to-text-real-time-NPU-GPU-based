use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::sync::mpsc::Sender;
use tracing::{info, error};

pub struct AudioRecorder {
    stream: Option<cpal::Stream>,
    is_recording: Arc<AtomicBool>,
    audio_buffer: Arc<Mutex<Vec<f32>>>,
    peak_amplitude: Arc<Mutex<f32>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        AudioRecorder {
            stream: None,
            is_recording: Arc::new(AtomicBool::new(false)),
            audio_buffer: Arc::new(Mutex::new(Vec::new())),
            peak_amplitude: Arc::new(Mutex::new(0.0)),
        }
    }

    pub fn start_recording(&mut self, tx: Sender<Vec<f32>>, device_name: &str) -> Result<(), String> {
        let host = cpal::default_host();
        
        let device = if device_name == "Default" {
            host.default_input_device()
        } else {
            host.input_devices().map_err(|e| e.to_string())?
                .find(|d| d.name().unwrap_or_default() == device_name)
        };

        let device = device.ok_or_else(|| "Requested microphone input device not found".to_string())?;
        info!("Recording using device: {}", device.name().unwrap_or_default());

        let default_config = device.default_input_config().map_err(|e| e.to_string())?;
        let config = default_config.config();
        
        let sample_rate = config.sample_rate.0;
        let channels = config.channels;
        
        info!("Microphone stream default configuration: Sample Rate: {}Hz, Channels: {}", sample_rate, channels);

        // Reset state
        self.is_recording.store(true, Ordering::SeqCst);
        {
            let mut buf = self.audio_buffer.lock().unwrap();
            buf.clear();
        }

        let is_recording_clone = Arc::clone(&self.is_recording);
        let audio_buf_clone = Arc::clone(&self.audio_buffer);
        let peak_amp_clone = Arc::clone(&self.peak_amplitude);
        
        let error_callback = |err| error!("An error occurred on the cpal input stream: {}", err);
        
        let data_callback = move |data: &[f32], _: &cpal::InputCallbackInfo| {
            if !is_recording_clone.load(Ordering::Relaxed) {
                return;
            }

            // Convert to mono
            let mut mono_data = Vec::with_capacity(data.len() / channels as usize);
            if channels == 1 {
                mono_data.extend_from_slice(data);
            } else {
                for chunk in data.chunks_exact(channels as usize) {
                    // Just take the first channel's sample to avoid phase cancellation on stereo mic arrays
                    mono_data.push(chunk[0]);
                }
            }

            // Apply gain control from configs
            let gain = crate::utils::config::APP_CONFIG.read().ok()
                .map(|c| c.audio.gain_control)
                .unwrap_or(1.0);
            if gain != 1.0 {
                for val in &mut mono_data {
                    *val *= gain;
                }
            }

            // Compute peak amplitude for visualization (using absolute peak value of this chunk)
            let max_val = mono_data.iter()
                .map(|&v| v.abs())
                .fold(0.0f32, |a, b| a.max(b));
            {
                let mut peak = peak_amp_clone.lock().unwrap();
                *peak = max_val;
            }

            // Resample to 16000Hz in real-time
            let resampled = resample(&mono_data, sample_rate, 16000);
            
            // Append to final transcription buffer
            {
                let mut final_buf = audio_buf_clone.lock().unwrap();
                final_buf.extend_from_slice(&resampled);
            }
            
            // Send chunk to VAD processing channel
            let _ = tx.send(resampled);
        };

        // cpal supports float streams natively. If it is an Int stream, cpal automatically 
        // handles type conversions to f32 under build_input_stream.
        let stream = device.build_input_stream(
            &default_config.into(),
            data_callback,
            error_callback,
            None
        ).map_err(|e| e.to_string())?;

        stream.play().map_err(|e| e.to_string())?;
        self.stream = Some(stream);
        
        info!("Microphone recording capture thread started.");
        Ok(())
    }

    pub fn stop_recording(&mut self) -> Vec<f32> {
        self.is_recording.store(false, Ordering::SeqCst);
        
        // Pause and drop the cpal stream immediately
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
            info!("Microphone stream paused and dropped.");
        }
        
        {
            let mut peak = self.peak_amplitude.lock().unwrap();
            *peak = 0.0;
        }

        // Return copy of the recorded audio data
        let buf = self.audio_buffer.lock().unwrap();
        buf.clone()
    }

    pub fn get_peak_amplitude(&self) -> f32 {
        let peak = self.peak_amplitude.lock().unwrap();
        *peak
    }
}

// Low-overhead linear resampler implementation
fn resample(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate {
        return input.to_vec();
    }
    
    let ratio = from_rate as f64 / to_rate as f64;
    let new_len = (input.len() as f64 / ratio).round() as usize;
    let mut output = Vec::with_capacity(new_len);
    
    for i in 0..new_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = pos - idx as f64;
        
        if idx + 1 < input.len() {
            let sample = input[idx] * (1.0 - frac as f32) + input[idx + 1] * frac as f32;
            output.push(sample);
        } else if idx < input.len() {
            output.push(input[idx]);
        }
    }
    
    output
}
