# Changelog

All notable changes to **ADMaster** are documented in this file.

## [3.0.3] - 2026-12-09

### Fixed & Improved
* **Horizontal Scrolling in Text Log (`src/gpui_app/studio.rs`)**: Enabled unconstrained horizontal sizing with `with_width_from_item(longest_filtered_idx)`, replaced row `.truncate()` clipping with `.whitespace_nowrap()`, and added persistent vertical + horizontal scrollbars (`ScrollbarAxis::Both`, `ScrollbarMode::Always`) so long log lines never get cut off.
* **Blind Mode Long Filename Wrapping (`src/gpui_app/blind.rs`)**: Added `.min_w_0()` and `.overflow_hidden()` to Blind Mode banners (`"Sync complete for ..."`), progress cards, error alerts, and file-selection action buttons so long movie and AD filenames wrap cleanly inside their boxes.
* **High-Contrast / Blind Mode Button Hover & Contrast (`src/gpui_app/ui_widgets.rs`)**: Fixed `BtnKind::Secondary` hover background (previously using `pal.border`, which appeared pure white in High-Contrast Dark and near-black in High-Contrast Light) to use readable high-contrast slate hover fills with accent border highlights, and fixed selected Primary / `toggle_pill` text contrast in High-Contrast Light mode.
* **Refreshed Documentation (`README.md`)**: Rewrote the top half of `README.md` in plain, screen-reader-friendly English for everyday users while expanding the bottom half with complete technical, DSP, CLI, and build documentation.

---

## [3.0.2] - 2026-12-09

### Changed
* **One-Click FFmpeg & MKVToolNix Auto-Downloader (Windows, macOS, Linux)**: Added **Download FFmpeg** and **Download MKVToolNix** buttons in Settings -> Tools and Studio Workspace whenever those tools are missing, installing binaries into `<exe_dir>/ffmpeg/` and `<exe_dir>/mkvtoolnix/` (with writable config-folder fallback on read-only app bundles) and auto-discovering them immediately.
* **Accessible High-Contrast, Colorblind-Safe App Icon (`#133`) & Larger `32x32` Header Logo**: Redesigned the app icon and banner with bold blue/yellow audio waves on a black background with a crisp sky-blue border and white center focus dot for strong visibility with low vision and color blindness, and enlarged the top-left header icon to `32x32` without increasing header height.
* **Color-Coded Icons for Blind Mode & Simple Mode**: Added distinct, high-visibility color-coded icon badges for every action in both Blind Mode (tuned for both WCAG AAA High-Contrast Dark and High-Contrast Light themes) and Simple Mode (Movie, Audio, Start/Ready, Night Mode, MKV Merge, Spot-Check, Folder, Play Result, Reset).
* **Window Size, Multi-Monitor Position Memory & Reset to Defaults**: Updated the default window size to `1200x900`, added reliable multi-monitor + maximized window state persistence with safe off-screen centering fallback, and added a two-click **Reset to Defaults** button in Settings.
* **Monospace Filename Previews**: Rendered all filename and MKV track tag previews in monospace font across Settings and Studio Step 2.
* **Track-by-Track Multi-AD Processing**: When multiple Audio Description tracks are staged, ADMaster now finishes each track end-to-end (align -> save `sync_params.json` -> render & encode deliverables) before starting the next track, while still decoding the movie reference audio (`REF_8k.wav`) only once and freeing the 8 kHz reference buffer before each track's HQ render.
* **Channel-Aware MKV AD Track Tagging (`{channels}`)**: Replaced hardcoded `Stereo` in the default MKV AD track pattern with `AD, {channels}{tag_paren}` -- automatically detecting `Mono`, `Stereo`, `Surround 5.1`, `Surround 7.1`, etc. from actual probed audio channels (e.g. `AD, Surround 5.1 (US)`, `AD, Surround 5.1 (US 1)`, `AD, Surround 7.1 (UK)`, `AD, Mono`).
* **Token Button Tooltips**: Added hover tooltips explaining what every token produces across AD Output Filename Syntax, MKV AD Track Tagging Syntax, and Log Filename Syntax in Settings.
* **Container & Codec Icon Buttons in Settings**: Updated Settings -> Deliverables -> Container & Codec to use full-width grouped Lossy/Lossless waveform-badge format cards matching the Studio toolbar.
* **Slightly Larger Default Font**: Gently increased default UI scale (~1.07x) and default Live Log font size (`12.5px`) for more comfortable readability.
* **Cleaner Step 2 Button Label**: Removed redundant `+` prefix from `"Add Audio Tracks..."` (which already displays a `+` icon).
* **Settings Preview & Test Coverage**: Added Settings preview lines and unit tests asserting non-region and multichannel MKV AD track naming.

---

## [3.0.1] - 2026-12-09

### Fixed
* **Merge MKV Without Downmixing Main Audio**: `mux_final_mkv` now works even when **Convert Main Reference Audio** is off, preserving untouched original movie audio tracks alongside synced AD tracks and optional commentary tracks.
* **Pre-Flight Output Skip Detection**: Fixed pre-flight skip checking to resolve custom `ad_filename_pattern` filenames via `format_ad_filename(...)` and skip pre-flight when `Merge MKV` or runtime `{method}` / `{speed}` tokens are active.
* **Blind Mode Keyboard Shortcut Scoping**: Scoped single-key Blind Mode shortcuts (`O`, `A`, `S`, `P`, `R`, `T`, `L`, `F`, `+`, `-`, `F1`) to the `BlindWorkspace` key context so text fields in Settings are never intercepted.
* **Crisp Anti-Aliased App Icons**: Replaced raw `512px` SVG downsampling with `2048px -> Lanczos`-downsampled PNG assets (`icon_64.png`, `icon_128.png`, `icon_256.png`) selected by display size for sharp edges at 1x-2x DPI.
* **Windows Manifest Schema Compliance**: Added architecture-specific `<assemblyIdentity>` and `language="*"` on `Microsoft.Windows.Common-Controls` v6 in `build.rs` (passes `mt.exe -validate_manifest` with exit code 0).
* **Linux CI Linking**: Added `libxkbcommon-x11-dev`, `libxcb1-dev`, and `libfreetype6-dev` to `.github/workflows/release.yml` so `gpui-fast` links cleanly on Ubuntu runners.

### Added
* **In-App 8-Second Spot-Check Audio Preview Player**: Added **Play AD** / **Movie** / **Stop** preview buttons on every Spot-Check row (`t - 1.5s`, 8s stereo via FFmpeg + `rodio` / `paplay`) for instant A/B verification inside ADMaster.
* **Centered v2.0.4-Parity About Screen**: Restored horizontal and vertical centering, hero version badge, full specification table (clickable GitHub link + Copy, OS/arch, License + View Notices jump, Alignment, Mastering, Accessibility, clickable Powered By links, Config File + Reveal), full Credits & MIT Licenses cards with project page links, collapsible full `LICENSE` notice viewer, and Open GitHub / Settings / Back to Workspace footer.
* **Live Step 2 MKV Track Tag Badges**: Staged AD rows now preview the exact resolved `MKV: <tag>` name live as labels or syntax change.
* **Simple Mode MKV Merge Toggle**: Added **"Save inside a ready-to-play MKV movie"** toggle directly in Simple Mode.
* **CLI Parity Flags**: Added `--no-commentary` and `--mkv-ad-pattern <PAT>` to `admaster-cli`.
* **Faster Dev DSP Tests**: Added `[profile.dev.package]` `opt-level = 2` for `rustfft`, `rayon`, and `num-complex`.

---

## [3.0.0] - 2026-12-09

### Major Architecture & GPU UI Migration (`gpui-fast`)
* **Replaced `egui` / `eframe` with `gpui-fast` (`gpui-kit = "=0.13.0"`)**: Rebuilt the entire desktop studio on a GPU-accelerated retained/immediate hybrid engine (`src/gpui_app/`) backed by a shared pure-Rust view model (`src/ui_model.rs`) while keeping headless `admaster-cli` 100% GUI-free (`--no-default-features`).
* **Three Dedicated Workspace Modes (`--mode studio|simple|blind` or `Ctrl+Alt+B`)**:
  * **Studio Mode (`src/gpui_app/studio.rs`, `charts.rs`)**: Responsive `Compact` (`< 900px`), `Regular` (`900..=1400px`), and `Wide` (`> 1400px`) layouts with GPU `canvas` Movie Structure Map & Alignment Offset Curve, linked vertical hover crosshairs with live offset/confidence/segment readouts, Spot-Check checklist, Output Files Ready with Reveal/Open, and virtualized `uniform_list` Live Text Log with search, filters, and Auto-scroll.
  * **Simple Mode (`src/gpui_app/simple.rs`)**: Streamlined big-button wizard (`>= 96px` controls) with automatic sibling AD discovery, a single Night Mode toggle, `ProgressCircle` with spoken ETA, and Play Result / Open Folder actions.
  * **Blind Mode (`src/gpui_app/blind.rs`, `speech.rs`)**: Zero-vision keyboard + voice + audio workflow featuring WCAG AAA 7:1 high-contrast mirror (`>= 24pt` text), AccessKit `LiveRegion` announcements, OS TTS voice feedback, synthesized `rodio` rising progress chimes (earcons), first-launch screen-reader detection banner, and single-key workflow shortcuts (`O`, `A`, `S`, `P`, `R`, `T`, `L`, `F`, `+`, `-`, `F1`, double-`Esc` cancel).
* **Refined Command Ribbon Top Bar & Format Select Box**:
  * Single-row top chrome with full-color `ADMaster` app logo (`img()` RGBA rendering), **Mode Dropdown** (`Studio Mode`, `Simple Mode`, `Blind Mode`), `Open Movie...`, compact `Cancel` during active jobs, and icon-only Theme / Settings / About utilities.
  * Clean single-line Studio Control Strip with **Match** & **Speed** dropdown select boxes, auto-collapsing **Deliverables** (`inline` chips at `>= 1080px`, `Options (N)` popover below `1080px`), and a **Format Select Box** featuring custom color-coded Square-Tag audio format icons (`M4A`, `WAV`, `W64`, `FLAC`, `MP3`, `AC3`, `EAC3`, `OPUS`) organized into **Delivery**, **Lossless**, and **Broadcast** groups with an integrated bitrate picker.
  * Moved the 4-stage stepper (`Stage -> Sync -> Review -> Done`) into the bottom status footer with Lucide stage icons and check icons (removing `[OK]` text) and fixed stage state so running jobs stay on `Sync` until finished.
  * Added **Start Over** in Studio setup and post-run headers; temporarily removed incomplete Batch Mode UI entry points until batch workflows are redesigned.

### MKV Multiplexing, AD Track Tagging & Commentary Support
* **Automatic MKV AD Track Tagging (`src/config.rs`, `src/media.rs`, `src/pipeline.rs`)**:
  * Detects country (`US`, `UK`) and `New` / `New Description` tokens from AD track labels and filenames, automatically naming multiplexed MKV tracks:
    * Single US track (without New): `AD, Stereo (US)`
    * Single UK track (without New): `AD, Stereo (UK)`
    * Tracks with New / New Description: `AD, Stereo (US New)` / `AD, Stereo (UK New)`
    * Multiple tracks in the same country without New: `AD, Stereo (US 1)`, `AD, Stereo (US 2)`
  * Added configurable `mkv_ad_track_pattern` syntax (default `"AD, Stereo{tag_paren}"`) with presets, token insertion (`{tag_paren}`, `{tag}`, `{country}`, `{new}`, `{num}`, `{index}`, `{label}`), live multi-scenario preview, and unit tests (`test_mkv_ad_track_tagging`).
* **Include Commentary Tracks (On by Default)**:
  * Added `include_commentary: bool` (default `true`) and updated `mux_final_mkv` to inspect `mkvmerge -J` `flag_commentary` / `"commentary"` track names and preserve existing commentary audio streams in multiplexed MKV outputs.
* **Custom Deliverable Path Lookup in MKV Muxing**:
  * `pipeline.rs` now pulls the actual rendered Stereo deliverable path from `res.deliverables` rather than assuming the default filename pattern.

### Settings Reorganization & Text Log Customization
* **8 Focused Settings Categories (`src/ui_model.rs`, `src/gpui_app/settings.rs`)**:
  * Reorganized Settings into **Alignment & Warping**, **Format & Encoding**, **Output Naming & AD Tags**, **MKV & Commentary**, **Tools & Folders**, **Text Log & Session Logs**, **UI, Theme & Scratch**, and **Voice & Audio Cues**.
  * Restored fine-stepping `-`/`+` controls for Anchors, Min Confidence, Crossfade, Discontinuity Cut Threshold, CPU Threads, Night Mode LUFS & True Peak Ceiling (`target_tp`), `ref_stream` input with `Auto` clear, `Preview Test Render` duration pills, resolved tool paths with `Auto`/`Use Default`/`Use MKV Folder` clear buttons, `--clean-scratch`, `Debug Mode`, and full resolved log path previews.
* **Text Log Font & Sizing + Layout Fix**:
  * Added configurable `log_font_family` (defaulting to `Consolas` on Windows and `monospace` on macOS/Linux) and `log_font_size` (`9pt - 20pt`, default `11.5pt`) in **Text Log & Session Logs**.
  * Fixed the `Text Log` tab height collapse below `1400px` by removing the nested outer scroll container around `uniform_list` and assigning fixed uniform row heights.

### Windows Platform & Build Fixes
* **ComCtl32 v6 Application Manifest (`build.rs`)**: Embedded `RT_MANIFEST` (ID `1`) declaring `Microsoft.Windows.Common-Controls` `6.0.0.0`, `PerMonitorV2` DPI awareness, and `SegmentHeap` alongside the application icon (passing `/MANIFEST:NO` on MSVC) to fix `TaskDialogIndirect` entry-point startup errors on Windows.
* **Native OS Window Title & Full-Color App Icon**: Configured `TitlebarOptions::title`, `window.set_window_title(...)`, and `app_id: Some("admaster")`, and switched `app_logo_svg` from monochrome `svg()` to full-color RGBA `img(APP_ICON_SVG_PATH)`.

---

## [2.0.5] - 2026-12-08
* Fixed Windows **Reveal** button in Output Files Ready so Explorer selects the actual output file rather than falling back to Documents.

## [2.0.4] - 2026-12-08
* Fixed all-channel mono folddown during surround analysis, added customizable AD output filename syntax (`ad_filename_pattern`), and added non-overwriting `-1`, `-2` suffixing for existing session log files.

## [2.0.3] - 2026-12-07
* Improved acoustic cut-point pinpointing, seamless Master Audio gap fills, calibrated confidence reporting, folder staging, and UI polish.

## [2.0.2] - 2026-12-06
* Added configurable output formats (`M4A`, `WAV`, `W64`, `FLAC`, `MP3`, `AC3`, `EAC3`, `Opus`) and stereo / 5.1 surround bitrates.
