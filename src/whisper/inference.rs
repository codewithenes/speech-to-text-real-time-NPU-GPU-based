use ort::session::Session;
use ort::value::Tensor;
use std::path::PathBuf;
use std::time::Instant;
use tracing::info;
use crate::utils::diagnostics::DIAGNOSTICS;
use crate::whisper::tokens::WhisperTokenizer;

/// Searches standard AMD Ryzen AI Software installation paths for vaip_config.json.
/// This config file is required by the VitisAI Execution Provider to target the NPU.
fn find_vaip_config() -> Option<String> {
    let candidates = [
        // Ryzen AI 1.8.x typical paths
        r"C:\Program Files\AMD\RyzenAI\1.8\voe-4.0-win_amd64\vaip_config.json",
        r"C:\Program Files\AMD\RyzenAI\voe-4.0-win_amd64\vaip_config.json",
        r"C:\Program Files (x86)\AMD\RyzenAI\voe-4.0-win_amd64\vaip_config.json",
        // Ryzen AI 1.7.x
        r"C:\Program Files\AMD\RyzenAI\1.7\voe-4.0-win_amd64\vaip_config.json",
        // Environment variable path (set by Ryzen AI installer)
        // Will be checked separately below
    ];

    // Check standard install paths
    for path in &candidates {
        if std::path::Path::new(path).exists() {
            return Some(path.to_string());
        }
    }

    // Check RYZEN_AI_INSTALLATION_PATH env var (set by installer)
    if let Ok(base) = std::env::var("RYZEN_AI_INSTALLATION_PATH") {
        let cfg = PathBuf::from(&base).join("voe-4.0-win_amd64").join("vaip_config.json");
        if cfg.exists() {
            return Some(cfg.to_string_lossy().into_owned());
        }
        let cfg2 = PathBuf::from(&base).join("vaip_config.json");
        if cfg2.exists() {
            return Some(cfg2.to_string_lossy().into_owned());
        }
    }

    // Search under Program Files\AMD recursively (shallow)
    let amd_base = r"C:\Program Files\AMD";
    if let Ok(entries) = std::fs::read_dir(amd_base) {
        for entry in entries.flatten() {
            let cfg = entry.path().join("voe-4.0-win_amd64").join("vaip_config.json");
            if cfg.exists() {
                return Some(cfg.to_string_lossy().into_owned());
            }
        }
    }

    None
}

pub struct WhisperInferenceSession {
    encoder: Option<Session>,
    decoder: Option<Session>,
    tokenizer: Option<WhisperTokenizer>,
    model_dir: PathBuf,
}

impl WhisperInferenceSession {
    pub fn new() -> Self {
        WhisperInferenceSession {
            encoder: None,
            decoder: None,
            tokenizer: None,
            model_dir: PathBuf::new(),
        }
    }

    pub fn initialize(&mut self, model_size: &str) -> Result<(), String> {
        let mut model_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("C:\\"));
        model_dir.push(".sound-to-text-real-time");
        model_dir.push("models");
        model_dir.push(model_size.to_lowercase());

        if !model_dir.exists() {
            return Err(format!(
                "Whisper model directory not found at: {:?}. Please download the models.",
                model_dir
            ));
        }

        self.model_dir = model_dir.clone();
        let encoder_path = model_dir.join("encoder_model.onnx");
        let decoder_path = model_dir.join("decoder_model.onnx");

        if !encoder_path.exists() || !decoder_path.exists() {
            return Err(format!(
                "Missing ONNX models inside directory {:?}. Needs encoder_model.onnx and decoder_model.onnx",
                model_dir
            ));
        }

        // Initialize Tokenizer
        let tokenizer = WhisperTokenizer::load_from_dir(&model_dir)?;
        self.tokenizer = Some(tokenizer);

        // Detect available hardware providers
        let provider = crate::check_npu_compatibility();
        info!("Selected Whisper ONNX execution provider: {}", provider);

        let start_time = Instant::now();

        // Build session options and cache paths
        let env_builder = Session::builder()
            .map_err(|e| e.to_string())?
            .with_optimization_level(ort::session::builder::GraphOptimizationLevel::All)
            .map_err(|e| e.to_string())?;

        // Add execution providers by priority
        let encoder_session = match provider {
            "VitisAIExecutionProvider" => {
                let cache_dir = model_dir.join("cache");
                let _ = std::fs::create_dir_all(&cache_dir);
                // Look for vaip_config.json in standard Ryzen AI install locations
                let vaip_config = find_vaip_config();
                info!("VitisAI EP: using vaip_config at {:?}", vaip_config);
                let ep = if let Some(cfg_path) = vaip_config {
                    ort::execution_providers::VitisAIExecutionProvider::default()
                        .with_config_file(cfg_path)
                        .build()
                } else {
                    ort::execution_providers::VitisAIExecutionProvider::default().build()
                };
                Session::builder()
                    .map_err(|e| e.to_string())?
                    .with_optimization_level(ort::session::builder::GraphOptimizationLevel::All)
                    .map_err(|e| e.to_string())?
                    .with_execution_providers([
                        ep,
                        ort::execution_providers::DirectMLExecutionProvider::default().with_device_id(0).build(),
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&encoder_path)
                    .map_err(|e| e.to_string())?
            }
            "DmlExecutionProvider" => {
                let cache_dir = model_dir.join("cache");
                let _ = std::fs::create_dir_all(&cache_dir);
                env_builder
                    .with_execution_providers([
                        ort::execution_providers::DirectMLExecutionProvider::default().with_device_id(0).build(),
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&encoder_path)
                    .map_err(|e| e.to_string())?
            }
            _ => {
                env_builder
                    .with_execution_providers([
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&encoder_path)
                    .map_err(|e| e.to_string())?
            }
        };
 
        let decoder_session = match provider {
            "VitisAIExecutionProvider" => {
                let vaip_config = find_vaip_config();
                let ep = if let Some(cfg_path) = vaip_config {
                    ort::execution_providers::VitisAIExecutionProvider::default()
                        .with_config_file(cfg_path)
                        .build()
                } else {
                    ort::execution_providers::VitisAIExecutionProvider::default().build()
                };
                Session::builder()
                    .map_err(|e| e.to_string())?
                    .with_execution_providers([
                        ep,
                        ort::execution_providers::DirectMLExecutionProvider::default().with_device_id(0).build(),
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&decoder_path)
                    .map_err(|e| e.to_string())?
            }
            "DmlExecutionProvider" => {
                Session::builder()
                    .map_err(|e| e.to_string())?
                    .with_execution_providers([
                        ort::execution_providers::DirectMLExecutionProvider::default().with_device_id(0).build(),
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&decoder_path)
                    .map_err(|e| e.to_string())?
            }
            _ => {
                Session::builder()
                    .map_err(|e| e.to_string())?
                    .with_execution_providers([
                        ort::execution_providers::CPUExecutionProvider::default().build()
                    ])
                    .map_err(|e| e.to_string())?
                    .commit_from_file(&decoder_path)
                    .map_err(|e| e.to_string())?
            }
        };

        self.encoder = Some(encoder_session);
        self.decoder = Some(decoder_session);

        let load_duration = start_time.elapsed();
        info!("Loaded Whisper encoder and decoder sessions in {:?}", load_duration);

        // Update Diagnostics
        if let Ok(mut diag) = DIAGNOSTICS.write() {
            diag.record_model_load(load_duration, model_size);
            diag.current_provider = provider.to_string();
            diag.provider_name = match provider {
                "VitisAIExecutionProvider" => "AMD Ryzen AI NPU".to_string(),
                "DmlExecutionProvider" => "DirectML (GPU/NPU)".to_string(),
                _ => "CPU".to_string(),
            };
            diag.inference_device = if provider == "CpuExecutionProvider" {
                "Host Processor".to_string()
            } else {
                "AMD Accelerated Device".to_string()
            };
        }

        Ok(())
    }

    pub fn transcribe(&mut self, mel_spectrogram: &[f32], forced_lang: &str, custom_words: &[String]) -> Result<String, String> {
        let encoder = self.encoder.as_mut().ok_or("Encoder session is uninitialized")?;
        let decoder = self.decoder.as_mut().ok_or("Decoder session is uninitialized")?;
        let tokenizer = self.tokenizer.as_ref().ok_or("Tokenizer is uninitialized")?;

        let start_time = Instant::now();

        // 1. Run Encoder: Input `input_features` shape [1, 80, 3000]
        let input_features_tensor = Tensor::from_array(([1, 80, 3000], mel_spectrogram.to_vec()))
            .map_err(|e| e.to_string())?;
        let encoder_inputs = ort::inputs![
            "input_features" => input_features_tensor
        ];

        let encoder_outputs = encoder.run(encoder_inputs).map_err(|e| e.to_string())?;
        
        let hidden_states_tensor = encoder_outputs.get("last_hidden_state")
            .ok_or("Failed to fetch encoder output 'last_hidden_state'")?;
            
        let hidden_states_extracted = hidden_states_tensor.try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        let hidden_shape = hidden_states_extracted.0.clone();
        let hidden_states = hidden_states_extracted.1.to_vec();
        info!("Encoder completed. Hidden state shape: {:?}", hidden_shape);

        // 2. Decoder Greedy Autoregressive Generation Loop
        // Pre-allocate hidden states tensor since it remains constant throughout decoding
        let encoder_hidden_tensor = Tensor::from_array((hidden_shape.to_vec(), hidden_states))
            .map_err(|e| e.to_string())?;

        // Initialize output token sequence starting with special prefix tokens
        let mut generated_tokens = Vec::new();
        
        // Custom dictionary prompt prefix biasing:
        let prompt_text = crate::whisper::dictionary::build_initial_prompt(custom_words);
        if !prompt_text.is_empty() {
            let prompt_tokens = tokenizer.encode(&prompt_text);
            if !prompt_tokens.is_empty() {
                generated_tokens.push(50361); // <|startofprev|> token ID
                generated_tokens.extend_from_slice(&prompt_tokens);
            }
        }

        generated_tokens.push(tokenizer.sot);
        
        // Select language token
        if forced_lang == "tr" {
            generated_tokens.push(tokenizer.turkish);
        } else if forced_lang == "en" {
            generated_tokens.push(tokenizer.english);
        } else {
            // Default to Turkish or English auto selection (Turkish default here)
            generated_tokens.push(tokenizer.turkish);
        }
        
        generated_tokens.push(tokenizer.transcribe);
        generated_tokens.push(tokenizer.no_timestamps);

        // Limit loop sequence to avoid infinite generations (max target length is 224 tokens)
        let max_new_tokens = 100;
        let mut tokens_generated = 0;
        // Ring buffer for repetition detection
        let mut last_tokens: Vec<u32> = Vec::with_capacity(8);

        for _ in 0..max_new_tokens {
            let seq_len = generated_tokens.len();
            
            // Build input_ids [1, seq_len] as i64
            let input_ids_i64: Vec<i64> = generated_tokens.iter().map(|&t| t as i64).collect();
            let input_ids_tensor = Tensor::from_array(([1, seq_len], input_ids_i64))
                .map_err(|e| e.to_string())?;

            let decoder_inputs = ort::inputs![
                "input_ids" => input_ids_tensor,
                "encoder_hidden_states" => &encoder_hidden_tensor
            ];

            let decoder_outputs = decoder.run(decoder_inputs).map_err(|e| e.to_string())?;
            
            let logits_tensor = decoder_outputs.get("logits")
                .ok_or("Failed to fetch decoder output 'logits'")?;
                
            let logits_extracted = logits_tensor.try_extract_tensor::<f32>()
                .map_err(|e| e.to_string())?;
            let logits_slice = logits_extracted.1;
            let logits_shape = logits_extracted.0.clone(); // [1, seq_len, vocab_size]
            
            let vocab_size = logits_shape[2] as usize;
            
            // Extract the logits for the last token in sequence
            let last_token_logits_start = (seq_len - 1) * vocab_size;
            let last_token_logits = &logits_slice[last_token_logits_start..last_token_logits_start + vocab_size];

            // Perform ArgMax (Greedy search)
            let mut next_token = 0;
            let mut max_logit = f32::NEG_INFINITY;
            
            // Skip special state tokens at the beginning to avoid early endings when starting
            let start_vocab_idx = 0; 
            
            for (idx, &logit) in last_token_logits.iter().enumerate().skip(start_vocab_idx) {
                if logit > max_logit {
                    max_logit = logit;
                    next_token = idx as u32;
                }
            }

            // Append and count
            generated_tokens.push(next_token);
            tokens_generated += 1;

            // Break if End Of Text (eot) token is hit
            if next_token == tokenizer.eot {
                break;
            }

            // Repetition detection: break if same token repeated 4+ times in a row
            last_tokens.push(next_token);
            if last_tokens.len() > 8 {
                last_tokens.remove(0);
            }
            if last_tokens.len() >= 4 {
                let candidate = last_tokens[last_tokens.len() - 1];
                let repeat_count = last_tokens.iter().rev().take(4).filter(|&&t| t == candidate).count();
                if repeat_count >= 4 {
                    info!("Repetition loop detected (token {} repeated 4x). Breaking decoder early.", candidate);
                    break;
                }
            }
        }

        let inference_duration = start_time.elapsed();
        info!("ASR Decoder finished. Generated {} tokens in {:?}", tokens_generated, inference_duration);

        // Convert tokens to final string
        let raw_text = tokenizer.decode(&generated_tokens);
        
        // Update Diagnostics tracker
        if let Ok(mut diag) = DIAGNOSTICS.write() {
            diag.record_inference(inference_duration, tokens_generated, 30.0);
        }

        Ok(raw_text)
    }

    pub fn unload_models(&mut self) {
        self.encoder = None;
        self.decoder = None;
        info!("Unloaded active ONNX sessions to release system memory.");
    }
}
