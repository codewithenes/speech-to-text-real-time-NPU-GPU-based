# MASTER PROMPT: Whisper Flow-Like Rust Native Speech-to-Text Application (Ryzen AI NPU Prioritized)

You are a Senior Windows Systems Engineer, AI Inference Engineer, Rust Software Architect, and Win32 UX Designer.
Your task is to build a production-ready, high-performance, 100% offline Windows desktop application for Speech-to-Text.

---

## 1. CORE SYSTEM ARCHITECTURE & REQUIREMENTS

### Technical Stack Constraints (HARD LIMITS)
- **Programming Language**: 100% Rust (No Python, Node.js/Electron, Tauri, Flutter, or MAUI).
- **UI Architecture**: Native Win32 API and WinRT bindings via the official Microsoft `windows` crate.
- **Graphics Engine**: Direct2D and DirectComposition for hardware-accelerated UI rendering, glassmorphism overlays, and real-time waveform visualizers.
- **Audio Stack**: WASAPI (Windows Audio Session API) via low-level native COM interfaces or the `cpal` crate.
- **Inference Engine**: ONNX Runtime (using the `ort` Rust wrapper crate).

### AI Inference Hardware Strategy
1. **Primary Target**: AMD Ryzen AI NPU (via AMD Vitis AI / QNN Execution Provider).
2. **Secondary Target**: DirectML (via `DmlExecutionProvider` targeting DX12-compatible NPU/GPU).
3. **Tertiary Target (Fallback)**: CPU (via `CpuExecutionProvider`, used only if NPU/DirectML initialization fails).
- The CPU must be kept idle, executing only basic OS-level tasks (microphone capture, hotkey hooks, window loops, clipboard, and input simulation). Speech recognition inference must never default to the CPU if the Ryzen AI NPU is active.

### Offline & Security Policy
- **No Network Requests**: The application must run 100% offline. No telemetry, no cloud API calls, no analytics, no external updates.
- **Local Cache**: All configuration (JSON), logs, and ONNX models must reside locally in `%USERPROFILE%\.sound-to-text-real-time\`.

### Long-Session Stability & System Native Mindset (CRITICAL UTILITY STABILITY)
> [!IMPORTANT]
> **Never optimize for benchmarks only. Optimize for months of uninterrupted execution.**
> The application is expected to remain running in the system tray for weeks without restart.
> - **Memory Constancy**: Native RAM usage must remain constant over time. Gradual RAM growth or memory leakage is an automatic failure.
> - **No Accumulation**: All audio buffers and temporary inference tensors must be immediately released or recycled.
> - **No UI Degradation**: The GDI objects, Direct2D contexts, and swap chains must not leak. Ensure paint buffers are completely cleared.
> - **Native Utility Behavior**: Start instantly, consume less than 1% CPU when idle, and respond immediately to the hotkey, operating like an core Windows component.

---

## 2. SYSTEM DATAFLOW DIAGRAM

```mermaid
graph TD
    A[Windows Startup / Auto-run] --> B[Tray Icon System Loop]
    B --> C[Global Hotkey Thread: WH_KEYBOARD_LL]
    C -->|Press CTRL + <| D[Overlay Appears: Transparent Win32 + D2D]
    D --> E[WASAPI Microphone Capture Thread]
    E --> F[Silero VAD ONNX Thread]
    F -->|Speech Probability > Sens| G[Waveform Visualizer Paints Output]
    F -->|Silence Detected / Limit Reached| H[WASAPI Stops & Closes Stream]
    H --> I[Whisper ONNX Inference Engine]
    I -->|Query EPs: VitisAI -> DirectML -> CPU| J[Process with Prompt Bias / Custom Dict]
    J --> K[Post-processing: Auto-replace & Formatting Rules]
    K --> L[Output Engine: Clipboard + SendInput Paste]
    L --> M[System returns to IDLE & releases/caches RAM]
```

---

## 3. PROJECT DIRECTORY STRUCTURE

```
sound_to_text/
├── Cargo.toml                  # Rust dependencies & target configuration
├── build.rs                    # Resource compilation for app manifests & tray icons
├── resources/
│   ├── app.manifest            # Win32 theme & DPI awareness manifest
│   └── tray_icon.ico           # Application tray icon
└── src/
    ├── main.rs                 # Win32 main entry point, message loop & threads orchestrator
    ├── audio/
    │   ├── mod.rs
    │   └── wasapi.rs           # WASAPI stream capture, ring buffers, and 16kHz resampling
    ├── vad/
    │   ├── mod.rs
    │   └── silero.rs           # Silero VAD session manager (ort CPU instance, chunk parser)
    ├── whisper/
    │   ├── mod.rs
    │   ├── feature_extractor.rs # Log-mel spectrogram extraction in pure Rust
    │   ├── inference.rs        # Whisper Encoder-Decoder sequence executor (ort EP detection)
    │   ├── dictionary.rs       # Prompt-injection custom dictionary manager
    │   ├── replace.rs          # Regex-based text post-processing mapping auto-replacements
    │   └── tokens.rs           # Tokenizers, Turkish/English decoding, Auto-punctuation
    ├── plugins/
    │   ├── mod.rs              # Extensible model interface traits (ASR, VAD model plugins)
    │   └── registry.rs         # Plugin loading registry
    ├── ui/
    │   ├── mod.rs
    │   ├── overlay.rs          # Direct2D frameless layered window (Raycast look, Acrylic, Waveform)
    │   ├── settings.rs         # tabbed Win32 UI (Notion-style sidebar, Mica backend, config grids)
    │   ├── tray.rs             # Shell_NotifyIconW context menu wrapper
    │   └── waveform.rs         # Paint-loop calculating & rendering raw audio levels
    ├── system/
    │   ├── mod.rs
    │   ├── hotkey.rs           # Low-level WH_KEYBOARD_LL hook hooker
    │   ├── output.rs           # Win32 Clipboard API & low-level SendInput automation
    │   └── startup.rs          # Registry run writer
    └── utils/
        ├── mod.rs
        ├── config.rs           # JSON config with hot-reloading file monitoring, Profile models
        ├── logger.rs           # Tracing & tracing-appender settings
        └── diagnostics.rs      # Detailed performance tracking (Latency, Memory, CPU/GPU/NPU stats)
```

---

## 4. CARGO.TOML DEPENDENCIES

Ensure the project uses the following dependencies for native Win32 compilation:

```toml
[package]
name = "sound-to-text-real-time"
version = "1.0.0"
edition = "2021"

[dependencies]
# Native Windows API bindings
windows = { version = "0.58.0", features = [
    "Win32_Foundation",
    "Win32_UI_WindowsAndMessaging",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_Graphics_Direct2D",
    "Win32_Graphics_Direct3D11",
    "Win32_Graphics_Dxgi",
    "Win32_Graphics_DirectComposition",
    "Win32_Graphics_Gdi",
    "Win32_System_DataExchange",
    "Win32_System_Com",
    "Win32_System_Diagnostics_ToolHelp",
    "Win32_System_Registry",
    "Win32_System_LibraryLoader",
    "Win32_Media_Audio",
] }

# Audio capture
cpal = "0.15.3"

# ONNX Runtime integration
ort = { version = "2.0.0-rc.9", features = [ "copy-dylibs" ] }

# Data handling and utilities
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
notify = "6.1.1" # Config hot-reloading
tracing = "0.1"
tracing-appender = "0.2"
hound = "3.5" # Debug WAV outputs
rustfft = "6.2" # Spectrogram processing
sysinfo = "0.30" # Monitoring RAM & CPU
once_cell = "1.19"
regex = "1.10" # For Auto-replace dictionary matches

[build-dependencies]
embed-resource = "2.4" # Embeds icon and manifest
```

---

## 5. HARDWARE DETECTION & EXECUTION PROVIDER CONFIGURATION

The application must dynamically resolve execution providers instead of hardcoding target strings. During initialization, verify the existence of the execution providers in the `ort` environment:

```rust
use ort::{Environment, SessionBuilder, ExecutionProviderDispatch};

pub fn check_npu_compatibility() -> &'static str {
    // Dynamic query of available Execution Providers
    let available_providers = ort::registered_execution_providers();
    
    if available_providers.iter().any(|ep| ep.contains("VitisAI") || ep.contains("QNN")) {
        "VitisAIExecutionProvider"
    } else if available_providers.iter().any(|ep| ep.contains("Dml") || ep.contains("DirectML")) {
        "DmlExecutionProvider"
    } else {
        "CpuExecutionProvider"
    }
}
```

### Ryzen AI NPU Optimizations
- **Static Input Tensor Shaping**: Whisper ONNX models targeting Ryzen AI NPUs (Vitis AI) expect static sizes. Pad the mel-spectrogram arrays to exactly 3000 frames (representing 30 seconds of audio at 16kHz) to avoid graph recompilation overhead.
- **Cache Compilations**: Configure the session options to cache the compiled NPU models locally to optimize startup latency:
  ```rust
  let mut session_options = SessionBuilder::new()?;
  session_options.add_provider_option("VitisAIExecutionProvider", [
      ("config_file".to_string(), "vaip_config.json".to_string()),
      ("cache_dir".to_string(), "%USERPROFILE%/.sound-to-text-real-time/cache".to_string()),
      ("cache_key".to_string(), "whisper_npu_v1".to_string())
  ])?;
  ```

---

## 6. COMPONENT SPECIFICATIONS & LOGIC

### A. Audio Module (WASAPI & Resampling)
- Target sample rate is 16000 Hz, mono channel, 16-bit PCM.
- If the hardware microphone does not natively support 16kHz, WASAPI must capture in its default format (e.g., 48kHz float) and resample to 16kHz float using a linear or band-limited sinc resampler in memory before sending chunks to the VAD layer.
- Ensure audio is captured on an event-driven basis (`AUDCLNT_STREAMFLAGS_EVENTCALLBACK`) rather than thread sleep polling.

### B. Voice Activity Detection (Silero VAD)
- Feed the Silero VAD ONNX model with chunks of size 512, 1024, or 1536 samples.
- **NPU-Accelerated Detection**: Prioritize executing the VAD model on the AMD Ryzen AI NPU or DirectML GPU context (using the same execution provider pipeline: Vitis AI -> DirectML -> CPU) to keep CPU overhead at absolute zero.
- **Dynamic Pre-Buffer / Post-Buffer**: Maintain a sliding window queue in memory. Include a 0.5-second pre-buffer before the onset of speech.
- **Silence Termination**: Stop recording and immediately start transcription when continuous silence duration exceeds the configured silence timeout (e.g., 1.5 seconds) after speech started.

### C. Whisper ONNX Inference & Advanced Decoding
- Integrate separate `encoder_model.onnx` and `decoder_model_merged.onnx` sessions.
- **Quantization Optimization**: All Whisper models (Tiny, Base, Small) and the Silero VAD model must be quantized to INT8 or FP16 format. This optimizes memory throughput, avoids FP32-to-FP16 driver conversion bottlenecks, and lets NPU cores run execution at full capacity.
- **Advanced Decoding Controls**:
  - Support **Greedy** (rapid latency), **Beam Search** (precision), and **Temperature Sampling** decoding methods.
  - Make parameters configurable via UI: `Beam Size`, `Length Penalty`, `No Speech Threshold`, and `Compression Ratio Threshold`.
- **Custom Dictionary (Biasing)**:
  - Inject custom phrases (e.g., `ChatGPT`, `Ryzen`, `ONNX`, `Rust`, `Kırıkkale`, `SellyGuide`, `Enes`) into the decoder's initial prompt tokens. This forces Whisper to favor these exact words for phonetically close audio inputs.
- **Auto Replace Engine**:
  - Run text substitutions post-transcription using a JSON regex mapping dictionary (e.g., `teşekür` -> `teşekkür`, `ryzen ay` -> `Ryzen AI`).
- **Memory Release Policy**:
  - **Mode A (Low Latency)**: Keep ONNX models loaded in memory.
  - **Mode B (Eco RAM)**: Drop the ONNX sessions (releasing the GPU/NPU memory contexts) after a configurable duration of idle state (default: 5 minutes).


### D. Model Manager & Benchmarking
- **Model Support**: Tiny, Base, Small ONNX models.
- **Operations**: Include UI utilities to import custom local models, delete models, verify compatibility, and check download status and local disk usage.
- **Benchmark Suite**: Run speed benchmarks for Tiny, Base, and Small, measuring:
  - Latency (ms)
  - Memory Peak (MB)
  - CPU % / GPU % / NPU % usage
  - Tokens/sec
  - Recommend the optimal model configuration based on hardware benchmarks.

### E. Profiles System
- Support profile presets that load custom VAD configurations, Whisper decoding modes, and dictionaries:
  - **General**: standard parameters.
  - **Coding**: biased dictionary for programming keywords (Rust, compiler terms).
  - **Meeting**: configured with high silence timeout (2.0s) and Base/Small model for accuracy.
  - **Gaming**: fast Greedy decoding, ultra-low timeout (1.0s), and minimal overlay footprint.
  - **English / Turkish**: single-language focus configurations.
  - **Medical / Legal / Custom**: specialized dictionaries and high-precision decoding rules.

### F. Plugin Subsystem
- Define simple Rust traits for future model extensions:
  ```rust
  pub trait ModelPlugin {
      fn name(&self) -> &str;
      fn initialize(&mut self, path: &str, provider: &str) -> Result<(), String>;
      fn run_inference(&self, audio_data: &[f32], options: &serde_json::Value) -> Result<String, String>;
      fn cleanup(&mut self);
  }
  ```
- Allow third-party implementations of alternative VAD/ASR engines (like Gemma, Parakeet, Moonshine, SenseVoice, or Whisper Large) to be easily registered in the registry module.

### G. UI Aesthetic: Win11 + Raycast + Notion Styling
- **Aesthetic Direction**: Blend Whisper Flow's minimal layout with Raycast's search panel speed, Notion's structural typography, and Windows 11 Fluent Design (Mica and Acrylic backdrops, rounded corners, thin glowing borders, subtle fade transitions).
- **Overlay Window**:
  - Transparent overlay with responsive GDI/D2D waveform visualizer sync'd directly to raw live microphone levels.
- **Settings Window**:
  - Features a Notion-like left sidebar, custom UI panels, dark-themed widgets, and glowing accent colors.

### H. AI Diagnostics Panel
- Provide real-time status trackers inside settings UI:
  - **Current Provider & Provider Name** (e.g. VitisAI, DirectML, CPU)
  - **Inference Device** (Exact device string query)
  - **Hardware Metrics**: CPU %, GPU %, NPU % (via AMD driver API query if available), RAM usage, Peak RAM, and Average RAM
  - **Inference Metrics**: Latency (ms), Tokens/sec, Audio Length, active Model, Active Mode (A/B), and Current Profile.

---

## 7. STABILITY & MEMORY RULES FOR LONG-RUNNING SESSIONS

To allow the application to run continuously for weeks without bloating memory:
- **Zero Allocations in Loop**: Reuse vector buffers for WASAPI audio streams and Mel-spectrogram processing. Avoid allocating new arrays inside the transcription loops.
- **Resource Cleanup (Drop)**: Explicitly wrap the ONNX session variables in Rust `Option` wrappers. When entering idle or unloading under Mode B, assign `None` to the variables to ensure memory is instantly reclaimed by the OS.
- **Leak Prevention**: Ensure all Win32 allocations (`HBITMAP`, `HDC`, `HMENU`, `HWND`) are properly destroyed (`DeleteObject`, `DestroyWindow`, `ReleaseDC`) on drop or close.

---

## 8. BUILD AND PACKAGING INSTRUCTIONS

Provide clear scripts or command sequences in the final codebase:
1. **Compilation Flags**: Setup `RUSTFLAGS="-C target-cpu=native"` to leverage AVX2/AVX-512 extensions on the CPU.
2. **Library Links**: Detail how to copy `onnxruntime.dll` and NPU-specific provider libraries (`onnxruntime_providers_vitisai.dll` / `onnxruntime_providers_shared.dll`) to the target build folder.
3. **App Installer**: Provide configurations for building a native MSI installer using Wix Toolset or cargo-wix. Ensure the installer writes registry run entries (`Software\Microsoft\Windows\CurrentVersion\Run`) for startup integration.

---

## 9. STEP-BY-STEP DEVELOPMENT INSTRUCTIONS

To build this app, execute the tasks in this exact order:
1. **Setup dependencies & Config Parser**: Create standard project structures and JSON configurations.
2. **Implement WASAPI Capture**: Build the WASAPI audio capture component in a separate thread.
3. **Build Silero VAD**: Write the VAD model wrapper using `ort` and the audio buffering queue.
4. **Implement Whisper Spec Extract & Decoder**: Develop the spectrogram calculation and Whisper ONNX generation loops in Rust.
5. **Construct Win32 UI (Overlay & Tray)**: Initialize the system tray, hook windows, and draw Direct2D animations.
6. **Implement Diagnostics and Output**: Add `SendInput` routines and the performance dashboard.
7. **Verify & Profile**: Run benchmarks for RAM leakage and NPU latency before final compilation.

Now, proceed to build the code files following this specification, aiming for clean architecture, modular design, and maximum performance.
