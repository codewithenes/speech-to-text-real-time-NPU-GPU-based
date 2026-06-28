use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use tracing::info;

pub struct WhisperTokenizer {
    id_to_token: HashMap<u32, String>,
    token_to_id: HashMap<String, u32>,
    pub sot: u32,
    pub eot: u32,
    pub transcribe: u32,
    pub no_timestamps: u32,
    pub turkish: u32,
    pub english: u32,
}

impl WhisperTokenizer {
    pub fn load_from_dir<P: AsRef<Path>>(model_dir: P) -> Result<Self, String> {
        let vocab_path = model_dir.as_ref().join("vocab.json");
        if !vocab_path.exists() {
            return Err(format!("Vocabulary file not found at {:?}", vocab_path));
        }

        let mut file = File::open(&vocab_path).map_err(|e| e.to_string())?;
        let mut content = String::new();
        file.read_to_string(&mut content).map_err(|e| e.to_string())?;

        // Deserialise the JSON mapping
        let token_to_id: HashMap<String, u32> = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse vocab.json: {}", e))?;

        let mut id_to_token = HashMap::with_capacity(token_to_id.len());
        for (token, &id) in &token_to_id {
            id_to_token.insert(id, token.clone());
        }

        // Standard special tokens inside Whisper vocabulary
        let sot = *token_to_id.get("<|startoftranscript|>").unwrap_or(&50258);
        let eot = *token_to_id.get("<|endoftext|>").unwrap_or(&50257);
        let transcribe = *token_to_id.get("<|transcribe|>").unwrap_or(&50359);
        let no_timestamps = *token_to_id.get("<|notimestamps|>").unwrap_or(&50363);
        
        // Language tokens
        let turkish = *token_to_id.get("<|tr|>").unwrap_or(&50330);
        let english = *token_to_id.get("<|en|>").unwrap_or(&50259);

        info!("Tokenizer loaded vocabulary size: {}", token_to_id.len());

        Ok(WhisperTokenizer {
            id_to_token,
            token_to_id,
            sot,
            eot,
            transcribe,
            no_timestamps,
            turkish,
            english,
        })
    }

    // Decode token IDs back to a readable String
    pub fn decode(&self, tokens: &[u32]) -> String {
        let mut bytes = Vec::new();
        
        for &token_id in tokens {
            if token_id == self.eot || token_id == self.sot {
                continue;
            }
            
            if let Some(token_str) = self.id_to_token.get(&token_id) {
                // Whisper tokenizer tokens representing bytes are formatted like "Ġ" for spaces 
                // and character encodings. Let's map them back to raw bytes.
                let token_bytes = token_to_bytes(token_str);
                bytes.extend_from_slice(&token_bytes);
            }
        }
        
        // Convert raw UTF-8 bytes to String, replacing invalid characters
        String::from_utf8_lossy(&bytes).into_owned()
    }

    // Encode string to token IDs (used primarily for prompt biases)
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let mut tokens = Vec::new();
        // A simplified token mapping (word by word BPE mapping lookup)
        // For custom dictionaries, we can search exact word tokens
        for word in text.split_whitespace() {
            let processed_word = format!("Ġ{}", word);
            if let Some(&id) = self.token_to_id.get(&processed_word) {
                tokens.push(id);
            } else if let Some(&id) = self.token_to_id.get(word) {
                tokens.push(id);
            }
        }
        tokens
    }
}

// Convert GPT-2/Whisper BPE tokens to raw bytes
fn token_to_bytes(token: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let chars: Vec<char> = token.chars().collect();
    let mut i = 0;
    
    while i < chars.len() {
        let c = chars[i];
        // BPE maps byte values to unicode ranges
        let b = match c {
            'Ġ' => b' ',
            'Ċ' => b'\n',
            other => {
                let code = other as u32;
                if (256..256 + 256).contains(&code) {
                    (code - 256) as u8
                } else if code < 256 {
                    code as u8
                } else {
                    // Fallback to UTF-8 bytes
                    let mut buf = [0u8; 4];
                    let s = other.encode_utf8(&mut buf);
                    bytes.extend_from_slice(s.as_bytes());
                    i += 1;
                    continue;
                }
            }
        };
        bytes.push(b);
        i += 1;
    }
    
    bytes
}
