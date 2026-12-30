//! Ses motoru: arayüzden bağımsızdır, tek başına test edilebilir.
pub mod decode;
pub mod encode;
pub mod limiter;
pub mod loudness;
pub mod process;
pub mod tags;

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

/// Arayüzün çevirebilmesi için hatalar sabit kodlarla taşınır.
#[derive(Debug)]
pub enum AudioError {
    /// Biçim veya codec desteklenmiyor
    Unsupported(String),
    /// Dosya okunamadı ya da bozuk
    Decode(String),
    /// Ölçülebilir ses yok (sessiz veya çok kısa)
    Silent,
    /// Çıktı yazılamadı
    Write(String),
    /// WAV 4 GB sınırını aşıyor
    TooLarge,
    Cancelled,
}

impl AudioError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "unsupported",
            Self::Decode(_) => "decode",
            Self::Silent => "silent",
            Self::Write(_) => "write",
            Self::TooLarge => "tooLarge",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn write(e: impl fmt::Display) -> Self {
        Self::Write(e.to_string())
    }
    pub fn decode(e: impl fmt::Display) -> Self {
        Self::Decode(e.to_string())
    }
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(m) | Self::Decode(m) | Self::Write(m) => {
                write!(f, "{}: {m}", self.code())
            }
            _ => f.write_str(self.code()),
        }
    }
}
impl std::error::Error for AudioError {}

pub type Result<T> = std::result::Result<T, AudioError>;

pub fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(AudioError::Cancelled)
    } else {
        Ok(())
    }
}

pub fn db_to_lin(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}
pub fn lin_to_db(lin: f64) -> f64 {
    20.0 * lin.log10()
}
