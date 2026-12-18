use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::time::Duration as AudioDuration;

use crate::decoder::AudioDecoder;
use crate::pcm_buffer::PcmProducer;
use crate::{AudioEngineError, TrackInfo};

/// Result of the background decoding process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecoderWorkerStatus {
    Running,
    Paused,
    Finished,
    Stopped,
    Failed(String),
}

/// Background audio decoding worker.
pub struct DecoderWorker {
    stop_flag: Arc<AtomicBool>,
    pause_flag: Arc<AtomicBool>,
    status: Arc<Mutex<DecoderWorkerStatus>>,
    thread: Option<JoinHandle<()>>,
}

impl DecoderWorker {
    /// Opens the audio file and starts decoding on a background thread.
    pub fn start(
        path: &Path,
        producer: PcmProducer,
    ) -> Result<(Self, TrackInfo), AudioEngineError> {
        Self::start_at(path, producer, AudioDuration::ZERO)
    }

    pub fn start_at(
        path: &Path,
        mut producer: PcmProducer,
        position: AudioDuration,
    ) -> Result<(Self, TrackInfo), AudioEngineError> {
        let mut decoder = AudioDecoder::open(path)?;
        if position > AudioDuration::ZERO {
            decoder.seek(position)?;
        }
        let track_info = decoder.info().clone();

        let stop_flag = Arc::new(AtomicBool::new(false));
        let pause_flag = Arc::new(AtomicBool::new(false));

        let worker_stop_flag = Arc::clone(&stop_flag);
        let worker_pause_flag = Arc::clone(&pause_flag);

        let status = Arc::new(Mutex::new(DecoderWorkerStatus::Running));
        let worker_status = Arc::clone(&status);

        let thread = thread::Builder::new()
            .name("rustify-decoder".into())
            .spawn(move || {
                let final_status = loop {
                    if worker_stop_flag.load(Ordering::Acquire) {
                        break DecoderWorkerStatus::Stopped;
                    }

                    if worker_pause_flag.load(Ordering::Acquire) {
                        {
                            let mut current_status = worker_status
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());

                            *current_status = DecoderWorkerStatus::Paused;
                        }

                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }

                    {
                        let mut current_status = worker_status
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());

                        if *current_status == DecoderWorkerStatus::Paused {
                            *current_status = DecoderWorkerStatus::Running;
                        }
                    }

                    match decoder.decode_into(&mut producer) {
                        Ok(Some(0)) => {
                            // The PCM buffer is full.
                            thread::sleep(Duration::from_millis(2));
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => {
                            break DecoderWorkerStatus::Finished;
                        }
                        Err(error) => {
                            break DecoderWorkerStatus::Failed(error.to_string());
                        }
                    }
                };

                let mut current_status = worker_status
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());

                *current_status = final_status;
            })
            .map_err(|error| {
                AudioEngineError::Output(format!("Failed to start decoder thread: {error}"))
            })?;

        Ok((
            Self {
                stop_flag,
                pause_flag,
                status,
                thread: Some(thread),
            },
            track_info,
        ))
    }

    /// Requests the worker to pause decoding.
    pub fn pause(&self) {
        self.pause_flag.store(true, Ordering::Release);
    }

    /// Resumes decoding after a pause.
    pub fn resume(&self) {
        self.pause_flag.store(false, Ordering::Release);
    }

    /// Requests the worker to stop and waits for it to finish.
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);

        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                let mut status = self
                    .status
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());

                *status = DecoderWorkerStatus::Failed("Decoder worker thread panicked".into());
            }
        }
    }

    /// Returns the current decoding status.
    pub fn status(&self) -> DecoderWorkerStatus {
        self.status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Returns true if the decoding thread has finished.
    pub fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .map(|thread| thread.is_finished())
            .unwrap_or(true)
    }
}

impl Drop for DecoderWorker {
    fn drop(&mut self) {
        self.stop();
    }
}
