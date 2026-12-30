# Loudness Normalizer

[Türkçe](README.tr.md)

A Windows app that brings your songs to the same loudness, so you don't have to reach for the volume between tracks. It measures how loud each song sounds (EBU R128, in LUFS) instead of looking at its highest peak.

![Eight songs at different levels, before normalizing](docs/before.png)

![The same songs, all at -14 LUFS](docs/after.png)

## Download

Get the latest version from [Releases](../../releases/latest):

- `LoudnessNormalizer-x.y.z-setup.exe` installs the app. It does not need administrator rights.
- `LoudnessNormalizer-x.y.z-portable.zip` runs without installing.

The app is not code signed, so Windows SmartScreen may warn you the first time. Choose **More info**, then **Run anyway**. You can compare your download with `SHA256SUMS.txt` on the release page.

It needs 64-bit Windows 10 or 11. The portable version also needs [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), which Windows 11 already has.

The app starts in Turkish. Click **EN** at the top right for English; it remembers your choice.

## How to use it

1. Drop songs or folders on the window.
2. Pick a preset, or drag the target anywhere from -20 to -5 LUFS.
3. Choose MP3 (320 kbps), FLAC, OGG or WAV, and an output folder if you want one.
4. Click **Normalize**.

It opens MP3, FLAC, OGG Vorbis, WAV, AIFF and M4A (AAC, ALAC). Opus and WMA are not supported yet.

## What to expect

- **Your originals are never changed.** New files go to a `Normalized` folder next to the source unless you pick another one. Existing files are not overwritten.
- **Tags and cover art are kept.** Old ReplayGain tags are dropped, because they no longer match.
- **Peaks stay below 0 dBTP.** A true-peak limiter with a -1 dBTP ceiling works only when a song needs it. MP3 and OGG files are decoded and checked again after encoding.
- **Very loud targets have a cost.** Around -8 LUFS and above, the limiter can audibly squash the music, and some songs cannot reach -5. The app warns you beforehand and shows the level each song really reached.
- **Mono files are measured as they play on two speakers.** Meters that don't do this show them 3 LU lower.
- **Everything runs on your computer.** Songs are not uploaded anywhere.

Fifty 4-minute MP3 files took 17 seconds to measure and 2 minutes 48 seconds to convert on a 4-core Intel i5-6600K.

## Build it yourself

You need Rust (MSVC), Node.js, pnpm, and Visual Studio Build Tools with C++ and CMake. `cmake` must be on your `PATH`; the copy inside Build Tools works:

```powershell
$env:PATH += ';C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin'
pnpm install
pnpm tauri dev      # run while developing
pnpm tauri build    # exe and installer
```

Run the tests with `cargo test --lib` inside `src-tauri`. To use the audio engine without the window:

```powershell
cargo run --release --example cli -- -14 mp3 output song.flac
```

After changing dependencies, run `pnpm licenses:update`.

### Publish a release

Set the same version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`, commit, then push a tag:

```powershell
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions builds the files and prepares a draft release. Check it, then publish it from the Releases page.

## License

[MIT](LICENSE). The app includes other open source software, listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). MP3 encoding uses [LAME](https://lame.sourceforge.io) under the LGPL.
