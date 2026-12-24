<img width="1672" height="500" alt="ADMaster banner showing interlocking blue and yellow audio waves on a dark background" src="assets/banner.png" />

# ADMaster

**ADMaster** (`v3.0.4`) is a free desktop app for Windows, macOS, and Linux that lines up Audio Description (AD) tracks with your movie files and optionally combines them into one ready-to-play MKV video.

Audio Description tracks often start a few seconds early or late, play at a slightly different speed (such as European PAL television speed versus standard film speed), or come from a slightly different edition of a movie with extra or shortened scenes. ADMaster listens to the background music and sound effects in both files, lines them up automatically, smoothly fills in any missing scenes from the movie's own soundtrack, and saves clean audio files or a finished MKV movie.

## Three Ways to Use ADMaster

You can switch between three built-in modes at any time from the top bar or by pressing `Ctrl+Alt+B`.

### Studio Mode

Studio Mode gives you the full workspace with complete control over every option.

* Organized top toolbar with grouped menus for output audio formats, sync method, speed detection, and output options.
* Interactive movie timeline and alignment chart showing where any cuts or filled gaps occurred.
* Built-in 8-second Spot-Check audio preview buttons (**Play AD** and **Movie**) so you can listen to tricky spots right inside the app without opening a media player.
* Searchable, filterable live text log with horizontal and vertical scrolling and customizable font settings.
* One-click **Start Over** button when you are ready for your next movie.

### Simple Mode

Simple Mode is designed for fast, everyday syncing with large, easy-to-read, color-coded buttons.

* Pick your movie and ADMaster automatically checks the same folder for matching Audio Description files.
* Simple toggles for **Night Mode** and **Save inside a ready-to-play MKV movie**.
* Clear circular progress indicator with estimated time remaining.
* One-click **Play Result** and **Open Folder** buttons when finished.

### Blind Mode

Blind Mode is designed from the ground up for screen-reader users, low-vision users, and zero-vision keyboard operation.

* Native screen-reader support with live status announcements and a first-launch screen-reader prompt.
* Built-in spoken progress updates and rising audio chimes as each stage progresses.
* High-contrast Dark and Light themes with extra-large text, color-coded high-visibility icons, and clean text wrapping for long movie filenames.
* Single-key shortcuts that stay active throughout the Blind Mode workflow:
  * `O`: Choose a movie file.
  * `A`: Choose one or more Audio Description files.
  * `S`: Start syncing.
  * `Esc` pressed twice: Cancel an active sync safely.
  * `P`: Speak current progress and time remaining.
  * `R`: Repeat the finished sync summary and result.
  * `T`: Speak and copy the next suggested spot-check timestamp.
  * `L`: Read recent log lines aloud.
  * `F`: Open the output folder.
  * `+` and `-`: Adjust built-in speech speed.
  * `F1`: Speak the full list of Blind Mode shortcuts.
  * `Ctrl+Alt+B`: Switch into or out of Blind Mode from anywhere in the app.

## Getting Started

### Step 1: Download ADMaster

Download the package for your operating system from the [ADMaster Releases page on GitHub](https://github.com/torrq/ADMaster/releases):

| Operating System | Architecture / Requirement | Direct Download | How to Run |
| :--- | :--- | :--- | :--- |
| **Windows** | 64-bit (`x86_64`) | [Download for Windows (.zip)](https://github.com/torrq/ADMaster/releases/latest/download/admaster-windows-x86_64.zip) | Extract the zip and run `admaster.exe` |
| **macOS** | Universal (Apple Silicon & Intel, macOS 11+) | [Download for macOS (.zip)](https://github.com/torrq/ADMaster/releases/latest/download/admaster-macos-universal.zip) | Extract the zip and open `ADMaster.app` |
| **Linux** | 64-bit (`x86_64`, glibc 2.28 or newer) | [Download for Linux (.tar.gz)](https://github.com/torrq/ADMaster/releases/latest/download/admaster-linux-x86_64.tar.gz) | Extract the archive and run `./admaster` |

Each package includes both the desktop app (`admaster`) and the standalone command-line tool (`admaster-cli`). You can also verify file integrity with [SHA256SUMS.txt](https://github.com/torrq/ADMaster/releases/latest/download/SHA256SUMS.txt).

### Step 2: Set Up FFmpeg and MKVToolNix in One Click

ADMaster uses **FFmpeg** to read and encode audio and **MKVToolNix** to create finished MKV movies.

* If you already have them installed, ADMaster detects them automatically.
* If either tool is missing, ADMaster shows **Download FFmpeg** and **Download MKVToolNix** buttons right in the workspace and in **Settings -> Tools**.
* Clicking a download button fetches the official binaries for Windows, macOS, or Linux, places them neatly in `ffmpeg` and `mkvtoolnix` folders next to ADMaster, and activates them immediately.

### Step 3: Sync Your First Movie

1. Open ADMaster and choose your reference movie file (or drag and drop it into the window).
2. Add one or more Audio Description audio files. When multiple tracks are added, ADMaster finishes each track completely and writes its files right away before moving on to the next one.
3. Click **Start Sync**.
4. When finished, use the **Play AD** and **Movie** spot-check buttons to verify any detected cuts or filled gaps, or click **Open Folder** / **Reveal** to jump straight to your saved files.

## Key Features for Everyday Use

* **Automatic Speed Detection**: Detects whether an Audio Description track runs at European 25 fps PAL speed or standard 23.976 fps film speed by listening to the audio rather than guessing from filenames.
* **Handles Different Movie Editions**: Aligns theatrical versus extended cuts, differing studio logos, and edited scenes, smoothly splicing in matching audio from the movie whenever a scene is missing from the AD track.
* **Ready-to-Play MKV Output**: Preserves your movie's original surround audio untouched (even if you do not convert the main audio), keeps director and cast commentary tracks by default, marks AD tracks with the proper Visual Impaired flag, and automatically labels tracks with their detected channel layout and region (for example: `AD, Stereo (US)`, `AD, Stereo (UK)`, `AD, Stereo (US New)`, `AD, Surround 5.1 (US)`, or `AD, Surround 7.1 (UK)`).
* **Night Mode Audio**: Optionally produces a loudness-balanced Night Mode stereo track so quiet narration is clear while loud action scenes stay comfortable for headphones or late-night viewing.
* **Flexible Audio Formats**: Choose from `M4A (AAC)`, `WAV`, `W64`, `FLAC`, `MP3`, `AC3`, `EAC3`, and `Opus`, with customizable stereo and surround bitrates and customizable output filename patterns with hover tooltips and monospace previews.
* **Remembers Your Window Setup**: Opens at a comfortable `1200x900` default size, remembers your window size, monitor position, and maximized state across restarts, and includes a two-click **Reset to Defaults** button in Settings.

---

## Technical Documentation

The sections below provide exact architectural, DSP, command-line, and build details for developers and advanced users.

### Binaries and Workspace Architecture

| Binary / Path | Purpose |
| :--- | :--- |
| **`admaster` / `admaster.exe`** | Pure-Rust GPU-accelerated desktop studio built on `gpui-fast` (`gpui-kit` / `gpui-component`) with responsive `Compact` / `Regular` / `Wide` layouts, Studio / Simple / Blind modes, AccessKit accessibility tree + live regions, non-blocking OS TTS + `rodio` earcons, `ffprobe` stream selector (`Match Against`), GPU canvas Movie Structure Map & Alignment Offset Curve, in-app 8-second FFmpeg + `rodio`/`paplay` Spot-Check A/B player, horizontally + vertically scrollable virtualized `uniform_list` Live Log, and cross-platform FFmpeg/MKVToolNix auto-downloader. |
| **`admaster-cli` / `admaster-cli.exe`** | Zero-GUI headless CLI (`--no-default-features`) for single-movie folders, multi-movie `--batch` queues, and explicit `--ref` / `--ad` file pairs with dual-meter terminal progress and `--json` machine-readable reporting. |
| **`src/ui_model.rs`** | Shared pure-Rust view model (`JobUiModel`, ETA invariants, `TrackStory`, `SpotCheckItem`, spoken formatting, drag-and-drop staging, platform Reveal/Open) shared identically across Studio, Simple, and Blind views. |
| **`src/dsp/`** | Pure-Rust acoustic alignment, time-warping, and gap-filling engine adapted from ADSync, executing in `< 55 MB` peak RAM even on 3.5-hour features. |
| **`assets/icon.svg` & `scripts/`** | High-contrast, colorblind-safe vector app icon (`#000000` background, `#38BDF8` border, `#60A5FA` + `#FDE047` audio waves, `#FFFFFF` center node) compiled by `scripts/render_icon.py` and `scripts/render_banner.py` into multi-size `.ico`, `.icns`, Lanczos-downsampled HiDPI PNGs (`32`/`64`/`128`/`256`), and `assets/banner.png`. |

### Core DSP and Mastering Pipeline

1. **Atomic Pre-Decoding & Bitstream Safety (`src/media.rs`)**:
   Never seeks repeatedly into raw compressed bitstreams (`.dts`, `.ac3`, `.eac3`, `.thd`, `.dtshd`). Pre-decodes once atomically (`_tmp.wav` -> `os::rename`) to 8 kHz mono analysis WAVs with all-channel folddown (falling back to `c0` only if anti-phase stereo cancels to silence). Always passes `-nostdin` and `-rf64 auto` (avoiding the 4 GB RIFF WAV truncation limit beyond 3h06m), and runs every FFmpeg / `mkvmerge` subprocess through `run_cancellable_command` with live `-progress pipe:1` / `Progress: N%` parsing, instant `child.kill()` on cancel, and partial file cleanup.
2. **3-Band Narration Speech Suppression (`src/dsp/filters.rs`)**:
   4th-order zero-phase Butterworth SOS `filtfilt` cascade splits audio into Low (`< 250 Hz`, weight `1.0`), Mid/Speech (`250 - 1200 Hz`, weight `0.2`), and High (`> 1200 Hz`, weight `0.8`), attenuating narrator dialogue so correlation locks onto score and sound effects.
3. **Automatic STFT Landmark Constellation PAL Speed Prober (`src/dsp/fingerprint.rs`)**:
   In `PalMode::AutoDetect`, always decodes at native `1.0x` first (never inferring PAL from `[UK]` tags or shorter duration). `probe_speed_transfer` extracts STFT spectral peak constellation pairs with 70th-percentile peak flooring and performs single-pass `O(n_matches)` bucket histogram matching at `1.0x` (`23.976 fps`) and the standard transfer ratios (`1.042709x` / `25.0 fps`, `25/24`, and their inverses). A PAL speed-up that also moved the pitch is restored with dynamic sample-rate clock restoration, built by `media::speed_correction_filters` as an exact integer ratio (`asetrate=R,aresample=O,asetrate=out`; ffmpeg rounds a fractional `asetrate` to whole hertz, which drifts ~50 ms per 2 h at 44.1 kHz) from the actual input sample rate. When the native alignment is already strong but its offset drifts along a standard ratio (>= 70% of matches within 1 s of the line over >= 120 s), the AD is a pitch-corrected tempo-only transfer and is corrected with `atempo=1/ratio` instead, so the narrator keeps its original pitch (`pitch_preserved` in `sync_params.json`).
4. **100-Anchor Packed SIMD FFT Cross-Correlation (`src/dsp/correlation.rs`)**:
   Evaluates 100 anchors across `5%..88%` of the timeline in parallel via `rayon` using thread-local cached 5-smooth `f32` SIMD FFTs (`rustfft`) with 2-real-in-1 Hermitian packing and parabolic sub-sample peak interpolation. Defines `winner_offset = t_ad - t_vid` (`> 0` trims start via post-input `-ss`; `< 0` prepends silence via `adelay`).
5. **Second-Order Viterbi Lattice & Monotone PCHIP Streaming Warp (`src/dsp/warp.rs`)**:
   When non-linear drift or scene cuts are detected (or `--force-warp` is set), receives `offset_hint = -winner_offset` (`t_vid - t_ad`), pre-computes 4 kHz 3-band signals, runs fingerprint-guided tight interior search + second-order Viterbi candidate lattice DP, filters micro-blip spurs, nudges cut boundaries into narrator silence windows, fits strictly monotone Fritsch-Carlson PCHIP cubic splines, and renders the 48 kHz warped audio in 30-second streaming chunks via 4-point Catmull-Rom cubic interpolation (`< 35 MB` peak RAM). AD-only recaps (a "previously on..." block the video does not have) are confirmed against the waveform by `src/dsp/insertions.rs` and dropped from the render instead of being matched to the earlier scene they recap.
6. **Windowed Reference Master Audio Gap Filling (`src/dsp/gap_fill.rs`)**:
   Detects timeline voids `>= 0.25 s` from spline endpoint offset discontinuities and splices level-matched (`-2.0 dB` RMS capped) reference soundtrack audio across each void using `50 ms` equal-power cosine crossfades via windowed random-access WAV reads (`< 15 MB` peak RAM). In single-offset mode an outro the AD never covered (the AD ends before the video) is handled by first padding the rendered WAV with silence to the video length, so the same void filling applies to the intro and the outro.
7. **Track-by-Track Orchestration, BS.775 Downmix, EBU R128 & MKV Muxing (`src/pipeline.rs`)**:
   * Decodes the movie 8 kHz reference once lazily, then processes each staged AD track end-to-end (align -> free 8 kHz ref buffer -> persist `sync_params.json` -> render & encode deliverables) before starting the next track.
   * **ITU-R BS.775 2.0 Stereo Downmix** (applied whenever surround `channels >= 6`):
     * Stereo: `-af "pan=stereo|c0=c0+0.7071*c2+0.7071*c4|c1=c1+0.7071*c2+0.7071*c5,alimiter=level_in=1:level_out=0.98:limit=0.98" -ac 2 -ar 48000`
     * Night Mode: `-af "pan=stereo|c0=c0+0.7071*c2+0.7071*c4|c1=c1+0.7071*c2+0.7071*c5,loudnorm=I=-16:TP=-1.5:LRA=11" -ac 2 -ar 48000`
   * **MKV Multiplexing (`mkvmerge`)**: Preserves original surround audio when `--convert-main` is disabled, inspects `mkvmerge -J` to retain commentary tracks (`flag_commentary` / `"commentary"` name, toggleable via `--no-commentary`), probes actual deliverable channel counts (`Mono`, `Stereo`, `Surround 5.1`, `Surround 7.1`, etc.) to resolve `mkv_ad_track_pattern` (default `AD, {channels}{tag_paren}`), and sets Matroska `flag-visual-impaired` metadata.

### Command-Line Interface (`admaster-cli`)

```powershell
# 1. Auto-discover source/ and tosync/ inside a movie folder and also convert Main Audio:
admaster-cli "F:\uploads\queue\Movie1" --convert-main

# 2. Batch-process all movie subdirectories inside a parent queue directory:
admaster-cli "F:\uploads\queue" --batch --convert-main

# 3. Sync explicit reference and AD track files directly and mux a final MKV:
admaster-cli --ref "F:\Master.mkv" --ad "F:\Track_UK_AD.m4a" --mux

# 4. Select a specific reference audio stream and force Time-Warp alignment:
admaster-cli --ref "F:\Master.mkv" --ref-stream 0:a:1 --ad "F:\Track_AD.mp3" --force-warp --no-pal

# 5. Fast uncompressed 48kHz stereo WAV test pass (skip Night Mode loudnorm):
admaster-cli "F:\uploads\queue\Movie1" --wav --no-night

# 6. Render a 180-second preview MKV with custom MKV track tag and log templates:
admaster-cli "F:\uploads\queue\Movie1" --preview 180 --mux --mkv-ad-pattern "AD, {channels}{tag_paren}" --log-pattern "{mkv}_sync_{date}.log"
```

Run `admaster-cli --help` for the complete list of flags (`--format`, `--bitrate`, `--surround-bitrate`, `--anchors`, `--min-confidence`, `--offset-only`, `--force-warp`, `--pal`, `--no-pal`, `--no-speed-detect`, `--no-multiband`, `--no-gap-fill`, `--stereo-only`, `--no-night`, `--no-commentary`, `--mkv-ad-pattern`, `--target-i`, `--target-tp`, `--threads`, `--clean-scratch`, `--keep-scratch`, `--log-dir`, `--log-pattern`, `--no-log-to-file`, `--no-render`, `--json`).

### Building from Source

Requires Rust stable (`2021` edition). All three release checks below match `.github/workflows/release.yml` (Windows `x86_64`, Linux `x86_64` glibc 2.28+ via `cargo-zigbuild`, macOS Universal `arm64 + x86_64`):

```powershell
# Run release unit tests (PCHIP monotonicity, packed FFT correlation, Viterbi warp, MKV tagging, log tokens):
cargo test --release --locked

# Build optimized release binaries (admaster + admaster-cli):
cargo build --release --locked --bins

# Verify headless CLI build without GUI dependencies:
cargo check --release --locked --no-default-features --bin admaster-cli
```

### Credits, Acknowledgments, and Open-Source Software

ADMaster stands on the shoulders of outstanding open-source audio, video, and Rust projects:

#### Core Alignment and Media Engines
* **[ADSync](https://github.com/JohnnyTheCoder1/ADSync)** by **Anilo ([JohnnyTheCoder1](https://github.com/JohnnyTheCoder1))** (*MIT License -- Copyright (c) 2026 Anilo*) -- Foundational non-linear Audio Description alignment architecture adapted into ADMaster's Rust DSP pipeline (`src/dsp/`).
* **[FFmpeg](https://github.com/FFmpeg/FFmpeg)** by **The FFmpeg Developers** (*LGPLv2.1+ / GPLv2+*) -- External media engine for stream probing (`ffprobe`), decoding, `asetrate` PAL conversion, ITU-R BS.775 downmixing, EBU R128 `loudnorm`, and encoding.
* **[MKVToolNix](https://github.com/mbunkus/mkvtoolnix)** by **[Moritz Bunkus](https://github.com/mbunkus)** (*GPLv2*) -- External Matroska toolkit (`mkvmerge`, `mkvpropedit`, `mkvextract`) for MKV multiplexing, visual-impaired/commentary flagging, and chapters.

#### Rust GUI, Accessibility, and DSP Ecosystem
* **[GPUI / GPUI-Fast & GPUI Kit](https://github.com/longbridge/gpui-component)** (*Apache-2.0*) -- GPU-accelerated pure-Rust UI framework and component library.
* **[AccessKit](https://github.com/AccessKit/accesskit)** (*MIT / Apache-2.0*) -- Native cross-platform screen-reader accessibility tree and live regions.
* **[Lucide Icons](https://lucide.dev)** (*ISC*) -- Vector iconography across toolbars, indicators, and settings.
* **[rodio](https://github.com/RustAudio/rodio)** & **[tts-rs](https://github.com/ndarilek/tts-rs)** (*MIT / Apache-2.0*) -- Spot-Check audio playback, synthesized progress earcons, and OS text-to-speech.
* **[RustFFT](https://github.com/ejmahler/RustFFT)** by **[Elliott Mahler (ejmahler)](https://github.com/ejmahler)** (*MIT / Apache-2.0*) -- SIMD-accelerated Fast Fourier Transform library.
* **[Rayon](https://github.com/rayon-rs/rayon)** by **[Niko Matsakis](https://github.com/nikomatsakis) & [Josh Stone](https://github.com/cuviper)** (*MIT / Apache-2.0*) -- Work-stealing data parallelism.
* **[rfd (Rusty File Dialog)](https://github.com/PolyMeilex/rfd)** by **[PolyMeilex](https://github.com/PolyMeilex)** (*MIT*) -- Native cross-platform file and folder dialogs.
* **[Crossbeam](https://github.com/crossbeam-rs/crossbeam)**, **[Serde](https://github.com/serde-rs/serde)**, **[toml-rs](https://github.com/toml-rs/toml)**, **[Chrono](https://github.com/chronotope/chrono)**, and **[directories-rs](https://github.com/dirs-dev/directories-rs)** (*MIT / Apache-2.0*).

### License and Third-Party Notices

**ADMaster** is Copyright (c) 2026 **torrq** and licensed under the [MIT License](LICENSE).

Portions of the non-linear audio alignment pipeline in `src/dsp/` are adapted from **[ADSync](https://github.com/JohnnyTheCoder1/ADSync)**, Copyright (c) 2026 **Anilo ([JohnnyTheCoder1](https://github.com/JohnnyTheCoder1))**, licensed under the [MIT License](LICENSE). Full copyright and permission notices are included in [`LICENSE`](LICENSE) and in the application's **About** screen.
