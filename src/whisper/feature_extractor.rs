use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;
use once_cell::sync::Lazy;

const FFT_SIZE: usize = 400;
const HOP_SIZE: usize = 160;
const MEL_BANDS: usize = 80;
const SAMPLE_RATE: f32 = 16000.0;

// Precomputed Mel filterbank weights [80, 201]
static MEL_FILTERBANK: Lazy<Vec<Vec<f32>>> = Lazy::new(|| {
    precompute_mel_filterbank()
});

pub struct FeatureExtractor {
    fft: Arc<dyn Fft<f32>>,
    hann_window: Vec<f32>,
}

impl FeatureExtractor {
    pub fn new() -> Self {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        
        // Precompute Hann Window
        let mut hann_window = Vec::with_capacity(FFT_SIZE);
        for i in 0..FFT_SIZE {
            let val = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE as f32)).cos());
            hann_window.push(val);
        }

        FeatureExtractor { fft, hann_window }
    }

    // Converts raw PCM audio samples into a Whisper log-mel spectrogram [80, 3000]
    pub fn extract_features(&self, pcm_samples: &[f32]) -> Vec<f32> {
        let mut frames = Vec::new();
        
        // Pad raw audio samples at the beginning and end (reflect padding)
        let pad_len = FFT_SIZE / 2;
        let mut padded_samples = vec![0.0; pad_len];
        padded_samples.extend_from_slice(pcm_samples);
        padded_samples.extend(vec![0.0; pad_len]);

        let step = HOP_SIZE;
        let mut i = 0;
        
        while i + FFT_SIZE <= padded_samples.len() {
            let chunk = &padded_samples[i..i + FFT_SIZE];
            
            // Apply Hann window
            let mut fft_input: Vec<Complex<f32>> = chunk.iter()
                .zip(&self.hann_window)
                .map(|(&sample, &window)| Complex::new(sample * window, 0.0))
                .collect();

            // Run forward FFT
            self.fft.process(&mut fft_input);
            
            // Compute power spectrum (magnitude squared) for the first 201 bins
            let mut power_spectrum = Vec::with_capacity(FFT_SIZE / 2 + 1);
            for bin in 0..=(FFT_SIZE / 2) {
                let mag_sq = fft_input[bin].norm_sqr();
                power_spectrum.push(mag_sq);
            }
            
            // Apply Mel filterbank
            let mut mel_bands = vec![0.0; MEL_BANDS];
            let filters = &*MEL_FILTERBANK;
            
            for band in 0..MEL_BANDS {
                let mut sum = 0.0;
                let filter = &filters[band];
                for bin in 0..=200 {
                    sum += power_spectrum[bin] * filter[bin];
                }
                
                // Keep values above a tiny positive epsilon to avoid log(0)
                mel_bands[band] = sum.max(1e-10);
            }
            
            frames.push(mel_bands);
            i += step;
        }

        // Pad spectrogram to exactly 3000 frames (representing 30 seconds) for NPU static shape input
        let target_frames = 3000;
        let mut flat_spectrogram = vec![0.0; MEL_BANDS * target_frames];
        
        let frames_to_copy = frames.len().min(target_frames);
        for frame_idx in 0..frames_to_copy {
            let bands = &frames[frame_idx];
            for band_idx in 0..MEL_BANDS {
                // Whisper log-mel extraction: log10(mel) -> normalize
                let mel_val = bands[band_idx];
                let log_val = mel_val.log10();
                // Max normalized value scaling
                let norm_val = log_val.max(log_val.max(-10.0) + 4.0) / 4.0;
                
                // Store in column-major or row-major depending on shape?
                // Standard Whisper expect shape: [batch, 80, 3000].
                // So row index is band_idx, col index is frame_idx.
                // Flatten index = band_idx * 3000 + frame_idx
                let flat_idx = band_idx * target_frames + frame_idx;
                flat_spectrogram[flat_idx] = norm_val;
            }
        }
        
        // Pad the remainder columns with -1.5 (silence constant in Mel-whisper)
        if frames_to_copy < target_frames {
            for band_idx in 0..MEL_BANDS {
                for frame_idx in frames_to_copy..target_frames {
                    let flat_idx = band_idx * target_frames + frame_idx;
                    flat_spectrogram[flat_idx] = -1.5;
                }
            }
        }

        flat_spectrogram
    }
}

// Precomputes mel filter weights matching Librosa's defaults
fn precompute_mel_filterbank() -> Vec<Vec<f32>> {
    let mut filterbank = vec![vec![0.0; 201]; MEL_BANDS];
    
    let min_mel = 0.0;
    let max_mel = frequency_to_mel(SAMPLE_RATE / 2.0);
    
    // Linearly spaced points in Mel scale
    let mut mel_points = Vec::with_capacity(MEL_BANDS + 2);
    for i in 0..=(MEL_BANDS + 1) {
        let frac = i as f32 / (MEL_BANDS + 1) as f32;
        let mel = min_mel + frac * (max_mel - min_mel);
        mel_points.push(mel_to_frequency(mel));
    }
    
    // Map frequency bins to FFT bins
    let mut bin_freqs = Vec::with_capacity(201);
    for i in 0..=200 {
        bin_freqs.push(i as f32 * SAMPLE_RATE / FFT_SIZE as f32);
    }
    
    for band in 0..MEL_BANDS {
        let prev = mel_points[band];
        let curr = mel_points[band + 1];
        let next = mel_points[band + 2];
        
        for bin in 0..=200 {
            let freq = bin_freqs[bin];
            
            if freq >= prev && freq <= curr {
                filterbank[band][bin] = (freq - prev) / (curr - prev);
            } else if freq >= curr && freq <= next {
                filterbank[band][bin] = (next - freq) / (next - curr);
            } else {
                filterbank[band][bin] = 0.0;
            }
        }
    }
    
    filterbank
}

fn frequency_to_mel(freq: f32) -> f32 {
    2595.0 * (1.0 + freq / 700.0).log10()
}

fn mel_to_frequency(mel: f32) -> f32 {
    700.0 * (10.0f32.powf(mel / 2595.0) - 1.0)
}
