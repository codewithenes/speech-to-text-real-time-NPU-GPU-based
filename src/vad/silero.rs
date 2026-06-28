use ort::session::Session;
use ort::value::Tensor;
use std::path::PathBuf;
use tracing::info;

pub struct SileroVadDetector {
    session: Option<Session>,
    state: Vec<f32>, // Hidden state vector [2, 1, 128] = 256 floats
    sample_rate: i64,
    is_speaking: bool,
    consecutive_silence_ms: u64,
    consecutive_speech_ms: u64,
    accumulated_audio: Vec<f32>,
    pre_buffer: Vec<f32>,
    input_buffer: Vec<f32>,
}

impl SileroVadDetector {
    pub fn new() -> Self {
        SileroVadDetector {
            session: None,
            state: vec![0.0; 256], // [2, 1, 128]
            sample_rate: 16000,
            is_speaking: false,
            consecutive_silence_ms: 0,
            consecutive_speech_ms: 0,
            accumulated_audio: Vec::new(),
            pre_buffer: Vec::new(),
            input_buffer: Vec::new(),
        }
    }

    pub fn initialize(&mut self) -> Result<(), String> {
        let mut model_path = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
        model_path.push(".sound-to-text-real-time");
        model_path.push("models");
        model_path.push("silero_vad.onnx");

        if !model_path.exists() {
            return Err(format!(
                "Silero VAD ONNX model file not found at: {:?}. Please place or download it.",
                model_path
            ));
        }

        let provider = crate::check_npu_compatibility();
        info!("Selected VAD ONNX execution provider: {}", provider);

        let builder = Session::builder()
            .map_err(|e| e.to_string())?
            .with_optimization_level(ort::session::builder::GraphOptimizationLevel::All)
            .map_err(|e| e.to_string())?;

        let session = match provider {
            "VitisAIExecutionProvider" | "DmlExecutionProvider" => {
                builder
                    .with_execution_providers([
                        ort::execution_providers::DirectMLExecutionProvider::default().with_device_id(0).build(),
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&model_path)
                    .map_err(|e| e.to_string())?
            }
            _ => {
                builder
                    .with_execution_providers([
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&model_path)
                    .map_err(|e| e.to_string())?
            }
        };
        self.session = Some(session);
        self.reset_state();
        
        info!("Silero VAD ONNX model loaded successfully.");
        Ok(())
    }

    pub fn reset_state(&mut self) {
        self.state = vec![0.0; 256];
        self.is_speaking = false;
        self.consecutive_silence_ms = 0;
        self.consecutive_speech_ms = 0;
        self.accumulated_audio.clear();
        self.pre_buffer.clear();
        self.input_buffer.clear();
    }

    // Process f32 audio samples (expects chunk size: 512, 1024 or 1536 samples at 16kHz)
    // Returns Ok(is_speech_ended_triggered)
    pub fn process_samples(
        &mut self,
        samples: &[f32],
        sensitivity: f32,
        silence_timeout_ms: u64,
        min_speech_ms: u64,
        max_duration_ms: u64,
        pre_buffer_ms: u64,
    ) -> Result<bool, String> {
        let session = self.session.as_mut().ok_or("VAD session not initialized")?;
        
        // Append incoming samples to our input buffer
        self.input_buffer.extend_from_slice(samples);
        
        let chunk_size = 512;
        let mut speech_ended_triggered = false;
        
        // Process in chunks of 512 samples
        while self.input_buffer.len() >= chunk_size {
            let chunk: Vec<f32> = self.input_buffer.drain(0..chunk_size).collect();
            
            // 1. Input Audio Tensor [1, chunk_size]
            let input_tensor = Tensor::from_array(([1, chunk_size], chunk.clone()))
                .map_err(|e| e.to_string())?;
                
            // 2. Sample Rate Tensor [1]
            let sr_tensor = Tensor::from_array(([1], vec![self.sample_rate]))
                .map_err(|e| e.to_string())?;
                
            // 3. Hidden Recurrent State [2, 1, 128]
            let state_tensor = Tensor::from_array(([2, 1, 128], self.state.clone()))
                .map_err(|e| e.to_string())?;

            // Run VAD session
            let inputs = ort::inputs![
                "input" => input_tensor,
                "sr" => sr_tensor,
                "state" => state_tensor
            ];
            
            let outputs = session.run(inputs).map_err(|e| e.to_string())?;
            
            // Extract speech probability output
            let output_tensor = outputs.get("output")
                .ok_or("Failed to fetch 'output' tensor from VAD")?;
            let output_extracted = output_tensor.try_extract_tensor::<f32>()
                .map_err(|e| e.to_string())?;
            let speech_probability = output_extracted.1[0];

            // Extract updated state output [2, 1, 128]
            let next_state_tensor = outputs.get("stateN")
                .ok_or("Failed to fetch 'stateN' tensor from VAD")?;
            let next_state_extracted = next_state_tensor.try_extract_tensor::<f32>()
                .map_err(|e| e.to_string())?;
            self.state = next_state_extracted.1.to_vec();

            // Calculate timeframe of chunk in milliseconds
            let chunk_ms = (chunk_size as f64 / 16000.0 * 1000.0) as u64;

            // Maintain Pre-buffer for speech onset
            let pre_buffer_capacity = (pre_buffer_ms as f32 / 1000.0 * 16000.0) as usize;
            if !self.is_speaking {
                self.pre_buffer.extend_from_slice(&chunk);
                if self.pre_buffer.len() > pre_buffer_capacity {
                    self.pre_buffer.drain(0..(self.pre_buffer.len() - pre_buffer_capacity));
                }
            }

            // State machine processing
            if speech_probability > sensitivity {
                self.consecutive_silence_ms = 0;
                self.consecutive_speech_ms += chunk_ms;
                
                if !self.is_speaking && self.consecutive_speech_ms >= min_speech_ms {
                    self.is_speaking = true;
                    info!("VAD: Speech onset detected.");
                    // Prepend pre-buffered audio to record stream
                    self.accumulated_audio.extend(self.pre_buffer.drain(..));
                }
            } else {
                self.consecutive_speech_ms = 0;
                if self.is_speaking {
                    self.consecutive_silence_ms += chunk_ms;
                }
            }

            if self.is_speaking {
                self.accumulated_audio.extend_from_slice(&chunk);
                
                // Check Max Recording Duration timeout
                let total_duration_ms = (self.accumulated_audio.len() as f32 / 16000.0 * 1000.0) as u64;
                if total_duration_ms >= max_duration_ms {
                    info!("VAD: Max recording duration reached ({}ms). Triggering stop.", total_duration_ms);
                    speech_ended_triggered = true;
                    break;
                }
                
                // Check Silence timeout
                if self.consecutive_silence_ms >= silence_timeout_ms {
                    info!("VAD: Silence duration ({}ms) exceeded limit. Stop triggered.", self.consecutive_silence_ms);
                    speech_ended_triggered = true;
                    break;
                }
            }
        }
        
        Ok(speech_ended_triggered)
    }


    pub fn get_accumulated_audio(&self) -> &[f32] {
        &self.accumulated_audio
    }
}
