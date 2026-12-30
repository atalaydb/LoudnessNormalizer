// Writes THIRD-PARTY-LICENSES.txt from the installed Rust crates and the npm packages shipped in the app.
// Run again after changing dependencies: pnpm licenses:update
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const isLicense = (f) => /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f);
// FLAC's command line tools are GPL and its manual is FDL; only the library (BSD, COPYING.Xiph) is used.
const unused = new Set(["COPYING.GPL", "COPYING.FDL", "COPYING.LGPL"]);

function licenseFiles(dir, depth = 2) {
  const found = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isFile() && isLicense(e.name) && !unused.has(e.name)) found.push(p);
    else if (e.isDirectory() && depth > 0 && !e.name.startsWith(".")) found.push(...licenseFiles(p, depth - 1));
  }
  return found.sort();
}

const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], {
    cwd: path.join(root, "src-tauri"), maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "inherit"],
  }),
);
const packages = meta.packages
  .filter((p) => p.source)
  .map((p) => ({ name: `${p.name} ${p.version}`, license: p.license, url: p.repository, dir: path.dirname(p.manifest_path) }));
for (const name of ["svelte", "@tauri-apps/api", "@tauri-apps/plugin-dialog"]) {
  const dir = path.join(root, "node_modules", name);
  const p = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8"));
  packages.push({ name: `${p.name} ${p.version} (npm)`, license: p.license, url: p.repository?.url ?? p.repository, dir });
}
packages.sort((a, b) => (a.name < b.name ? -1 : 1));

const texts = new Map(); // license text -> packages using it
for (const p of packages) {
  for (const f of licenseFiles(p.dir)) {
    const text = fs.readFileSync(f, "utf8").replace(/\r\n/g, "\n").trim();
    if (!texts.has(text)) texts.set(text, new Set());
    texts.get(text).add(p.name);
  }
}

// LGPL-3.0 builds on GPL-3.0 and asks for both texts.
texts.set(fs.readFileSync(path.join(root, "scripts/gpl-3.0.txt"), "utf8").replace(/\r\n/g, "\n").trim(), new Set(["GPL-3.0, referenced by the LGPL-3.0 above"]));

const line = "=".repeat(78);
const out = [
  "Loudness Normalizer uses the open source packages below.",
  "",
  "MP3 encoding uses LAME (https://lame.sourceforge.io) through mp3lame-encoder, under the LGPL.",
  "The complete source of this app is public, so it can be rebuilt with a modified LAME.",
  "",
  ...packages.map((p) => `- ${p.name} | ${p.license ?? "see text"} | ${p.url ?? "https://crates.io"}`),
];
for (const [text, users] of texts) out.push("", line, [...users].join(", "), line, "", text);
fs.writeFileSync(path.join(root, "THIRD-PARTY-LICENSES.txt"), out.join("\n") + "\n");
console.log(`${packages.length} packages, ${texts.size} license texts`);
