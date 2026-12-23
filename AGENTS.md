# ADMaster -- Pure-Rust Studio & DSP Architecture Guidelines

## 1. Repository Architecture (`v3.0.4`)

**ADMaster** is a pure-Rust GPU-accelerated desktop GUI studio (`admaster`) and headless CLI (`admaster-cli`) built with `gpui-fast` (`gpui-kit` / `gpui-component`), `rustfft`, `rayon`, AccessKit + TTS/earcons, and external `ffmpeg` / `ffprobe` / `mkvmerge` subprocesses. Legacy Python sync scripts and DescribeAlign were retired in `v2.0.0`, and `egui` / `eframe` were replaced by `gpui-fast` in `v3.0.0`.

### Core Rust Modules (`src/`)
* **`src/main.rs` & `src/lib.rs`**: GUI entry point (`gpui_app::run`) with `--mode <studio|simple|blind>` support and release unit test suite.
* **`src/bin/admaster_cli.rs` & `src/cli.rs`**: Standalone zero-GUI CLI (`--no-default-features`), argument parser, JSON reporting, and terminal dual-meter progress display.
* **`src/ui_model.rs`**: Pure-Rust view model (`JobUiModel`, ETA invariants, `TrackStory`, `SpotCheckItem`, spoken formatting, `ModelNotice`, drag-and-drop staging, and platform Reveal/Open actions) shared identically across Studio, Simple, and Blind modes.
* **`src/gpui_app/`**: GPU-accelerated GPUI-Fast front end:
  * `mod.rs`: `AdmasterRoot` shell, sticky top bar, `Stage -> Sync -> Review -> Done` stepper, global & Blind-mode shortcuts (`Ctrl+Alt+B`), AccessKit `LiveRegion` mounts, and first-launch screen-reader prompt.
  * `studio.rs` & `charts.rs`: Responsive Studio workspace (`Compact` / `Regular` / `Wide`), GPU `canvas` Movie Structure Map & Alignment Curve, Spot-Check checklist, Output Files Ready, and `uniform_list` virtualized Live Log.
  * `simple.rs`: Streamlined big-button wizard (`>= 96px` controls, auto-discovered sibling AD, Night Mode toggle, `ProgressCircle` + spoken ETA, Play Result / Open Folder).
  * `blind.rs`: Zero-vision keyboard + audio wizard with WCAG AAA high-contrast 7:1 mirror, >=24pt text, AccessKit metadata, rising progress chimes (earcons), TTS announcements, and single-key workflow shortcuts.
  * `settings.rs`, `assets.rs`, `theme.rs`, `speech.rs`, `ui_widgets.rs`: Complete Settings & About panes, Lucide SVG assets, breakpoint/contrast themes, non-blocking TTS + `rodio`/`spd-say` earcons, and shared UI primitives.
* **`src/config.rs`**: Cross-platform `config.toml` persistence (`directories`), `PalMode` / `SyncMode`, log directory & token-based `log_filename_pattern` formatting, and external tool path discovery.
* **`src/media.rs`**: Async `ffprobe` media & audio stream probing (`probe_audio_streams`), cancellable subprocess runner (`run_cancellable_command` with instant `child.kill()` + partial file cleanup), live FFmpeg `-progress pipe:1` and `mkvmerge` progress parsing, atomic pre-decoding (`_tmp.wav` -> `os::rename`), and `-rf64 auto` WAV handling.
* **`src/pipeline.rs`**: End-to-end movie & batch orchestration, PAL speed probing, single-offset vs. non-linear warp dispatch, gap filling, ITU-R BS.775 stereo downmixing, EBU R128 Night Mode encoding, MKVMerge multiplexing, and session logging (defaults to source MKV directory).
* **`src/dsp/filters.rs`**: 4th-order zero-phase Butterworth SOS `filtfilt` 3-band speech suppression (`< 250 Hz` weight 1.0, `250 - 1200 Hz` speech weight 0.2, `> 1200 Hz` weight 0.8).
* **`src/dsp/fingerprint.rs`**: STFT acoustic landmark constellation hashing with 70th-percentile peak flooring and single-pass `O(n_matches)` bucket histogram matching for automatic 25fps PAL vs. 23.976fps speed probing.
  * `probe_speed_transfer` (replaces `detect_speed_pal`): native-first speed probe returning `SpeedProbe { detected, ratio, matches, pitch_preserved, fp }`. A strong native alignment whose offset drifts along a standard ratio is reported as a tempo-only (pitch-preserved) transfer.
* **`src/dsp/correlation.rs`**: 100-anchor parallel cross-correlation using thread-local cached 5-smooth `f32` SIMD FFTs with 2-real-in-1 Hermitian packing and parabolic sub-sample peak interpolation.
* **`src/dsp/warp.rs`**: Native Rust ADSync non-linear warp engine -- pre-computed 4 kHz 3-band signals, fingerprint-guided tight interior search, second-order Viterbi candidate lattice DP, micro-blip spur filtering, silence-nudged cut boundaries, monotone Fritsch-Carlson PCHIP cubic splines, and 30-second streaming Catmull-Rom cubic rendering (`< 35 MB` peak RAM).
* **`src/dsp/gap_fill.rs`**: Windowed Reference Master Audio gap splicer (`>= 0.25 s` voids, `-2.0 dB` RMS capped level matching, 50 ms equal-power cosine crossfades, `< 15 MB` RAM).
* **`src/dsp/insertions.rs`**: AD-only recap (insertion) detector adapted from ADSync v1.42 (`locate_insertions`). Re-correlates independent 2 s windows on both sides of a suspected join (`>= 0.5` score, `>= 1.08x` over any rival peak), locates the switch with normalized 10 ms blocks (0.5 s of evidence on each side), refines it to the sample, and returns `Insertion { ad_start, ad_end, video_time, score }`. `warp.rs` pins each span to one video instant so it renders as nothing.

### Build-Time Asset Scripts (`scripts/`)
* `scripts/render_icon.py`: Rasterizes `assets/icon.svg` into `.ico` and `.icns`.
* `scripts/render_banner.py`: Generates `assets/banner.png` from `assets/icon.svg`.

---

## 2. Build, Test & CI Release Parity Rules

The GitHub Actions workflow (`.github/workflows/release.yml`) builds Windows (`x86_64`), Linux (`x86_64`, glibc 2.28+ via `cargo-zigbuild`), and macOS (`Universal arm64 + x86_64 .app`) with `--locked`.

Before pushing any commit or tag, ALWAYS verify all three checks locally with **0 warnings**:
```powershell
cargo test --release --locked
cargo build --release --locked --bins
cargo check --release --locked --no-default-features --bin admaster-cli
```
* **Lockfile Rule**: Whenever bumping `version` in `Cargo.toml` or updating dependencies, run `cargo test --release` first to sync `Cargo.lock`, then commit both `Cargo.toml` and `Cargo.lock` so `--locked` CI builds pass.
* **Cross-Platform GUI/CLI Rule**: Keep GUI/audio/speech crates (`gpui-kit`, `rfd`, `tts`, `rodio`) strictly behind `#[cfg(feature = "gui")]` so headless `admaster-cli --no-default-features` always compiles cleanly on Windows, Linux, and macOS.
* **Release Rule**: A version bump touches `Cargo.toml`, `Cargo.lock` (sync with `cargo test --release`), the `assemblyIdentity` version in `build.rs` (`X.Y.Z.0`), the version in the `README.md` and `AGENTS.md` headers, and a new `## [X.Y.Z] - YYYY-MM-DD` section in `CHANGELOG.md`. Pushing tag `vX.Y.Z` runs the release workflow, which fails early unless the tag, the `Cargo.toml` version, and the CHANGELOG section agree, then publishes a DRAFT GitHub Release whose notes are that CHANGELOG section.

---

## 3. Critical Alignment, DSP & FFmpeg Invariants

### 1. Never Force PAL Slowdown From Filename Tags
* In `PalMode::AutoDetect`, **ALWAYS** decode the AD track at native `1.0x` first and run `probe_speed_transfer` (landmark constellation prober).
* Never assume `[UK]` or shorter total duration implies a 25.0 fps PAL speedup; native-speed UK releases and shorter Theatrical Cuts run at `1.0x` (23.976 fps). Only apply PAL slowdown when `probe_speed_transfer` confirms a true ~1.0427x speed ratio or the user explicitly sets `--pal`.

* If the native `1.0x` alignment is already strong but its residual offset slope sits on a standard ratio (`25/23.976`, `25/24`, or an inverse), the AD is a tempo-only (pitch-preserved) transfer, not a native-speed track: see section 3.3.

### 2. Offset Sign Convention (`correlation` vs `warp`)
* `correlation.rs` defines `winner_offset = t_ad - t_vid`:
  * `offset > 0` (AD starts earlier / has extra intro) -> trim start (`-ss <offset>` after `-i`).
  * `offset < 0` (AD starts later) -> prepend silence (`adelay=<ms>|<ms>`).
* `warp.rs` defines lattice offsets as `t_vid - t_ad`, so `pipeline.rs` MUST pass `-winner_offset` as `offset_hint` into `warp.rs`. Inverting this sign causes false cut hallucinations and stalls.

### 3. Sample-Accurate PAL -> Film Conversion (`asetrate` vs `atempo`)
* A PAL speed-up that also moved the pitch (the common case) is restored with dynamic sample-rate clock restoration, never `atempo`. ffmpeg rounds `asetrate` to whole hertz (about 7 ppm, ~50 ms per 2 h at 44.1 kHz), so ALWAYS build the filters through `media::speed_correction_filters`, which expresses `input_sr / stretch` as an exact integer ratio: `asetrate=R,aresample=O,asetrate=<out_sr>` (44.1 kHz PAL -> 48 kHz is exactly `42336 / 48048`).
* Always probe the input sample rate first. Never hardcode `46033.966` or `42293.706`.
* **Exception -- pitch-preserved ADs**: when `probe_speed_transfer` reports `pitch_preserved` (native landmarks match strongly while the offset drifts along a standard ratio, so the frequencies were left untouched), correct with `atempo=1/ratio` only. A sample-rate change would drag the narrator about 73 cents flat. The flag is persisted as `pitch_preserved` in `sync_params.json` (`#[serde(default)]`, so older caches read `false`), and the analysis scratch file gets a `_tempo` suffix so it is never mixed up with an `asetrate` decode. Analysis and render MUST use the same correction.

### 4. Raw Bitstream Seeking & Subprocess Safety
* **Never repeatedly seek into raw bitstreams** (`.dts`, `.ac3`, `.eac3`, `.thd`, `.dtshd`) with FFmpeg `-ss`. Always pre-decode once to an 8 kHz mono analysis WAV (atomically via `_tmp.wav`) and slice in memory.
* **Always pass `-nostdin`** to FFmpeg so it never hangs waiting on terminal stdin.
* **Always pass `-rf64 auto`** when extracting 48 kHz WAV intermediates to avoid the 4 GB RIFF WAV truncation bug on movies longer than 3h06m.
* **Always use `run_cancellable_command`** (polling `try_wait` + `child.kill()` on cancel) so clicking **Cancel Sync** terminates active FFmpeg/mkvmerge jobs immediately and deletes partial outputs.

### 5. Strict 2.0 Stereo Downmixing & Loudnorm
* Whenever generating Stereo or Night Mode deliverables from a surround source (`channels >= 6`), ALWAYS apply the ITU-R BS.775 pan matrix and explicit `-ac 2 -ar 48000`:
  * Stereo AAC: `-af "pan=stereo|c0=c0+0.7071*c2+0.7071*c4|c1=c1+0.7071*c2+0.7071*c5,alimiter=level_in=1:level_out=0.98:limit=0.98" -ac 2 -c:a aac -b:a 256k -ar 48000`
  * Night Mode AAC: `-af "pan=stereo|c0=c0+0.7071*c2+0.7071*c4|c1=c1+0.7071*c2+0.7071*c5,loudnorm=I=-16:TP=-1.5:LRA=11" -ac 2 -c:a aac -b:a 256k -ar 48000`
* Remember `loudnorm` upsamples internally to 192 kHz -> 96 kHz unless `-ar 48000` is explicitly set after the filter chain.

### 6. Streaming Memory Discipline (`< 55 MB` RAM)
* Never allocate full-movie `f64` stereo waveform arrays for 3-hour features.
* Keep `warp.rs` rendering in 30-second streaming chunks (Catmull-Rom cubic interpolation) and `gap_fill.rs` reading reference audio via windowed random-access WAV I/O.

### 7. MKVPropEdit Track Selector Syntax & Chapters
* `--edit track:=<uid>` selects by 64-bit Matroska Track UID (`=`).
* `--edit track:@<n>` selects by 1-based Track Number (`@`). Never pair `@` with a Track UID.
```powershell
mkvextract "movie.mkv" chapters "chapters.xml"
mkvpropedit "movie.mkv" --chapters "chapters.xml"
```

### 8. Gap Filling Only Reaches Existing WAV Frames
* `fill_master_audio_gaps_windowed` clamps every gap to the length of the AD WAV. In single-offset mode the WAV ends where the AD ends, so an outro the AD never covered lies past the end of the file and would be silently skipped. `pipeline.rs` therefore calls `media::pad_wav_with_silence` (plain RIFF PCM only) to extend the WAV with digital silence up to the video length BEFORE filling, and logs a warning if the layout cannot be extended. Warp mode renders into a full-length buffer and never needed this.

### 9. AD-Only Recaps (Insertions)
* A recap in the AD correlates with the earlier scene it recaps, which makes the decoded path jump back in video time. `locate_insertions` (`src/dsp/insertions.rs`) confirms such spans from the waveform; `warp.rs` rewrites each as two points pinned to one video instant and skips the midpoint split for that boundary. The detection threshold is `max(discontinuity_threshold, 2.0 s)`.
* Render spans use an exclusive end of `ceil(vid_end * sr)` so two touching ranges never write the same output sample.

---

## 4. Pure ASCII Enforcement Rule
* **All Rust source files, Python asset scripts, YAML workflows, JSON/TOML configs, markdown documentation, comments, and console outputs MUST be 100% pure ASCII.**
* Never use Unicode checkmarks (use `[OK]`), cross marks (use `[X]`), em-dashes (use `--`), en-dashes (use `-`), Unicode bullets (use `*`), Unicode arrows (use `->` or `<-`), curly quotes (use `'` or `"`), mathematical symbols (use `+/-`, `*`, `pi`, `^2`), or box-drawing characters.
