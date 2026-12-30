import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { dictionaries, type Key, type Lang } from "./i18n";

export const MIN = -20;
export const MAX = -5;
const CEILING = -1;
/** Limiter bundan fazla bastırırsa kullanıcı uyarılır (dB). */
const CRUSH_WARNING = 6;

export const PRESETS: { key: Key; value: number }[] = [
  { key: "calm", value: -19 },
  { key: "apple", value: -16 },
  { key: "streaming", value: -14 },
  { key: "loud", value: -11 },
  { key: "club", value: -8 },
];
export const FORMATS = ["mp3", "flac", "ogg", "wav"] as const;
export type Format = (typeof FORMATS)[number];

type Status = "waiting" | "analyzing" | "ready" | "queued" | "processing" | "done" | "error";
export interface Track {
  id: number;
  name: string;
  folder: string;
  ext: string;
  status: Status;
  progress: number;
  duration?: number;
  lufs?: number;
  peak?: number;
  outLufs?: number;
  outPeak?: number;
  error?: string;
  detail?: string;
  /** Hangi ayarlarla kaydedildiği; ayar değişince şarkı yeniden işlenebilir olur. */
  savedAs?: string;
}
type Update = Partial<Track> & { id: number };
interface Finished { ok: number; failed: number; cancelled: boolean; dir: string | null }

function load() {
  try {
    return JSON.parse(localStorage.getItem("settings") ?? "{}");
  } catch {
    return {};
  }
}
const saved = load();

export const app = $state({
  lang: (saved.lang === "en" ? "en" : "tr") as Lang,
  target: typeof saved.target === "number" ? clamp(saved.target) : -14,
  format: (FORMATS.includes(saved.format) ? saved.format : "mp3") as Format,
  output: (typeof saved.output === "string" ? saved.output : null) as string | null,
  tracks: [] as Track[],
  running: false,
  cancelling: false,
  runIds: [] as number[],
  finished: null as Finished | null,
  notice: null as Key | null,
});

const byId = new Map<number, Track>();
/** Yeni eklenenler bir kez canlandırılır; kaydırınca tekrar oynamaz. */
export const fresh = new Map<number, number>();

export function clamp(v: number) {
  return Math.min(MAX, Math.max(MIN, Math.round(v * 2) / 2));
}
export function t(key: Key, vars: Record<string, string | number> = {}) {
  return dictionaries[app.lang][key].replace(/\{(\w+)\}/g, (_, k) => String(vars[k]));
}
export function num(v: number, digits = 1, sign = false) {
  return new Intl.NumberFormat(app.lang, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
    signDisplay: sign ? "exceptZero" : "auto",
  }).format(v);
}
export function persist() {
  const { lang, target, format, output } = app;
  localStorage.setItem("settings", JSON.stringify({ lang, target, format, output }));
}

export function settingsKey() {
  return `${app.target}|${app.format}|${app.output ?? ""}`;
}
export const isSaved = (x: Track) => x.status === "done" && x.savedAs === settingsKey();
export const gainOf = (x: Track) => app.target - x.lufs!;
/** Limiter'ın bastıracağı miktar (dB). */
export const crushOf = (x: Track) => gainOf(x) + x.peak! - CEILING;
export const isCrushed = (x: Track) => crushOf(x) > CRUSH_WARNING;

const measured = (x: Track) => x.lufs !== undefined;
export const pending = () => app.tracks.filter((x) => measured(x) && !isSaved(x));
export const measuring = () => app.tracks.filter((x) => x.status === "waiting" || x.status === "analyzing");

let noticeTimer: ReturnType<typeof setTimeout>;
export function notify(key: Key) {
  app.notice = key;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (app.notice = null), 5000);
}

export async function addPaths(paths: string[]) {
  if (!paths.length) return;
  const found = await invoke<Pick<Track, "id" | "name" | "folder" | "ext">[]>("add_paths", { paths });
  if (!found.length) return notify("nothingFound");
  app.notice = null;
  found.forEach((f, i) => fresh.set(f.id, Math.min(i, 14)));
  setTimeout(() => found.forEach((f) => fresh.delete(f.id)), 900);
  const start = app.tracks.length;
  app.tracks.push(...found.map((f): Track => ({ ...f, status: "waiting", progress: 0 })));
  // Haritada, arayüzün izlediği nesneler tutulmalı.
  for (let i = start; i < app.tracks.length; i++) byId.set(app.tracks[i].id, app.tracks[i]);
  if (!app.running) app.finished = null;
  await invoke("analyze", { ids: found.map((f) => f.id) });
}

export async function pickFiles() {
  const r = await open({
    multiple: true,
    filters: [{ name: "Audio", extensions: ["mp3", "flac", "ogg", "oga", "wav", "aif", "aiff", "m4a", "mp4", "aac", "caf"] }],
  });
  if (r) await addPaths(r);
}
export async function pickFolder() {
  const r = await open({ directory: true, multiple: true });
  if (r) await addPaths(r);
}
export async function pickOutput() {
  const r = await open({ directory: true, defaultPath: app.output ?? undefined });
  if (r) app.output = r;
}

export function removeTracks(ids: number[]) {
  const gone = new Set(ids);
  app.tracks = app.tracks.filter((x) => !gone.has(x.id));
  ids.forEach((id) => byId.delete(id));
  if (!app.tracks.length) app.finished = null;
  invoke("remove", { ids });
}

let runKey = "";
export async function start() {
  const ids = pending().map((x) => x.id);
  if (!ids.length || app.running) return;
  runKey = settingsKey();
  app.runIds = ids;
  app.running = true;
  app.finished = null;
  try {
    await invoke("process", { ids, target: app.target, format: app.format, output: app.output });
  } catch {
    app.running = false;
  }
}
export function cancel() {
  app.cancelling = true;
  invoke("cancel");
}
export function runProgress() {
  let sum = 0;
  let done = 0;
  for (const id of app.runIds) {
    const x = byId.get(id);
    if (!x) continue;
    const over = x.status === "done" || x.status === "error";
    sum += over ? 1 : x.progress;
    if (over) done++;
  }
  return { fraction: app.runIds.length ? sum / app.runIds.length : 0, done, total: app.runIds.length };
}
export function openFolder(path: string) {
  invoke("open_folder", { path }).catch(() => notify("folderMissing"));
}

listen<{ updates: Update[]; finished: Finished | null }>("batch", ({ payload }) => {
  for (const u of payload.updates) {
    const x = byId.get(u.id);
    if (!x) continue;
    if (u.status === "done") x.savedAs = runKey;
    Object.assign(x, u);
  }
  if (payload.finished) {
    app.running = false;
    app.cancelling = false;
    app.finished = payload.finished;
  }
});
