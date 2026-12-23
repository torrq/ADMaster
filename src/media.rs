use crate::config::AppConfig;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

///ITU-R BS.775 True 2.0 stereo downmix matrix for 5.1/7.1 sources
pub const PAN_STEREO_BS775: &str =
    "pan=stereo|c0=c0+0.7071*c2+0.7071*c4|c1=c1+0.7071*c2+0.7071*c5";

#[derive(Debug, Clone)]
pub struct ToolPaths {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub mkvmerge: Option<PathBuf>,
    pub mkvpropedit: Option<PathBuf>,
    pub mkvextract: Option<PathBuf>,
}

impl ToolPaths {
    pub fn discover(cfg: &AppConfig) -> Self {
        let common_dirs = &[
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/opt/local/bin",
            "/usr/bin",
            "/snap/bin",
        ];
        let ffmpeg = find_tool(&cfg.ffmpeg_path, "ffmpeg", common_dirs);
        let ffprobe = if !cfg.ffprobe_path.is_empty() && Path::new(&cfg.ffprobe_path).exists() {
            PathBuf::from(&cfg.ffprobe_path)
        } else if let Some(parent) = ffmpeg.parent() {
            let sibling = parent.join(exe_name("ffprobe"));
            if sibling.exists() {
                sibling
            } else {
                find_tool("", "ffprobe", common_dirs)
            }
        } else {
            find_tool("", "ffprobe", common_dirs)
        };

        let mkv_dirs = mkv_search_dirs();
        let mkv_dir_refs: Vec<&str> = mkv_dirs.iter().map(|s| s.as_str()).collect();
        let mkvmerge = find_optional_tool(&cfg.mkvmerge_path, "mkvmerge", &mkv_dir_refs);
        let mkvpropedit = find_optional_tool(&cfg.mkvpropedit_path, "mkvpropedit", &mkv_dir_refs);
        let mkvextract = find_optional_tool(&cfg.mkvextract_path, "mkvextract", &mkv_dir_refs);

        Self {
            ffmpeg,
            ffprobe,
            mkvmerge,
            mkvpropedit,
            mkvextract,
        }
    }

    pub fn has_ffmpeg_and_ffprobe(&self) -> bool {
        self.ffmpeg.exists() && self.ffprobe.exists()
    }

    pub fn has_mkvtoolnix(&self) -> bool {
        self.mkvmerge.as_ref().map(|p| p.exists()).unwrap_or(false)
    }
}

fn mkv_search_dirs() -> Vec<String> {
    let mut dirs = vec![
        r"C:\Program Files\MKVToolNix".to_string(),
        r"C:\Program Files (x86)\MKVToolNix".to_string(),
        "/Applications/MKVToolNix.app/Contents/MacOS".to_string(),
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".to_string(),
        "/opt/local/bin".to_string(),
        "/usr/bin".to_string(),
        "/snap/bin".to_string(),
    ];
    // Official macOS MKVToolNix bundles are often named /Applications/MKVToolNix-XX.0.app
    if let Ok(entries) = fs::read_dir("/Applications") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(s) = name.to_str() {
                if s.starts_with("MKVToolNix") && s.ends_with(".app") {
                    let macos_bin = entry.path().join("Contents").join("MacOS");
                    if macos_bin.is_dir() {
                        dirs.push(macos_bin.to_string_lossy().to_string());
                    }
                }
            }
        }
    }
    dirs
}

fn exe_name(base: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{}.exe", base)
    } else {
        base.to_string()
    }
}

fn candidate_bin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            dirs.push(p.join("ffmpeg"));
            dirs.push(p.join("mkvtoolnix"));
            dirs.push(
                p.join("mkvtoolnix")
                    .join("MKVToolNix.app")
                    .join("Contents")
                    .join("MacOS"),
            );
            dirs.push(p.join("bin"));
            dirs.push(p.to_path_buf());
            if let Some(gp) = p.parent().and_then(|x| x.parent()) {
                dirs.push(gp.join("bin"));
            }
        }
    }
    if let Some(cfg_dir) = AppConfig::config_file_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let tools_dir = cfg_dir.join("tools");
        dirs.push(tools_dir.join("ffmpeg"));
        dirs.push(tools_dir.join("mkvtoolnix"));
        dirs.push(
            tools_dir
                .join("mkvtoolnix")
                .join("MKVToolNix.app")
                .join("Contents")
                .join("MacOS"),
        );
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("ffmpeg"));
        dirs.push(cwd.join("mkvtoolnix"));
        dirs.push(cwd.join("bin"));
    }
    dirs
}

fn which_in_path(exe: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let full = dir.join(exe);
        if full.is_file() {
            return Some(full);
        }
    }
    None
}

fn find_tool(custom: &str, name: &str, extra_dirs: &[&str]) -> PathBuf {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.exists() {
            return p;
        }
    }
    let exe = exe_name(name);
    for d in candidate_bin_dirs() {
        let cand = d.join(&exe);
        if cand.exists() {
            return cand;
        }
    }
    for &ed in extra_dirs {
        let cand = PathBuf::from(ed).join(&exe);
        if cand.exists() {
            return cand;
        }
    }
    if let Some(found) = which_in_path(&exe) {
        return found;
    }
    PathBuf::from(exe)
}

fn find_optional_tool(custom: &str, name: &str, extra_dirs: &[&str]) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.exists() {
            return Some(p);
        }
    }
    let exe = exe_name(name);
    for d in candidate_bin_dirs() {
        let cand = d.join(&exe);
        if cand.exists() {
            return Some(cand);
        }
    }
    for &ed in extra_dirs {
        let cand = PathBuf::from(ed).join(&exe);
        if cand.exists() {
            return Some(cand);
        }
    }
    which_in_path(&exe)
}

pub fn apply_no_window(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

/// Formats stream selector into `(ffprobe_selector, ffmpeg_map_selector)`.
pub fn format_stream_selector(stream_str: &str) -> (String, String) {
    let s = stream_str.trim().to_ascii_lowercase();
    if s.is_empty() {
        return ("a:0".to_string(), "0:a:0".to_string());
    }
    let stripped = s.strip_prefix("0:").unwrap_or(&s);
    if stripped.starts_with("a:") {
        (stripped.to_string(), format!("0:{}", stripped))
    } else if stripped.chars().all(|c| c.is_ascii_digit()) {
        (format!("a:{}", stripped), format!("0:a:{}", stripped))
    } else {
        (stripped.to_string(), format!("0:{}", stripped))
    }
}

#[derive(Debug, Clone)]
pub struct AudioStreamInfo {
    pub duration: f64,
    pub channels: u32,
    pub sample_rate: u32,
}

#[derive(Debug, Clone)]
pub struct AudioStreamSummary {
    pub selector: String,       // e.g. "0:a:0"
    pub compact_label: String,  // e.g. "#1 English 5.1 (6ch) EAC3 (Default)"
    pub detail_tooltip: String, // Full metadata on hover
    pub is_default: bool,
}

#[derive(Deserialize)]
struct FfprobeStreamListOutput {
    streams: Option<Vec<FfprobeDetailedStream>>,
}

#[derive(Deserialize)]
struct FfprobeDetailedStream {
    codec_name: Option<String>,
    profile: Option<String>,
    channels: Option<u32>,
    channel_layout: Option<String>,
    sample_rate: Option<String>,
    tags: Option<std::collections::HashMap<String, String>>,
    disposition: Option<FfprobeDisposition>,
}

#[derive(Deserialize)]
struct FfprobeDisposition {
    default: Option<i32>,
    comment: Option<i32>,
    visual_impaired: Option<i32>,
}

fn friendly_language_name(code: &str) -> Option<String> {
    let c = code.trim().to_ascii_lowercase();
    if c.is_empty() || c == "und" || c == "unk" || c == "zxx" {
        return None;
    }
    let name = match c.as_str() {
        "eng" | "en" => "English",
        "fra" | "fre" | "fr" => "French",
        "spa" | "es" => "Spanish",
        "deu" | "ger" | "de" => "German",
        "ita" | "it" => "Italian",
        "jpn" | "ja" => "Japanese",
        "por" | "pt" => "Portuguese",
        "kor" | "ko" => "Korean",
        "zho" | "chi" | "zh" => "Chinese",
        "rus" | "ru" => "Russian",
        "hin" | "hi" => "Hindi",
        "pol" | "pl" => "Polish",
        "nld" | "dut" | "nl" => "Dutch",
        "swe" | "sv" => "Swedish",
        "nor" | "nb" | "nn" | "no" => "Norwegian",
        "dan" | "da" => "Danish",
        "fin" | "fi" => "Finnish",
        "ces" | "cze" | "cs" => "Czech",
        "tur" | "tr" => "Turkish",
        "ara" | "ar" => "Arabic",
        "heb" | "he" => "Hebrew",
        "ukr" | "uk" => "Ukrainian",
        _ => return Some(c.to_ascii_uppercase()),
    };
    Some(name.to_string())
}

fn friendly_codec_name(codec: &str, profile: Option<&str>) -> String {
    let c = codec.trim().to_ascii_lowercase();
    let p = profile.unwrap_or("").to_ascii_lowercase();
    match c.as_str() {
        "eac3" => "EAC3".to_string(),
        "ac3" => "AC3".to_string(),
        "truehd" => {
            if p.contains("atmos") {
                "TrueHD Atmos".to_string()
            } else {
                "TrueHD".to_string()
            }
        }
        "dts" => {
            if p.contains("ma") {
                "DTS-HD MA".to_string()
            } else if p.contains("hra") {
                "DTS-HD HRA".to_string()
            } else if p.contains("dts:x") {
                "DTS:X".to_string()
            } else {
                "DTS".to_string()
            }
        }
        "aac" => "AAC".to_string(),
        "flac" => "FLAC".to_string(),
        "opus" => "Opus".to_string(),
        "mp3" => "MP3".to_string(),
        "vorbis" => "Vorbis".to_string(),
        s if s.starts_with("pcm_") => "PCM".to_string(),
        "" => "Audio".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

fn compact_channel_label(channels: u32, layout: Option<&str>) -> String {
    let lay = layout.unwrap_or("").to_ascii_lowercase();
    match channels {
        1 => "1.0 (1ch)".to_string(),
        2 => "2.0 (2ch)".to_string(),
        6 => "5.1 (6ch)".to_string(),
        8 => "7.1 (8ch)".to_string(),
        _ if lay.contains("5.1") => format!("5.1 ({}ch)", channels),
        _ if lay.contains("7.1") => format!("7.1 ({}ch)", channels),
        _ if channels > 0 => format!("{}ch", channels),
        _ => String::new(),
    }
}

/// Probes all audio streams inside `input_path` via `ffprobe` for human-readable stream selection.
pub fn probe_audio_streams(ffprobe_bin: &Path, input_path: &Path) -> Vec<AudioStreamSummary> {
    if !input_path.exists() {
        return Vec::new();
    }
    let mut cmd = Command::new(ffprobe_bin);
    apply_no_window(&mut cmd);
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "a",
        "-show_entries",
        "stream=codec_name,profile,channels,channel_layout,sample_rate:stream_tags=language,title:stream_disposition=default,comment,visual_impaired",
        "-of",
        "json",
    ])
    .arg(input_path)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let Ok(parsed) = serde_json::from_slice::<FfprobeStreamListOutput>(&out.stdout) else {
        return Vec::new();
    };

    let mut results = Vec::new();
    for (idx, st) in parsed.streams.unwrap_or_default().into_iter().enumerate() {
        let selector = format!("0:a:{}", idx);
        let channels = st.channels.unwrap_or(0);
        let codec = friendly_codec_name(
            st.codec_name.as_deref().unwrap_or(""),
            st.profile.as_deref(),
        );
        let ch_str = compact_channel_label(channels, st.channel_layout.as_deref());
        let sr_khz = st
            .sample_rate
            .as_deref()
            .and_then(|s| s.parse::<f64>().ok())
            .map(|hz| format!("{:.1} kHz", hz / 1000.0))
            .unwrap_or_default();

        let mut lang_raw = String::new();
        let mut title_raw = String::new();
        if let Some(tags) = &st.tags {
            for (k, v) in tags {
                if k.eq_ignore_ascii_case("language") {
                    lang_raw = v.trim().to_string();
                } else if k.eq_ignore_ascii_case("title") {
                    title_raw = v.trim().to_string();
                }
            }
        }
        let lang_opt = friendly_language_name(&lang_raw);

        let is_default = st
            .disposition
            .as_ref()
            .and_then(|d| d.default)
            .unwrap_or(0)
            != 0;
        let is_comment = st
            .disposition
            .as_ref()
            .and_then(|d| d.comment)
            .unwrap_or(0)
            != 0;
        let is_ad = st
            .disposition
            .as_ref()
            .and_then(|d| d.visual_impaired)
            .unwrap_or(0)
            != 0;

        // Build compact label: "#1 English 5.1 (6ch) EAC3 (Default)"
        let mut parts: Vec<String> = vec![format!("#{}", idx + 1)];
        if let Some(ref lang) = lang_opt {
            parts.push(lang.clone());
        }
        if !ch_str.is_empty() {
            parts.push(ch_str.clone());
        }
        parts.push(codec.clone());

        let mut compact = parts.join(" ");

        // Append a concise tag if Commentary or AD or short distinct title
        let title_lower = title_raw.to_ascii_lowercase();
        if is_ad || title_lower.contains("audio description") || title_lower.contains("descriptive") {
            compact.push_str(" [AD]");
        } else if is_comment || title_lower.contains("commentary") {
            compact.push_str(" [Commentary]");
        } else if !title_raw.is_empty()
            && !title_lower.starts_with("surround")
            && !title_lower.starts_with("stereo")
            && !title_lower.contains(&codec.to_ascii_lowercase())
        {
            let short_t: String = title_raw.chars().take(18).collect();
            let trimmed = short_t.trim();
            if !trimmed.is_empty() {
                compact.push_str(" -- ");
                compact.push_str(trimmed);
                if title_raw.chars().count() > 18 {
                    compact.push_str("...");
                }
            }
        }
        if is_default {
            compact.push_str(" (Default)");
        }

        // Rich tooltip on hover
        let mut tip_lines = vec![format!("Stream: {}", selector)];
        if let Some(ref lang) = lang_opt {
            tip_lines.push(format!("Language: {} ({})", lang, lang_raw));
        }
        tip_lines.push(format!(
            "Format: {} {} {}",
            codec,
            ch_str,
            if sr_khz.is_empty() {
                String::new()
            } else {
                format!("@ {}", sr_khz)
            }
        ));
        if !title_raw.is_empty() {
            tip_lines.push(format!("Title: {}", title_raw));
        }
        let mut flags = Vec::new();
        if is_default {
            flags.push("Default");
        }
        if is_comment {
            flags.push("Commentary");
        }
        if is_ad {
            flags.push("Audio Description");
        }
        if !flags.is_empty() {
            tip_lines.push(format!("Flags: {}", flags.join(", ")));
        }

        results.push(AudioStreamSummary {
            selector,
            compact_label: compact,
            detail_tooltip: tip_lines.join("\n"),
            is_default,
        });
    }

    results
}

#[derive(Deserialize)]
struct FfprobeOutput {
    streams: Option<Vec<FfprobeStream>>,
    format: Option<FfprobeFormat>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    channels: Option<u32>,
    sample_rate: Option<String>,
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

pub fn get_audio_info(
    ffprobe_bin: &Path,
    input_path: &Path,
    stream_selector: &str,
) -> Result<AudioStreamInfo, String> {
    // Fast native path for standard RIFF / RF64 WAV files (no subprocess needed)
    if let Some(ext) = input_path.extension().and_then(|s| s.to_str()) {
        if ext.eq_ignore_ascii_case("wav") {
            if let Ok(hdr) = probe_wav_header(input_path) {
                return Ok(hdr);
            }
        }
    }

    let (select_stream, _) = format_stream_selector(stream_selector);
    let mut cmd = Command::new(ffprobe_bin);
    apply_no_window(&mut cmd);
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        &select_stream,
        "-show_entries",
        "format=duration:stream=channels,channel_layout,duration,sample_rate",
        "-of",
        "json",
    ])
    .arg(input_path)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let out = cmd.output().map_err(|e| {
        format!(
            "Failed to run ffprobe on '{}': {}",
            input_path.display(),
            e
        )
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "ffprobe failed on '{}': {}",
            input_path.display(),
            err.trim()
        ));
    }

    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let parsed: FfprobeOutput = serde_json::from_str(&stdout_str)
        .map_err(|e| format!("Failed to parse ffprobe JSON: {}", e))?;

    let mut channels = 2u32;
    let mut sample_rate = 48_000u32;
    let mut duration = 0.0f64;

    if let Some(streams) = parsed.streams {
        if let Some(st) = streams.into_iter().next() {
            if let Some(ch) = st.channels {
                channels = ch.max(1);
            }
            if let Some(sr_str) = st.sample_rate {
                if let Ok(sr) = sr_str.parse::<u32>() {
                    sample_rate = sr.max(1000);
                }
            }
            if let Some(d_str) = st.duration {
                if let Ok(d) = d_str.parse::<f64>() {
                    if d > 0.0 {
                        duration = d;
                    }
                }
            }
        }
    }
    if duration <= 0.0 {
        if let Some(fmt) = parsed.format {
            if let Some(d_str) = fmt.duration {
                if let Ok(d) = d_str.parse::<f64>() {
                    if d > 0.0 {
                        duration = d;
                    }
                }
            }
        }
    }

    Ok(AudioStreamInfo {
        duration,
        channels,
        sample_rate,
    })
}

/// Runs a child process (FFmpeg or mkvmerge) with instant cancellation and live progress reporting.
/// Parses FFmpeg `-progress pipe:1` (`out_time_us=` / `out_time_ms=`) and mkvmerge (`Progress: N%`)
/// lines from stdout without blocking cancellation. When `cancel_flag` trips, kills the child
/// immediately (`child.kill()`), reaps it, deletes `partial_output_to_clean`, and returns `Err("Cancelled")`.
pub fn run_cancellable_command<F>(
    cmd: &mut Command,
    cancel_flag: &AtomicBool,
    expected_duration_sec: Option<f64>,
    partial_output_to_clean: Option<&Path>,
    mut on_progress: F,
) -> Result<(ExitStatus, Vec<u8>, Vec<u8>), String>
where
    F: FnMut(f64),
{
    if cancel_flag.load(Ordering::Relaxed) {
        return Err("Cancelled".to_string());
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn process: {}", e))?;

    let prog_permille = Arc::new(AtomicU64::new(0));
    let dur_us = expected_duration_sec
        .filter(|&d| d.is_finite() && d > 0.05)
        .map(|d| d * 1_000_000.0);

    let stdout_handle = child.stdout.take().map(|out_pipe| {
        let p_arc = Arc::clone(&prog_permille);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(out_pipe);
            let mut collected = Vec::new();
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if let Some(total_us) = dur_us {
                            if let Some(val) = trimmed
                                .strip_prefix("out_time_us=")
                                .or_else(|| trimmed.strip_prefix("out_time_ms="))
                            {
                                if let Ok(us) = val.trim().parse::<i64>() {
                                    if us > 0 {
                                        let pm = (((us as f64) / total_us).clamp(0.0, 0.999)
                                            * 1000.0)
                                            as u64;
                                        p_arc.store(pm, Ordering::Relaxed);
                                    }
                                }
                            } else if trimmed == "progress=end" {
                                p_arc.store(1000, Ordering::Relaxed);
                            }
                        }
                        if let Some(rest) = trimmed.strip_prefix("Progress:") {
                            if let Some(num_str) = rest.trim().strip_suffix('%') {
                                if let Ok(pct) = num_str.trim().parse::<f64>() {
                                    let pm = ((pct / 100.0).clamp(0.0, 1.0) * 1000.0) as u64;
                                    p_arc.store(pm, Ordering::Relaxed);
                                }
                            }
                        }
                        if collected.len() < 256 * 1024 {
                            collected.extend_from_slice(line.as_bytes());
                        }
                    }
                    Err(_) => break,
                }
            }
            collected
        })
    });

    let stderr_handle = child.stderr.take().map(|mut err_pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err_pipe.read_to_end(&mut buf);
            buf
        })
    });

    let mut last_pm = u64::MAX;
    let status = loop {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stdout_handle {
                let _ = h.join();
            }
            if let Some(h) = stderr_handle {
                let _ = h.join();
            }
            if let Some(p) = partial_output_to_clean {
                let _ = fs::remove_file(p);
            }
            return Err("Cancelled".to_string());
        }

        let pm = prog_permille.load(Ordering::Relaxed);
        if pm != last_pm {
            last_pm = pm;
            on_progress((pm as f64) / 1000.0);
        }

        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => std::thread::sleep(Duration::from_millis(45)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Process wait error: {}", e));
            }
        }
    };

    let stdout_bytes = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if status.success() {
        on_progress(1.0);
    }

    Ok((status, stdout_bytes, stderr_bytes))
}

/// Best rational approximation `p / q` of `x` with `q <= max_den` (continued fractions).
fn best_rational(x: f64, max_den: u64) -> (u64, u64) {
    let (mut h_prev, mut h) = (1_u64, x.floor() as u64);
    let (mut k_prev, mut k) = (0_u64, 1_u64);
    let mut frac = x - x.floor();
    while frac > 1e-12 && ((h as f64) / (k as f64) - x).abs() / x > 1e-11 {
        let inv = 1.0 / frac;
        let a = inv.floor() as u64;
        frac = inv - inv.floor();
        let (h_next, k_next) = (a * h + h_prev, a * k + k_prev);
        if k_next > max_den {
            break;
        }
        h_prev = h;
        h = h_next;
        k_prev = k;
        k = k_next;
    }
    (h.max(1), k.max(1))
}

/// Builds the ffmpeg filters that apply a speed/PAL clock correction of `stretch` to audio at
/// `input_sr` Hz, leaving it labelled `output_sr` Hz. With `pitch_preserved` the correction is a
/// tempo-only `atempo` instead (for ADs whose pitch was already corrected at the 25fps transfer).
///
/// ffmpeg rounds `asetrate` to whole hertz (a 44.1 kHz PAL fix then drifts ~50 ms over two hours)
/// and `atempo` ignores corrections below ~1e-4, so the exact clock `input_sr / stretch` is
/// expressed as an integer ratio instead: relabel to `R`, resample to `O` (near `output_sr`), then
/// relabel to `output_sr`, giving a net speed of exactly `R * output_sr / O`. PAL 25 -> 23.976 at
/// 44.1 kHz is exactly 126/143. Every decode path must use this so analysis and HQ audio match.
pub fn speed_correction_filters(
    input_sr: u32,
    stretch: f64,
    output_sr: u32,
    pitch_preserved: bool,
) -> Vec<String> {
    if input_sr == 0 || output_sr == 0 || !stretch.is_finite() || stretch <= 0.0 {
        return Vec::new(); // invalid request: leave the audio untouched rather than mislabel it
    }
    if pitch_preserved {
        // The AD was sped up WITHOUT changing pitch, so undo the tempo only. Changing the sample
        // rate here would also drag the narrator's pitch down by the same 4.1%.
        //
        // atempo's output length is accurate to roughly 25 ppm (about 80 ms over 53 minutes,
        // measured). Both the analysis decode and the render go through this same filter, so
        // they share one timeline; the sync measurement absorbs the residual.
        let tempo = 1.0 / stretch;
        if (0.5..=100.0).contains(&tempo) {
            return vec![format!("atempo={:.9}", tempo)];
        }
        return Vec::new();
    }
    let exact_clock = (input_sr as f64) / stretch;
    let (p, q) = best_rational(exact_clock / (output_sr as f64), output_sr as u64);
    let k = (((output_sr as f64) / (q as f64)).round() as u64).max(1);
    vec![
        format!("asetrate={}", p * k),
        format!("aresample={}", q * k),
        format!("asetrate={}", output_sr),
    ]
}

/// Pre-decodes any audio/video stream to an 8kHz (or 16kHz) mono 16-bit PCM WAV with atomic temp-file replacement.
/// If `speed_stretch` is `Some(s)` with `|s - 1.0| > 1e-5`, applies sample-accurate clock scaling
/// `asetrate = input_sr / s` before resampling to `target_sr` (e.g. `s = 25.0 / 23.976023976` for PAL -> film).
#[allow(clippy::too_many_arguments)]
pub fn predecode_to_mono_wav<F>(
    ffmpeg_bin: &Path,
    input_path: &Path,
    scratch_dir: &Path,
    label: &str,
    target_sr: u32,
    stream_map: Option<&str>,
    speed_stretch: Option<f64>,
    input_sr: u32,
    threads: usize,
    expected_duration_sec: Option<f64>,
    cancel_flag: &AtomicBool,
    on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(f64),
{
    predecode_to_mono_wav_ex(
        ffmpeg_bin,
        input_path,
        scratch_dir,
        label,
        target_sr,
        stream_map,
        speed_stretch,
        false,
        input_sr,
        threads,
        expected_duration_sec,
        cancel_flag,
        on_progress,
    )
}

/// Same as [`predecode_to_mono_wav`], with `pitch_preserved` selecting a tempo-only speed correction.
#[allow(clippy::too_many_arguments)]
pub fn predecode_to_mono_wav_ex<F>(
    ffmpeg_bin: &Path,
    input_path: &Path,
    scratch_dir: &Path,
    label: &str,
    target_sr: u32,
    stream_map: Option<&str>,
    speed_stretch: Option<f64>,
    pitch_preserved: bool,
    input_sr: u32,
    threads: usize,
    expected_duration_sec: Option<f64>,
    cancel_flag: &AtomicBool,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(f64),
{
    fs::create_dir_all(scratch_dir)
        .map_err(|e| format!("Failed to create scratch dir: {}", e))?;

    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("audio");
    let raw_tag = format!("{}_{}", label, stem);
    let mut safe_name: String = raw_tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let active_stretch = speed_stretch.filter(|&s| s.is_finite() && s > 0.5 && s < 2.0 && (s - 1.0).abs() > 1e-5);
    if let Some(s) = active_stretch {
        let tag = format!("_spd{:.5}", s).replace('.', "p");
        safe_name.push_str(&tag);
        if pitch_preserved {
            safe_name.push_str("_tempo"); // never reuse an asetrate-decoded scratch file
        }
    }
    let suffix = format!("_mono{}k.wav", target_sr / 1000);
    let out_wav = scratch_dir.join(format!("{}{}", safe_name, suffix));
    let tmp_wav = scratch_dir.join(format!("{}_tmp{}", safe_name, suffix));

    if out_wav.exists() {
        let valid_cached = fs::metadata(&out_wav)
            .map(|m| m.len() > 1024)
            .unwrap_or(false)
            && !wav_appears_all_zeros(&out_wav);
        if valid_cached {
            return Ok(out_wav);
        }
        let _ = fs::remove_file(&out_wav);
    }

    let mut base_af = vec!["asetpts=PTS-STARTPTS".to_string()];
    if let Some(s) = active_stretch {
        base_af.extend(speed_correction_filters(input_sr, s, target_sr, pitch_preserved));
    }
    base_af.push(format!("aresample={}", target_sr));

    // Primary decode: mix ALL channels cleanly via `-ac 1` (handles 5.1/7.1, stereo, left-only,
    // and right-only tracks instead of discarding everything except c0).
    // If the result is all zeros (e.g. anti-phase stereo where L == -R cancels under L+R),
    // automatically fall back to c0-only so alignment still gets a clean signal.
    let passes: [Option<&str>; 2] = [None, Some("pan=mono|c0=c0")];
    for (pass_idx, extra_pan) in passes.iter().enumerate() {
        let mut af_chain = base_af.clone();
        if let Some(pan) = extra_pan {
            af_chain.push((*pan).to_string());
        }

        let mut cmd = Command::new(ffmpeg_bin);
        apply_no_window(&mut cmd);
        cmd.args([
            "-y",
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-threads",
            &threads.to_string(),
            "-fflags",
            "+genpts",
            "-i",
        ])
        .arg(input_path);

        if let Some(smap) = stream_map {
            if !smap.is_empty() {
                cmd.args(["-map", smap]);
            }
        }

        cmd.args([
            "-vn",
            "-af",
            &af_chain.join(","),
            "-ac",
            "1",
            "-c:a",
            "pcm_s16le",
            "-rf64",
            "auto",
            "-f",
            "wav",
            "-progress",
            "pipe:1",
            "-nostats",
        ])
        .arg(&tmp_wav);

        let (status, _stdout, stderr) = run_cancellable_command(
            &mut cmd,
            cancel_flag,
            expected_duration_sec,
            Some(&tmp_wav),
            |f| on_progress(f),
        )?;
        if !status.success() || !tmp_wav.exists() {
            let _ = fs::remove_file(&tmp_wav);
            let err = String::from_utf8_lossy(&stderr);
            return Err(format!(
                "Failed to pre-decode '{}' to {}Hz mono WAV: {}",
                input_path.display(),
                target_sr,
                err.trim()
            ));
        }

        if pass_idx == 0 && wav_appears_all_zeros(&tmp_wav) {
            let _ = fs::remove_file(&tmp_wav);
            continue;
        }
        break;
    }

    fs::rename(&tmp_wav, &out_wav).map_err(|e| format!("Failed to rename temp WAV: {}", e))?;
    Ok(out_wav)
}

/// Samples a few slices across a WAV file in <1ms to detect all-zero decodes (e.g. a silent
/// channel selection or anti-phase L == -R mono cancellation).
fn wav_appears_all_zeros(path: &Path) -> bool {
    let Ok(mut reader) = WavStreamReader::open(path) else {
        return false;
    };
    let total = reader.layout.total_frames;
    if total == 0 {
        return true;
    }
    let sr = reader.layout.sample_rate as u64;
    let take = (sr * 2).min(total) as usize;
    let mut buf = Vec::new();
    for pct in [15u64, 35, 55, 75] {
        let start = ((total * pct) / 100).min(total.saturating_sub(take as u64));
        if let Ok(n) = reader.read_frames_stereo_f32(start, take, &mut buf) {
            if buf[..n * 2].iter().any(|&s| s.abs() > 1e-5) {
                return false;
            }
        }
    }
    true
}

/// Extracts or retrieves a clean 48kHz 2.0 stereo 16-bit PCM WAV downmix of the reference master audio.
#[allow(clippy::too_many_arguments)]
pub fn extract_master_stereo_wav(
    ffmpeg_bin: &Path,
    ref_path: &Path,
    ref_stream_map: Option<&str>,
    channels: u32,
    scratch_dir: &Path,
    threads: usize,
    cancel_flag: &AtomicBool,
) -> Result<PathBuf, String> {
    let ref_stereo_wav = scratch_dir.join("ref_master_stereo_48k.wav");
    if ref_stereo_wav.exists() {
        if let Ok(meta) = fs::metadata(&ref_stereo_wav) {
            if meta.len() > 1000 {
                return Ok(ref_stereo_wav);
            }
        }
    }

    let tmp_wav = scratch_dir.join("ref_master_stereo_48k_tmp.wav");
    let filter_str = if channels >= 6 {
        format!("{},asetpts=PTS-STARTPTS,aresample=48000", PAN_STEREO_BS775)
    } else {
        "asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo".to_string()
    };

    let mut cmd = Command::new(ffmpeg_bin);
    apply_no_window(&mut cmd);
    cmd.args([
        "-y",
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "fatal",
        "-threads",
        &threads.to_string(),
        "-fflags",
        "+genpts",
        "-i",
    ])
    .arg(ref_path);

    if let Some(smap) = ref_stream_map {
        if !smap.is_empty() {
            cmd.args(["-map", smap]);
        }
    }

    cmd.args([
        "-vn",
        "-af",
        &filter_str,
        "-ac",
        "2",
        "-c:a",
        "pcm_s16le",
        "-rf64",
        "auto",
        "-f",
        "wav",
    ])
    .arg(&tmp_wav);

    let (status, _stdout, stderr) =
        run_cancellable_command(&mut cmd, cancel_flag, None, Some(&tmp_wav), |_| {})?;
    if !status.success() || !tmp_wav.exists() {
        let _ = fs::remove_file(&tmp_wav);
        return Err(format!(
            "FFmpeg failed extracting master stereo WAV: {}",
            String::from_utf8_lossy(&stderr).trim()
        ));
    }

    fs::rename(&tmp_wav, &ref_stereo_wav)
        .map_err(|e| format!("Failed to rename master stereo WAV: {}", e))?;
    Ok(ref_stereo_wav)
}

#[derive(Debug, Clone)]
pub struct WavLayout {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub audio_format: u16, // 1 = PCM, 3 = IEEE float
    pub data_offset: u64,
    pub data_bytes: u64,
    pub total_frames: u64,
}

/// Parses both standard RIFF WAV and 64-bit RF64 WAV headers without loading sample data into RAM.
pub fn parse_wav_layout(path: &Path) -> Result<WavLayout, String> {
    let mut f = File::open(path)
        .map_err(|e| format!("Failed to open WAV '{}': {}", path.display(), e))?;
    let file_len = f
        .metadata()
        .map(|m| m.len())
        .unwrap_or(0);

    let mut head = [0u8; 12];
    f.read_exact(&mut head)
        .map_err(|e| format!("WAV header too short in '{}': {}", path.display(), e))?;

    let is_rf64 = &head[0..4] == b"RF64";
    if (&head[0..4] != b"RIFF" && !is_rf64) || &head[8..12] != b"WAVE" {
        return Err(format!("Not a valid RIFF/RF64 WAVE file: {}", path.display()));
    }

    let mut rf64_data_size: Option<u64> = None;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut audio_format = 1u16;
    let mut data_offset = 0u64;
    let mut data_bytes = 0u64;

    loop {
        let mut chdr = [0u8; 8];
        if f.read_exact(&mut chdr).is_err() {
            break;
        }
        let cid = &chdr[0..4];
        let csize32 = u32::from_le_bytes([chdr[4], chdr[5], chdr[6], chdr[7]]) as u64;
        let cur_pos = f.stream_position().unwrap_or(0);

        if cid == b"ds64" && csize32 >= 24 {
            let mut ds = vec![0u8; csize32 as usize];
            f.read_exact(&mut ds)
                .map_err(|e| format!("Failed to read ds64 chunk: {}", e))?;
            rf64_data_size = Some(u64::from_le_bytes(ds[8..16].try_into().unwrap()));
        } else if cid == b"fmt " && csize32 >= 16 {
            let mut fmt = vec![0u8; csize32 as usize];
            f.read_exact(&mut fmt)
                .map_err(|e| format!("Failed to read fmt chunk: {}", e))?;
            audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            if audio_format == 0xFFFE && fmt.len() >= 40 {
                audio_format = u16::from_le_bytes([fmt[24], fmt[25]]);
            }
        } else if cid == b"data" {
            data_offset = cur_pos;
            data_bytes = if is_rf64 && csize32 == 0xFFFF_FFFF {
                rf64_data_size.unwrap_or_else(|| file_len.saturating_sub(cur_pos))
            } else if csize32 == 0xFFFF_FFFF {
                file_len.saturating_sub(cur_pos)
            } else {
                csize32.min(file_len.saturating_sub(cur_pos))
            };
            break;
        } else {
            let skip = csize32 + (csize32 & 1);
            if f.seek(SeekFrom::Current(skip as i64)).is_err() {
                break;
            }
        }
    }

    if channels == 0 || sample_rate == 0 || data_offset == 0 {
        return Err(format!("Incomplete WAV chunks in '{}'", path.display()));
    }
    let bytes_per_frame = (channels as u64) * ((bits_per_sample as u64) / 8).max(1);
    let total_frames = data_bytes / bytes_per_frame;

    Ok(WavLayout {
        channels,
        sample_rate,
        bits_per_sample,
        audio_format,
        data_offset,
        data_bytes,
        total_frames,
    })
}

pub fn probe_wav_header(path: &Path) -> Result<AudioStreamInfo, String> {
    let layout = parse_wav_layout(path)?;
    Ok(AudioStreamInfo {
        duration: (layout.total_frames as f64) / (layout.sample_rate as f64),
        channels: layout.channels as u32,
        sample_rate: layout.sample_rate,
    })
}

/// Extends a plain RIFF PCM WAV with digital silence so it lasts at least `target_sec`.
///
/// The master-audio gap filler clamps every gap to the length of the AD WAV, so a gap that lies
/// beyond the end of a short AD (an outro the AD never covered) would silently be skipped. Padding
/// the file first gives that region something to be written into.
///
/// Returns `Ok(true)` when the file was extended and `Ok(false)` when nothing was done (already long
/// enough, or a layout this routine will not touch: RF64, 8-bit, trailing chunks, unknown sizes).
pub fn pad_wav_with_silence(path: &Path, target_sec: f64) -> Result<bool, String> {
    use std::fs::OpenOptions;

    if !target_sec.is_finite() || target_sec <= 0.0 {
        return Ok(false);
    }
    let layout = parse_wav_layout(path)?;
    if layout.bits_per_sample < 16 || layout.sample_rate == 0 {
        return Ok(false); // 8-bit PCM silence is not zero
    }
    let bytes_per_frame = (layout.channels as u64) * ((layout.bits_per_sample as u64) / 8);
    let target_frames = (target_sec * layout.sample_rate as f64).ceil() as u64;
    if bytes_per_frame == 0 || target_frames <= layout.total_frames {
        return Ok(false);
    }

    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("Failed to open WAV '{}' for padding: {}", path.display(), e))?;
    let file_len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut riff = [0u8; 4];
    f.read_exact(&mut riff).map_err(|e| e.to_string())?;
    let data_end = layout.data_offset + layout.data_bytes;
    // Plain RIFF only, with the data chunk last and an honest size field.
    if &riff != b"RIFF" || file_len > data_end + 1 || layout.data_offset < 8 {
        return Ok(false);
    }
    let mut size_field = [0u8; 4];
    f.seek(SeekFrom::Start(layout.data_offset - 4))
        .map_err(|e| e.to_string())?;
    f.read_exact(&mut size_field).map_err(|e| e.to_string())?;
    if u32::from_le_bytes(size_field) as u64 != layout.data_bytes {
        return Ok(false);
    }
    let add_bytes = (target_frames - layout.total_frames) * bytes_per_frame;
    let new_data_bytes = layout.data_bytes + add_bytes;
    if layout.data_offset + new_data_bytes > 0xFFFF_FFF0 {
        return Ok(false); // would need RF64
    }

    f.seek(SeekFrom::Start(data_end))
        .map_err(|e| e.to_string())?;
    let zeros = vec![0u8; 1 << 20];
    let mut remaining = add_bytes;
    while remaining > 0 {
        let n = remaining.min(zeros.len() as u64) as usize;
        f.write_all(&zeros[..n]).map_err(|e| e.to_string())?;
        remaining -= n as u64;
    }
    f.seek(SeekFrom::Start(layout.data_offset - 4))
        .map_err(|e| e.to_string())?;
    f.write_all(&(new_data_bytes as u32).to_le_bytes())
        .map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(4)).map_err(|e| e.to_string())?;
    f.write_all(&((layout.data_offset + new_data_bytes - 8) as u32).to_le_bytes())
        .map_err(|e| e.to_string())?;
    f.flush().map_err(|e| e.to_string())?;
    Ok(true)
}

/// Reads a mono (or multi-channel averaged to mono) WAV file into `Vec<f32>` in `[-1.0, 1.0]`
/// using a tiny 64 KB streaming buffer (never allocates raw byte buffer + int16 buffer simultaneously).
pub fn read_wav_mono_f32(path: &Path) -> Result<(Vec<f32>, u32), String> {
    let layout = parse_wav_layout(path)?;
    let mut f = BufReader::with_capacity(64 * 1024, File::open(path).map_err(|e| e.to_string())?);
    f.seek(SeekFrom::Start(layout.data_offset))
        .map_err(|e| e.to_string())?;

    let ch = layout.channels as usize;
    let total_frames = layout.total_frames as usize;
    let mut out = Vec::with_capacity(total_frames);

    if layout.bits_per_sample == 16 {
        let frame_bytes = ch * 2;
        let chunk_frames = 8192;
        let mut buf = vec![0u8; chunk_frames * frame_bytes];
        let mut remaining = total_frames;
        let inv = 1.0_f32 / 32768.0_f32;
        while remaining > 0 {
            let take = remaining.min(chunk_frames);
            let slice = &mut buf[..take * frame_bytes];
            if f.read_exact(slice).is_err() {
                break;
            }
            if ch == 1 {
                for pair in slice.chunks_exact(2) {
                    let s = i16::from_le_bytes([pair[0], pair[1]]);
                    out.push((s as f32) * inv);
                }
            } else {
                for frame in slice.chunks_exact(frame_bytes) {
                    let mut sum = 0.0_f32;
                    for c in 0..ch {
                        let s = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]);
                        sum += (s as f32) * inv;
                    }
                    out.push(sum / (ch as f32));
                }
            }
            remaining -= take;
        }
    } else if layout.bits_per_sample == 32 && layout.audio_format == 3 {
        let frame_bytes = ch * 4;
        let chunk_frames = 8192;
        let mut buf = vec![0u8; chunk_frames * frame_bytes];
        let mut remaining = total_frames;
        while remaining > 0 {
            let take = remaining.min(chunk_frames);
            let slice = &mut buf[..take * frame_bytes];
            if f.read_exact(slice).is_err() {
                break;
            }
            for frame in slice.chunks_exact(frame_bytes) {
                let mut sum = 0.0_f32;
                for c in 0..ch {
                    let s = f32::from_le_bytes([
                        frame[c * 4],
                        frame[c * 4 + 1],
                        frame[c * 4 + 2],
                        frame[c * 4 + 3],
                    ]);
                    sum += s;
                }
                out.push(sum / (ch as f32));
            }
            remaining -= take;
        }
    } else {
        return Err(format!(
            "Unsupported WAV sample format ({} bits, fmt={})",
            layout.bits_per_sample, layout.audio_format
        ));
    }

    Ok((out, layout.sample_rate))
}

/// Random-access WAV window reader: seeks directly to `start_frame` and reads `frame_count` frames
/// as interleaved stereo `f32` in `[-1.0, 1.0]` without loading the rest of the file into RAM.
pub struct WavStreamReader {
    file: File,
    pub layout: WavLayout,
}

impl WavStreamReader {
    pub fn open(path: &Path) -> Result<Self, String> {
        let layout = parse_wav_layout(path)?;
        let file = File::open(path).map_err(|e| e.to_string())?;
        Ok(Self { file, layout })
    }

    pub fn read_frames_stereo_f32(
        &mut self,
        start_frame: u64,
        frame_count: usize,
        out_interleaved: &mut Vec<f32>,
    ) -> Result<usize, String> {
        out_interleaved.clear();
        if start_frame >= self.layout.total_frames || frame_count == 0 {
            return Ok(0);
        }
        let avail = (self.layout.total_frames - start_frame) as usize;
        let take = frame_count.min(avail);
        let ch = self.layout.channels as usize;
        let bps = (self.layout.bits_per_sample as usize) / 8;
        let frame_bytes = ch * bps;

        let byte_off = self.layout.data_offset + start_frame * (frame_bytes as u64);
        self.file
            .seek(SeekFrom::Start(byte_off))
            .map_err(|e| e.to_string())?;

        let mut raw = vec![0u8; take * frame_bytes];
        let n_read = self.file.read(&mut raw).map_err(|e| e.to_string())?;
        let actual_frames = n_read / frame_bytes;
        out_interleaved.reserve(actual_frames * 2);

        if self.layout.bits_per_sample == 16 {
            let inv = 1.0_f32 / 32768.0_f32;
            for frame in raw[..actual_frames * frame_bytes].chunks_exact(frame_bytes) {
                let l = i16::from_le_bytes([frame[0], frame[1]]) as f32 * inv;
                let r = if ch >= 2 {
                    i16::from_le_bytes([frame[2], frame[3]]) as f32 * inv
                } else {
                    l
                };
                out_interleaved.push(l);
                out_interleaved.push(r);
            }
        } else if self.layout.bits_per_sample == 32 && self.layout.audio_format == 3 {
            for frame in raw[..actual_frames * frame_bytes].chunks_exact(frame_bytes) {
                let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
                let r = if ch >= 2 {
                    f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]])
                } else {
                    l
                };
                out_interleaved.push(l);
                out_interleaved.push(r);
            }
        } else {
            return Err("Unsupported WAV bit depth for windowed read".to_string());
        }

        Ok(actual_frames)
    }
}

/// Streaming 16-bit PCM WAV / RF64 writer (automatically writes 64-bit RF64 ds64 chunk when > 4GB).
pub struct WavStreamWriter {
    writer: BufWriter<File>,
    sample_rate: u32,
    channels: u16,
    frames_written: u64,
    is_rf64: bool,
    pcm_byte_buf: Vec<u8>,
}

impl WavStreamWriter {
    pub fn create(
        path: &Path,
        sample_rate: u32,
        channels: u16,
        expected_frames: u64,
    ) -> Result<Self, String> {
        let f = File::create(path)
            .map_err(|e| format!("Failed to create WAV '{}': {}", path.display(), e))?;
        let mut writer = BufWriter::with_capacity(128 * 1024, f);
        let expected_bytes = expected_frames * (channels as u64) * 2;
        let is_rf64 = expected_bytes > 0xFFFF_0000;

        Self::write_header(&mut writer, sample_rate, channels, 0, is_rf64)?;
        Ok(Self {
            writer,
            sample_rate,
            channels,
            frames_written: 0,
            is_rf64,
            pcm_byte_buf: Vec::with_capacity(64 * 1024),
        })
    }

    fn write_header(
        w: &mut BufWriter<File>,
        sr: u32,
        channels: u16,
        frames: u64,
        is_rf64: bool,
    ) -> Result<(), String> {
        let block_align = channels * 2;
        let byte_rate = sr * (block_align as u32);
        let data_bytes = frames * (block_align as u64);

        if is_rf64 {
            let riff_size64 = 64u64 + data_bytes;
            w.write_all(b"RF64").map_err(|e| e.to_string())?;
            w.write_all(&0xFFFF_FFFFu32.to_le_bytes())
                .map_err(|e| e.to_string())?;
            w.write_all(b"WAVE").map_err(|e| e.to_string())?;
            // ds64 chunk (28 bytes)
            w.write_all(b"ds64").map_err(|e| e.to_string())?;
            w.write_all(&28u32.to_le_bytes()).map_err(|e| e.to_string())?;
            w.write_all(&riff_size64.to_le_bytes())
                .map_err(|e| e.to_string())?;
            w.write_all(&data_bytes.to_le_bytes())
                .map_err(|e| e.to_string())?;
            w.write_all(&frames.to_le_bytes()).map_err(|e| e.to_string())?;
            w.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;
        } else {
            let data32 = data_bytes.min(0xFFFF_FF00) as u32;
            let riff32 = 36u32.saturating_add(data32);
            w.write_all(b"RIFF").map_err(|e| e.to_string())?;
            w.write_all(&riff32.to_le_bytes()).map_err(|e| e.to_string())?;
            w.write_all(b"WAVE").map_err(|e| e.to_string())?;
        }

        // fmt chunk (16 bytes)
        w.write_all(b"fmt ").map_err(|e| e.to_string())?;
        w.write_all(&16u32.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?; // PCM
        w.write_all(&channels.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&sr.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&byte_rate.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&block_align.to_le_bytes()).map_err(|e| e.to_string())?;
        w.write_all(&16u16.to_le_bytes()).map_err(|e| e.to_string())?;

        // data chunk header
        w.write_all(b"data").map_err(|e| e.to_string())?;
        let data_hdr32 = if is_rf64 {
            0xFFFF_FFFFu32
        } else {
            data_bytes.min(0xFFFF_FF00) as u32
        };
        w.write_all(&data_hdr32.to_le_bytes())
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn write_interleaved_f32(&mut self, samples: &[f32]) -> Result<(), String> {
        self.pcm_byte_buf.clear();
        self.pcm_byte_buf.reserve(samples.len() * 2);
        for &s in samples {
            let clamped = s.clamp(-1.0, 1.0);
            let q = (clamped * 32767.0).round() as i16;
            self.pcm_byte_buf.extend_from_slice(&q.to_le_bytes());
        }
        self.writer
            .write_all(&self.pcm_byte_buf)
            .map_err(|e| e.to_string())?;
        self.frames_written += (samples.len() as u64) / (self.channels as u64);
        Ok(())
    }

    pub fn finalize(mut self) -> Result<(), String> {
        self.writer.flush().map_err(|e| e.to_string())?;
        self.writer
            .seek(SeekFrom::Start(0))
            .map_err(|e| e.to_string())?;
        Self::write_header(
            &mut self.writer,
            self.sample_rate,
            self.channels,
            self.frames_written,
            self.is_rf64,
        )?;
        self.writer.flush().map_err(|e| e.to_string())
    }
}

/// Multiplexes a video sample preview MKV using zero-re-encode stream copy (`-c:v copy -c:a copy`).
pub fn mux_video_sample(
    ffmpeg_bin: &Path,
    video_src: &Path,
    audio_src: &Path,
    out_mkv: &Path,
    render_duration: f64,
    cancel_flag: &AtomicBool,
) -> Result<(), String> {
    let mut cmd = Command::new(ffmpeg_bin);
    apply_no_window(&mut cmd);
    cmd.args([
        "-y",
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "fatal",
        "-ss",
        "0",
        "-t",
        &format!("{:.3}", render_duration),
        "-i",
    ])
    .arg(video_src)
    .arg("-i")
    .arg(audio_src)
    .args([
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-c:v",
        "copy",
        "-c:a",
        "copy",
        "-metadata:s:a:0",
        "title=Audio Description (Synced)",
        "-disposition:a:0",
        "default+visual_impaired",
    ])
    .arg(out_mkv);

    let (status, _stdout, stderr) =
        run_cancellable_command(&mut cmd, cancel_flag, Some(render_duration), Some(out_mkv), |_| {})?;
    if !status.success() {
        return Err(String::from_utf8_lossy(&stderr).trim().to_string());
    }
    Ok(())
}

#[derive(Deserialize)]
struct MkvMergeInfo {
    tracks: Option<Vec<MkvMergeTrack>>,
}

#[derive(Deserialize)]
struct MkvMergeTrack {
    id: u32,
    #[serde(rename = "type")]
    track_type: String,
    properties: Option<MkvMergeTrackProps>,
}

#[derive(Deserialize)]
struct MkvMergeTrackProps {
    language: Option<String>,
    language_ietf: Option<String>,
    track_name: Option<String>,
    flag_commentary: Option<bool>,
}

/// Multiplexes reference video, either downmixed main stereo (`Some(main_stereo)`) or
/// untouched original MKV audio (`None`), optional commentary audio tracks,
/// and synced AD stereo tracks into a final MKV using `mkvmerge`.
/// Returns a short summary string describing which audio tracks were included.
#[allow(clippy::too_many_arguments)]
pub fn mux_final_mkv<F>(
    mkvmerge_bin: &Path,
    ref_mkv: &Path,
    main_stereo: Option<&Path>,
    ad_tracks_stereo: &[(PathBuf, String)],
    include_commentary: bool,
    out_mkv: &Path,
    cancel_flag: &AtomicBool,
    on_progress: F,
) -> Result<String, String>
where
    F: FnMut(f64),
{
    if !mkvmerge_bin.exists() {
        return Err("mkvmerge binary not found for final MKV multiplexing".to_string());
    }

    let mut probe_cmd = Command::new(mkvmerge_bin);
    apply_no_window(&mut probe_cmd);
    probe_cmd
        .arg("-J")
        .arg(ref_mkv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut video_ids = Vec::new();
    let mut main_src_audio_ids = Vec::new();
    let mut commentary_ids = Vec::new();
    let mut eng_sub_ids = Vec::new();
    let probe_ok = if let Ok(res) = probe_cmd.output() {
        if res.status.success() {
            if let Ok(info) = serde_json::from_slice::<MkvMergeInfo>(&res.stdout) {
                for t in info.tracks.unwrap_or_default() {
                    if t.track_type == "video" {
                        video_ids.push(t.id);
                    } else if t.track_type == "audio" {
                        let is_commentary = t
                            .properties
                            .as_ref()
                            .map(|p| {
                                let is_flag = p.flag_commentary.unwrap_or(false);
                                let name_lower = p
                                    .track_name
                                    .as_deref()
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                is_flag || name_lower.contains("commentary")
                            })
                            .unwrap_or(false);
                        if is_commentary {
                            if include_commentary {
                                commentary_ids.push(t.id);
                            }
                        } else {
                            main_src_audio_ids.push(t.id);
                        }
                    } else if t.track_type == "subtitles" {
                        if let Some(p) = t.properties {
                            let lang = p.language.unwrap_or_default().to_ascii_lowercase();
                            let ietf = p.language_ietf.unwrap_or_default().to_ascii_lowercase();
                            if lang == "eng" || lang == "en" || ietf.starts_with("en") {
                                eng_sub_ids.push(t.id);
                            }
                        }
                    }
                }
            }
            true
        } else {
            false
        }
    } else {
        false
    };

    let mut kept_src_audio_ids: Vec<u32> = Vec::new();
    if main_stereo.is_none() {
        kept_src_audio_ids.extend(&main_src_audio_ids);
    }
    if include_commentary {
        kept_src_audio_ids.extend(&commentary_ids);
    }

    let mut mux_cmd = Command::new(mkvmerge_bin);
    apply_no_window(&mut mux_cmd);
    mux_cmd.arg("-o").arg(out_mkv);
    if kept_src_audio_ids.is_empty() {
        if main_stereo.is_some() || probe_ok {
            mux_cmd.arg("--no-audio");
        }
    } else {
        let a_list: Vec<String> = kept_src_audio_ids.iter().map(|i| i.to_string()).collect();
        mux_cmd.args(["--audio-tracks", &a_list.join(",")]);
    }

    if !eng_sub_ids.is_empty() {
        let sub_list: Vec<String> = eng_sub_ids.iter().map(|i| i.to_string()).collect();
        mux_cmd.args(["--stracks", &sub_list.join(",")]);
    } else if probe_ok {
        mux_cmd.arg("--no-subtitles");
    }
    mux_cmd.arg(ref_mkv);

    let mut next_input_idx = 1usize;
    let main_stereo_input_idx = if let Some(ms_path) = main_stereo {
        mux_cmd
            .args([
                "--track-name",
                "0:Main, Stereo",
                "--language",
                "0:eng",
                "--default-track-flag",
                "0:yes",
            ])
            .arg(ms_path);
        let idx = next_input_idx;
        next_input_idx += 1;
        Some(idx)
    } else {
        None
    };

    // AD stereo track(s)
    let ad_start_idx = next_input_idx;
    for (ad_path, track_name) in ad_tracks_stereo {
        let name_arg = format!("0:{}", track_name);
        mux_cmd
            .args([
                "--track-name",
                &name_arg,
                "--language",
                "0:eng",
                "--default-track-flag",
                "0:no",
                "--visual-impaired-flag",
                "0:yes",
            ])
            .arg(ad_path);
    }

    if !video_ids.is_empty() {
        let mut order: Vec<String> = video_ids.iter().map(|id| format!("0:{}", id)).collect();
        if let Some(ms_idx) = main_stereo_input_idx {
            order.push(format!("{}:0", ms_idx));
        } else {
            for aid in &main_src_audio_ids {
                order.push(format!("0:{}", aid));
            }
        }
        for idx in 0..ad_tracks_stereo.len() {
            order.push(format!("{}:0", ad_start_idx + idx));
        }
        for cid in &commentary_ids {
            order.push(format!("0:{}", cid));
        }
        for sid in &eng_sub_ids {
            order.push(format!("0:{}", sid));
        }
        mux_cmd.args(["--track-order", &order.join(",")]);
    }

    let (status, stdout, stderr) =
        run_cancellable_command(&mut mux_cmd, cancel_flag, None, Some(out_mkv), on_progress)?;
    let code = status.code().unwrap_or(2);
    if (code == 0 || code == 1)
        && out_mkv.exists()
        && fs::metadata(out_mkv).map(|m| m.len()).unwrap_or(0) > 1000
    {
        let main_desc = if main_stereo.is_some() {
            "Downmixed Main Stereo".to_string()
        } else {
            format!("{} untouched source audio track(s)", main_src_audio_ids.len())
        };
        let comm_desc = if include_commentary {
            format!("{} commentary track(s) preserved", commentary_ids.len())
        } else {
            "commentary excluded".to_string()
        };
        Ok(format!(
            "{} + {} AD track(s), {}",
            main_desc,
            ad_tracks_stereo.len(),
            comm_desc
        ))
    } else {
        let mut msg = String::from_utf8_lossy(&stderr).trim().to_string();
        if msg.is_empty() {
            msg = String::from_utf8_lossy(&stdout).trim().to_string();
        }
        Err(format!("mkvmerge failed (code {}): {}", code, msg))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolBundle {
    Ffmpeg,
    MkvToolNix,
}

impl ToolBundle {
    pub fn label(self) -> &'static str {
        match self {
            ToolBundle::Ffmpeg => "FFmpeg & FFprobe",
            ToolBundle::MkvToolNix => "MKVToolNix",
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            ToolBundle::Ffmpeg => "ffmpeg",
            ToolBundle::MkvToolNix => "mkvtoolnix",
        }
    }
}

/// Returns the preferred install directory for a downloaded tool bundle:
/// `<exe_dir>/<folder_name>` when writable, falling back to `<config_dir>/tools/<folder_name>`
/// on read-only install locations (e.g. macOS `/Applications/ADMaster.app` or `/usr/bin`).
pub fn tool_install_dir(bundle: ToolBundle) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let candidate = parent.join(bundle.folder_name());
            if dir_is_writable(&candidate) {
                return candidate;
            }
        }
    }
    if let Some(cfg_dir) = AppConfig::config_file_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        return cfg_dir.join("tools").join(bundle.folder_name());
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(bundle.folder_name())
}

fn dir_is_writable(dir: &Path) -> bool {
    let existed = dir.exists();
    if !existed && fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".admaster_write_test_{}", std::process::id()));
    let ok = fs::write(&probe, b"ok").is_ok();
    let _ = fs::remove_file(&probe);
    if !existed && !ok {
        let _ = fs::remove_dir(dir);
    }
    ok
}

fn download_url_to_file(url: &str, out_path: &Path) -> Result<(), String> {
    let curl_bin = if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    };
    let mut cmd = Command::new(curl_bin);
    cmd.args([
        "-fSL",
        "--retry",
        "2",
        "--connect-timeout",
        "20",
        "-A",
        "ADMaster/3.0",
        "-o",
    ]);
    cmd.arg(out_path);
    cmd.arg(url);
    cmd.stdin(Stdio::null());
    apply_no_window(&mut cmd);

    if let Ok(out) = cmd.output() {
        if out.status.success()
            && out_path.exists()
            && fs::metadata(out_path).map(|m| m.len()).unwrap_or(0) > 1024
        {
            return Ok(());
        }
        let err_msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !cfg!(target_os = "windows") && !cfg!(target_os = "linux") {
            return Err(format!("Download failed from {}: {}", url, err_msg));
        }
    }

    #[cfg(target_os = "windows")]
    {
        let ps_cmd = format!(
            "$ProgressPreference='SilentlyContinue'; Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'",
            url.replace('\'', "''"),
            out_path.to_string_lossy().replace('\'', "''")
        );
        let mut ps = Command::new("powershell");
        ps.args(["-NoProfile", "-Command", &ps_cmd])
            .stdin(Stdio::null());
        apply_no_window(&mut ps);
        let out = ps
            .output()
            .map_err(|e| format!("Failed to launch PowerShell downloader: {}", e))?;
        if out.status.success()
            && out_path.exists()
            && fs::metadata(out_path).map(|m| m.len()).unwrap_or(0) > 1024
        {
            return Ok(());
        }
        return Err(format!(
            "Download failed from {}: {}",
            url,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut wget = Command::new("wget");
        wget.args(["-q", "-O"])
            .arg(out_path)
            .arg(url)
            .stdin(Stdio::null());
        let out = wget
            .output()
            .map_err(|e| format!("Neither curl nor wget could download {}: {}", url, e))?;
        if out.status.success()
            && out_path.exists()
            && fs::metadata(out_path).map(|m| m.len()).unwrap_or(0) > 1024
        {
            return Ok(());
        }
        return Err(format!(
            "Download failed from {}: {}",
            url,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    #[cfg(target_os = "macos")]
    Err(format!("Failed to download {}", url))
}

fn fetch_latest_mkvtoolnix_version() -> String {
    const FALLBACK: &str = "103.0";
    let curl_bin = if cfg!(target_os = "windows") {
        "curl.exe"
    } else {
        "curl"
    };
    let mut cmd = Command::new(curl_bin);
    cmd.args([
        "-fsSL",
        "--connect-timeout",
        "10",
        "-A",
        "ADMaster/3.0",
        "https://mkvtoolnix.download/latest-release.xml",
    ])
    .stdin(Stdio::null());
    apply_no_window(&mut cmd);

    let Ok(out) = cmd.output() else {
        return FALLBACK.to_string();
    };
    if !out.status.success() {
        return FALLBACK.to_string();
    }
    let body = String::from_utf8_lossy(&out.stdout);
    if let Some(start) = body.find("<version>") {
        let rest = &body[start + 9..];
        if let Some(end) = rest.find("</version>") {
            let ver = rest[..end].trim();
            if !ver.is_empty()
                && ver.len() <= 16
                && ver.chars().all(|c| c.is_ascii_digit() || c == '.')
            {
                return ver.to_string();
            }
        }
    }
    FALLBACK.to_string()
}

#[cfg(not(target_os = "macos"))]
fn find_file_recursive(root: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                if fname.eq_ignore_ascii_case(target_name) {
                    return Some(p);
                }
            }
        } else if p.is_dir() {
            if let Some(found) = find_file_recursive(&p, target_name) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn copy_ext_recursive(root: &Path, ext: &str, dest_dir: &Path) {
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let matches = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| e.eq_ignore_ascii_case(ext))
                    .unwrap_or(false);
                if matches {
                    if let Some(fname) = p.file_name() {
                        let _ = fs::copy(&p, dest_dir.join(fname));
                    }
                }
            } else if p.is_dir() {
                copy_ext_recursive(&p, ext, dest_dir);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn extract_zip_windows(zip_path: &Path, out_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("Failed to create extract dir: {}", e))?;
    let mut tar = Command::new("tar.exe");
    tar.args(["-xf"])
        .arg(zip_path)
        .arg("-C")
        .arg(out_dir)
        .stdin(Stdio::null());
    apply_no_window(&mut tar);
    if let Ok(out) = tar.output() {
        if out.status.success() {
            return Ok(());
        }
    }
    let ps_cmd = format!(
        "$ProgressPreference='SilentlyContinue'; Expand-Archive -Force -Path '{}' -DestinationPath '{}'",
        zip_path.to_string_lossy().replace('\'', "''"),
        out_dir.to_string_lossy().replace('\'', "''")
    );
    let mut ps = Command::new("powershell");
    ps.args(["-NoProfile", "-Command", &ps_cmd])
        .stdin(Stdio::null());
    apply_no_window(&mut ps);
    let out = ps
        .output()
        .map_err(|e| format!("Failed to extract archive: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Archive extraction failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(path, perms);
    }
}

/// Downloads and installs FFmpeg+FFprobe or MKVToolNix for the current OS into
/// `<exe_dir>/ffmpeg/` or `<exe_dir>/mkvtoolnix/` (or writable fallback).
pub fn download_and_install_tool<F>(bundle: ToolBundle, mut on_status: F) -> Result<PathBuf, String>
where
    F: FnMut(String),
{
    let dest_dir = tool_install_dir(bundle);
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Cannot create '{}': {}", dest_dir.display(), e))?;

    let stage_dir = std::env::temp_dir().join(format!(
        "admaster_dl_{}_{}",
        bundle.folder_name(),
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Cannot create temp folder: {}", e))?;

    let result = match bundle {
        ToolBundle::Ffmpeg => install_ffmpeg_for_os(&dest_dir, &stage_dir, &mut on_status),
        ToolBundle::MkvToolNix => install_mkvtoolnix_for_os(&dest_dir, &stage_dir, &mut on_status),
    };

    let _ = fs::remove_dir_all(&stage_dir);
    result.map(|()| dest_dir)
}

fn install_ffmpeg_for_os<F: FnMut(String)>(
    dest_dir: &Path,
    stage_dir: &Path,
    on_status: &mut F,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let url = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
        let zip_path = stage_dir.join("ffmpeg.zip");
        let ext_dir = stage_dir.join("unpacked");
        on_status("Downloading FFmpeg for Windows (~115 MB)...".to_string());
        download_url_to_file(url, &zip_path)?;
        on_status("Extracting ffmpeg.exe and ffprobe.exe...".to_string());
        extract_zip_windows(&zip_path, &ext_dir)?;
        let ff = find_file_recursive(&ext_dir, "ffmpeg.exe")
            .ok_or_else(|| "ffmpeg.exe not found inside downloaded archive".to_string())?;
        let fp = find_file_recursive(&ext_dir, "ffprobe.exe")
            .ok_or_else(|| "ffprobe.exe not found inside downloaded archive".to_string())?;
        fs::copy(&ff, dest_dir.join("ffmpeg.exe"))
            .map_err(|e| format!("Failed to copy ffmpeg.exe: {}", e))?;
        fs::copy(&fp, dest_dir.join("ffprobe.exe"))
            .map_err(|e| format!("Failed to copy ffprobe.exe: {}", e))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let (ff_url, fp_url) = if cfg!(target_arch = "aarch64") {
            (
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/snapshot/ffmpeg.zip",
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/snapshot/ffprobe.zip",
            )
        } else {
            (
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip",
                "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffprobe.zip",
            )
        };
        let ff_zip = stage_dir.join("ffmpeg.zip");
        let fp_zip = stage_dir.join("ffprobe.zip");
        on_status("Downloading FFmpeg for macOS (~30 MB)...".to_string());
        download_url_to_file(ff_url, &ff_zip)?;
        on_status("Downloading FFprobe for macOS (~30 MB)...".to_string());
        download_url_to_file(fp_url, &fp_zip)?;
        on_status("Extracting ffmpeg and ffprobe...".to_string());
        for z in [&ff_zip, &fp_zip] {
            let out = Command::new("unzip")
                .args(["-qo"])
                .arg(z)
                .arg("-d")
                .arg(dest_dir)
                .output()
                .map_err(|e| format!("Failed to run unzip: {}", e))?;
            if !out.status.success() {
                return Err(format!(
                    "unzip failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        }
        let ff = dest_dir.join("ffmpeg");
        let fp = dest_dir.join("ffprobe");
        if !ff.exists() || !fp.exists() {
            return Err("Extracted ffmpeg/ffprobe binaries not found".to_string());
        }
        set_executable(&ff);
        set_executable(&fp);
        let _ = Command::new("xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(dest_dir)
            .output();
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz";
        let tar_path = stage_dir.join("ffmpeg.tar.xz");
        let ext_dir = stage_dir.join("unpacked");
        fs::create_dir_all(&ext_dir)
            .map_err(|e| format!("Failed to create extract dir: {}", e))?;
        on_status("Downloading FFmpeg for Linux (~65 MB)...".to_string());
        download_url_to_file(url, &tar_path)?;
        on_status("Extracting ffmpeg and ffprobe...".to_string());
        let out = Command::new("tar")
            .args(["-xJf"])
            .arg(&tar_path)
            .arg("-C")
            .arg(&ext_dir)
            .output()
            .map_err(|e| format!("Failed to run tar: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "tar extraction failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let ff = find_file_recursive(&ext_dir, "ffmpeg")
            .ok_or_else(|| "ffmpeg not found inside downloaded archive".to_string())?;
        let fp = find_file_recursive(&ext_dir, "ffprobe")
            .ok_or_else(|| "ffprobe not found inside downloaded archive".to_string())?;
        let dst_ff = dest_dir.join("ffmpeg");
        let dst_fp = dest_dir.join("ffprobe");
        fs::copy(&ff, &dst_ff).map_err(|e| format!("Failed to copy ffmpeg: {}", e))?;
        fs::copy(&fp, &dst_fp).map_err(|e| format!("Failed to copy ffprobe: {}", e))?;
        set_executable(&dst_ff);
        set_executable(&dst_fp);
        Ok(())
    }
}

fn install_mkvtoolnix_for_os<F: FnMut(String)>(
    dest_dir: &Path,
    stage_dir: &Path,
    on_status: &mut F,
) -> Result<(), String> {
    on_status("Checking latest MKVToolNix release...".to_string());
    let ver = fetch_latest_mkvtoolnix_version();

    #[cfg(target_os = "windows")]
    {
        let url = format!(
            "https://mkvtoolnix.download/windows/releases/{}/mkvtoolnix-64-bit-{}.zip",
            ver, ver
        );
        let zip_path = stage_dir.join("mkvtoolnix.zip");
        let ext_dir = stage_dir.join("unpacked");
        on_status(format!("Downloading MKVToolNix v{} for Windows...", ver));
        download_url_to_file(&url, &zip_path)?;
        on_status("Extracting mkvmerge, mkvpropedit, and mkvextract...".to_string());
        extract_zip_windows(&zip_path, &ext_dir)?;
        for bin_name in ["mkvmerge.exe", "mkvpropedit.exe", "mkvextract.exe"] {
            let src = find_file_recursive(&ext_dir, bin_name)
                .ok_or_else(|| format!("{} not found inside downloaded archive", bin_name))?;
            fs::copy(&src, dest_dir.join(bin_name))
                .map_err(|e| format!("Failed to copy {}: {}", bin_name, e))?;
        }
        copy_ext_recursive(&ext_dir, "dll", dest_dir);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let url = format!("https://mkvtoolnix.download/macos/MKVToolNix-{}.dmg", ver);
        let dmg_path = stage_dir.join("mkvtoolnix.dmg");
        let mnt_dir = stage_dir.join("mnt");
        fs::create_dir_all(&mnt_dir)
            .map_err(|e| format!("Failed to create mount point: {}", e))?;
        on_status(format!("Downloading MKVToolNix v{} for macOS...", ver));
        download_url_to_file(&url, &dmg_path)?;
        on_status("Mounting disk image and installing MKVToolNix.app...".to_string());
        let attach = Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
            .arg(&mnt_dir)
            .arg(&dmg_path)
            .output()
            .map_err(|e| format!("Failed to run hdiutil: {}", e))?;
        if !attach.status.success() {
            return Err(format!(
                "hdiutil attach failed: {}",
                String::from_utf8_lossy(&attach.stderr).trim()
            ));
        }

        let app_src = fs::read_dir(&mnt_dir)
            .ok()
            .and_then(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .find(|p| p.extension().and_then(|s| s.to_str()) == Some("app"))
            });
        let copy_res = if let Some(src_app) = app_src {
            let dst_app = dest_dir.join("MKVToolNix.app");
            let _ = fs::remove_dir_all(&dst_app);
            let cp = Command::new("cp")
                .args(["-R"])
                .arg(&src_app)
                .arg(&dst_app)
                .output()
                .map_err(|e| format!("Failed to copy MKVToolNix.app: {}", e))?;
            if cp.status.success() {
                let _ = Command::new("xattr")
                    .args(["-dr", "com.apple.quarantine"])
                    .arg(&dst_app)
                    .output();
                Ok(())
            } else {
                Err(format!(
                    "Failed to copy MKVToolNix.app: {}",
                    String::from_utf8_lossy(&cp.stderr).trim()
                ))
            }
        } else {
            Err("MKVToolNix .app bundle not found inside DMG".to_string())
        };

        let _ = Command::new("hdiutil")
            .args(["detach", "-quiet"])
            .arg(&mnt_dir)
            .output();
        copy_res
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let url = format!(
            "https://mkvtoolnix.download/appimage/MKVToolNix_GUI-{}-x86_64.AppImage",
            ver
        );
        let appimg_path = stage_dir.join("MKVToolNix.AppImage");
        on_status(format!("Downloading MKVToolNix v{} for Linux (~60 MB)...", ver));
        download_url_to_file(&url, &appimg_path)?;
        set_executable(&appimg_path);
        on_status("Extracting mkvmerge, mkvpropedit, and mkvextract...".to_string());
        let extract = Command::new(&appimg_path)
            .arg("--appimage-extract")
            .current_dir(stage_dir)
            .output()
            .map_err(|e| format!("Failed to extract MKVToolNix AppImage: {}", e))?;
        if !extract.status.success() {
            return Err(format!(
                "MKVToolNix AppImage extraction failed: {}",
                String::from_utf8_lossy(&extract.stderr).trim()
            ));
        }
        let squash_usr = stage_dir.join("squashfs-root").join("usr");
        let app_dir = dest_dir.join("_app");
        let _ = fs::remove_dir_all(&app_dir);
        fs::create_dir_all(app_dir.join("bin"))
            .map_err(|e| format!("Failed to create _app/bin: {}", e))?;
        for tool in ["mkvmerge", "mkvpropedit", "mkvextract"] {
            let src = find_file_recursive(&squash_usr, tool)
                .ok_or_else(|| format!("{} not found inside MKVToolNix AppImage", tool))?;
            let dst = app_dir.join("bin").join(tool);
            fs::copy(&src, &dst).map_err(|e| format!("Failed to copy {}: {}", tool, e))?;
            set_executable(&dst);
        }
        let src_lib = squash_usr.join("lib");
        if src_lib.is_dir() {
            let _ = Command::new("cp")
                .args(["-a"])
                .arg(&src_lib)
                .arg(app_dir.join("lib"))
                .output();
        }
        for tool in ["mkvmerge", "mkvpropedit", "mkvextract"] {
            let wrapper = dest_dir.join(tool);
            let script = format!(
                "#!/bin/sh\nDIR=\"$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\"\nexport LD_LIBRARY_PATH=\"$DIR/_app/lib:$DIR/_app/lib/x86_64-linux-gnu:${{LD_LIBRARY_PATH:-}}\"\nexec \"$DIR/_app/bin/{}\" \"$@\"\n",
                tool
            );
            fs::write(&wrapper, script)
                .map_err(|e| format!("Failed to write {} wrapper: {}", tool, e))?;
            set_executable(&wrapper);
        }
        Ok(())
    }
}

#[cfg(test)]
mod speed_filter_tests {
    use super::speed_correction_filters;

    fn net_clock(filters: &[String], out_sr: u32) -> f64 {
        let n = |f: &str, key: &str| f.trim_start_matches(key).parse::<f64>().unwrap();
        n(&filters[0], "asetrate=") * (out_sr as f64) / n(&filters[1], "aresample=")
    }

    #[test]
    fn pitch_preserved_uses_tempo_only_never_a_rate_change() {
        let stretch = 25.0 / 23.976023976;
        let f = speed_correction_filters(44100, stretch, 48000, true);
        assert_eq!(f.len(), 1);
        assert!(f[0].starts_with("atempo="), "{f:?}");
        let tempo: f64 = f[0].trim_start_matches("atempo=").parse().unwrap();
        assert!((tempo - 23.976023976 / 25.0).abs() < 1e-8);
        assert!(!f.iter().any(|x| x.contains("asetrate")));
        assert!(speed_correction_filters(44100, 1.0, 48000, true)[0].starts_with("atempo=1.000"));
    }

    #[test]
    fn invalid_requests_leave_audio_untouched() {
        assert!(speed_correction_filters(0, 1.04, 48000, false).is_empty());
        assert!(speed_correction_filters(48000, 0.0, 48000, false).is_empty());
        assert!(speed_correction_filters(48000, f64::NAN, 48000, false).is_empty());
        assert!(speed_correction_filters(48000, 1.04, 0, false).is_empty());
    }

    #[test]
    fn pal_clock_is_exact_for_common_rates() {
        let stretch = 25.0 / 23.976023976;
        for (in_sr, out_sr) in [
            (44100_u32, 48000_u32),
            (48000, 48000),
            (44100, 8000),
            (48000, 8000),
            (32000, 48000),
        ] {
            let f = speed_correction_filters(in_sr, stretch, out_sr, false);
            assert_eq!(f[2], format!("asetrate={}", out_sr));
            let exact = (in_sr as f64) / stretch;
            let rel = (net_clock(&f, out_sr) - exact).abs() / exact;
            assert!(rel < 1e-8, "{in_sr}->{out_sr}: rel err {rel}");
        }
        assert_eq!(
            speed_correction_filters(44100, stretch, 48000, false),
            vec![
                "asetrate=42336".to_string(),
                "aresample=48048".to_string(),
                "asetrate=48000".to_string()
            ]
        );
    }
}

#[cfg(test)]
mod wav_pad_tests {
    use super::*;

    fn write_wav(path: &Path, frames: u32, sr: u32, tail_chunk: bool) {
        let ch = 2u16;
        let data_bytes = frames * (ch as u32) * 2;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_bytes + if tail_chunk { 12 } else { 0 }).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&ch.to_le_bytes());
        b.extend_from_slice(&sr.to_le_bytes());
        b.extend_from_slice(&(sr * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..frames {
            let v = ((i % 200) as i16 - 100) * 100; // non-silent ramp so we can see it is preserved
            b.extend_from_slice(&v.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        if tail_chunk {
            b.extend_from_slice(b"LIST");
            b.extend_from_slice(&4u32.to_le_bytes());
            b.extend_from_slice(b"INFO");
        }
        std::fs::write(path, b).unwrap();
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("admaster_{}_{}.wav", name, std::process::id()))
    }

    #[test]
    fn pads_with_silence_keeps_audio_and_fixes_headers() {
        let p = tmp("pad");
        write_wav(&p, 48_000, 48_000, false); // 1.0 s
        assert!(pad_wav_with_silence(&p, 2.5).unwrap());
        let l = parse_wav_layout(&p).unwrap();
        assert_eq!(l.total_frames, 120_000);
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(bytes.len() as u64, l.data_offset + l.data_bytes);
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
        let (mono, sr) = read_wav_mono_f32(&p).unwrap();
        assert_eq!(sr, 48_000);
        assert!(
            mono[..48_000].iter().any(|v| v.abs() > 0.01),
            "original audio must survive"
        );
        assert!(
            mono[48_000..].iter().all(|v| *v == 0.0),
            "padding must be digital silence"
        );
        assert!(
            !pad_wav_with_silence(&p, 2.0).unwrap(),
            "already long enough: no-op"
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn refuses_layouts_it_cannot_extend_safely() {
        let p = tmp("trail");
        write_wav(&p, 48_000, 48_000, true); // a chunk follows the audio
        assert!(!pad_wav_with_silence(&p, 5.0).unwrap());
        assert_eq!(parse_wav_layout(&p).unwrap().total_frames, 48_000);
        let _ = std::fs::remove_file(&p);
        assert!(!pad_wav_with_silence(Path::new("/nonexistent/none.wav"), 5.0).is_ok());
    }
}
