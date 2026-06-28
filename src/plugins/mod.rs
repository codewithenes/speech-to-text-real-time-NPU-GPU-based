use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use once_cell::sync::Lazy;

pub trait ModelPlugin: Send + Sync {
    fn name(&self) -> &str;
    fn initialize(&mut self, model_path: &str, provider: &str) -> Result<(), String>;
    fn run_inference(&self, audio_data: &[f32], options: &serde_json::Value) -> Result<String, String>;
    fn cleanup(&mut self);
}

pub struct PluginRegistry {
    plugins: HashMap<String, Box<dyn ModelPlugin>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        PluginRegistry {
            plugins: HashMap::new(),
        }
    }

    pub fn register(&mut self, plugin: Box<dyn ModelPlugin>) {
        let name = plugin.name().to_string();
        self.plugins.insert(name.clone(), plugin);
        tracing::info!("Registered ASR model plugin: {}", name);
    }

    pub fn get(&self, name: &str) -> Option<&Box<dyn ModelPlugin>> {
        self.plugins.get(name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Box<dyn ModelPlugin>> {
        self.plugins.get_mut(name)
    }

    pub fn list_plugins(&self) -> Vec<String> {
        self.plugins.keys().cloned().collect()
    }
}

// Concrete Mock Formatting plugin for system integration
pub struct GemmaFormattingPlugin;

impl ModelPlugin for GemmaFormattingPlugin {
    fn name(&self) -> &str {
        "GemmaFormattingPlugin"
    }
    fn initialize(&mut self, _model_path: &str, _provider: &str) -> Result<(), String> {
        Ok(())
    }
    fn run_inference(&self, _audio_data: &[f32], _options: &serde_json::Value) -> Result<String, String> {
        Ok("Gemma processed formatting".to_string())
    }
    fn cleanup(&mut self) {}
}

pub static PLUGIN_REGISTRY: Lazy<Arc<RwLock<PluginRegistry>>> = Lazy::new(|| {
    let mut registry = PluginRegistry::new();
    registry.register(Box::new(GemmaFormattingPlugin));
    Arc::new(RwLock::new(registry))
});
