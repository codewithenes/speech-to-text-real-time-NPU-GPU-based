# NPU & GPU Accelerated Real-Time Speech-to-Text Utility (Rust Win32)

A production-ready, ultra-low-latency, 100% offline Windows desktop application optimized for **AMD Ryzen AI NPU** laptop hardware and modern GPUs. It intercepts a global hotkey, captures audio using event-driven WASAPI, detects speech endpoints via the Silero VAD ONNX model, transcribes the voice using Whisper ONNX models (Tiny/Base/Small) accelerated by NPU/GPU, and instantly pastes the text back into active applications.

---

## Technical Stack & Architecture

- **Core**: Native Rust (`ms windows` Win32 bindings).
- **UI Engine**: GPU-accelerated Direct2D Overlay + DWM Acrylic backing + dynamic waveform animations.
- **Audio Capture**: Low-latency event-driven WASAPI (`cpal` backend) with phase-cancellation channel extraction.
- **AI Inference**: ONNX Runtime (`ort` crate) configured with:
  - **`VitisAIExecutionProvider` (AMD Ryzen AI NPU)** using static quantized model shapes.
  - **`DirectMLExecutionProvider` (DirectML GPU)** fallback.
  - **`CPUExecutionProvider`** fallback.
- **VAD (Voice Activity Detection)**: Silero VAD ONNX.
- **ASR (Automatic Speech Recognition)**: Whisper (base, tiny, small) with custom greedy token decoder, token repetition guard, and prompt-injection dictionary biasing.

---

## Features

- **AMD Ryzen AI NPU Optimization**: Offloads execution to the XDNA NPU, saving CPU and GPU cycles to keep the system responsive.
- **Interactive Overlay UI**: Displays recording status, transcribing status, and dynamic audio waveforms.
- **Repetition Guard**: Detects token repetition loops (common in Whisper under silent/noisy trails) and terminates decoder loops early to prevent CPU/GPU spikes.
- **Dynamic Config Hot-Reloading**: Automatically updates behavior (sensitivity, custom dictionaries, hotkeys, profiles) when modifying `%USERPROFILE%\.sound-to-text-real-time\config.json`.
- **Developer Dictionary Biasing**: Enhanced context prompts containing over 30+ commonly used software developer terms (React, Vite, Next.js, cargo, Rust, etc.) ensuring near-perfect tech term detection.
- **Output Targets**:
  - `Clipboard`: Direct copy.
  - `AutoPaste`: Simulates `Ctrl+V` key strokes.
  - `SendInput`: Simulates layout-independent keyboard typing for protected windows.

---

## Directory Setup & Offline Models

The application runs 100% offline. Local paths are structured under the user's home profile configuration directory:

```
%USERPROFILE%\.sound-to-text-real-time\
├── config.json                     # Generated automatically on first launch
├── logs\
│   └── app.log.2026-xx-xx          # Roll-over logging metrics
└── models\
    ├── silero_vad.onnx             # Voice Activity Detection ONNX file
    └── small\                      # Selected Whisper model size folder
        ├── encoder_model.onnx      # Whisper Encoder (ONNX format)
        ├── decoder_model.onnx      # Whisper Decoder (ONNX format)
        ├── vocabulary.json         # Tokenizer vocabulary configuration
        └── config.json             # Model config
```

### Automatic Model Downloader scripts
Two PowerShell helper scripts are included to fetch the model weights:
- `download_small_models.ps1` / `download_models.ps1`: Downloads standard Whisper models.
- `download_npu_models.ps1`: Downloads AMD NPU-optimized INT8 quantized Whisper ONNX models from HuggingFace (`amd/whisper-small-onnx-npu`).

---

## Build and Execution

### Prerequisites
1. **Rust Compiler**: Install the MSVC toolchain via [rustup.rs](https://rustup.rs/).
2. **AMD Ryzen AI Software**: To run on NPU, make sure you have the [Ryzen AI Software Pack](https://www.amd.com/en/developer/ryzen-ai-software.html) installed to provide `onnxruntime_vitisai_ep.dll` and the NPU kernel drivers (`amdxdna.sys`).

### Run Unit Tests
Verify resampling, config loader, and text-replacement dictionaries:
```powershell
cargo test
```

### Build Optimized Release
Ensures maximum compiler vectorization and loops optimizations:
```powershell
$env:RUSTFLAGS="-C target-cpu=native"
cargo build --release
```

---

## Configuration (`config.json`)

The application generates a customizable config under `%USERPROFILE%\.sound-to-text-real-time\config.json`. Below are key configurable fields:

- **`active_profile`**: Toggle between `Coding`, `Meeting`, `Gaming`, and `General`.
- **`custom_dictionary`**: List of custom words injected as Whisper prompt biases. Keep this short (<=30 terms) to stay within the Whisper token attention limits.
- **`auto_replace`**: Post-processing search-and-replace mappings (e.g. `"vite js": "Vite"`, `"nextjs": "Next.js"`).
- **`performance_mode`**:
  - `ModeA`: Keeps models hot in NPU/GPU memory for instant trigger response times.
  - `ModeB` (Eco RAM): Unloads ONNX sessions automatically after `unload_timeout_mins` of idle inactivity to release 100% of device memory.
