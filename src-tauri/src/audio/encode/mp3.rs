use super::Encoder;
use crate::audio::{decode::Shape, AudioError, Result};
use mp3lame_encoder::{
    max_required_buffer_size, Bitrate, Builder, FlushGap, InterleavedPcm, MonoPcm, Quality,
};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};

pub struct Mp3 {
    file: BufWriter<File>,
    enc: mp3lame_encoder::Encoder,
    channels: usize,
    buf: Vec<u8>,
}

impl Mp3 {
    pub fn new(file: BufWriter<File>, shape: Shape) -> Result<Self> {
        let enc = Builder::new()
            .ok_or_else(|| AudioError::Write("LAME".into()))?
            .with_num_channels(shape.channels as u8)
            .and_then(|b| b.with_sample_rate(shape.rate))
            .and_then(|b| b.with_brate(Bitrate::Kbps320))
            .and_then(|b| b.with_quality(Quality::NearBest))
            .and_then(|b| b.with_to_write_vbr_tag(true))
            .and_then(|b| b.build())
            .map_err(AudioError::write)?;
        Ok(Self { file, enc, channels: shape.channels, buf: Vec::new() })
    }
}

impl Encoder for Mp3 {
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        self.buf.clear();
        self.buf.reserve(max_required_buffer_size(samples.len() / self.channels));
        if self.channels == 1 {
            self.enc.encode_to_vec(MonoPcm(samples), &mut self.buf)
        } else {
            self.enc.encode_to_vec(InterleavedPcm(samples), &mut self.buf)
        }
        .map_err(AudioError::write)?;
        self.file.write_all(&self.buf).map_err(AudioError::write)
    }

    fn finish(mut self: Box<Self>) -> Result<()> {
        self.buf.clear();
        self.buf.reserve(max_required_buffer_size(4096));
        self.enc.flush_to_vec::<FlushGap>(&mut self.buf).map_err(AudioError::write)?;
        self.file.write_all(&self.buf).map_err(AudioError::write)?;
        // LAME ilk kareyi boş bırakır; süre ve boşluksuz çalma bilgisi sonda oraya yazılır.
        self.buf.clear();
        self.buf.reserve(self.enc.lame_tag_size().max(4096));
        if self.enc.lame_tag_encode_to_vec(&mut self.buf).is_some() {
            self.file.seek(SeekFrom::Start(0)).map_err(AudioError::write)?;
            self.file.write_all(&self.buf).map_err(AudioError::write)?;
        }
        self.file.flush().map_err(AudioError::write)
    }
}
