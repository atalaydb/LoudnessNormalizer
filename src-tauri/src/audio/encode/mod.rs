//! Çıktı formatları.
mod flac;
mod mp3;
mod ogg;
mod wav;

use super::decode::{Info, Shape};
use super::{AudioError, Result};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Mp3,
    Flac,
    Ogg,
    Wav,
}

impl Format {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "mp3" => Self::Mp3,
            "flac" => Self::Flac,
            "ogg" => Self::Ogg,
            "wav" => Self::Wav,
            _ => return None,
        })
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
            Self::Wav => "wav",
        }
    }
    pub fn is_lossy(self) -> bool {
        matches!(self, Self::Mp3 | Self::Ogg)
    }

    /// Formatın taşıyabileceği hız ve kanal sayısı.
    pub fn shape(self, info: &Info) -> Shape {
        let (max_ch, rate) = match self {
            Self::Mp3 => (
                2,
                match info.rate {
                    // 320 kbps yalnızca bu hızlarda mümkündür.
                    32_000 | 44_100 | 48_000 => info.rate,
                    r if r % 11_025 == 0 => 44_100,
                    _ => 48_000,
                },
            ),
            Self::Ogg => (8, info.rate.min(192_000)),
            _ => (8, info.rate),
        };
        let channels = if info.channels > max_ch { 2 } else { info.channels };
        Shape { channels, rate }
    }
}

pub trait Encoder {
    /// İç içe f32 örnekler.
    fn write(&mut self, samples: &[f32]) -> Result<()>;
    fn finish(self: Box<Self>) -> Result<()>;
}

pub fn create(
    format: Format,
    path: &Path,
    shape: Shape,
    high_res: bool,
    frames: u64,
) -> Result<Box<dyn Encoder>> {
    let bits = if high_res { 24 } else { 16 };
    if format == Format::Wav
        && frames * shape.channels as u64 * (bits as u64 / 8) > u32::MAX as u64 - 4096
    {
        return Err(AudioError::TooLarge);
    }
    let file = BufWriter::with_capacity(1 << 18, File::create(path).map_err(AudioError::write)?);
    Ok(match format {
        Format::Mp3 => Box::new(mp3::Mp3::new(file, shape)?),
        Format::Flac => Box::new(flac::Flac::new(file, shape, bits)?),
        Format::Ogg => Box::new(ogg::Ogg::new(file, shape)?),
        Format::Wav => Box::new(wav::Wav::new(file, shape, bits)?),
    })
}

/// f32 -> tamsayı çevrimi. 16 bitte TPDF dither eklenir, 24 bitte gerekmez.
pub(crate) struct Quantizer {
    scale: f32,
    dither: bool,
    seed: u32,
}

impl Quantizer {
    pub fn new(bits: u32) -> Self {
        Self { scale: (1u32 << (bits - 1)) as f32, dither: bits <= 16, seed: 0x9E37_79B9 }
    }
    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }
    pub fn convert(&mut self, s: f32) -> i32 {
        let mut v = s * self.scale;
        // Tam sessizlik sessiz kalsın.
        if self.dither && s != 0.0 {
            v += self.rand() - self.rand();
        }
        v.round().clamp(-self.scale, self.scale - 1.0) as i32
    }
}
