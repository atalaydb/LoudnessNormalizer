//! İş havuzu: analiz ve normalize işlerini çekirdeklere dağıtır, ilerlemeyi toplu bildirir.
use crate::audio::encode::Format;
use crate::audio::process::{self, Analysis, Outcome};
use crate::audio::AudioError;
use crate::naming::{self, Reservations};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Saniyede en çok 30 olay.
const FLUSH: Duration = Duration::from_millis(33);

struct Track {
    path: PathBuf,
    root: Option<PathBuf>,
    analysis: Mutex<Option<Analysis>>,
    removed: AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTrack {
    id: u32,
    name: String,
    folder: String,
    ext: String,
}

#[derive(Clone)]
pub struct Settings {
    pub target: f64,
    pub format: Format,
    pub output: Option<PathBuf>,
}

/// Yalnızca değişen alanlar gönderilir.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    progress: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lufs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    peak: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    out_lufs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    out_peak: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

impl Update {
    fn merge(&mut self, n: Update) {
        macro_rules! take { ($($f:ident),*) => { $( if n.$f.is_some() { self.$f = n.$f; } )* } }
        take!(status, progress, duration, lufs, peak, out_lufs, out_peak, error, detail);
    }
}

#[derive(Clone, Serialize)]
struct Finished {
    ok: usize,
    failed: usize,
    cancelled: bool,
    dir: Option<PathBuf>,
}

#[derive(Default, Clone, Serialize)]
struct Batch {
    updates: Vec<Update>,
    finished: Option<Finished>,
}

#[derive(Default)]
struct Outbox {
    updates: HashMap<u32, Update>,
    finished: Option<Finished>,
}

struct Shared {
    tracks: Mutex<HashMap<u32, Arc<Track>>>,
    outbox: Mutex<Outbox>,
    names: Reservations,
    /// Yazılmakta olan geçici dosyalar; uygulama kapanırsa silinir.
    temps: Mutex<HashSet<PathBuf>>,
    cancel: AtomicBool,
    running: AtomicBool,
}

impl Shared {
    fn post(&self, u: Update) {
        let mut o = self.outbox.lock().unwrap();
        o.updates.entry(u.id).or_insert_with(|| Update { id: u.id, ..Default::default() }).merge(u);
    }
    fn fail(&self, id: u32, e: &AudioError) {
        self.post(Update {
            id,
            status: Some("error"),
            error: Some(e.code()),
            detail: Some(e.to_string()),
            ..Default::default()
        });
    }
}

struct Run {
    settings: Settings,
    left: AtomicUsize,
    ok: AtomicUsize,
    failed: AtomicUsize,
    dir: Option<PathBuf>,
}

pub struct Queue {
    shared: Arc<Shared>,
    pool: rayon::ThreadPool,
    next_id: AtomicU32,
}

#[cfg(windows)]
fn lower_priority() {
    // Tüm çekirdekler doluyken arayüz ve diğer programlar akıcı kalsın.
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
#[cfg(not(windows))]
fn lower_priority() {}

/// Bozuk bir dosya kütüphanede paniğe yol açsa bile kuyruk sürer.
fn guarded<T>(f: impl FnOnce() -> Result<T, AudioError>) -> Result<T, AudioError> {
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(AudioError::Decode("internal error".into())))
}

impl Queue {
    pub fn new(app: AppHandle) -> Self {
        let shared = Arc::new(Shared {
            tracks: Default::default(),
            outbox: Default::default(),
            names: Default::default(),
            temps: Default::default(),
            cancel: AtomicBool::new(false),
            running: AtomicBool::new(false),
        });
        let s = shared.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(FLUSH);
            let batch = {
                let mut o = s.outbox.lock().unwrap();
                if o.updates.is_empty() && o.finished.is_none() {
                    continue;
                }
                Batch { updates: o.updates.drain().map(|(_, u)| u).collect(), finished: o.finished.take() }
            };
            let _ = app.emit("batch", batch);
        });
        let pool = rayon::ThreadPoolBuilder::new()
            .start_handler(|_| lower_priority())
            .build()
            .expect("iş havuzu kurulamadı");
        Self { shared, pool, next_id: AtomicU32::new(1) }
    }

    pub fn add(&self, paths: &[PathBuf]) -> Vec<NewTrack> {
        let found = naming::collect(paths);
        let mut tracks = self.shared.tracks.lock().unwrap();
        let mut known: HashSet<PathBuf> = tracks.values().map(|t| t.path.clone()).collect();
        let mut out = Vec::new();
        for f in found {
            if !known.insert(f.path.clone()) {
                continue;
            }
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            let text = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
            out.push(NewTrack {
                id,
                name: text(f.path.file_stem()),
                folder: f.path.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                ext: text(f.path.extension()).to_lowercase(),
            });
            tracks.insert(
                id,
                Arc::new(Track {
                    path: f.path,
                    root: f.root,
                    analysis: Mutex::new(None),
                    removed: AtomicBool::new(false),
                }),
            );
        }
        out
    }

    fn pick(&self, ids: &[u32]) -> Vec<(u32, Arc<Track>)> {
        let tracks = self.shared.tracks.lock().unwrap();
        ids.iter().filter_map(|id| tracks.get(id).map(|t| (*id, t.clone()))).collect()
    }

    pub fn analyze(&self, ids: &[u32]) {
        for (id, track) in self.pick(ids) {
            let s = self.shared.clone();
            self.pool.spawn_fifo(move || {
                if track.removed.load(Ordering::Relaxed) {
                    return;
                }
                s.post(Update { id, status: Some("analyzing"), progress: Some(0.0), ..Default::default() });
                let result = guarded(|| {
                    process::analyze(&track.path, &track.removed, &mut |p| {
                        s.post(Update { id, progress: Some(p), ..Default::default() })
                    })
                });
                match result {
                    Ok(a) => {
                        *track.analysis.lock().unwrap() = Some(a);
                        s.post(Update {
                            id,
                            status: Some("ready"),
                            duration: Some(a.info.frames as f64 / a.info.rate as f64),
                            lufs: Some(a.loudness.lufs),
                            peak: Some(a.loudness.true_peak),
                            ..Default::default()
                        });
                    }
                    Err(AudioError::Cancelled) => {}
                    Err(e) => s.fail(id, &e),
                }
            });
        }
    }

    pub fn remove(&self, ids: &[u32]) {
        let mut tracks = self.shared.tracks.lock().unwrap();
        for id in ids {
            if let Some(t) = tracks.remove(id) {
                t.removed.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn process(&self, ids: &[u32], settings: Settings) -> Result<(), String> {
        let jobs: Vec<_> = self
            .pick(ids)
            .into_iter()
            .filter_map(|(id, t)| {
                let a = *t.analysis.lock().unwrap();
                a.map(|a| (id, t, a))
            })
            .collect();
        let Some((_, first, _)) = jobs.first() else { return Err("empty".into()) };
        if self.shared.running.swap(true, Ordering::SeqCst) {
            return Err("running".into());
        }
        self.shared.cancel.store(false, Ordering::SeqCst);
        let run = Arc::new(Run {
            dir: Some(naming::output_base(&first.path, first.root.as_deref(), settings.output.as_deref())),
            settings,
            left: AtomicUsize::new(jobs.len()),
            ok: AtomicUsize::new(0),
            failed: AtomicUsize::new(0),
        });
        for (id, ..) in &jobs {
            self.shared.post(Update { id: *id, status: Some("queued"), progress: Some(0.0), ..Default::default() });
        }
        for (id, track, analysis) in jobs {
            let (s, run) = (self.shared.clone(), run.clone());
            self.pool.spawn_fifo(move || {
                match guarded(|| job(&s, id, &track, &analysis, &run.settings)) {
                    Ok(o) => {
                        run.ok.fetch_add(1, Ordering::Relaxed);
                        s.post(Update {
                            id,
                            status: Some("done"),
                            progress: Some(1.0),
                            out_lufs: Some(o.loudness.lufs),
                            out_peak: Some(o.loudness.true_peak),
                            ..Default::default()
                        });
                    }
                    Err(AudioError::Cancelled) => {
                        s.post(Update { id, status: Some("ready"), progress: Some(0.0), ..Default::default() })
                    }
                    Err(e) => {
                        run.failed.fetch_add(1, Ordering::Relaxed);
                        s.fail(id, &e);
                    }
                }
                if run.left.fetch_sub(1, Ordering::SeqCst) == 1 {
                    s.running.store(false, Ordering::SeqCst);
                    s.outbox.lock().unwrap().finished = Some(Finished {
                        ok: run.ok.load(Ordering::Relaxed),
                        failed: run.failed.load(Ordering::Relaxed),
                        cancelled: s.cancel.load(Ordering::SeqCst),
                        dir: run.dir.clone(),
                    });
                }
            });
        }
        Ok(())
    }

    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
    }

    pub fn shutdown(&self) {
        self.cancel();
        for t in self.shared.temps.lock().unwrap().drain() {
            let _ = std::fs::remove_file(t);
        }
    }
}

fn job(
    s: &Shared,
    id: u32,
    track: &Track,
    analysis: &Analysis,
    set: &Settings,
) -> Result<Outcome, AudioError> {
    crate::audio::check(&s.cancel)?;
    s.post(Update { id, status: Some("processing"), progress: Some(0.0), ..Default::default() });
    let dir = naming::output_dir(&track.path, track.root.as_deref(), set.output.as_deref());
    std::fs::create_dir_all(&dir).map_err(AudioError::write)?;
    let ext = set.format.extension();
    let stem = track.path.file_stem().unwrap_or_default().to_string_lossy();

    // Yarım kalan iş hiçbir zaman gerçek adıyla görünmez.
    let temp = dir.join(format!(".loudness-{}-{id}.{ext}", std::process::id()));
    s.temps.lock().unwrap().insert(temp.clone());
    let result = guarded(|| {
        process::normalize(&track.path, &temp, analysis, set.target, set.format, &s.cancel, &mut |p| {
            s.post(Update { id, progress: Some(p), ..Default::default() })
        })
    })
    .and_then(|o| {
        commit(&s.names, &temp, &dir, &stem, ext)?;
        Ok(o)
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    s.temps.lock().unwrap().remove(&temp);
    result
}

fn commit(names: &Reservations, temp: &Path, dir: &Path, stem: &str, ext: &str) -> Result<(), AudioError> {
    let path = names.reserve(dir, stem, ext);
    let r = std::fs::rename(temp, &path).map_err(AudioError::write);
    names.release(&path);
    r
}
