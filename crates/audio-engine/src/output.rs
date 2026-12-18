use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::pcm_buffer::PcmConsumer;
use crate::{AudioEngineError, TrackInfo};

#[derive(Debug, Clone)]
pub struct OutputConfigInfo {
    pub channels: u16,
    pub min_sample_rate: u32,
    pub max_sample_rate: u32,
    pub sample_format: String,
}

#[derive(Debug, Clone)]
pub struct OutputDeviceInfo {
    pub name: String,
    pub supported_configs: Vec<OutputConfigInfo>,
}

/// Returns information about available output devices.
pub fn list_output_devices() -> Result<Vec<OutputDeviceInfo>, AudioEngineError> {
    let host = cpal::default_host();

    let devices = host.output_devices().map_err(|error| {
        AudioEngineError::Output(format!("Failed to enumerate output devices: {error}"))
    })?;

    let mut result = Vec::new();

    for device in devices {
        let name = device.to_string();

        let configs = device.supported_output_configs().map_err(|error| {
            AudioEngineError::Output(format!(
                "Failed to read configurations for '{name}': {error}"
            ))
        })?;

        let mut supported_configs = Vec::new();

        for config in configs {
            supported_configs.push(OutputConfigInfo {
                channels: config.channels(),
                min_sample_rate: config.min_sample_rate(),
                max_sample_rate: config.max_sample_rate(),
                sample_format: format!("{:?}", config.sample_format()),
            });
        }

        result.push(OutputDeviceInfo {
            name,
            supported_configs,
        });
    }

    Ok(result)
}

/// Selects an F32 output configuration matching the source audio.
pub fn select_output_config(
    device: &cpal::Device,
    channels: u16,
    sample_rate: u32,
) -> Result<cpal::SupportedStreamConfig, AudioEngineError> {
    let configs = device.supported_output_configs().map_err(|error| {
        AudioEngineError::Output(format!("Failed to read output configurations: {error}"))
    })?;

    for range in configs {
        if range.sample_format() != cpal::SampleFormat::F32 {
            continue;
        }

        if range.channels() != channels {
            continue;
        }

        if sample_rate < range.min_sample_rate() || sample_rate > range.max_sample_rate() {
            continue;
        }

        return Ok(range.with_sample_rate(sample_rate));
    }

    Err(AudioEngineError::Output(format!(
        "No F32 output configuration supports {channels} channels at {sample_rate} Hz"
    )))
}

/// Owns the CPAL output stream and playback counter.
pub struct AudioOutput {
    stream: cpal::Stream,
    channels: u16,
    sample_rate: u32,
    played_samples: Arc<AtomicU64>,
    buffered_samples: Arc<AtomicUsize>,
    volume: Arc<AtomicU32>,
    start_position: std::time::Duration,
}

impl AudioOutput {
    /// Opens the default output device using the track's audio format.
    pub fn open_default(
        consumer: PcmConsumer,
        track_info: &TrackInfo,
    ) -> Result<Self, AudioEngineError> {
        Self::open_at(consumer, track_info, std::time::Duration::ZERO)
    }

    pub fn open_at(
        mut consumer: PcmConsumer,
        track_info: &TrackInfo,
        start_position: std::time::Duration,
    ) -> Result<Self, AudioEngineError> {
        let host = cpal::default_host();

        let device = host.default_output_device().ok_or_else(|| {
            AudioEngineError::Output("No default audio output device found".into())
        })?;

        let channels = track_info.channels;
        let sample_rate = track_info.sample_rate;

        let supported_config = select_output_config(&device, channels, sample_rate)?;

        let config = supported_config.config();

        let played_samples = Arc::new(AtomicU64::new(0));
        let callback_counter = Arc::clone(&played_samples);
        let buffered_samples = consumer.shared_sample_count();
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let callback_volume = Arc::clone(&volume);

        let stream = device
            .build_output_stream::<f32, _, _>(
                config,
                move |data: &mut [f32], _info: &cpal::OutputCallbackInfo| {
                    let mut consumed = 0u64;

                    for sample in data.iter_mut() {
                        match consumer.pop() {
                            Some(value) => {
                                *sample =
                                    value * f32::from_bits(callback_volume.load(Ordering::Relaxed));
                                consumed += 1;
                            }
                            None => {
                                *sample = 0.0;
                            }
                        }
                    }

                    if consumed > 0 {
                        callback_counter.fetch_add(consumed, Ordering::Relaxed);
                    }
                },
                |error| {
                    eprintln!("Rustify audio output error: {error}");
                },
                None,
            )
            .map_err(|error| {
                AudioEngineError::Output(format!("Failed to create audio stream: {error}"))
            })?;

        Ok(Self {
            stream,
            channels,
            sample_rate,
            played_samples,
            buffered_samples,
            volume,
            start_position,
        })
    }

    /// Starts audio output.
    pub fn play(&self) -> Result<(), AudioEngineError> {
        self.stream.play().map_err(|error| {
            AudioEngineError::Output(format!("Failed to start audio stream: {error}"))
        })
    }

    /// Pauses audio output.
    pub fn pause(&self) -> Result<(), AudioEngineError> {
        self.stream.pause().map_err(|error| {
            AudioEngineError::Output(format!("Failed to pause audio stream: {error}"))
        })
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Returns the number of real PCM samples consumed by the output.
    pub fn played_samples(&self) -> u64 {
        self.played_samples.load(Ordering::Relaxed)
    }

    pub fn is_drained(&self) -> bool {
        self.buffered_samples.load(Ordering::Acquire) == 0
    }

    /// Returns the playback position based on consumed PCM samples.
    pub fn position(&self) -> std::time::Duration {
        let samples = self.played_samples();

        let samples_per_second = self.sample_rate as u64 * self.channels as u64;

        if samples_per_second == 0 {
            return std::time::Duration::ZERO;
        }

        self.start_position
            + std::time::Duration::from_secs_f64(samples as f64 / samples_per_second as f64)
    }
}
