use super::{Encoder, Quantizer};
use crate::audio::{decode::Shape, AudioError, Result};
use std::fs::File;
use std::io::BufWriter;

pub struct Wav {
    writer: hound::WavWriter<BufWriter<File>>,
    q: Quantizer,
}

impl Wav {
    pub fn new(file: BufWriter<File>, shape: Shape, bits: u32) -> Result<Self> {
        let spec = hound::WavSpec {
            channels: shape.channels as u16,
            sample_rate: shape.rate,
            bits_per_sample: bits as u16,
            sample_format: hound::SampleFormat::Int,
        };
        let writer = hound::WavWriter::new(file, spec).map_err(AudioError::write)?;
        Ok(Self { writer, q: Quantizer::new(bits) })
    }
}

impl Encoder for Wav {
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        for &s in samples {
            self.writer.write_sample(self.q.convert(s)).map_err(AudioError::write)?;
        }
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<()> {
        self.writer.finalize().map_err(AudioError::write)
    }
}
