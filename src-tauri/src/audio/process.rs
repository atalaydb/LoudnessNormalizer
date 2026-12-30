//! Analiz ve normalize akışı.
use super::decode::{decode_file, Info, Shape, Source};
use super::encode::{self, Format};
use super::limiter::{Character, Limiter, CHARACTERS};
use super::loudness::{Loudness, Meter};
use super::{db_to_lin, tags, AudioError, Result};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Limiter tavanı (dBTP). Kayıplı kodlama tepeleri yükselttiği için 0'ın altında tutulur.
pub const CEILING: f64 = -1.0;
const TOLERANCE: f64 = 0.1;
const MAX_ROUNDS: usize = 4;
/// Hedefe ulaşılamayan parçada kazancın sonsuza gitmesini önler.
const MAX_EXTRA_GAIN: f64 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct Analysis {
    pub info: Info,
    pub loudness: Loudness,
}

fn measure(path: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Result<Analysis> {
    let mut meter: Option<Meter> = None;
    let info = decode_file(path, cancel, progress, &mut |block, ch, rate| {
        if meter.is_none() {
            meter = Some(Meter::new(ch, rate)?);
        }
        meter.as_mut().unwrap().add(block)
    })?;
    let loudness = meter.ok_or(AudioError::Silent)?.finish()?;
    Ok(Analysis { info, loudness })
}

pub fn analyze(path: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Result<Analysis> {
    measure(path, cancel, progress)
}

#[derive(Clone, Copy)]
struct Setting {
    gain_db: f64,
    /// Tavan ve karakter; `None` ise limiter devre dışı.
    limit: Option<(f64, Character)>,
}

fn render(
    src: &Source,
    set: Setting,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
    sink: &mut dyn FnMut(&[f32]) -> Result<()>,
) -> Result<()> {
    let gain = db_to_lin(set.gain_db);
    let mut out = Vec::new();
    match set.limit {
        None => {
            src.for_each(false, cancel, progress, &mut |b, _| {
                out.clear();
                out.extend(b.iter().map(|s| s * gain as f32));
                sink(&out)
            })?;
        }
        Some((ceiling, character)) => {
            let mut lim = Limiter::new(
                src.shape.channels,
                src.shape.rate,
                gain,
                db_to_lin(ceiling),
                character,
            );
            let tail = src.for_each(true, cancel, progress, &mut |b, p| {
                out.clear();
                lim.process(b, p, &mut out);
                sink(&out)
            })?;
            out.clear();
            lim.finish(&tail, &mut out);
            sink(&out)?;
        }
    }
    Ok(())
}

fn measure_render(
    src: &Source,
    set: Setting,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Loudness> {
    let mut m = Meter::new(src.shape.channels, src.shape.rate)?;
    render(src, set, cancel, progress, &mut |b| m.add(b))?;
    m.finish()
}

/// Limiter'ın yuttuğu gürlüğü telafi eden kazancı arar.
fn solve(
    src: &Source,
    source: Loudness,
    target: f64,
    start_gain: f64,
    ceiling: f64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<(Setting, Loudness)> {
    let max_gain = target - source.lufs + MAX_EXTRA_GAIN;
    let mut gain = start_gain;
    let mut best: Option<(f64, Setting, Loudness)> = None;
    let total = (CHARACTERS.len() * MAX_ROUNDS) as f32;

    for (level, character) in CHARACTERS.into_iter().enumerate() {
        let mut inner_ceiling = ceiling;
        let mut prev: Option<(f64, f64)> = None;
        for round in 0..MAX_ROUNDS {
            let set = Setting { gain_db: gain, limit: Some((inner_ceiling, character)) };
            let done = (level * MAX_ROUNDS + round) as f32;
            let got = measure_render(src, set, cancel, &mut |p| progress((done + p) / total))?;
            let over = got.true_peak - ceiling;
            let err = target - got.lufs;
            // Tavan aşımı, küçük bir gürlük sapmasından daha ağır cezalandırılır.
            let score = err.abs() + over.max(0.0) * 10.0;
            if best.is_none_or(|(s, ..)| score < s) {
                best = Some((score, set, got));
            }
            if err.abs() <= TOLERANCE && over <= 0.05 {
                return Ok((set, got));
            }
            if over > 0.05 {
                inner_ceiling -= over;
            }
            // Limiter altında kazancın etkisi 1'den küçüktür; eğim önceki turdan tahmin edilir.
            let slope = match prev {
                Some((g, l)) if (gain - g).abs() > 1e-3 => (got.lufs - l) / (gain - g),
                _ => 0.8,
            };
            // Kazanç artsa da gürlük artmıyor: bu karakter doydu, daha hızlısına geç.
            if err > 0.5 && slope < 0.2 {
                break;
            }
            prev = Some((gain, got.lufs));
            gain = (gain + err / slope.clamp(0.2, 1.0)).min(max_gain);
        }
        if best.is_some_and(|(s, ..)| s <= 0.2) {
            break;
        }
        // Yeni karakter daha gür çalar; aynı kazançla başlamak hedefi aşardı.
        gain = start_gain + (gain - start_gain) * 0.5;
    }
    let (_, set, got) = best.unwrap();
    Ok((set, got))
}

pub struct Outcome {
    /// Çıktının ölçülen değerleri.
    pub loudness: Loudness,
    pub limited: bool,
}

/// `src_path` dosyasını hedefe getirip `out_path` dosyasına yazar.
pub fn normalize(
    src_path: &Path,
    out_path: &Path,
    analysis: &Analysis,
    target: f64,
    format: Format,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Outcome> {
    let mut high = 0f32;
    // Tekrar denemelerde çubuk geri gitmesin.
    let mut report = |from: f32, to: f32, p: f32| {
        high = high.max(from + (to - from) * p);
        progress(high);
    };

    let shape: Shape = format.shape(&analysis.info);
    let mut src = Source::load(src_path, analysis.info, shape, cancel, &mut |p| report(0.0, 0.15, p))?;
    let source = if src.is_native() {
        analysis.loudness
    } else {
        // Hız veya kanal değiştiyse gürlük de değişmiş olabilir.
        let unity = Setting { gain_db: 0.0, limit: None };
        measure_render(&src, unity, cancel, &mut |p| report(0.15, 0.25, p))?
    };

    let mut gain = target - source.lufs;
    let mut ceiling = CEILING;
    for attempt in 0.. {
        let limited = source.true_peak + gain > ceiling;
        let (set, expected) = if limited {
            src.prepare_peaks();
            solve(&src, source, target, gain, ceiling, cancel, &mut |p| report(0.25, 0.5, p))?
        } else {
            let l = Loudness { lufs: target, true_peak: source.true_peak + gain };
            (Setting { gain_db: gain, limit: None }, l)
        };

        let mut enc = encode::create(format, out_path, shape, analysis.info.high_res, src.frames())?;
        render(&src, set, cancel, &mut |p| report(0.5, 0.9, p), &mut |b| enc.write(b))?;
        enc.finish()?;

        // Kayıplı formatlarda gerçekte ne çıktığını dosyayı geri okuyarak doğrula.
        let result = if format.is_lossy() {
            measure(out_path, cancel, &mut |p| report(0.9, 1.0, p))?.loudness
        } else {
            expected
        };
        if result.true_peak > -0.05 && attempt < 2 {
            ceiling -= result.true_peak + 0.3;
            gain = set.gain_db;
            continue;
        }
        // Etiket kopyalama başarısız olsa da ses dosyası geçerlidir.
        let _ = tags::copy(src_path, out_path);
        return Ok(Outcome { loudness: result, limited });
    }
    unreachable!()
}
