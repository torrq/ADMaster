use admaster::config::AppConfig;
use crossbeam_channel::{unbounded, Sender};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechPriority {
    Polite,
    Interrupt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarconKind {
    ProgressTick(u32),
    StageStart(usize),
    Success,
    Warning,
    Error,
    Heartbeat,
    Click,
}

enum AudioCmd {
    Speak {
        text: String,
        priority: SpeechPriority,
        rate: f32,
    },
    Earcon {
        kind: EarconKind,
        volume: f32,
    },
    PlayClipSamples {
        playback_id: u64,
        samples: Vec<f32>,
        channels: u16,
        sample_rate: u32,
        active_id: Arc<AtomicU64>,
    },
    StopClip,
}

pub struct SpeechAndAudio {
    tx: Sender<AudioCmd>,
    active_clip_id: Arc<AtomicU64>,
    next_clip_id: AtomicU64,
}

impl Default for SpeechAndAudio {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeechAndAudio {
    pub fn new() -> Self {
        let (tx, rx) = unbounded::<AudioCmd>();
        std::thread::spawn(move || {
            let mut backend = WorkerAudio::init();
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    AudioCmd::Speak {
                        text,
                        priority,
                        rate,
                    } => {
                        backend.speak(&text, priority, rate);
                    }
                    AudioCmd::Earcon { kind, volume } => {
                        backend.play_earcon(kind, volume);
                    }
                    AudioCmd::PlayClipSamples {
                        playback_id,
                        samples,
                        channels,
                        sample_rate,
                        active_id,
                    } => {
                        backend.play_clip_samples(
                            playback_id,
                            samples,
                            channels,
                            sample_rate,
                            &active_id,
                        );
                    }
                    AudioCmd::StopClip => {
                        backend.stop_preview();
                    }
                }
            }
        });
        Self {
            tx,
            active_clip_id: Arc::new(AtomicU64::new(0)),
            next_clip_id: AtomicU64::new(1),
        }
    }

    pub fn speak(&self, cfg: &AppConfig, text: impl Into<String>, priority: SpeechPriority) {
        if !cfg.speech_enabled {
            return;
        }
        let msg = text.into();
        if msg.trim().is_empty() {
            return;
        }
        let _ = self.tx.send(AudioCmd::Speak {
            text: msg,
            priority,
            rate: cfg.speech_rate,
        });
    }

    pub fn speak_forced(&self, rate: f32, text: impl Into<String>, priority: SpeechPriority) {
        let msg = text.into();
        if msg.trim().is_empty() {
            return;
        }
        let _ = self.tx.send(AudioCmd::Speak {
            text: msg,
            priority,
            rate,
        });
    }

    pub fn earcon(&self, cfg: &AppConfig, kind: EarconKind) {
        if !cfg.earcons_enabled || cfg.earcon_volume <= 0.01 {
            return;
        }
        let _ = self.tx.send(AudioCmd::Earcon {
            kind,
            volume: cfg.earcon_volume,
        });
    }

    pub fn earcon_forced(&self, volume: f32, kind: EarconKind) {
        let _ = self.tx.send(AudioCmd::Earcon {
            kind,
            volume: volume.clamp(0.05, 1.0),
        });
    }

    /// Extracts an 8-second stereo preview clip via FFmpeg on a worker thread and plays it
    /// non-blockingly through the shared audio backend. Calling again or calling
    /// `stop_preview_clip` immediately silences the prior clip and cancels stale decodes.
    pub fn play_preview_clip(
        &self,
        ffmpeg_bin: PathBuf,
        audio_path: PathBuf,
        stream_selector: Option<String>,
        start_sec: f64,
        duration_sec: f64,
    ) -> u64 {
        let mut id = self.next_clip_id.fetch_add(1, Ordering::Relaxed);
        if id == 0 {
            id = self.next_clip_id.fetch_add(1, Ordering::Relaxed).max(1);
        }
        self.active_clip_id.store(id, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::StopClip);

        let tx = self.tx.clone();
        let active_id = Arc::clone(&self.active_clip_id);
        let start = start_sec.max(0.0);
        let dur = duration_sec.clamp(1.0, 20.0);

        std::thread::spawn(move || {
            let Some(samples) =
                decode_preview_pcm_f32(&ffmpeg_bin, &audio_path, stream_selector.as_deref(), start, dur)
            else {
                let _ = active_id.compare_exchange(id, 0, Ordering::Relaxed, Ordering::Relaxed);
                return;
            };
            if samples.is_empty() || active_id.load(Ordering::Relaxed) != id {
                let _ = active_id.compare_exchange(id, 0, Ordering::Relaxed, Ordering::Relaxed);
                return;
            }
            let _ = tx.send(AudioCmd::PlayClipSamples {
                playback_id: id,
                samples,
                channels: 2,
                sample_rate: 48_000,
                active_id,
            });
        });

        id
    }

    pub fn stop_preview_clip(&self) {
        self.active_clip_id.store(0, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::StopClip);
    }

    pub fn is_preview_playing(&self, playback_id: u64) -> bool {
        playback_id != 0 && self.active_clip_id.load(Ordering::Relaxed) == playback_id
    }
}

fn decode_preview_pcm_f32(
    ffmpeg_bin: &PathBuf,
    audio_path: &PathBuf,
    stream_selector: Option<&str>,
    start_sec: f64,
    duration_sec: f64,
) -> Option<Vec<f32>> {
    use std::process::{Command, Stdio};

    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &format!("{:.3}", start_sec),
        "-t",
        &format!("{:.3}", duration_sec),
        "-i",
    ]);
    cmd.arg(audio_path);
    if let Some(sel) = stream_selector {
        let trimmed = sel.trim();
        if !trimmed.is_empty() {
            cmd.args(["-map", trimmed]);
        }
    }
    cmd.args([
        "-vn",
        "-sn",
        "-dn",
        "-ac",
        "2",
        "-ar",
        "48000",
        "-f",
        "f32le",
        "pipe:1",
    ]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.len() < 8 {
        return None;
    }
    let mut samples = Vec::with_capacity(out.stdout.len() / 4);
    for chunk in out.stdout.chunks_exact(4) {
        let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        samples.push(if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 });
    }
    Some(samples)
}

pub fn detect_screen_reader() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(
                uiAction: u32,
                uiParam: u32,
                pvParam: *mut u32,
                fWinIni: u32,
            ) -> i32;
        }
        const SPI_GETSCREENREADER: u32 = 0x0046;
        let mut active: u32 = 0;
        let ok = unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, &mut active, 0) };
        ok != 0 && active != 0
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "voiceOverOnOffKey"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| matches!(s.trim(), "1" | "true" | "YES"))
            .unwrap_or(false)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if std::env::var("ACCESSIBILITY_ENABLED")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            return true;
        }
        std::process::Command::new("pgrep")
            .args(["-x", "orca"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

struct WorkerAudio {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    tts: Option<tts::Tts>,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    mixer_handle: Option<rodio::MixerDeviceSink>,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    preview_player: Option<rodio::Player>,
    #[cfg(all(unix, not(target_os = "macos")))]
    preview_child: Option<std::process::Child>,
    #[cfg(all(unix, not(target_os = "macos")))]
    preview_wav: Option<PathBuf>,
}

impl WorkerAudio {
    fn init() -> Self {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let tts = tts::Tts::default().ok();
            let mixer_handle = rodio::DeviceSinkBuilder::open_default_sink().ok();
            Self {
                tts,
                mixer_handle,
                preview_player: None,
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Self {
                preview_child: None,
                preview_wav: None,
            }
        }
    }

    fn stop_preview(&mut self) {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            if let Some(player) = self.preview_player.take() {
                player.stop();
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Some(mut child) = self.preview_child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(p) = self.preview_wav.take() {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    fn play_clip_samples(
        &mut self,
        playback_id: u64,
        samples: Vec<f32>,
        channels: u16,
        sample_rate: u32,
        active_id: &Arc<AtomicU64>,
    ) {
        self.stop_preview();
        if active_id.load(Ordering::Relaxed) != playback_id {
            return;
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            if let Some(ref stream) = self.mixer_handle {
                if let (Some(ch), Some(sr)) = (
                    std::num::NonZero::new(channels),
                    std::num::NonZero::new(sample_rate),
                ) {
                    let player = rodio::Player::connect_new(stream.mixer());
                    player.append(rodio::buffer::SamplesBuffer::new(ch, sr, samples));
                    self.preview_player = Some(player);
                    return;
                }
            }
            let _ = active_id.compare_exchange(playback_id, 0, Ordering::Relaxed, Ordering::Relaxed);
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Some((child, wav_path)) =
                spawn_pcm_linux_wav(&samples, channels, sample_rate, playback_id)
            {
                self.preview_child = Some(child);
                self.preview_wav = Some(wav_path);
            } else {
                let _ =
                    active_id.compare_exchange(playback_id, 0, Ordering::Relaxed, Ordering::Relaxed);
            }
        }
    }

    fn speak(&mut self, text: &str, priority: SpeechPriority, rate: f32) {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            if let Some(ref mut engine) = self.tts {
                let min_r = engine.min_rate();
                let max_r = engine.max_rate();
                let norm = engine.normal_rate();
                let mapped = if rate >= 1.0 {
                    let frac = ((rate - 1.0) / 1.5).clamp(0.0, 1.0);
                    norm + frac * (max_r - norm)
                } else {
                    let frac = ((1.0 - rate) / 0.5).clamp(0.0, 1.0);
                    norm - frac * (norm - min_r)
                };
                let _ = engine.set_rate(mapped);
                let interrupt = priority == SpeechPriority::Interrupt;
                let _ = engine.speak(text, interrupt);
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if priority == SpeechPriority::Interrupt {
                let _ = std::process::Command::new("spd-say").arg("-C").spawn();
            }
            let spd_rate = (((rate - 1.0) * 60.0).round() as i32).clamp(-100, 100);
            let _ = std::process::Command::new("spd-say")
                .args(["-r", &spd_rate.to_string(), text])
                .spawn();
        }
    }

    fn play_earcon(&mut self, kind: EarconKind, volume: f32) {
        let samples = synthesize_earcon_pcm(kind, volume);
        if samples.is_empty() {
            return;
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            if let Some(ref stream) = self.mixer_handle {
                let player = rodio::Player::connect_new(stream.mixer());
                let ch = std::num::NonZero::new(1u16).unwrap();
                let sr = std::num::NonZero::new(44100u32).unwrap();
                let buf = rodio::buffer::SamplesBuffer::new(ch, sr, samples);
                player.append(buf);
                player.detach();
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            play_pcm_linux_wav(&samples);
        }
    }
}

fn synthesize_earcon_pcm(kind: EarconKind, volume: f32) -> Vec<f32> {
    let sr = 44100.0f32;
    let vol = volume.clamp(0.0, 1.0) * 0.28;
    let mut notes: Vec<(f32, f32, f32)> = Vec::new(); // (freq_hz, start_sec, dur_sec)

    match kind {
        EarconKind::ProgressTick(pct) => {
            let frac = (pct.clamp(0, 100) as f32) / 100.0;
            let hz = 330.0 + frac * 550.0;
            notes.push((hz, 0.0, 0.070));
        }
        EarconKind::StageStart(stage) => match stage.min(3) {
            0 => {
                notes.push((392.0, 0.0, 0.075));
                notes.push((493.9, 0.08, 0.095));
            }
            1 => {
                notes.push((440.0, 0.0, 0.075));
                notes.push((554.4, 0.08, 0.095));
            }
            2 => {
                notes.push((493.9, 0.0, 0.075));
                notes.push((659.3, 0.08, 0.095));
            }
            _ => {
                notes.push((523.3, 0.0, 0.075));
                notes.push((784.0, 0.08, 0.11));
            }
        },
        EarconKind::Success => {
            notes.push((523.25, 0.00, 0.09)); // C5
            notes.push((659.25, 0.08, 0.09)); // E5
            notes.push((783.99, 0.16, 0.09)); // G5
            notes.push((1046.5, 0.24, 0.18)); // C6
        }
        EarconKind::Warning => {
            notes.push((587.33, 0.00, 0.11));
            notes.push((587.33, 0.15, 0.14));
        }
        EarconKind::Error => {
            notes.push((220.0, 0.00, 0.14));
            notes.push((196.0, 0.16, 0.18));
        }
        EarconKind::Heartbeat => {
            notes.push((293.66, 0.0, 0.045));
        }
        EarconKind::Click => {
            notes.push((660.0, 0.0, 0.032));
        }
    }

    let total_sec = notes
        .iter()
        .map(|(_, st, d)| st + d)
        .fold(0.0f32, f32::max);
    let total_samples = ((total_sec * sr).ceil() as usize).max(1);
    let mut out = vec![0.0f32; total_samples];

    for (hz, start_sec, dur_sec) in notes {
        let s0 = (start_sec * sr) as usize;
        let len = (dur_sec * sr) as usize;
        let attack = (0.012 * sr).max(1.0);
        let release = (0.025 * sr).max(1.0);
        for i in 0..len {
            let idx = s0 + i;
            if idx >= out.len() {
                break;
            }
            let t = i as f32;
            let env = if t < attack {
                t / attack
            } else if i as f32 > (len as f32 - release) {
                ((len - i) as f32 / release).max(0.0)
            } else {
                1.0
            };
            let phase = 2.0 * std::f32::consts::PI * hz * (t / sr);
            out[idx] += phase.sin() * env * vol;
        }
    }
    for s in &mut out {
        *s = s.clamp(-0.95, 0.95);
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn play_pcm_linux_wav(samples: &[f32]) {
    use std::io::Write;
    let tmp = std::env::temp_dir().join(format!("admaster_earcon_{}.wav", std::process::id()));
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&44100u32.to_le_bytes());
    wav.extend_from_slice(&(44100u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let i = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        wav.extend_from_slice(&i.to_le_bytes());
    }
    if let Ok(mut f) = std::fs::File::create(&tmp) {
        if f.write_all(&wav).is_ok() {
            let played = std::process::Command::new("paplay")
                .arg(&tmp)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !played {
                let _ = std::process::Command::new("aplay").arg(&tmp).status();
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
}

#[cfg(all(unix, not(target_os = "macos")))]
fn spawn_pcm_linux_wav(
    samples: &[f32],
    channels: u16,
    sample_rate: u32,
    playback_id: u64,
) -> Option<(std::process::Child, PathBuf)> {
    use std::io::Write;
    let tmp = std::env::temp_dir().join(format!(
        "admaster_preview_{}_{}.wav",
        std::process::id(),
        playback_id
    ));
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36 + data_bytes;
    let block_align = channels * 2;
    let byte_rate = sample_rate * (block_align as u32);
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let i = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        wav.extend_from_slice(&i.to_le_bytes());
    }
    let mut f = std::fs::File::create(&tmp).ok()?;
    f.write_all(&wav).ok()?;
    let child = std::process::Command::new("paplay")
        .arg(&tmp)
        .spawn()
        .or_else(|_| std::process::Command::new("aplay").arg(&tmp).spawn())
        .ok()?;
    Some((child, tmp))
}
