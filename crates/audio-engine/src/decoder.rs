use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder as SymphoniaDecoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::pcm_buffer::PcmProducer;
use crate::{AudioEngineError, TrackInfo};

pub struct AudioDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymphoniaDecoder>,
    track_id: u32,
    info: TrackInfo,
    pending_samples: Vec<f32>,
    pending_offset: usize,
}

impl AudioDecoder {
    pub fn open(path: &Path) -> Result<Self, AudioEngineError> {
        let file =
            File::open(path).map_err(|error| AudioEngineError::FileOpen(error.to_string()))?;

        let source = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();

        if let Some(extension) = path.extension().and_then(|ext| ext.to_str()) {
            hint.with_extension(extension);
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                source,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|error| AudioEngineError::Decoder(error.to_string()))?;

        let format = probed.format;

        let track = format
            .default_track()
            .ok_or_else(|| AudioEngineError::Decoder("no default audio track found".into()))?;

        let track_id = track.id;
        let codec_params = track.codec_params.clone();

        let sample_rate = codec_params.sample_rate.unwrap_or(0);

        let channels = codec_params
            .channels
            .map(|channels| channels.count() as u16)
            .unwrap_or(0);

        if sample_rate == 0 || channels == 0 {
            return Err(AudioEngineError::Decoder(
                "invalid audio stream parameters".into(),
            ));
        }

        let duration = codec_params
            .n_frames
            .map(|frames| Duration::from_secs_f64(frames as f64 / sample_rate as f64));

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|error| AudioEngineError::Decoder(error.to_string()))?;

        Ok(Self {
            format,
            decoder,
            track_id,
            info: TrackInfo {
                duration,
                sample_rate,
                channels,
            },
            pending_samples: Vec::new(),
            pending_offset: 0,
        })
    }

    pub fn info(&self) -> &TrackInfo {
        &self.info
    }

    /// Decodes the next packet into interleaved f32 PCM samples.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, AudioEngineError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(SymphoniaError::ResetRequired) => return Ok(None),
                Err(SymphoniaError::IoError(error))
                    if error.kind() == io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None);
                }
                Err(error) => {
                    return Err(AudioEngineError::Decoder(error.to_string()));
                }
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            let decoded = self
                .decoder
                .decode(&packet)
                .map_err(|error| AudioEngineError::Decoder(error.to_string()))?;

            let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());

            samples.copy_interleaved_ref(decoded);

            return Ok(Some(samples.samples().to_vec()));
        }
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), AudioEngineError> {
        let target = position.as_secs_f64().min(
            self.info
                .duration
                .map(|duration| duration.as_secs_f64())
                .unwrap_or(f64::MAX),
        );
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: symphonia::core::units::Time::from(target),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|error| AudioEngineError::Decoder(error.to_string()))?;
        self.decoder.reset();
        self.pending_samples.clear();
        self.pending_offset = 0;
        Ok(())
    }

    /// Transfers decoded samples into the PCM ring buffer.
    /// Keeps any samples that do not fit for the next call.
    pub fn decode_into(
        &mut self,
        producer: &mut PcmProducer,
    ) -> Result<Option<usize>, AudioEngineError> {
        if self.pending_offset >= self.pending_samples.len() {
            self.pending_samples.clear();
            self.pending_offset = 0;

            match self.next_chunk()? {
                Some(samples) => {
                    self.pending_samples = samples;
                }
                None => return Ok(None),
            }
        }

        let remaining = &self.pending_samples[self.pending_offset..];
        let written = producer.push_samples(remaining);

        self.pending_offset += written;

        Ok(Some(written))
    }
}
