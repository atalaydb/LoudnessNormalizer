//! İleri bakışlı true peak limiter.
//!
//! 1. `PeakDetector` sinyali 4 kat örnekleyip örnekler arasındaki gerçek tepeyi bulur.
//! 2. Gereken kazancın ileri bakış penceresindeki minimumu alınır.
//! 3. Bırakma (release) üstel, atak ise kutu filtre ile yumuşatılır.
//!
//! Bu sıra, kazancın her tepe noktasında gereken değere inmiş olmasını garanti eder.
use std::collections::VecDeque;

const TAPS: usize = 16;
/// Tepe değeri, ait olduğu örnekten bu kadar kare sonra bulunur.
pub const DETECTOR_DELAY: usize = TAPS / 2;

/// Limiter'ın ne kadar sert çalıştığı.
#[derive(Clone, Copy, Debug)]
pub struct Character {
    pub lookahead_s: f64,
    pub release_s: f64,
}

/// Yumuşaktan serte. Hızlı ayarlar daha yüksek gürlüğe izin verir ama sesi daha çok ezer;
/// bu yüzden yalnızca bir önceki hedefe yetmediğinde kullanılır.
pub const CHARACTERS: [Character; 3] = [
    Character { lookahead_s: 0.005, release_s: 0.100 },
    Character { lookahead_s: 0.003, release_s: 0.025 },
    Character { lookahead_s: 0.0015, release_s: 0.005 },
];

pub struct PeakDetector {
    channels: usize,
    phases: Vec<[f32; TAPS]>,
    /// Kanal başına çift yazmalı halka tampon: her an bitişik 16 örnek okunabilir.
    hist: Vec<[f32; TAPS * 2]>,
    pos: usize,
}

impl PeakDetector {
    pub fn new(channels: usize, rate: u32) -> Self {
        let factor = match rate {
            0..=95_999 => 4,
            96_000..=191_999 => 2,
            _ => 1,
        };
        let phases = (1..factor)
            .map(|p| {
                let frac = p as f64 / factor as f64;
                let mut c = [0f64; TAPS];
                for (k, v) in c.iter_mut().enumerate() {
                    let x = k as f64 - (TAPS / 2 - 1) as f64 - frac;
                    let px = std::f64::consts::PI * x;
                    let window = 0.5 + 0.5 * (px / (TAPS / 2) as f64).cos();
                    *v = px.sin() / px * window;
                }
                let sum: f64 = c.iter().sum();
                c.map(|v| (v / sum) as f32)
            })
            .collect();
        Self { channels, phases, hist: vec![[0.0; TAPS * 2]; channels], pos: 0 }
    }

    /// Her kare için kanallar arası en yüksek tepeyi `out` sonuna ekler.
    pub fn process(&mut self, interleaved: &[f32], out: &mut Vec<f32>) {
        out.reserve(interleaved.len() / self.channels);
        for frame in interleaved.chunks_exact(self.channels) {
            let mut peak = 0f32;
            let start = self.pos + 1;
            for (h, &x) in self.hist.iter_mut().zip(frame) {
                h[self.pos] = x;
                h[self.pos + TAPS] = x;
                let w: &[f32; TAPS] = h[start..start + TAPS].try_into().unwrap();
                peak = peak.max(w[TAPS / 2 - 1].abs());
                for c in &self.phases {
                    let mut acc = [0f32; 4];
                    for i in 0..TAPS / 4 {
                        for j in 0..4 {
                            acc[j] += w[i * 4 + j] * c[i * 4 + j];
                        }
                    }
                    peak = peak.max((acc[0] + acc[1] + acc[2] + acc[3]).abs());
                }
            }
            self.pos = (self.pos + 1) % TAPS;
            out.push(peak);
        }
    }

    /// Son karelerin tepelerini dışarı alır.
    pub fn tail(&mut self) -> Vec<f32> {
        let mut out = Vec::new();
        self.process(&vec![0.0; DETECTOR_DELAY * self.channels], &mut out);
        out
    }
}

pub struct Limiter {
    channels: usize,
    gain: f32,
    ceiling: f32,
    delay: Vec<f32>,
    delay_pos: usize,
    delay_frames: usize,
    window: usize,
    minima: VecDeque<(u64, f32)>,
    n: u64,
    env: f32,
    release: f32,
    boxcar: Vec<f32>,
    box_pos: usize,
    box_sum: f64,
    skip: usize,
}

impl Limiter {
    /// `gain` ve `ceiling` doğrusal değerlerdir.
    pub fn new(channels: usize, rate: u32, gain: f64, ceiling: f64, character: Character) -> Self {
        let n = ((rate as f64 * character.lookahead_s) as usize).max(8);
        let delay_frames = n + DETECTOR_DELAY;
        Self {
            channels,
            gain: gain as f32,
            ceiling: ceiling as f32,
            delay: vec![0.0; delay_frames * channels],
            delay_pos: 0,
            delay_frames,
            window: n + 4,
            minima: VecDeque::with_capacity(n + 8),
            n: 0,
            env: 1.0,
            release: (1.0 - (-1.0 / (rate as f64 * character.release_s)).exp()) as f32,
            boxcar: vec![1.0; n],
            box_pos: 0,
            box_sum: n as f64,
            skip: delay_frames,
        }
    }

    /// `peaks`: kazanç uygulanmamış sinyalin `PeakDetector` çıktısı.
    pub fn process(&mut self, interleaved: &[f32], peaks: &[f32], out: &mut Vec<f32>) {
        let ch = self.channels;
        out.reserve(interleaved.len());
        for (frame, &peak) in interleaved.chunks_exact(ch).zip(peaks) {
            let p = peak * self.gain;
            let need = if p > self.ceiling { self.ceiling / p } else { 1.0 };

            while self.minima.back().is_some_and(|&(_, v)| v >= need) {
                self.minima.pop_back();
            }
            self.minima.push_back((self.n, need));
            if self.minima[0].0 + self.window as u64 <= self.n {
                self.minima.pop_front();
            }
            self.n += 1;

            let target = self.minima[0].1;
            self.env = if target < self.env {
                target
            } else {
                self.env + (target - self.env) * self.release
            };

            self.box_sum += (self.env - self.boxcar[self.box_pos]) as f64;
            self.boxcar[self.box_pos] = self.env;
            self.box_pos = (self.box_pos + 1) % self.boxcar.len();
            let g = (self.box_sum / self.boxcar.len() as f64) as f32 * self.gain;

            let d = &mut self.delay[self.delay_pos * ch..][..ch];
            if self.skip > 0 {
                self.skip -= 1;
            } else {
                out.extend(d.iter().map(|s| s * g));
            }
            d.copy_from_slice(frame);
            self.delay_pos = (self.delay_pos + 1) % self.delay_frames;
        }
    }

    /// Gecikme hattında kalan kareleri boşaltır; toplam uzunluk girdiyle aynı olur.
    pub fn finish(&mut self, tail_peaks: &[f32], out: &mut Vec<f32>) {
        let mut peaks = tail_peaks.to_vec();
        peaks.resize(self.delay_frames, 0.0);
        let zeros = vec![0.0; self.delay_frames * self.channels];
        self.process(&zeros, &peaks, out);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{db_to_lin, loudness::Meter};
    use super::*;

    /// Tekrarlanabilir gürültü + ani vuruşlar: limiter için zor bir sinyal.
    fn nasty(frames: usize) -> Vec<f32> {
        let mut s = 0x1234_5678u32;
        (0..frames * 2)
            .map(|i| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let noise = s as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let hit = if (i / 2) % 9000 < 40 { 1.0 } else { 0.15 };
                noise * hit
            })
            .collect()
    }

    fn run(x: &[f32], gain_db: f64, block: usize) -> Vec<f32> {
        run_with(x, gain_db, block, CHARACTERS[0])
    }

    fn run_with(x: &[f32], gain_db: f64, block: usize, c: Character) -> Vec<f32> {
        let mut det = PeakDetector::new(2, 44100);
        let mut lim = Limiter::new(2, 44100, db_to_lin(gain_db), db_to_lin(-1.0), c);
        let mut out = Vec::new();
        for b in x.chunks(block * 2) {
            let mut p = Vec::new();
            det.process(b, &mut p);
            lim.process(b, &p, &mut out);
        }
        lim.finish(&det.tail(), &mut out);
        out
    }

    #[test]
    fn never_exceeds_ceiling_and_keeps_length() {
        let x = nasty(44100 * 3);
        for (gain, c) in [0.0, 6.0, 12.0, 20.0].iter().flat_map(|g| CHARACTERS.map(|c| (*g, c))) {
            let y = run_with(&x, gain, 1024, c);
            assert_eq!(y.len(), x.len());
            let sample_peak = y.iter().fold(0f32, |a, b| a.max(b.abs())) as f64;
            assert!(sample_peak <= db_to_lin(-1.0) + 1e-4, "gain {gain}: {sample_peak}");
            let mut m = Meter::new(2, 44100).unwrap();
            m.add(&y).unwrap();
            let tp = m.finish().unwrap().true_peak;
            assert!(tp < -0.3, "gain {gain}: {tp} dBTP");
        }
    }

    #[test]
    fn transparent_and_aligned_below_ceiling() {
        let x: Vec<f32> = nasty(20000).iter().map(|v| v * 0.3).collect();
        let y = run(&x, 0.0, 777);
        for (a, b) in x.iter().zip(&y) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn block_size_does_not_change_result() {
        let x = nasty(30000);
        assert_eq!(run(&x, 10.0, 64), run(&x, 10.0, 4096));
    }
}
