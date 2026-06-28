#[cfg(test)]
mod tests {
    use crate::utils::config::AppConfig;
    use crate::whisper::replace::AutoReplacer;
    use crate::whisper::dictionary::build_initial_prompt;

    #[test]
    fn test_default_config_loading() {
        let config = AppConfig::default_settings();
        assert_eq!(config.active_profile, "General");
        assert_eq!(config.whisper.model_size, "Base");
        assert_eq!(config.output.mode, "Clipboard");
    }

    #[test]
    fn test_profile_preset_application() {
        let mut config = AppConfig::default_settings();
        
        // Apply coding profile
        config.apply_profile("Coding");
        assert_eq!(config.active_profile, "Coding");
        assert_eq!(config.whisper.language, "en");
        assert_eq!(config.vad.silence_timeout_ms, 1200);
        
        // Assert custom dictionary was extended
        assert!(config.custom_dictionary.contains(&"Rust".to_string()));
    }

    #[test]
    fn test_auto_replace_engine() {
        let mut replacements = std::collections::HashMap::new();
        replacements.insert("teşekür".to_string(), "teşekkür".to_string());
        replacements.insert("ryzen ay".to_string(), "Ryzen AI".to_string());

        let input_text = "Çok teşekür ederim ryzen ay kullanıyorum.";
        let output = AutoReplacer::process(input_text, &replacements);
        
        assert_eq!(output, "Çok teşekkür ederim Ryzen AI kullanıyorum.");
    }

    #[test]
    fn test_dictionary_prompt_injection() {
        let words = vec![
            "ChatGPT".to_string(),
            "Rust".to_string(),
            "Enes".to_string()
        ];
        
        let prompt = build_initial_prompt(&words);
        assert_eq!(prompt, "ChatGPT, Rust, Enes");
    }

    #[test]
    fn test_dml_device_id() {
        let _ = ort::execution_providers::DirectMLExecutionProvider::default().with_device_id(1);
    }
}
