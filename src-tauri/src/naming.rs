//! Klasör tarama ve çıktı yollarının belirlenmesi.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const OUTPUT_DIR: &str = "Normalized";
const EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "wav", "wave", "aif", "aiff", "aifc", "m4a", "mp4", "aac", "alac", "caf",
];

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    /// Dosya bir klasörle birlikte eklendiyse o klasör.
    pub root: Option<PathBuf>,
}

/// Dosya ve klasör karışık listeyi ses dosyalarına açar.
pub fn collect(paths: &[PathBuf]) -> Vec<Found> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut files = Vec::new();
            walk(p, &mut files);
            out.extend(files.into_iter().map(|path| Found { path, root: Some(p.clone()) }));
        } else if p.is_file() && is_audio(p) {
            out.push(Found { path: p.clone(), root: None });
        }
    }
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    for e in entries {
        // Sembolik bağlar izlenmez: sonsuz döngüye yol açabilir.
        let Ok(kind) = e.file_type() else { continue };
        let path = e.path();
        if kind.is_dir() {
            // Kendi çıktılarımızı yeniden içeri almayalım.
            if e.file_name() != OUTPUT_DIR {
                walk(&path, out);
            }
        } else if kind.is_file() && is_audio(&path) {
            out.push(path);
        }
    }
}

/// Seçilen çıktı klasörü ya da kaynağın yanındaki `Normalized`.
pub fn output_base(path: &Path, root: Option<&Path>, chosen: Option<&Path>) -> PathBuf {
    match chosen {
        Some(c) => c.to_path_buf(),
        None => root.or(path.parent()).unwrap_or(Path::new(".")).join(OUTPUT_DIR),
    }
}

/// Çıktının yazılacağı klasör; alt klasör yapısı korunur.
pub fn output_dir(path: &Path, root: Option<&Path>, chosen: Option<&Path>) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let base = output_base(path, root, chosen);
    match root.and_then(|r| parent.strip_prefix(r).ok()) {
        Some(rel) => base.join(rel),
        None => base,
    }
}

/// Aynı anda çalışan işlerin aynı ada yazmasını ve var olan dosyaların ezilmesini önler.
#[derive(Default)]
pub struct Reservations(Mutex<HashSet<String>>);

impl Reservations {
    pub fn reserve(&self, dir: &Path, stem: &str, ext: &str) -> PathBuf {
        let mut taken = self.0.lock().unwrap();
        for i in 0.. {
            let name = if i == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({i}).{ext}") };
            let p = dir.join(name);
            // Windows büyük/küçük harf ayırmaz.
            if !p.exists() && taken.insert(p.to_string_lossy().to_lowercase()) {
                return p;
            }
        }
        unreachable!()
    }
    pub fn release(&self, path: &Path) {
        self.0.lock().unwrap().remove(&path.to_string_lossy().to_lowercase());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_paths() {
        let p = Path::new(r"C:\M\Rock\a.mp3");
        assert_eq!(output_dir(p, None, None), Path::new(r"C:\M\Rock\Normalized"));
        assert_eq!(output_dir(p, Some(Path::new(r"C:\M")), None), Path::new(r"C:\M\Normalized\Rock"));
        assert_eq!(output_dir(p, None, Some(Path::new(r"D:\Out"))), Path::new(r"D:\Out"));
        assert_eq!(
            output_dir(p, Some(Path::new(r"C:\M")), Some(Path::new(r"D:\Out"))),
            Path::new(r"D:\Out\Rock")
        );
    }

    #[test]
    fn collisions_get_numbered() {
        let dir = std::env::temp_dir().join(format!("ln-naming-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Şarkı.mp3"), b"x").unwrap();
        let r = Reservations::default();
        assert_eq!(r.reserve(&dir, "Şarkı", "mp3"), dir.join("Şarkı (1).mp3"));
        assert_eq!(r.reserve(&dir, "şarkı", "mp3"), dir.join("şarkı (2).mp3"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scanning_skips_own_output() {
        let dir = std::env::temp_dir().join(format!("ln-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Alt")).unwrap();
        std::fs::create_dir_all(dir.join(OUTPUT_DIR)).unwrap();
        for f in ["a.MP3", "not.txt", "Alt/b.flac", "Normalized/a.mp3"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let names: Vec<_> = collect(&[dir.clone()])
            .into_iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.MP3", "b.flac"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
