//! Dosyadan f32 iç içe (interleaved) örnek okuma; gerekirse stereoya indirme ve hız çevirme.
use super::limiter::PeakDetector;
use super::{check, AudioError, Result};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use symphonia::core::audio::{Channels, Position};
use symphonia::core::codecs::audio::well_known::*;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Bu kadar örnekten (15 dk, 48 kHz stereo) uzun parçalar belleğe alınmaz.
const MAX_IN_MEMORY: usize = 15 * 60 * 48_000 * 2;

struct Opened {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    frames: Option<u64>,
    high_res: bool,
}

fn open(path: &Path) -> Result<Opened> {
    let file = File::open(path).map_err(AudioError::decode)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| AudioError::Unsupported(e.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| AudioError::Unsupported("no audio track".into()))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| AudioError::Unsupported("unknown codec".into()))?;
    let lossy = [
        CODEC_ID_MP1,
        CODEC_ID_MP2,
        CODEC_ID_MP3,
        CODEC_ID_AAC,
        CODEC_ID_VORBIS,
    ]
    .contains(&params.codec);
    let high_res = !lossy && params.bits_per_sample.is_none_or(|b| b > 16);
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| AudioError::Unsupported(e.to_string()))?;
    let (track_id, frames) = (track.id, track.num_frames);
    Ok(Opened { format, decoder, track_id, frames, high_res })
}

/// Dosyanın özgün özellikleri.
#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub rate: u32,
    pub channels: usize,
    pub frames: u64,
    pub high_res: bool,
}

type Sink<'a> = dyn FnMut(&[f32], &Channels, u32) -> Result<()> + 'a;

/// Tüm dosyayı blok blok çözer. `progress` 0..1 arasıdır.
fn decode_raw(
    path: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
    sink: &mut Sink,
) -> Result<Info> {
    let mut o = open(path)?;
    let mut buf: Vec<f32> = Vec::new();
    let mut spec: Option<(u32, Channels)> = None;
    let mut done = 0u64;
    let mut last_error = None;
    loop {
        check(cancel)?;
        let packet = match o.format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            // Kesik dosya: okunabilen kısım kullanılır.
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => {
                if done == 0 {
                    return Err(AudioError::decode(e));
                }
                break;
            }
        };
        if packet.track_id != o.track_id {
            continue;
        }
        let audio = match o.decoder.decode(&packet) {
            Ok(a) => a,
            Err(e @ (SymError::DecodeError(_) | SymError::IoError(_))) => {
                last_error = Some(e.to_string());
                continue;
            }
            Err(e) => return Err(AudioError::decode(e)),
        };
        if audio.frames() == 0 {
            continue;
        }
        let (rate, channels) = (audio.spec().rate(), audio.spec().channels());
        match &spec {
            None => spec = Some((rate, channels.clone())),
            Some((r, c)) if *r != rate || c.count() != channels.count() => {
                return Err(AudioError::Unsupported("format changes mid-file".into()))
            }
            _ => {}
        }
        audio.copy_to_vec_interleaved(&mut buf);
        for s in &mut buf {
            if !s.is_finite() {
                *s = 0.0;
            }
        }
        done += audio.frames() as u64;
        sink(&buf, channels, rate)?;
        if let Some(total) = o.frames.filter(|t| *t > 0) {
            progress((done as f32 / total as f32).min(1.0));
        }
    }
    let (rate, channels) = spec.ok_or_else(|| {
        AudioError::Decode(last_error.unwrap_or_else(|| "no audio data".into()))
    })?;
    Ok(Info { rate, channels: channels.count(), frames: done, high_res: o.high_res })
}

/// Ölçüm için sade okuma (dönüşüm yok).
pub fn decode_file(
    path: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
    sink: &mut dyn FnMut(&[f32], usize, u32) -> Result<()>,
) -> Result<Info> {
    decode_raw(path, cancel, progress, &mut |s, c, r| sink(s, c.count(), r))
}

/// Çıktı formatının gerektirdiği dönüşümler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub channels: usize,
    pub rate: u32,
}

fn downmix(input: &[f32], channels: &Channels, out: &mut Vec<f32>) {
    let n = channels.count();
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let mut l = vec![0f32; n];
    let mut r = vec![0f32; n];
    let mut found = false;
    if let Channels::Positioned(set) = channels {
        for (pos, gl, gr) in [
            (Position::FRONT_LEFT, 1.0, 0.0),
            (Position::FRONT_RIGHT, 0.0, 1.0),
            (Position::FRONT_CENTER, H, H),
            (Position::REAR_LEFT, H, 0.0),
            (Position::REAR_RIGHT, 0.0, H),
            (Position::SIDE_LEFT, H, 0.0),
            (Position::SIDE_RIGHT, 0.0, H),
            (Position::REAR_CENTER, 0.5, 0.5),
        ] {
            // Kütüphane, kümede olmayan konum için de indeks döndürür; önce varlığı denetlenir.
            if !set.contains(pos) {
                continue;
            }
            if let Some(i) = channels.get_canonical_index_for_positioned_channel(pos) {
                l[i] = gl;
                r[i] = gr;
                found = true;
            }
        }
    }
    if !found {
        for i in 0..n {
            if i % 2 == 0 { l[i] = 1.0 } else { r[i] = 1.0 }
        }
    }
    out.clear();
    for f in input.chunks_exact(n) {
        out.push(f.iter().zip(&l).map(|(a, b)| a * b).sum());
        out.push(f.iter().zip(&r).map(|(a, b)| a * b).sum());
    }
}

struct Resample {
    fft: Fft<f32>,
    channels: usize,
    ratio: f64,
    pending: Vec<f32>,
    scratch: Vec<f32>,
    skip: usize,
    fed: u64,
    produced: u64,
}

impl Resample {
    fn new(channels: usize, from: u32, to: u32) -> Result<Self> {
        let fft = Fft::new(from as usize, to as usize, 4096, channels, FixedSync::Input)
            .map_err(|e| AudioError::Unsupported(e.to_string()))?;
        Ok(Self {
            skip: fft.output_delay(),
            scratch: vec![0.0; fft.output_frames_max() * channels],
            fft,
            channels,
            ratio: to as f64 / from as f64,
            pending: Vec::new(),
            fed: 0,
            produced: 0,
        })
    }

    fn process(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        self.fed += (input.len() / self.channels) as u64;
        self.pump(input, out)
    }

    fn pump(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        let ch = self.channels;
        self.pending.extend_from_slice(input);
        let mut used = 0;
        loop {
            let need = self.fft.input_frames_next();
            let rest = &self.pending[used..];
            if rest.len() < need * ch {
                break;
            }
            let cap = self.scratch.len() / ch;
            let a = InterleavedSlice::new(&rest[..need * ch], ch, need).map_err(AudioError::decode)?;
            let mut b = InterleavedSlice::new_mut(&mut self.scratch, ch, cap)
                .map_err(AudioError::decode)?;
            let (_, got) = self.fft.process_into_buffer(&a, &mut b, None).map_err(AudioError::decode)?;
            used += need * ch;
            let drop = self.skip.min(got);
            self.skip -= drop;
            out.extend_from_slice(&self.scratch[drop * ch..got * ch]);
            self.produced += (got - drop) as u64;
        }
        self.pending.drain(..used);
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let want = (self.fed as f64 * self.ratio).round() as u64;
        while self.produced < want {
            let zeros = vec![0.0; self.fft.input_frames_next() * self.channels];
            self.pump(&zeros, out)?;
        }
        let extra = (self.produced - want) as usize * self.channels;
        out.truncate(out.len().saturating_sub(extra));
        Ok(())
    }
}

/// Defalarca okunabilen ses kaynağı: kısa parçalar bellekten, uzunlar diskten.
pub struct Source {
    path: PathBuf,
    native: Info,
    pub shape: Shape,
    memory: Option<(Vec<f32>, Vec<f32>)>,
}

impl Source {
    pub fn load(
        path: &Path,
        native: Info,
        shape: Shape,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Self> {
        let mut s = Self { path: path.to_path_buf(), native, shape, memory: None };
        let samples = s.frames() as usize * shape.channels;
        if samples <= MAX_IN_MEMORY {
            let mut data = Vec::with_capacity(samples);
            s.stream(cancel, progress, &mut |b| {
                data.extend_from_slice(b);
                Ok(())
            })?;
            s.memory = Some((data, Vec::new()));
        }
        Ok(s)
    }

    pub fn frames(&self) -> u64 {
        (self.native.frames as f64 * self.shape.rate as f64 / self.native.rate as f64).round() as u64
    }

    pub fn is_native(&self) -> bool {
        self.shape.rate == self.native.rate && self.shape.channels == self.native.channels
    }

    fn stream(
        &self,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
        sink: &mut dyn FnMut(&[f32]) -> Result<()>,
    ) -> Result<()> {
        let mix = self.shape.channels != self.native.channels;
        let mut rs = if self.shape.rate != self.native.rate {
            Some(Resample::new(self.shape.channels, self.native.rate, self.shape.rate)?)
        } else {
            None
        };
        let (mut mixed, mut out) = (Vec::new(), Vec::new());
        decode_raw(&self.path, cancel, progress, &mut |block, channels, _| {
            let block = if mix {
                downmix(block, channels, &mut mixed);
                &mixed[..]
            } else {
                block
            };
            match &mut rs {
                Some(r) => {
                    out.clear();
                    r.process(block, &mut out)?;
                    sink(&out)
                }
                None => sink(block),
            }
        })?;
        if let Some(r) = &mut rs {
            out.clear();
            r.finish(&mut out)?;
            sink(&out)?;
        }
        Ok(())
    }

    /// Bellekteki parçada tepeler bir kez hesaplanır; sonraki limiter turları hızlanır.
    pub fn prepare_peaks(&mut self) {
        let shape = self.shape;
        if let Some((data, peaks)) = &mut self.memory {
            if peaks.is_empty() {
                let mut d = PeakDetector::new(shape.channels, shape.rate);
                d.process(data, peaks);
                peaks.extend(d.tail());
            }
        }
    }

    /// Örnekleri (ve istenirse tepeleri) sırayla verir, son tepe kuyruğunu döndürür.
    pub fn for_each(
        &self,
        with_peaks: bool,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
        sink: &mut dyn FnMut(&[f32], &[f32]) -> Result<()>,
    ) -> Result<Vec<f32>> {
        const BLOCK: usize = 8192;
        let ch = self.shape.channels;
        let mut detector = PeakDetector::new(ch, self.shape.rate);
        let mut scratch = Vec::new();
        if let Some((data, peaks)) = &self.memory {
            let frames = data.len() / ch;
            let cached = !peaks.is_empty();
            for (i, block) in data.chunks(BLOCK * ch).enumerate() {
                check(cancel)?;
                let start = i * BLOCK;
                let n = block.len() / ch;
                if !with_peaks {
                    sink(block, &[])?;
                } else if cached {
                    sink(block, &peaks[start..start + n])?;
                } else {
                    scratch.clear();
                    detector.process(block, &mut scratch);
                    sink(block, &scratch)?;
                }
                progress((start + n) as f32 / frames as f32);
            }
            if with_peaks && cached {
                return Ok(peaks[frames..].to_vec());
            }
        } else {
            self.stream(cancel, progress, &mut |block| {
                scratch.clear();
                if with_peaks {
                    detector.process(block, &mut scratch);
                }
                sink(block, &scratch)
            })?;
        }
        Ok(if with_peaks { detector.tail() } else { Vec::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_5_1_uses_only_present_channels() {
        let ch = Channels::Positioned(Position::from_wave_channel_count(6).unwrap());
        let mut out = Vec::new();
        // L, R, C, LFE, arka/yan sol, arka/yan sağ
        downmix(&[1.0, 0.0, 0.0, 9.0, 0.0, 0.0], &ch, &mut out);
        assert_eq!(out, [1.0, 0.0]);
        downmix(&[0.0, 0.0, 1.0, 9.0, 0.0, 1.0], &ch, &mut out);
        assert!((out[0] - 0.7071).abs() < 1e-3 && (out[1] - 1.4142).abs() < 1e-3, "{out:?}");
    }

    #[test]
    fn resample_keeps_length_and_alignment() {
        let x: Vec<f32> = (0..96_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let mut r = Resample::new(1, 96_000, 48_000).unwrap();
        let mut y = Vec::new();
        for b in x.chunks(1111) {
            r.process(b, &mut y).unwrap();
        }
        r.finish(&mut y).unwrap();
        assert_eq!(y.len(), 48_000);
        for i in 1000..47_000 {
            assert!((y[i] - x[i * 2]).abs() < 2e-3, "{i}: {} {}", y[i], x[i * 2]);
        }
    }
}
