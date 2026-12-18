use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rtrb::{Consumer, Producer, RingBuffer};

/// Creates a single-producer, single-consumer PCM buffer.
pub fn create_pcm_buffer(capacity: usize) -> Result<(PcmProducer, PcmConsumer), &'static str> {
    if capacity == 0 {
        return Err("PCM buffer capacity must be greater than zero");
    }

    let (producer, consumer) = RingBuffer::<f32>::new(capacity);
    let buffered_samples = Arc::new(AtomicUsize::new(0));

    Ok((
        PcmProducer {
            inner: producer,
            buffered_samples: Arc::clone(&buffered_samples),
        },
        PcmConsumer {
            inner: consumer,
            buffered_samples,
        },
    ))
}

/// Writes decoded samples into the buffer.
/// Intended for the decoder thread, not the audio callback.
pub struct PcmProducer {
    inner: Producer<f32>,
    buffered_samples: Arc<AtomicUsize>,
}

impl PcmProducer {
    /// Writes as many samples as the buffer can currently accept.
    /// Returns the number of samples written.
    pub fn push_samples(&mut self, samples: &[f32]) -> usize {
        let mut written = 0;

        for &sample in samples {
            self.buffered_samples.fetch_add(1, Ordering::AcqRel);
            if self.inner.push(sample).is_err() {
                self.buffered_samples.fetch_sub(1, Ordering::AcqRel);
                break;
            }

            written += 1;
        }

        written
    }
}

/// Reads samples from the PCM buffer.
/// Intended for the audio output callback.
pub struct PcmConsumer {
    inner: Consumer<f32>,
    buffered_samples: Arc<AtomicUsize>,
}

impl PcmConsumer {
    /// Discards queued PCM after the output stream has been paused.
    pub fn clear(&mut self) {
        while self.pop().is_some() {}
    }

    /// Returns the next sample, or None if the buffer is empty.
    pub fn pop(&mut self) -> Option<f32> {
        self.inner.pop().ok().map(|sample| {
            self.buffered_samples.fetch_sub(1, Ordering::AcqRel);
            sample
        })
    }

    /// Returns the next sample, or silence if the buffer is empty.
    pub fn pop_or_silence(&mut self) -> f32 {
        self.pop().unwrap_or(0.0)
    }

    pub(crate) fn shared_sample_count(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.buffered_samples)
    }

    #[cfg(test)]
    fn buffered_samples(&self) -> usize {
        self.buffered_samples.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_reads_samples() {
        let (mut producer, mut consumer) = create_pcm_buffer(4).unwrap();

        let written = producer.push_samples(&[0.1, 0.2, 0.3]);

        assert_eq!(written, 3);
        assert_eq!(consumer.pop(), Some(0.1));
        assert_eq!(consumer.pop(), Some(0.2));
        assert_eq!(consumer.pop(), Some(0.3));
    }

    #[test]
    fn buffer_does_not_accept_more_than_capacity() {
        let (mut producer, _consumer) = create_pcm_buffer(2).unwrap();

        let written = producer.push_samples(&[1.0, 2.0, 3.0]);

        assert_eq!(written, 2);
    }

    #[test]
    fn empty_buffer_returns_none() {
        let (_producer, mut consumer) = create_pcm_buffer(4).unwrap();

        assert_eq!(consumer.pop(), None);
    }

    #[test]
    fn empty_buffer_returns_silence() {
        let (_producer, mut consumer) = create_pcm_buffer(4).unwrap();

        assert_eq!(consumer.pop_or_silence(), 0.0);
    }

    #[test]
    fn buffered_sample_count_reaches_zero_after_consumption() {
        let (mut producer, mut consumer) = create_pcm_buffer(4).unwrap();

        assert_eq!(producer.push_samples(&[0.1, 0.2]), 2);
        assert_eq!(consumer.buffered_samples(), 2);
        assert_eq!(consumer.pop(), Some(0.1));
        assert_eq!(consumer.buffered_samples(), 1);
        assert_eq!(consumer.pop(), Some(0.2));
        assert_eq!(consumer.buffered_samples(), 0);
    }

    #[test]
    fn zero_capacity_is_rejected() {
        assert!(create_pcm_buffer(0).is_err());
    }
}
