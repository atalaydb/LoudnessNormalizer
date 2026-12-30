//! EBU R128 ölçümü: entegre LUFS ve true peak.
use super::{lin_to_db, AudioError, Result};
use ebur128::{Channel, EbuR128, Mode};

#[derive(Clone, Copy, Debug)]
pub struct Loudness {
    pub lufs: f64,
    /// dBTP
    pub true_peak: f64,
}

pub struct Meter {
    inner: EbuR128,
    channels: u32,
}

impl Meter {
    pub fn new(channels: usize, rate: u32) -> Result<Self> {
        let mut inner = EbuR128::new(channels as u32, rate, Mode::I | Mode::TRUE_PEAK)
            .map_err(|e| AudioError::Unsupported(e.to_string()))?;
        if channels == 1 {
            // Mono dosya iki hoparlörden birden çalınır; stereo parçalarla aynı
            // duyulması için çift mono olarak ölçülmeli (aksi hâlde 3 dB yüksek kalır).
            inner
                .set_channel(0, Channel::DualMono)
                .map_err(|e| AudioError::Unsupported(e.to_string()))?;
        }
        Ok(Self { inner, channels: channels as u32 })
    }

    pub fn add(&mut self, interleaved: &[f32]) -> Result<()> {
        self.inner.add_frames_f32(interleaved).map_err(AudioError::decode)
    }

    pub fn finish(&self) -> Result<Loudness> {
        let lufs = self.inner.loudness_global().map_err(AudioError::decode)?;
        if !lufs.is_finite() {
            return Err(AudioError::Silent);
        }
        let mut peak = 0f64;
        for c in 0..self.channels {
            peak = peak.max(self.inner.true_peak(c).map_err(AudioError::decode)?);
        }
        Ok(Loudness { lufs, true_peak: lin_to_db(peak) })
    }
}
