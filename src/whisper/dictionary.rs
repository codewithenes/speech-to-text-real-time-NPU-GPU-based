use tracing::info;

// Builds a single comma-separated string of custom words to use as initial prompt
pub fn build_initial_prompt(custom_words: &[String]) -> String {
    if custom_words.is_empty() {
        return String::new();
    }
    
    let mut prompt = custom_words.join(", ");
    if !prompt.is_empty() {
        prompt.push('.');
    }
    info!("Built Whisper prompt bias injection: \"{}\"", prompt);
    prompt
}
