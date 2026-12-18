//! Rustify audio engine public interface.

pub mod decoder;
pub mod engine;
pub mod output;
pub mod pcm_buffer;
pub mod worker;

pub use engine::DefaultAudioEngine;

use std::path::Path;
use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub struct TrackInfo {
    pub duration: Option<Duration>,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Error)]
pub enum AudioEngineError {
    #[error("audio engine is not initialized")]
    NotInitialized,

    #[error("no track is loaded")]
    NoTrackLoaded,

    #[error("failed to open audio file: {0}")]
    FileOpen(String),

    #[error("audio decoder error: {0}")]
    Decoder(String),

    #[error("audio output error: {0}")]
    Output(String),
}

/// Public interface between the application and audio engine.
pub trait AudioEngine: Send {
    fn load(&mut self, path: &Path) -> Result<TrackInfo, AudioEngineError>;

    fn play(&mut self) -> Result<(), AudioEngineError>;

    fn pause(&mut self) -> Result<(), AudioEngineError>;

    fn stop(&mut self) -> Result<(), AudioEngineError>;

    fn state(&self) -> PlaybackState;

    fn position(&self) -> Duration;

    fn seek(&mut self, position: Duration) -> Result<(), AudioEngineError>;

    fn set_volume(&mut self, volume: f32) -> Result<(), AudioEngineError>;
}
