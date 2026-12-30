//! libFLAC doğrudan kullanılır: seek destekli geri çağrılar sayesinde süre ve MD5
//! bilgisi dosya başlığına doğru biçimde yazılır.
use super::{Encoder, Quantizer};
use crate::audio::{decode::Shape, AudioError, Result};
use libflac_sys::*;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::os::raw::c_void;

pub struct Flac {
    enc: *mut FLAC__StreamEncoder,
    // Kutu, C tarafına verilen adresin sabit kalmasını sağlar.
    file: Box<BufWriter<File>>,
    channels: usize,
    q: Quantizer,
    buf: Vec<i32>,
}

unsafe extern "C" fn on_write(
    _: *const FLAC__StreamEncoder,
    data: *const FLAC__byte,
    len: usize,
    _: u32,
    _: u32,
    client: *mut c_void,
) -> FLAC__StreamEncoderWriteStatus {
    let file = &mut *(client as *mut BufWriter<File>);
    match file.write_all(std::slice::from_raw_parts(data, len)) {
        Ok(()) => FLAC__STREAM_ENCODER_WRITE_STATUS_OK,
        Err(_) => FLAC__STREAM_ENCODER_WRITE_STATUS_FATAL_ERROR,
    }
}

unsafe extern "C" fn on_seek(
    _: *const FLAC__StreamEncoder,
    offset: FLAC__uint64,
    client: *mut c_void,
) -> FLAC__StreamEncoderSeekStatus {
    let file = &mut *(client as *mut BufWriter<File>);
    match file.seek(SeekFrom::Start(offset)) {
        Ok(_) => FLAC__STREAM_ENCODER_SEEK_STATUS_OK,
        Err(_) => FLAC__STREAM_ENCODER_SEEK_STATUS_ERROR,
    }
}

unsafe extern "C" fn on_tell(
    _: *const FLAC__StreamEncoder,
    offset: *mut FLAC__uint64,
    client: *mut c_void,
) -> FLAC__StreamEncoderTellStatus {
    let file = &mut *(client as *mut BufWriter<File>);
    match file.stream_position() {
        Ok(p) => {
            *offset = p;
            FLAC__STREAM_ENCODER_TELL_STATUS_OK
        }
        Err(_) => FLAC__STREAM_ENCODER_TELL_STATUS_ERROR,
    }
}

impl Flac {
    pub fn new(file: BufWriter<File>, shape: Shape, bits: u32) -> Result<Self> {
        let enc = unsafe { FLAC__stream_encoder_new() };
        if enc.is_null() {
            return Err(AudioError::Write("libFLAC".into()));
        }
        // Bundan sonraki her çıkışta Drop, kodlayıcıyı serbest bırakır.
        let mut s = Self {
            enc,
            file: Box::new(file),
            channels: shape.channels,
            q: Quantizer::new(bits),
            buf: Vec::new(),
        };
        unsafe {
            FLAC__stream_encoder_set_channels(enc, shape.channels as u32);
            FLAC__stream_encoder_set_bits_per_sample(enc, bits);
            FLAC__stream_encoder_set_sample_rate(enc, shape.rate);
            FLAC__stream_encoder_set_compression_level(enc, 5);
            FLAC__stream_encoder_set_streamable_subset(enc, 0);
            let client = &mut *s.file as *mut BufWriter<File> as *mut c_void;
            let status = FLAC__stream_encoder_init_stream(
                enc,
                Some(on_write),
                Some(on_seek),
                Some(on_tell),
                None,
                client,
            );
            if status != FLAC__STREAM_ENCODER_INIT_STATUS_OK {
                return Err(AudioError::Write(format!("libFLAC init {status}")));
            }
        }
        Ok(s)
    }
}

impl Encoder for Flac {
    fn write(&mut self, samples: &[f32]) -> Result<()> {
        self.buf.clear();
        for &s in samples {
            self.buf.push(self.q.convert(s));
        }
        let frames = (samples.len() / self.channels) as u32;
        let ok = unsafe {
            FLAC__stream_encoder_process_interleaved(self.enc, self.buf.as_ptr(), frames)
        };
        if ok == 0 {
            return Err(AudioError::Write("libFLAC".into()));
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<()> {
        if unsafe { FLAC__stream_encoder_finish(self.enc) } == 0 {
            return Err(AudioError::Write("libFLAC finish".into()));
        }
        self.file.flush().map_err(AudioError::write)
    }
}

impl Drop for Flac {
    fn drop(&mut self) {
        unsafe { FLAC__stream_encoder_delete(self.enc) }
    }
}
