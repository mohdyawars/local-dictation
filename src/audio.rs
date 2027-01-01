use anyhow::{Result, ensure};
use std::path::Path;

pub const MAX_SECONDS: usize = 120;
pub const TARGET_RATE: u32 = 16_000;

pub fn mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels == 0 {
        return Vec::new();
    }
    samples
        .chunks_exact(channels)
        .map(|frame| {
            frame
                .iter()
                .map(|v| if v.is_finite() { v.clamp(-1., 1.) } else { 0. })
                .sum::<f32>()
                / channels as f32
        })
        .collect()
}

// Windowed-sinc, low-pass interpolation for conversion from typical mic rates.
pub fn resample(input: &[f32], rate: u32) -> Vec<f32> {
    if input.is_empty() || rate == 0 {
        return Vec::new();
    }
    if rate == TARGET_RATE {
        return input.to_vec();
    }
    let step = rate as f64 / TARGET_RATE as f64;
    let cutoff = (1.0 / step).min(1.0) * 0.94;
    let radius = 24_i64;
    let output_len = (input.len() as f64 / step).floor() as usize;
    (0..output_len)
        .map(|i| {
            let pos = i as f64 * step;
            let center = pos.floor() as i64;
            let mut sum = 0.;
            let mut weights = 0.;
            for j in (center - radius + 1)..=(center + radius) {
                if j < 0 || j >= input.len() as i64 {
                    continue;
                }
                let x = j as f64 - pos;
                let t = std::f64::consts::PI * x * cutoff;
                let sinc = if t.abs() < 1e-9 { 1. } else { t.sin() / t };
                let win = 0.5 + 0.5 * (std::f64::consts::PI * x / radius as f64).cos();
                let w = sinc * win * cutoff;
                sum += input[j as usize] as f64 * w;
                weights += w;
            }
            if weights.abs() < 1e-9 {
                0.
            } else {
                (sum / weights).clamp(-1., 1.) as f32
            }
        })
        .collect()
}
pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    ensure!(
        (8_000..=192_000).contains(&spec.sample_rate) && (1..=8).contains(&spec.channels),
        "Unsupported WAV format"
    );
    ensure!(
        reader.duration() as usize <= spec.sample_rate as usize * MAX_SECONDS,
        "WAV exceeds 120 seconds"
    );
    let input: Vec<f32> = if spec.sample_format == hound::SampleFormat::Float {
        reader
            .samples::<f32>()
            .collect::<std::result::Result<_, _>>()?
    } else {
        ensure!(
            (1..=32).contains(&spec.bits_per_sample),
            "Unsupported bit depth"
        );
        let d = (1_u64 << (spec.bits_per_sample - 1)) as f32;
        reader
            .samples::<i32>()
            .map(|s| s.map(|s| s as f32 / d))
            .collect::<std::result::Result<_, _>>()?
    };
    Ok(resample(
        &mono(&input, spec.channels as usize),
        spec.sample_rate,
    ))
}
#[cfg(target_os = "macos")]
pub mod microphone {
    use super::*;
    use anyhow::{Context, bail};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    };

    pub struct Captured {
        pub samples: Vec<f32>,
        pub rate: u32,
        pub failed: bool,
    }

    pub struct Capture {
        stream: cpal::Stream,
        samples: Arc<Mutex<Vec<f32>>>,
        pub rate: u32,
        pub failed: Arc<AtomicBool>,
    }
    impl Capture {
        pub fn start() -> Result<Self> {
            let input = cpal::default_host()
                .default_input_device()
                .context("No input device")?;
            let config = input.default_input_config()?;
            let rate = config.sample_rate().0;
            let ch = config.channels() as usize;
            ensure!(
                (8_000..=192_000).contains(&rate) && (1..=32).contains(&ch),
                "Unsupported mic format"
            );
            let cap = rate as usize * MAX_SECONDS;
            let samples = Arc::new(Mutex::new(Vec::with_capacity(cap)));
            let failed = Arc::new(AtomicBool::new(false));
            let fail = failed.clone();
            let on_error = move |_| {
                fail.store(true, Ordering::Relaxed);
            };
            let buffer = samples.clone();
            let append = move |frame: &[f32]| {
                if let Ok(mut data) = buffer.try_lock() {
                    let remaining = cap.saturating_sub(data.len());
                    data.extend(mono(frame, ch).into_iter().take(remaining));
                }
            };
            let stream = match config.sample_format() {
                cpal::SampleFormat::F32 => input.build_input_stream(
                    &config.into(),
                    move |f: &[f32], _| append(f),
                    on_error,
                    None,
                )?,
                cpal::SampleFormat::I16 => input.build_input_stream(
                    &config.into(),
                    move |f: &[i16], _| {
                        append(&f.iter().map(|v| *v as f32 / 32768.).collect::<Vec<_>>())
                    },
                    on_error,
                    None,
                )?,
                cpal::SampleFormat::U16 => input.build_input_stream(
                    &config.into(),
                    move |f: &[u16], _| {
                        append(
                            &f.iter()
                                .map(|v| (*v as f32 - 32768.) / 32768.)
                                .collect::<Vec<_>>(),
                        )
                    },
                    on_error,
                    None,
                )?,
                _ => bail!("Unsupported microphone sample format"),
            };
            stream.play()?;
            Ok(Self {
                stream,
                samples,
                rate,
                failed,
            })
        }
        /// Closes the microphone. Audio captured before a device failure is kept.
        pub fn stop(self) -> Captured {
            drop(self.stream);
            Captured {
                samples: std::mem::take(
                    &mut *self.samples.lock().unwrap_or_else(PoisonError::into_inner),
                ),
                rate: self.rate,
                failed: self.failed.load(Ordering::Relaxed),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_audio() {
        assert_eq!(mono(&[1., -1., 0.5, 0.5], 2), vec![0., 0.5]);
        let a = resample(&vec![0.2; 48000], 48000);
        assert_eq!(a.len(), 16000);
        assert!((a[8000] - 0.2).abs() < 0.001);
        assert_eq!(resample(&[], 48000), Vec::<f32>::new());
    }
    #[test]
    fn suppresses_high_frequency() {
        let wave: Vec<_> = (0..4800)
            .map(|n| (2. * std::f32::consts::PI * 12000. * n as f32 / 48000.).sin())
            .collect();
        let out = resample(&wave, 48000);
        assert!(out[100..1500].iter().all(|s| s.abs() < 0.03));
    }
}
