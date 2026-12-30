//! Motoru arayüzsüz denemek için: cli <hedef LUFS> <mp3|flac|ogg|wav> <çıktı klasörü> <dosya...>
use loudness_normalizer::audio::{encode::Format, process};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let target: f64 = a[0].parse().unwrap();
    let format = Format::parse(&a[1]).unwrap();
    let dir = PathBuf::from(&a[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let cancel = AtomicBool::new(false);
    for f in &a[3..] {
        let src = Path::new(f);
        let name = src.file_stem().unwrap().to_string_lossy();
        let t = Instant::now();
        let an = match process::analyze(src, &cancel, &mut |_| {}) {
            Ok(x) => x,
            Err(e) => {
                println!("{name}\tERR {e}");
                continue;
            }
        };
        let t_an = t.elapsed().as_secs_f32();
        let out = dir.join(format!("{name}.{}", format.extension()));
        let t = Instant::now();
        match process::normalize(src, &out, &an, target, format, &cancel, &mut |_| {}) {
            Ok(o) => println!(
                "{name}\tin {:.2} LUFS {:.2} dBTP\tout {:.2} LUFS {:.2} dBTP lim={}\tanalyze {:.2}s process {:.2}s",
                an.loudness.lufs, an.loudness.true_peak, o.loudness.lufs, o.loudness.true_peak, o.limited,
                t_an, t.elapsed().as_secs_f32()
            ),
            Err(e) => println!("{name}\tERR {e}"),
        }
    }
}
