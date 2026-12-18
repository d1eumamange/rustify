use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::output::AudioOutput;
use crate::pcm_buffer::create_pcm_buffer;
use crate::worker::{DecoderWorker, DecoderWorkerStatus};
use crate::{AudioEngine, AudioEngineError, PlaybackState, TrackInfo};

const PCM_BUFFER_CAPACITY: usize = 96_000;

pub struct DefaultAudioEngine {
    track_path: Option<PathBuf>,
    track_info: Option<TrackInfo>,
    output: Option<AudioOutput>,
    worker: Option<DecoderWorker>,
    state: PlaybackState,
    last_position: Duration,
    volume: f32,
}

impl Default for DefaultAudioEngine {
    fn default() -> Self {
        Self {
            track_path: None,
            track_info: None,
            output: None,
            worker: None,
            state: PlaybackState::Stopped,
            last_position: Duration::ZERO,
            volume: 1.0,
        }
    }
}

impl DefaultAudioEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn refresh(&mut self) {
        self.refresh_state();
    }

    fn ensure_track_loaded(&self) -> Result<(), AudioEngineError> {
        if self.track_path.is_none() {
            return Err(AudioEngineError::NoTrackLoaded);
        }

        Ok(())
    }

    fn start_playback(&mut self) -> Result<(), AudioEngineError> {
        self.ensure_track_loaded()?;

        let path = self
            .track_path
            .clone()
            .ok_or(AudioEngineError::NoTrackLoaded)?;

        let info = self
            .track_info
            .clone()
            .ok_or(AudioEngineError::NoTrackLoaded)?;

        let (producer, consumer) = create_pcm_buffer(PCM_BUFFER_CAPACITY)
            .map_err(|error| AudioEngineError::Output(error.to_string()))?;

        let (worker, _) = DecoderWorker::start_at(&path, producer, self.last_position)?;

        let output = match AudioOutput::open_default(consumer, &info) {
            Ok(output) => output,
            Err(error) => {
                drop(worker);
                return Err(error);
            }
        };
        output.set_volume(self.volume);

        if let Err(error) = output.play() {
            drop(output);
            drop(worker);
            return Err(error);
        }

        self.worker = Some(worker);
        self.output = Some(output);
        self.state = PlaybackState::Playing;
        Ok(())
    }

    fn refresh_state(&mut self) {
        if self.state != PlaybackState::Playing {
            return;
        }

        let decoder_finished = self
            .worker
            .as_ref()
            .map(|worker| {
                matches!(
                    worker.status(),
                    DecoderWorkerStatus::Finished
                        | DecoderWorkerStatus::Failed(_)
                        | DecoderWorkerStatus::Stopped
                )
            })
            .unwrap_or(true);
        let output_drained = self
            .output
            .as_ref()
            .map(AudioOutput::is_drained)
            .unwrap_or(true);

        if decoder_finished && output_drained {
            if let Some(output) = self.output.take() {
                self.last_position = output.position();
                let _ = output.pause();
                drop(output);
            }

            if let Some(mut worker) = self.worker.take() {
                worker.stop();
            }

            self.state = PlaybackState::Stopped;
        }
    }
}

impl AudioEngine for DefaultAudioEngine {
    fn load(&mut self, path: &Path) -> Result<TrackInfo, AudioEngineError> {
        // Validate first, so an invalid selection doesn't discard the loaded track.
        let decoder = crate::decoder::AudioDecoder::open(path)?;
        let track_info = decoder.info().clone();
        drop(decoder);

        self.stop()?;

        self.track_path = Some(path.to_path_buf());
        self.track_info = Some(track_info.clone());

        Ok(track_info)
    }

    fn play(&mut self) -> Result<(), AudioEngineError> {
        self.refresh_state();

        if self.state == PlaybackState::Playing {
            return Ok(());
        }

        // A paused stream can continue without creating new resources.
        if self.state == PlaybackState::Paused {
            if let Some(worker) = &self.worker {
                worker.resume();
            }

            if let Some(output) = &self.output {
                output.play()?;
            } else {
                return Err(AudioEngineError::NotInitialized);
            }

            self.state = PlaybackState::Playing;
            return Ok(());
        }

        // Stopped playback starts a fresh decoder and output stream.
        self.start_playback()
    }

    fn pause(&mut self) -> Result<(), AudioEngineError> {
        self.refresh_state();

        if self.state != PlaybackState::Playing {
            return Ok(());
        }

        if let Some(output) = &self.output {
            self.last_position = output.position();
            output.pause()?;
        }

        if let Some(worker) = &self.worker {
            worker.pause();
        }

        self.state = PlaybackState::Paused;

        Ok(())
    }

    fn stop(&mut self) -> Result<(), AudioEngineError> {
        if let Some(output) = self.output.take() {
            self.last_position = output.position();
            let _ = output.pause();
            drop(output);
        }

        if let Some(mut worker) = self.worker.take() {
            worker.stop();
        }

        self.state = PlaybackState::Stopped;
        self.last_position = Duration::ZERO;

        Ok(())
    }

    fn state(&self) -> PlaybackState {
        self.state
    }

    fn position(&self) -> Duration {
        self.output
            .as_ref()
            .map(AudioOutput::position)
            .unwrap_or(self.last_position)
    }

    fn seek(&mut self, position: Duration) -> Result<(), AudioEngineError> {
        self.ensure_track_loaded()?;
        let was_playing = self.state == PlaybackState::Playing;
        let was_paused = self.state == PlaybackState::Paused;
        let target = self
            .track_info
            .as_ref()
            .and_then(|i| i.duration)
            .map(|d| position.min(d))
            .unwrap_or(position);
        if !was_playing && !was_paused {
            self.last_position = target;
            return Ok(());
        }
        if self.output.is_some() || self.worker.is_some() {
            if let Some(output) = self.output.take() {
                let _ = output.pause();
                drop(output);
            }
            if let Some(mut worker) = self.worker.take() {
                worker.stop();
            }
        }
        let path = self
            .track_path
            .clone()
            .ok_or(AudioEngineError::NoTrackLoaded)?;
        let info = self
            .track_info
            .clone()
            .ok_or(AudioEngineError::NoTrackLoaded)?;
        let (producer, consumer) = create_pcm_buffer(PCM_BUFFER_CAPACITY)
            .map_err(|error| AudioEngineError::Output(error.to_string()))?;
        let (worker, _) = DecoderWorker::start_at(&path, producer, target)?;
        let output = AudioOutput::open_at(consumer, &info, target)?;
        output.set_volume(self.volume);
        output.play()?;
        self.worker = Some(worker);
        self.output = Some(output);
        self.last_position = target;
        self.state = PlaybackState::Playing;
        if !was_playing {
            self.output.as_ref().unwrap().pause()?;
            self.worker.as_ref().unwrap().pause();
            self.state = if was_paused {
                PlaybackState::Paused
            } else {
                PlaybackState::Stopped
            };
        }
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), AudioEngineError> {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(output) = &self.output {
            output.set_volume(self.volume);
        }
        Ok(())
    }
}

impl Drop for DefaultAudioEngine {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_engine_starts_stopped() {
        let engine = DefaultAudioEngine::new();

        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position(), Duration::ZERO);
    }

    #[test]
    fn new_engine_has_no_loaded_track() {
        let mut engine = DefaultAudioEngine::new();

        let result = engine.play();

        assert!(matches!(result, Err(AudioEngineError::NoTrackLoaded)));
    }

    #[test]
    fn stopping_empty_engine_is_safe() {
        let mut engine = DefaultAudioEngine::new();

        assert!(engine.stop().is_ok());
        assert_eq!(engine.state(), PlaybackState::Stopped);
    }

    #[test]
    fn pausing_stopped_engine_is_safe() {
        let mut engine = DefaultAudioEngine::new();

        assert!(engine.pause().is_ok());
        assert_eq!(engine.state(), PlaybackState::Stopped);
    }
}
