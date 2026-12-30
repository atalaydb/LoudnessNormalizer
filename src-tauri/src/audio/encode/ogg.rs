use super::Encoder;
use crate::audio::{decode::Shape, AudioError, Result};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::num::{NonZeroU32, NonZeroU8};
use vorbis_rs::{VorbisBitrateManagementStrategy, VorbisEncoder, VorbisEncoderBuilder};

pub struct Ogg {
    enc: VorbisEncoder<BufWriter<File>>,
    planes: Vec<Vec<f32>>,
    order: &'static [usize],
}

/// Vorbis'in kanal sırası WAV sırasından farklıdır.
fn order(channels: usize) -> &'static [usize] {
    match channels {
        1 => &[0],
        2 => &[0, 1],
        3 => &[0, 2, 1],
        4 => &[0, 1, 2, 3],
        5 => &[0, 2, 1, 3, 4],
        6 => &[0, 2, 1, 4, 5, 3],
        7 => &[0, 2, 1, 5, 6, 4, 3],
        _ => &[0, 2, 1, 6, 7, 4, 5, 3],
    }
}

impl Ogg {
    pub fn new(file: BufWriter<File>, shape: Shape) -> Result<Self> {
        let bad = || AudioError::Unsupported("sample rate / channels".into());
        let enc = VorbisEncoderBuilder::new(
            NonZeroU32::new(shape.rate).ok_or_else(bad)?,
            NonZeroU8::new(shape.channels as u8).ok_or_else(bad)?,
            file,
        )
        .map_err(AudioError::write)?
        .bitrate_management_strategy(VorbisBitrateManagementStrategy::QualityVbr {
            target_quality: 0.8,
        })
        .build()
        .map_err(AudioError::write)?;
        Ok(Self { enc, planes: vec![Vec::new(); shape.channels], order: order(shape.channels) })
    }
}

impl Encoder for Ogg {
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        let ch = self.planes.len();
        // libvorbis büyük bloklarda yığın belleğini zorlar; küçük parçalar verilir.
        for part in samples.chunks(2048 * ch) {
            for (plane, &src) in self.planes.iter_mut().zip(self.order) {
                plane.clear();
                plane.extend(part.iter().skip(src).step_by(ch));
            }
            self.enc.encode_audio_block(&self.planes).map_err(AudioError::write)?;
        }
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<()> {
        self.enc.finish().map_err(AudioError::write)?.flush().map_err(AudioError::write)
    }
}
