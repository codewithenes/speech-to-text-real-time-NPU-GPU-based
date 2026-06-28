use std::collections::HashMap;
use regex::RegexBuilder;
use tracing::warn;

pub struct AutoReplacer;

impl AutoReplacer {
    pub fn process(text: &str, replacements: &HashMap<String, String>) -> String {
        let mut processed = text.to_string();
        
        for (target, replacement) in replacements {
            // Build regex with case insensitivity and word boundaries
            // Using RegexBuilder to ignore case if specified, or search raw
            let pattern = format!(r"(?i)\b{}\b", regex::escape(target));
            
            match RegexBuilder::new(&pattern).build() {
                Ok(re) => {
                    // Retain original capitalization casing where possible
                    processed = re.replace_all(&processed, replacement).to_string();
                }
                Err(e) => {
                    warn!("Failed to compile auto-replace regex pattern for {}: {:?}", target, e);
                    // Fallback to basic string replace
                    processed = processed.replace(target, replacement);
                }
            }
        }
        
        processed
    }
}
