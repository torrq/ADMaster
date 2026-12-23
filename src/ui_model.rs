use crate::config::{AppConfig, TimerDisplayMode};
use crate::media::{probe_audio_streams, AudioStreamSummary, ToolPaths};
use crate::pipeline::{
    auto_discover_inputs, discover_batch_queue_dirs, format_human_duration, spawn_pipeline_job,
    JobTarget, MovieJobReport, PipelineEvent, TrackSyncResult,
};
use crossbeam_channel::{unbounded, Receiver};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveView {
    #[default]
    Workspace,
    Settings,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AboutTab {
    #[default]
    Overview,
    Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    Alignment,
    Deliverables,
    Naming,
    MkvMuxing,
    ToolPaths,
    Logs,
    Appearance,
    Speech,
}

impl SettingsSection {
    pub fn all() -> &'static [SettingsSection] {
        &[
            SettingsSection::Alignment,
            SettingsSection::Deliverables,
            SettingsSection::Naming,
            SettingsSection::MkvMuxing,
            SettingsSection::ToolPaths,
            SettingsSection::Logs,
            SettingsSection::Appearance,
            SettingsSection::Speech,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Alignment => "Alignment & Warping",
            SettingsSection::Deliverables => "Format & Encoding",
            SettingsSection::Naming => "Output Naming & AD Tags",
            SettingsSection::MkvMuxing => "MKV & Commentary",
            SettingsSection::ToolPaths => "Tools & Folders",
            SettingsSection::Logs => "Text Log & Session Logs",
            SettingsSection::Appearance => "UI, Theme & Scratch",
            SettingsSection::Speech => "Voice & Audio Cues",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SettingsSection::Alignment => {
                "Anchor correlation, PAL speed detection, Viterbi DP, and gap filling"
            }
            SettingsSection::Deliverables => {
                "Output container, bitrate, downmixing, Night Mode loudness, and threads"
            }
            SettingsSection::Naming => {
                "AD output filename syntax and MKV AD track tagging (US, UK, New, numbering)"
            }
            SettingsSection::MkvMuxing => {
                "Final MKV container multiplexing, commentary track inclusion, and MKV destination"
            }
            SettingsSection::ToolPaths => {
                "ffmpeg, ffprobe, mkvmerge, mkvpropedit, mkvextract, and output folder"
            }
            SettingsSection::Logs => {
                "Text Log font family and size, debug output, and session log file naming"
            }
            SettingsSection::Appearance => {
                "UI mode, theme, scaling, high contrast, reduce motion, and scratch handling"
            }
            SettingsSection::Speech => {
                "Screen-reader announcements, TTS speed, verbosity, and audio progress chimes"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    Success,
    Warnings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResultsTab {
    #[default]
    VisualInspector,
    TextLog,
}

#[derive(Debug, Clone)]
pub struct LiveTrackStatus {
    pub name: String,
    pub filename: String,
    pub fraction: f32,
    pub done: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackStory {
    pub headline: String,
    pub lead: String,
    pub detail: String,
    pub badge: String,
}

#[derive(Debug, Clone)]
pub struct SpotCheckItem {
    pub time_sec: f64,
    pub timestamp: String,
    pub spoken_time: String,
    pub badge: &'static str,
    pub badge_kind: u8, // 0 = filled scene (warning), 1 = intro/outro (muted), 2 = timing shift (accent)
    pub summary: String,
    pub tooltip: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressSnapshot {
    pub overall_fraction: f32,
    pub overall_pct: u32,
    pub overall_elapsed: f64,
    pub overall_eta: Option<f64>,
    pub task_fraction: f32,
    pub task_pct: u32,
    pub task_elapsed: f64,
    pub task_eta: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct OutputItem {
    pub path: PathBuf,
    pub tag: &'static str,
    pub size_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    StageChange(usize),
    ProgressTick(u32),
    Completed { warn: bool },
    Cancelled,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelNotice {
    pub kind: NoticeKind,
    pub text: String,
    pub spoken: String,
}

pub struct JobUiModel {
    pub config: AppConfig,
    pub active_view: ActiveView,
    pub about_tab: AboutTab,
    pub settings_section: SettingsSection,

    // Active pipeline job state
    pub is_running: bool,
    pub job_queue: VecDeque<JobTarget>,
    pub job_rx: Option<Receiver<PipelineEvent>>,
    pub cancel_flag: Option<Arc<AtomicBool>>,
    pub job_start_instant: Option<Instant>,
    pub task_start_instant: Option<Instant>,
    pub task_overall_start: f32,
    pub overall_fraction: f32,
    pub overall_label: String,
    pub active_stage_index: usize,
    pub stage_started_at: [Option<Instant>; 4],
    pub stage_elapsed_secs: [Option<f64>; 4],
    pub show_eta: bool,
    pub progress_completed: usize,
    pub progress_total: usize,
    pub current_step_label: String,
    pub live_movie_title: String,
    pub live_ref_filename: String,
    pub live_ref_summary: String,
    pub live_tracks: Vec<LiveTrackStatus>,

    // Explicit input staging state
    pub explicit_ref: Option<PathBuf>,
    pub explicit_ads: Vec<(String, PathBuf)>,
    pub staged_folder: Option<PathBuf>,
    pub staged_batch_dirs: Vec<PathBuf>,
    pub probed_ref_for: Option<PathBuf>,
    pub probed_ref_streams: Vec<AudioStreamSummary>,
    pub stream_probe_rx: Option<Receiver<(PathBuf, Vec<AudioStreamSummary>)>>,

    // Results & console log state
    pub status_message: String,
    pub last_was_error: bool,
    pub last_was_success: bool,
    pub console_log: String,
    pub console_lines: Vec<String>,
    pub log_filter: LogFilter,
    pub log_search: String,
    pub reports: Vec<MovieJobReport>,
    pub results_tab: ResultsTab,
    pub selected_movie_idx: usize,
    pub selected_ad_idx: usize,

    // Accessibility / Blind mode tracking
    pub last_spoken_tick_bucket: u32,
    pub blind_cancel_armed_at: Option<Instant>,
    pub blind_spot_idx: usize,
    pub last_stage_announced: Option<usize>,
}

impl JobUiModel {
    pub fn new(config: AppConfig) -> Self {
        let init_show_eta = config.default_timer_mode == TimerDisplayMode::Eta;
        Self {
            config,
            active_view: ActiveView::Workspace,
            about_tab: AboutTab::Overview,
            settings_section: SettingsSection::Alignment,
            is_running: false,
            job_queue: VecDeque::new(),
            job_rx: None,
            cancel_flag: None,
            job_start_instant: None,
            task_start_instant: None,
            task_overall_start: 0.0,
            overall_fraction: 0.0,
            overall_label: String::new(),
            active_stage_index: 0,
            stage_started_at: [None; 4],
            stage_elapsed_secs: [None; 4],
            show_eta: init_show_eta,
            progress_completed: 0,
            progress_total: 100,
            current_step_label: String::new(),
            live_movie_title: String::new(),
            live_ref_filename: String::new(),
            live_ref_summary: String::new(),
            live_tracks: Vec::new(),
            explicit_ref: None,
            explicit_ads: Vec::new(),
            staged_folder: None,
            staged_batch_dirs: Vec::new(),
            probed_ref_for: None,
            probed_ref_streams: Vec::new(),
            stream_probe_rx: None,
            status_message: "Drop a reference .mkv and audio tracks (.mp3, .m4a, .flac, .aac, .wav) or a movie folder anywhere to begin.".to_string(),
            last_was_error: false,
            last_was_success: false,
            console_log: String::new(),
            console_lines: Vec::new(),
            log_filter: LogFilter::All,
            log_search: String::new(),
            reports: Vec::new(),
            results_tab: ResultsTab::VisualInspector,
            selected_movie_idx: 0,
            selected_ad_idx: 0,
            last_spoken_tick_bucket: 0,
            blind_cancel_armed_at: None,
            blind_spot_idx: 0,
            last_stage_announced: None,
        }
    }

    pub fn can_start(&self) -> bool {
        if self.is_running {
            return false;
        }
        !self.staged_batch_dirs.is_empty()
            || (self.explicit_ref.is_some()
                && (!self.explicit_ads.is_empty() || self.config.convert_main))
    }

    pub fn clear_staging(&mut self) {
        if self.is_running {
            return;
        }
        self.explicit_ref = None;
        self.explicit_ads.clear();
        self.staged_folder = None;
        self.staged_batch_dirs.clear();
        self.probed_ref_for = None;
        self.probed_ref_streams.clear();
        self.stream_probe_rx = None;
        self.reports.clear();
        self.console_log.clear();
        self.console_lines.clear();
        self.last_was_error = false;
        self.last_was_success = false;
        self.selected_movie_idx = 0;
        self.selected_ad_idx = 0;
        self.blind_spot_idx = 0;
        self.status_message = "Ready for the next movie. Drop files or click Choose Movie.".to_string();
    }

    pub fn return_to_setup_keeping_staged(&mut self) {
        if self.is_running {
            return;
        }
        self.reports.clear();
        self.console_log.clear();
        self.console_lines.clear();
        self.last_was_error = false;
        self.last_was_success = false;
        self.selected_movie_idx = 0;
        self.selected_ad_idx = 0;
        self.blind_spot_idx = 0;
        self.update_staging_status();
    }

    pub fn swap_ad_tracks(&mut self, a: usize, b: usize) {
        if a < self.explicit_ads.len() && b < self.explicit_ads.len() && a != b {
            self.explicit_ads.swap(a, b);
            self.update_staging_status();
        }
    }

    pub fn remove_batch_dir_at(&mut self, idx: usize) {
        if idx < self.staged_batch_dirs.len() {
            self.staged_batch_dirs.remove(idx);
            let n = self.staged_batch_dirs.len();
            self.status_message = if n == 0 {
                "Batch queue cleared.".to_string()
            } else {
                format!(
                    "Loaded {} movie folder{} -- click Start Sync when ready.",
                    n,
                    if n == 1 { "" } else { "s" }
                )
            };
        }
    }

    pub fn stage_reference_file(&mut self, p: PathBuf, auto_discover_sibling_ad: bool) {
        self.staged_batch_dirs.clear();
        if self
            .staged_folder
            .as_ref()
            .map(|d| !p.starts_with(d))
            .unwrap_or(false)
        {
            self.staged_folder = None;
        }
        if auto_discover_sibling_ad && self.explicit_ads.is_empty() {
            if let Some(parent) = p.parent() {
                let (_ref_found, ads) = auto_discover_inputs(parent);
                for (lbl, ad_path) in ads {
                    if ad_path != p && !self.explicit_ads.iter().any(|(_, ex)| ex == &ad_path) {
                        self.explicit_ads.push((lbl, ad_path));
                    }
                }
            }
        }
        self.explicit_ref = Some(p);
        self.update_staging_status();
    }

    pub fn add_ad_files(&mut self, files: Vec<PathBuf>) {
        self.staged_batch_dirs.clear();
        for f in files {
            if !self.explicit_ads.iter().any(|(_, ex)| ex == &f) {
                let lbl = f
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("AD")
                    .to_string();
                self.explicit_ads.push((lbl, f));
            }
        }
        self.update_staging_status();
    }

    pub fn remove_ad_at(&mut self, idx: usize) {
        if idx < self.explicit_ads.len() {
            self.explicit_ads.remove(idx);
            self.update_staging_status();
        }
    }

    pub fn rename_ad_at(&mut self, idx: usize, name: String) {
        if let Some(entry) = self.explicit_ads.get_mut(idx) {
            entry.0 = name;
        }
    }

    pub fn update_staging_status(&mut self) {
        self.last_was_error = false;
        self.last_was_success = false;
        let movie_str = self
            .explicit_ref
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("None selected");
        let n = self.explicit_ads.len();
        let tracks_word = if n == 1 {
            "1 audio track".to_string()
        } else {
            format!("{} audio tracks", n)
        };
        self.status_message = format!("Main Movie: {}  |  Audio Tracks to Sync: {}", movie_str, tracks_word);
    }

    pub fn enqueue_or_start_job(&mut self, target: JobTarget) {
        if self.is_running {
            self.job_queue.push_back(target);
        } else {
            self.start_job(target);
        }
    }

    pub fn start_staged_job(&mut self) -> bool {
        if !self.can_start() {
            return false;
        }
        if !self.staged_batch_dirs.is_empty() {
            let dirs = std::mem::take(&mut self.staged_batch_dirs);
            for d in dirs {
                self.enqueue_or_start_job(JobTarget::Directory(d));
            }
            return true;
        }
        if let Some(rp) = self.explicit_ref.clone() {
            let matched_folder = self
                .staged_folder
                .as_ref()
                .filter(|dir| rp.starts_with(dir))
                .cloned();
            let title = matched_folder.as_ref().and_then(|dir| {
                dir.file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            });
            let out_dir = matched_folder
                .as_ref()
                .filter(|_| self.config.custom_output_dir.trim().is_empty())
                .map(|dir| dir.join("output"));
            let scratch_dir = matched_folder.as_ref().map(|dir| dir.join("scratch"));
            self.start_job(JobTarget::Explicit {
                ref_path: rp,
                ad_paths: self.explicit_ads.clone(),
                title,
                out_dir,
                scratch_dir,
                mux_video_path: None,
            });
            return true;
        }
        false
    }

    pub fn start_job(&mut self, target: JobTarget) {
        if self.is_running {
            return;
        }
        let label = target.display_label();
        let (tx, rx) = unbounded();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let now = Instant::now();
        self.prepare_job_state(&label, now);
        self.job_rx = Some(rx);
        self.cancel_flag = Some(cancel_flag.clone());

        spawn_pipeline_job(target, self.config.clone(), false, cancel_flag, tx);
    }

    pub fn prepare_job_state(&mut self, label: &str, now: Instant) {
        self.active_view = ActiveView::Workspace;
        self.is_running = true;
        self.job_start_instant = Some(now);
        self.task_start_instant = Some(now);
        self.task_overall_start = 0.0;
        self.overall_fraction = 0.0;
        self.overall_label = format!("Starting {}...", label);
        self.active_stage_index = 0;
        self.stage_started_at = [Some(now), None, None, None];
        self.stage_elapsed_secs = [None; 4];
        self.progress_completed = 0;
        self.progress_total = 100;
        self.current_step_label = format!("Inspecting {}...", label);
        self.live_movie_title = label.to_string();
        self.live_ref_filename.clear();
        self.live_ref_summary.clear();
        self.live_tracks.clear();
        self.last_was_error = false;
        self.last_was_success = false;
        self.console_log.clear();
        self.console_lines.clear();
        self.log_filter = LogFilter::All;
        self.log_search.clear();
        self.reports.clear();
        self.results_tab = ResultsTab::VisualInspector;
        self.selected_movie_idx = 0;
        self.selected_ad_idx = 0;
        self.last_spoken_tick_bucket = 0;
        self.blind_cancel_armed_at = None;
        self.blind_spot_idx = 0;
        self.last_stage_announced = None;
        self.status_message = format!("Starting {}...", label);
    }

    pub fn cancel_active_job(&mut self) {
        if let Some(ref flag) = self.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            self.blind_cancel_armed_at = None;
            self.status_message = "Cancelling sync & stopping FFmpeg...".to_string();
        }
    }

    pub fn poll_stream_probe(&mut self) -> bool {
        let mut updated = false;
        if self.probed_ref_for != self.explicit_ref {
            self.probed_ref_for = self.explicit_ref.clone();
            self.probed_ref_streams.clear();
            self.stream_probe_rx = None;
            updated = true;

            if let Some(ref_path) = self.explicit_ref.clone() {
                let ffprobe = ToolPaths::discover(&self.config).ffprobe;
                let (tx, rx) = unbounded();
                self.stream_probe_rx = Some(rx);
                std::thread::spawn(move || {
                    let streams = probe_audio_streams(&ffprobe, &ref_path);
                    let _ = tx.send((ref_path, streams));
                });
            }
        }

        if let Some(ref rx) = self.stream_probe_rx {
            if let Ok((path, streams)) = rx.try_recv() {
                if self.explicit_ref.as_ref() == Some(&path) {
                    if !streams.is_empty()
                        && !streams.iter().any(|s| s.selector == self.config.ref_stream)
                    {
                        let def_sel = streams
                            .iter()
                            .find(|s| s.is_default)
                            .map(|s| s.selector.clone())
                            .unwrap_or_else(|| streams[0].selector.clone());
                        self.config.ref_stream = def_sel;
                        let _ = self.config.save();
                    }
                    self.probed_ref_streams = streams;
                }
                self.stream_probe_rx = None;
                updated = true;
            }
        }
        updated
    }

    pub fn poll_job_events(&mut self) -> Vec<ModelNotice> {
        let mut notices = Vec::new();
        let mut finished = false;
        let mut drained = Vec::new();
        if let Some(ref rx) = self.job_rx {
            while let Ok(ev) = rx.try_recv() {
                drained.push(ev);
            }
        }
        for ev in drained {
            let (step_notices, is_done) = self.apply_pipeline_event(ev, Instant::now());
            notices.extend(step_notices);
            if is_done {
                finished = true;
            }
        }
        if finished {
            self.is_running = false;
            self.job_rx = None;
            self.cancel_flag = None;
            self.job_start_instant = None;
            self.task_start_instant = None;
            self.blind_cancel_armed_at = None;
            if let Some(next_job) = self.job_queue.pop_front() {
                self.start_job(next_job);
            }
        }
        notices
    }

    pub fn apply_pipeline_event(
        &mut self,
        ev: PipelineEvent,
        now: Instant,
    ) -> (Vec<ModelNotice>, bool) {
        let mut notices = Vec::new();
        let mut finished = false;

        match ev {
            PipelineEvent::Started { label, .. } => {
                self.status_message = format!("Running: {}", label);
                let spoken = format!("Sync started for {}.", label);
                notices.push(ModelNotice {
                    kind: NoticeKind::Info,
                    text: self.status_message.clone(),
                    spoken,
                });
            }
            PipelineEvent::JobMeta {
                movie_title,
                ref_filename,
                ref_summary,
                track_names,
            } => {
                self.live_movie_title = movie_title;
                self.live_ref_filename = ref_filename;
                self.live_ref_summary = ref_summary;
                self.live_tracks = track_names
                    .into_iter()
                    .map(|(name, filename)| LiveTrackStatus {
                        name,
                        filename,
                        fraction: 0.0,
                        done: false,
                        note: "Waiting in queue...".to_string(),
                    })
                    .collect();
            }
            PipelineEvent::TrackProgress {
                track_index,
                fraction,
                done,
                note,
            } => {
                if let Some(t) = self.live_tracks.get_mut(track_index) {
                    t.fraction = fraction.clamp(0.0, 1.0);
                    t.done = done;
                    t.note = note;
                }
            }
            PipelineEvent::LogLine(line) => {
                if !self.console_log.is_empty() {
                    self.console_log.push('\n');
                }
                self.console_log.push_str(&line);
                for sub in line.lines() {
                    self.console_lines.push(sub.to_string());
                }
                if line.is_empty() {
                    self.console_lines.push(String::new());
                }
            }
            PipelineEvent::Progress {
                overall_label,
                overall_fraction,
                stage_index,
                step_label,
                completed,
                total,
                task_changed,
            } => {
                let stage_clamped = stage_index.min(3);
                if stage_clamped != self.active_stage_index {
                    let prev = self.active_stage_index.min(3);
                    if let Some(st) = self.stage_started_at[prev] {
                        self.stage_elapsed_secs[prev] =
                            Some(now.saturating_duration_since(st).as_secs_f64());
                    }
                    self.active_stage_index = stage_clamped;
                    if self.stage_started_at[stage_clamped].is_none() {
                        self.stage_started_at[stage_clamped] = Some(now);
                    }
                } else if self.stage_started_at[stage_clamped].is_none() {
                    self.stage_started_at[stage_clamped] = Some(now);
                }

                if self.last_stage_announced != Some(stage_clamped) {
                    self.last_stage_announced = Some(stage_clamped);
                    let plain = stage_plain_label(stage_clamped);
                    notices.push(ModelNotice {
                        kind: NoticeKind::StageChange(stage_clamped),
                        text: format!("Step {} of 4: {}", stage_clamped + 1, plain),
                        spoken: format!("Step {} of 4: {}.", stage_clamped + 1, plain),
                    });
                }

                if task_changed {
                    self.task_start_instant = Some(now);
                    self.task_overall_start = overall_fraction.clamp(0.0, 1.0);
                }
                self.overall_label = overall_label;
                self.overall_fraction = overall_fraction.clamp(0.0, 1.0);
                self.current_step_label = step_label.clone();
                self.progress_completed = completed;
                self.progress_total = total.max(1);
                self.status_message = step_label;

                let tick_step = self.config.progress_tick_percent.clamp(5, 50);
                let pct = (self.overall_fraction * 100.0).floor().clamp(0.0, 99.0) as u32;
                let bucket = (pct / tick_step) * tick_step;
                if bucket > 0 && bucket > self.last_spoken_tick_bucket {
                    self.last_spoken_tick_bucket = bucket;
                    notices.push(ModelNotice {
                        kind: NoticeKind::ProgressTick(bucket),
                        text: format!("Overall progress {}%", bucket),
                        spoken: format!("{} percent.", bucket),
                    });
                }
            }
            PipelineEvent::MovieCompleted(rep) => {
                self.reports.push(rep);
            }
            PipelineEvent::BatchCompleted {
                reports,
                elapsed_secs,
            } => {
                if !reports.is_empty() {
                    self.reports = reports;
                }
                self.last_was_error = false;
                self.last_was_success = true;
                self.overall_fraction = 1.0;
                self.progress_completed = self.progress_total;
                let prev = self.active_stage_index.min(3);
                if let Some(st) = self.stage_started_at[prev] {
                    self.stage_elapsed_secs[prev] =
                        Some(now.saturating_duration_since(st).as_secs_f64());
                }
                self.status_message = format!(
                    "Completed {} movie job(s) in {}",
                    self.reports.len(),
                    format_human_duration(elapsed_secs)
                );
                let (warn, spoken) = self.build_completion_spoken();
                notices.push(ModelNotice {
                    kind: NoticeKind::Completed { warn },
                    text: self.status_message.clone(),
                    spoken,
                });
                finished = true;
            }
            PipelineEvent::Cancelled => {
                self.last_was_error = false;
                self.last_was_success = false;
                self.status_message =
                    "Sync cancelled -- active FFmpeg process stopped.".to_string();
                notices.push(ModelNotice {
                    kind: NoticeKind::Cancelled,
                    text: self.status_message.clone(),
                    spoken: "Sync cancelled.".to_string(),
                });
                finished = true;
            }
            PipelineEvent::Error(err) => {
                self.last_was_error = true;
                self.last_was_success = false;
                self.status_message = format!("Error: {}", err);
                let err_line = format!("[ERROR] {}", err);
                if !self.console_log.is_empty() {
                    self.console_log.push('\n');
                }
                self.console_log.push_str(&err_line);
                self.console_lines.push(err_line);
                let hint = friendly_error_hint(&err);
                notices.push(ModelNotice {
                    kind: NoticeKind::Error,
                    text: self.status_message.clone(),
                    spoken: format!("Sync error: {}. {}", err, hint),
                });
                finished = true;
            }
        }

        (notices, finished)
    }

    pub fn build_completion_spoken(&self) -> (bool, String) {
        let Some(rep) = self.current_report() else {
            return (false, self.status_message.clone());
        };
        let outs = collect_output_items(rep);
        if let Some(ad) = rep.ad_results.first() {
            let spots = build_spot_check_items(ad, rep.target_duration);
            let verdict = conf_verdict_label(ad.confidence);
            let warn = ad.confidence < 0.35 || !spots.is_empty();
            let spot_clause = if spots.is_empty() {
                "No spot-checks needed.".to_string()
            } else if spots.len() == 1 {
                "1 moment to spot-check. Press T to hear it.".to_string()
            } else {
                format!("{} moments to spot-check. Press T to review them.", spots.len())
            };
            let spoken = format!(
                "Sync complete for {}. {}. {} output files saved in the output folder. {}",
                rep.base_title,
                verdict,
                outs.len(),
                spot_clause
            );
            (warn, spoken)
        } else {
            let spoken = format!(
                "Sync complete for {}. {} output files saved in the output folder.",
                rep.base_title,
                outs.len()
            );
            (false, spoken)
        }
    }

    pub fn speak_live_progress_text(&self) -> String {
        if !self.is_running {
            return if !self.reports.is_empty() {
                self.build_completion_spoken().1
            } else {
                self.status_message.clone()
            };
        }
        let snap = self.progress_snapshot();
        let plain = stage_plain_label(self.active_stage_index);
        let eta_str = snap
            .overall_eta
            .map(format_eta_spoken)
            .unwrap_or_else(|| "estimating time left".to_string());
        format!(
            "Step {} of 4, {}, {} percent, {}.",
            self.active_stage_index + 1,
            plain,
            snap.overall_pct,
            eta_str
        )
    }

    pub fn stage_single_folder(&mut self, dir: &Path) -> bool {
        let (ref_file, ad_files) = auto_discover_inputs(dir);
        if ref_file.is_none() && ad_files.is_empty() {
            return false;
        }
        self.active_view = ActiveView::Workspace;
        self.reports.clear();
        self.console_log.clear();
        self.console_lines.clear();
        self.staged_batch_dirs.clear();
        self.staged_folder = Some(dir.to_path_buf());
        self.explicit_ref = ref_file;
        self.explicit_ads = ad_files;
        self.last_was_error = false;
        self.last_was_success = false;
        let folder_name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Folder");
        let n = self.explicit_ads.len();
        let tracks_word = if n == 1 {
            "1 audio track".to_string()
        } else {
            format!("{} audio tracks", n)
        };
        let movie_str = self
            .explicit_ref
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("None found");
        self.status_message = format!(
            "Loaded folder '{}' -- Main Movie: {}  |  {} (click Start Sync when ready)",
            folder_name, movie_str, tracks_word
        );
        true
    }

    pub fn stage_dropped_directories(&mut self, dirs: Vec<PathBuf>) {
        if dirs.is_empty() {
            return;
        }
        if self.config.auto_start_on_folder_drop {
            for d in dirs {
                self.enqueue_or_start_job(JobTarget::Directory(d));
            }
            return;
        }
        if self.is_running {
            self.last_was_error = false;
            self.last_was_success = false;
            self.status_message =
                "Sync in progress -- wait for it to finish before loading another folder."
                    .to_string();
            return;
        }

        let convert_main = self.config.convert_main || self.config.stereo_only;
        if dirs.len() == 1 {
            let dir = &dirs[0];
            if self.stage_single_folder(dir) {
                return;
            }
            let sub_movies = discover_batch_queue_dirs(dir, convert_main);
            if sub_movies.len() == 1 && self.stage_single_folder(&sub_movies[0]) {
                return;
            }
            if !sub_movies.is_empty() {
                self.active_view = ActiveView::Workspace;
                self.reports.clear();
                self.console_log.clear();
                self.console_lines.clear();
                self.explicit_ref = None;
                self.explicit_ads.clear();
                self.staged_folder = None;
                self.staged_batch_dirs = sub_movies;
                self.last_was_error = false;
                self.last_was_success = false;
                let folder_name = dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Folder");
                self.status_message = format!(
                    "Loaded {} movie folders from '{}' -- click Start Sync when ready.",
                    self.staged_batch_dirs.len(),
                    folder_name
                );
                return;
            }
            let folder_name = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Folder");
            self.last_was_error = true;
            self.last_was_success = false;
            self.status_message =
                format!("No video or audio files found in folder '{}'.", folder_name);
            return;
        }

        let mut valid_dirs: Vec<PathBuf> = Vec::new();
        for d in dirs {
            let (r, ads) = auto_discover_inputs(&d);
            if r.is_some() || !ads.is_empty() {
                valid_dirs.push(d);
            } else {
                for sub in discover_batch_queue_dirs(&d, convert_main) {
                    if !valid_dirs.contains(&sub) {
                        valid_dirs.push(sub);
                    }
                }
            }
        }
        if valid_dirs.len() == 1 {
            let _ = self.stage_single_folder(&valid_dirs[0]);
        } else if !valid_dirs.is_empty() {
            self.active_view = ActiveView::Workspace;
            self.reports.clear();
            self.console_log.clear();
            self.console_lines.clear();
            self.explicit_ref = None;
            self.explicit_ads.clear();
            self.staged_folder = None;
            self.staged_batch_dirs = valid_dirs;
            self.last_was_error = false;
            self.last_was_success = false;
            self.status_message = format!(
                "Loaded {} movie folders -- click Start Sync when ready.",
                self.staged_batch_dirs.len()
            );
        } else {
            self.last_was_error = true;
            self.last_was_success = false;
            self.status_message =
                "No video or audio files found in the dropped folders.".to_string();
        }
    }

    pub fn stage_dropped_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                dirs.push(p);
            } else if p.is_file() {
                files.push(p);
            }
        }
        if !dirs.is_empty() {
            self.stage_dropped_directories(dirs);
        } else if !files.is_empty() {
            if !self.is_running {
                self.active_view = ActiveView::Workspace;
                self.reports.clear();
                self.console_log.clear();
                self.console_lines.clear();
            }
            self.staged_batch_dirs.clear();

            let mut added_ref = false;
            let mut added_ads = 0usize;
            let mut ignored = Vec::new();

            for f in files {
                if is_video_or_surround_master(&f) {
                    if self
                        .staged_folder
                        .as_ref()
                        .map(|d| !f.starts_with(d))
                        .unwrap_or(false)
                    {
                        self.staged_folder = None;
                    }
                    self.explicit_ref = Some(f);
                    added_ref = true;
                } else if is_syncable_audio(&f) {
                    if !self.explicit_ads.iter().any(|(_, existing)| existing == &f) {
                        let lbl = f
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("AD")
                            .to_string();
                        self.explicit_ads.push((lbl, f));
                        added_ads += 1;
                    }
                } else {
                    ignored.push(
                        f.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file")
                            .to_string(),
                    );
                }
            }

            if added_ref || added_ads > 0 {
                self.update_staging_status();
            } else if !ignored.is_empty() {
                self.last_was_error = true;
                self.last_was_success = false;
                self.status_message =
                    format!("Unsupported dropped file(s): {}", ignored.join(", "));
            }
        }
    }

    pub fn progress_snapshot(&self) -> ProgressSnapshot {
        let now = Instant::now();
        let overall_elapsed = self
            .job_start_instant
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        let task_elapsed = self
            .task_start_instant
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        compute_progress_snapshot(
            self.overall_fraction,
            self.task_overall_start,
            overall_elapsed,
            self.progress_completed,
            self.progress_total,
            task_elapsed,
        )
    }

    pub fn filtered_log_indices(&self) -> Vec<usize> {
        let q = self.log_search.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for (idx, line) in self.console_lines.iter().enumerate() {
            let matches_filter = match self.log_filter {
                LogFilter::All => true,
                LogFilter::Success => {
                    line.contains("[SUCCESS]")
                        || line.contains("[OK]")
                        || line.contains("SUMMARY")
                        || line.contains("===")
                }
                LogFilter::Warnings => {
                    line.contains("[WARNING]")
                        || line.contains("[ERROR]")
                        || line.contains("FAILED")
                        || line.contains("[FALLBACK]")
                }
            };
            if !matches_filter {
                continue;
            }
            if !q.is_empty() && !line.to_ascii_lowercase().contains(&q) {
                continue;
            }
            out.push(idx);
        }
        out
    }

    pub fn current_report(&self) -> Option<&MovieJobReport> {
        if self.reports.is_empty() {
            None
        } else {
            let idx = self.selected_movie_idx.min(self.reports.len() - 1);
            self.reports.get(idx)
        }
    }

    pub fn current_ad_result(&self) -> Option<&TrackSyncResult> {
        let rep = self.current_report()?;
        if rep.ad_results.is_empty() {
            None
        } else {
            let idx = self.selected_ad_idx.min(rep.ad_results.len() - 1);
            rep.ad_results.get(idx)
        }
    }
}

pub fn is_video_or_surround_master(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "mkv" | "mp4" | "m2ts" | "ts" | "mov" | "avi" | "webm" | "dts" | "dtshd" | "thd"
    )
}

pub fn is_syncable_audio(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "mp3"
            | "m4a"
            | "flac"
            | "aac"
            | "ogg"
            | "oga"
            | "opus"
            | "wav"
            | "w64"
            | "ac3"
            | "eac3"
            | "mka"
    )
}

pub fn compute_progress_snapshot(
    overall_fraction: f32,
    task_overall_start: f32,
    overall_elapsed: f64,
    progress_completed: usize,
    progress_total: usize,
    task_elapsed: f64,
) -> ProgressSnapshot {
    let overall_raw = overall_fraction.clamp(0.0, 1.0);
    let overall_pct = (overall_raw * 100.0).round().clamp(0.0, 100.0) as u32;
    let total = progress_total.max(1);
    let completed = progress_completed.min(total);
    let task_raw = (completed as f32) / (total as f32);
    let task_pct = (task_raw * 100.0).round().clamp(0.0, 100.0) as u32;

    let task_eta = if task_raw >= 0.03 && task_raw < 0.999 {
        Some(task_elapsed * ((1.0 - (task_raw as f64)) / (task_raw as f64)))
    } else {
        None
    };

    let linear_overall_eta = if overall_raw >= 0.025 && overall_raw < 0.999 {
        Some(overall_elapsed * ((1.0 - (overall_raw as f64)) / (overall_raw as f64)))
    } else {
        None
    };

    let overall_eta = match (linear_overall_eta, task_eta) {
        (Some(lin_ov), Some(tk)) => {
            let task_delta = (overall_raw - task_overall_start).max(0.0) as f64;
            let est_task_share = if (task_raw as f64) >= 0.05 && task_delta > 0.0005 {
                (task_delta / (task_raw as f64))
                    .min((1.0 - (task_overall_start as f64)).max(0.0))
            } else {
                0.0
            };
            let rem_after_task = (1.0 - (task_overall_start as f64) - est_task_share).max(0.0);
            let after_eta = if rem_after_task <= 0.005 {
                0.0
            } else if task_overall_start >= 0.05 {
                let prior_elapsed = (overall_elapsed - task_elapsed).max(0.0);
                let prior_rate = prior_elapsed / (task_overall_start as f64);
                let cur_rate = if est_task_share > 0.01 {
                    (task_elapsed + tk) / est_task_share
                } else {
                    prior_rate
                };
                rem_after_task * (0.5 * prior_rate + 0.5 * cur_rate)
            } else {
                (lin_ov - tk).max(0.0)
            };
            Some((tk + after_eta).max(tk))
        }
        (Some(lin_ov), None) => Some(lin_ov),
        (None, Some(tk)) => Some(tk),
        (None, None) => None,
    };

    ProgressSnapshot {
        overall_fraction: overall_raw,
        overall_pct,
        overall_elapsed,
        overall_eta,
        task_fraction: task_raw,
        task_pct,
        task_elapsed,
        task_eta,
    }
}

pub fn stage_plain_label(idx: usize) -> &'static str {
    match idx.min(3) {
        0 => "Reading the movie audio",
        1 => "Checking speed and PAL timing",
        2 => "Matching the description to the movie",
        _ => "Saving the synced audio files",
    }
}

pub fn stage_studio_title(idx: usize) -> &'static str {
    match idx.min(3) {
        0 => "Reading Movie Audio",
        1 => "Checking Speed & PAL",
        2 => "Aligning Audio Track",
        _ => "Encoding & Mastering",
    }
}

pub fn conf_verdict_label(conf: f64) -> &'static str {
    if conf >= 0.80 {
        "Strong Match"
    } else if conf >= 0.60 {
        "Good Match"
    } else if conf >= 0.35 {
        "Fair Match"
    } else {
        "Needs Review"
    }
}

pub fn format_file_size(path: &Path) -> String {
    let bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0) as f64;
    if bytes >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", bytes / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024.0 * 1024.0 {
        format!("{:.1} MB", bytes / (1024.0 * 1024.0))
    } else if bytes >= 1024.0 {
        format!("{:.1} KB", bytes / 1024.0)
    } else if bytes > 0.0 {
        format!("{:.0} B", bytes)
    } else {
        "--".to_string()
    }
}

pub fn format_hms_short(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let r = s % 60;
    format!("{:02}:{:02}:{:02}", h, m, r)
}

pub fn format_hms_spoken(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let r = s % 60;
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(if h == 1 {
            "1 hour".to_string()
        } else {
            format!("{} hours", h)
        });
    }
    if m > 0 || h > 0 {
        parts.push(if m == 1 {
            "1 minute".to_string()
        } else {
            format!("{} minutes", m)
        });
    }
    parts.push(if r == 1 {
        "1 second".to_string()
    } else {
        format!("{} seconds", r)
    });
    parts.join(", ")
}

pub fn format_eta_spoken(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    if s < 10 {
        "less than 10 seconds left".to_string()
    } else if s < 60 {
        let rounded = ((s + 4) / 5) * 5;
        format!("about {} seconds left", rounded)
    } else if s < 3600 {
        let mins = (s + 30) / 60;
        if mins == 1 {
            "about 1 minute left".to_string()
        } else {
            format!("about {} minutes left", mins)
        }
    } else {
        let hrs = s / 3600;
        let mins = ((s % 3600) + 30) / 60;
        if mins == 0 {
            if hrs == 1 {
                "about 1 hour left".to_string()
            } else {
                format!("about {} hours left", hrs)
            }
        } else {
            format!("about {} hours {} minutes left", hrs, mins)
        }
    }
}

pub fn friendly_error_hint(err: &str) -> &'static str {
    let low = err.to_ascii_lowercase();
    if low.contains("ffmpeg") || low.contains("ffprobe") {
        "Check that ffmpeg and ffprobe are installed or configured in Settings -> External Tool Paths."
    } else if low.contains("mkvmerge") {
        "Check that MKVToolNix (mkvmerge) is installed, or turn off MKV multiplexing."
    } else if low.contains("no such file") || low.contains("cannot find") || low.contains("not found") {
        "One of the selected files may have moved or is still downloading."
    } else if low.contains("permission denied") || low.contains("access is denied") {
        "Close any media player using the output file, or choose a writable output folder."
    } else if low.contains("no space") || low.contains("disk full") {
        "Free up disk space on the destination drive and try again."
    } else {
        "Review the selected movie and audio description files, then try again."
    }
}

pub fn describe_offset_plain(offset: f64) -> String {
    let abs_ms = (offset.abs() * 1000.0).round();
    if abs_ms < 5.0 {
        "Timing lined up right on the mark (0 ms shift) with no trim or padding needed."
            .to_string()
    } else if offset > 0.0 {
        if offset < 1.0 {
            format!(
                "Trimmed {:.0} ms ({:+.3}s) from the start so it opens right on frame.",
                abs_ms, offset
            )
        } else {
            format!(
                "Trimmed {:.2}s ({:+.3}s) of extra intro from the beginning.",
                offset, offset
            )
        }
    } else if offset.abs() < 1.0 {
        format!(
            "Added {:.0} ms ({:+.3}s) of lead-in padding so it enters right on frame.",
            abs_ms, offset
        )
    } else {
        format!(
            "Added {:.2}s ({:+.3}s) of lead-in alignment at the start.",
            offset.abs(),
            offset
        )
    }
}

pub fn describe_shift_short(offset: f64) -> String {
    let abs_ms = (offset.abs() * 1000.0).round();
    if abs_ms < 5.0 {
        format!("virtually zero timing drift ({:+.3}s)", offset)
    } else if abs_ms < 100.0 {
        format!("a tiny {:.0} ms timing adjustment ({:+.3}s)", abs_ms, offset)
    } else if abs_ms < 1000.0 {
        format!("a {:.0} ms timing adjustment ({:+.3}s)", abs_ms, offset)
    } else {
        format!("a {:.2}s timing adjustment ({:+.3}s)", offset.abs(), offset)
    }
}

pub fn build_track_story(ad: &TrackSyncResult) -> TrackStory {
    let pct = (ad.confidence * 100.0).round();
    let badge = format!("{}  {:.0}%", conf_verdict_label(ad.confidence), pct);

    let speed_clause = if ad.is_pal {
        if let Some(st) = ad.speed_stretch {
            format!(
                "Detected a x{:.4} speed transfer and restored exact movie speed and pitch",
                st
            )
        } else {
            "Detected a PAL 25fps transfer and restored exact 23.976fps movie speed and pitch"
                .to_string()
        }
    } else {
        "Playback stayed at native 1.0x speed (no pitch or tempo stretching)".to_string()
    };

    let low_conf = ad.confidence < 0.35;

    if ad.method == "warp" {
        let segs = ad.warp_cuts.len().max(1);
        let gaps = ad.filled_gaps.len();
        let total_gap: f64 = ad.filled_gaps.iter().map(|g| g.duration_sec).sum();
        let seg_word = if segs == 1 { "segment" } else { "segments" };
        let gap_word = if gaps == 1 { "scene" } else { "scenes" };

        if gaps > 0 {
            let headline = if low_conf {
                "Synced -- quick listen check recommended".to_string()
            } else if ad.is_pal {
                format!(
                    "Synced with PAL speed fix and {} missing {} filled",
                    gaps, gap_word
                )
            } else {
                format!("Synced cleanly -- {} missing {} filled", gaps, gap_word)
            };
            let lead = format!(
                "Time-Warp matched this track across {} continuous {} and seamlessly filled {} missing {} ({:.1}s total) using volume-matched movie audio.",
                segs, seg_word, gaps, gap_word, total_gap
            );
            let detail = format!("{}, with {}.", speed_clause, describe_shift_short(ad.offset));
            TrackStory {
                headline,
                lead,
                detail,
                badge,
            }
        } else if segs > 1 {
            let headline = if low_conf {
                "Synced -- quick listen check recommended".to_string()
            } else if ad.is_pal {
                format!("Synced with PAL speed fix across {} scene segments", segs)
            } else {
                format!("Synced cleanly across {} scene segments", segs)
            };
            let lead = format!(
                "Time-Warp continuously aligned this track across {} scene segments so it stays locked to the movie from start to finish.",
                segs
            );
            let detail = format!(
                "{}, aligned with {}.",
                speed_clause,
                describe_shift_short(ad.offset)
            );
            TrackStory {
                headline,
                lead,
                detail,
                badge,
            }
        } else {
            let headline = if low_conf {
                "Synced -- quick listen check recommended".to_string()
            } else if ad.is_pal {
                "Synced cleanly -- PAL speed restored".to_string()
            } else {
                "Synced cleanly -- no cuts or speed changes needed".to_string()
            };
            let lead = "This track matched the full movie as one smooth, uninterrupted timeline with no missing scenes.".to_string();
            let detail = format!(
                "{}, aligned by Time-Warp with {}.",
                speed_clause,
                describe_shift_short(ad.offset)
            );
            TrackStory {
                headline,
                lead,
                detail,
                badge,
            }
        }
    } else {
        let headline = if low_conf {
            "Synced -- quick listen check recommended".to_string()
        } else if ad.is_pal {
            "Synced cleanly -- PAL speed restored".to_string()
        } else {
            "Synced cleanly -- direct frame-accurate lock".to_string()
        };
        let lead = if ad.total_anchors > 0 {
            format!(
                "This track locked directly onto the movie across {} of {} checkpoints with no structural edits needed.",
                ad.winner_anchors, ad.total_anchors
            )
        } else {
            "This track locked directly onto the movie with no structural edits needed.".to_string()
        };
        let detail = format!("{}. {}", speed_clause, describe_offset_plain(ad.offset));
        TrackStory {
            headline,
            lead,
            detail,
            badge,
        }
    }
}

pub fn build_spot_check_items(ad: &TrackSyncResult, target_duration: f64) -> Vec<SpotCheckItem> {
    let mut items: Vec<SpotCheckItem> = Vec::new();
    let mut gap_spans: Vec<(f64, f64, usize)> = Vec::new();

    for g in &ad.filled_gaps {
        let is_intro = g.start_sec <= 5.0;
        let is_outro = target_duration > 30.0 && g.end_sec >= target_duration - 15.0;
        let (badge, badge_kind, desc) = if is_intro {
            (
                "Intro Fill",
                1u8,
                format!(
                    "{:.1}s intro filled with movie audio ({} -> {})",
                    g.duration_sec,
                    format_hms_short(g.start_sec),
                    format_hms_short(g.end_sec)
                ),
            )
        } else if is_outro {
            (
                "Outro Fill",
                1u8,
                format!(
                    "{:.1}s end section filled with movie audio ({} -> {})",
                    g.duration_sec,
                    format_hms_short(g.start_sec),
                    format_hms_short(g.end_sec)
                ),
            )
        } else {
            (
                "Filled Scene",
                0u8,
                format!(
                    "{:.1}s missing scene filled with movie audio ({} -> {})",
                    g.duration_sec,
                    format_hms_short(g.start_sec),
                    format_hms_short(g.end_sec)
                ),
            )
        };
        let db_s = if g.gain_start > 1e-6 {
            20.0 * g.gain_start.log10()
        } else {
            -60.0
        };
        let tooltip = format!(
            "{} -> {} ({:.1}s) | Level match: {:+.1} dB",
            format_hms_short(g.start_sec),
            format_hms_short(g.end_sec),
            g.duration_sec,
            db_s
        );
        let idx = items.len();
        items.push(SpotCheckItem {
            time_sec: g.start_sec,
            timestamp: format_hms_short(g.start_sec),
            spoken_time: format_hms_spoken(g.start_sec),
            badge,
            badge_kind,
            summary: desc,
            tooltip,
        });
        gap_spans.push((g.start_sec, g.end_sec, idx));
    }

    for cut in ad.warp_cuts.iter().skip(1) {
        let mut merged_into = None;
        for &(gs, ge, item_idx) in &gap_spans {
            if cut.vid_start >= gs - 4.0 && cut.vid_start <= ge + 6.0 {
                merged_into = Some(item_idx);
                break;
            }
        }
        if let Some(idx) = merged_into {
            items[idx].tooltip.push_str(&format!(
                " | Timing shift: {:+.2}s (offset {:+.2}s)",
                -cut.jump, -cut.offset
            ));
        } else if cut.jump.abs() >= 0.25 {
            items.push(SpotCheckItem {
                time_sec: cut.vid_start,
                timestamp: format_hms_short(cut.vid_start),
                spoken_time: format_hms_spoken(cut.vid_start),
                badge: "Timing Shift",
                badge_kind: 2u8,
                summary: format!("Timing adjusted by {:+.2}s at scene transition", -cut.jump),
                tooltip: format!(
                    "Cut at {} | Shift {:+.2}s -> new offset {:+.2}s",
                    format_hms_short(cut.vid_start),
                    -cut.jump,
                    -cut.offset
                ),
            });
        }
    }

    items.sort_by(|a, b| {
        a.time_sec
            .partial_cmp(&b.time_sec)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    items
}

pub fn classify_output_tag(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".log") || name.ends_with(".txt") || name.ends_with(".md") {
        "Session Log"
    } else if name.ends_with(".mkv") {
        "Final MKV"
    } else if name.contains("night mode") {
        "Night Mode"
    } else if name.contains("surround") || name.ends_with(".ac3") {
        "5.1 Surround"
    } else if name.ends_with(".wav") {
        "Stereo WAV"
    } else if name.ends_with(".flac") {
        "Stereo FLAC"
    } else if name.ends_with(".w64") {
        "Stereo W64"
    } else if name.ends_with(".mp3") {
        "Stereo MP3"
    } else if name.ends_with(".opus") {
        "Stereo Opus"
    } else if name.ends_with(".eac3") {
        "Stereo EAC3"
    } else {
        "Stereo AAC"
    }
}

pub fn collect_output_items(rep: &MovieJobReport) -> Vec<OutputItem> {
    let mut items = Vec::new();
    for ad in &rep.ad_results {
        for d in &ad.deliverables {
            items.push(OutputItem {
                path: d.clone(),
                tag: classify_output_tag(d),
                size_label: format_file_size(d),
            });
        }
    }
    for m in &rep.main_deliverables {
        items.push(OutputItem {
            path: m.clone(),
            tag: classify_output_tag(m),
            size_label: format_file_size(m),
        });
    }
    if let Some(ref mkv) = rep.final_mkv {
        items.push(OutputItem {
            path: mkv.clone(),
            tag: "Final MKV",
            size_label: format_file_size(mkv),
        });
    }
    if let Some(ref log_p) = rep.saved_log_path {
        items.push(OutputItem {
            path: log_p.clone(),
            tag: "Session Log",
            size_label: format_file_size(log_p),
        });
    }
    items
}

#[cfg(target_os = "windows")]
pub fn normalize_windows_explorer_path(path: &Path) -> String {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", unc)
    } else {
        raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
    };
    stripped.replace('/', "\\")
}

pub fn open_folder_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let clean = normalize_windows_explorer_path(path);
        let _ = std::process::Command::new("explorer").arg(&clean).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    let clean = {
        let raw = path.to_string_lossy();
        raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
    };
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&clean).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&clean).spawn();
    }
}

pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !abs.exists() {
            if let Some(parent) = abs.parent() {
                if parent.exists() {
                    open_folder_in_file_manager(parent);
                    return;
                }
            }
        }
        let clean = normalize_windows_explorer_path(&abs);
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", clean))
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    let clean = {
        let raw = path.to_string_lossy();
        raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
    };
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R", &clean])
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = Path::new(&clean)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(clean);
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

pub fn open_file_in_default_player(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let clean = normalize_windows_explorer_path(path);
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!("/C start \"\" \"{}\"", clean))
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    let clean = path.to_string_lossy().to_string();
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&clean).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&clean).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::gap_fill::FilledGapReport;
    use crate::dsp::warp::WarpCut;

    fn sample_track(method: &str, confidence: f64, is_pal: bool) -> TrackSyncResult {
        TrackSyncResult {
            name: "Narrator".to_string(),
            source_path: PathBuf::from("narrator.mp3"),
            method: method.to_string(),
            offset: 1.25,
            atempo: 1.0,
            confidence,
            is_pal,
            speed_stretch: if is_pal { Some(1.0427) } else { None },
            pitch_preserved: false,
            winner_anchors: 84,
            total_anchors: 100,
            runner_ups: Vec::new(),
            anchor_measurements: Vec::new(),
            warp_points: Vec::new(),
            warp_cuts: Vec::new(),
            filled_gaps: Vec::new(),
            deliverables: Vec::new(),
        }
    }

    #[test]
    fn test_eta_invariant_overall_ge_task() {
        let snap = compute_progress_snapshot(0.50, 0.25, 20.0, 50, 100, 10.0);
        let ov_eta = snap.overall_eta.expect("overall_eta present");
        let tk_eta = snap.task_eta.expect("task_eta present");
        assert!(ov_eta >= tk_eta, "overall_eta ({}) must be >= task_eta ({})", ov_eta, tk_eta);
        assert_eq!(snap.overall_pct, 50);
        assert_eq!(snap.task_pct, 50);
    }

    #[test]
    fn test_verdict_tiers_and_track_story() {
        assert_eq!(conf_verdict_label(0.85), "Strong Match");
        assert_eq!(conf_verdict_label(0.65), "Good Match");
        assert_eq!(conf_verdict_label(0.40), "Fair Match");
        assert_eq!(conf_verdict_label(0.20), "Needs Review");

        let corr = build_track_story(&sample_track("cross_correlation", 0.88, false));
        assert!(corr.headline.contains("direct frame-accurate lock"));
        assert!(corr.badge.contains("Strong Match"));

        let warp_pal = build_track_story(&sample_track("warp", 0.72, true));
        assert!(warp_pal.headline.contains("PAL speed restored"));
    }

    #[test]
    fn test_spot_check_deduplication_and_sorting() {
        let mut ad = sample_track("warp", 0.75, false);
        ad.filled_gaps = vec![
            FilledGapReport {
                start_sec: 1200.0,
                end_sec: 1212.0,
                duration_sec: 12.0,
                gain_start: 1.0,
                gain_end: 1.0,
            },
            FilledGapReport {
                start_sec: 1.0,
                end_sec: 5.0,
                duration_sec: 4.0,
                gain_start: 1.0,
                gain_end: 1.0,
            },
        ];
        // Cut right next to filled gap at 1200..1212 should merge instead of creating a duplicate row
        ad.warp_cuts = vec![
            WarpCut {
                index: 0,
                vid_start: 0.0,
                vid_end: 1200.0,
                offset: 0.0,
                jump: 0.0,
                is_initial: true,
            },
            WarpCut {
                index: 1,
                vid_start: 1213.0,
                vid_end: 2400.0,
                offset: 12.0,
                jump: 12.0,
                is_initial: false,
            },
            WarpCut {
                index: 2,
                vid_start: 600.0,
                vid_end: 1200.0,
                offset: 3.0,
                jump: 3.0,
                is_initial: false,
            },
        ];
        let items = build_spot_check_items(&ad, 5000.0);
        assert_eq!(items.len(), 3);
        assert!(items[0].time_sec < items[1].time_sec && items[1].time_sec < items[2].time_sec);
        assert_eq!(items[0].badge, "Intro Fill");
        assert_eq!(items[1].badge, "Timing Shift");
        assert_eq!(items[2].badge, "Filled Scene");
        assert!(items[2].tooltip.contains("Timing shift:"));
    }

    #[test]
    fn test_spoken_formatting() {
        assert_eq!(format_hms_spoken(4330.0), "1 hour, 12 minutes, 10 seconds");
        assert_eq!(format_hms_spoken(61.0), "1 minute, 1 second");
        assert_eq!(format_eta_spoken(245.0), "about 4 minutes left");
        assert_eq!(format_eta_spoken(6.0), "less than 10 seconds left");
    }

    #[test]
    fn test_pipeline_event_state_machine_and_notices() {
        let mut cfg = AppConfig::default();
        cfg.progress_tick_percent = 10;
        let mut model = JobUiModel::new(cfg);
        let t0 = Instant::now();
        model.prepare_job_state("Test Movie", t0);

        let (n1, done1) = model.apply_pipeline_event(
            PipelineEvent::Started {
                total_movies: 1,
                label: "Test Movie".to_string(),
            },
            t0,
        );
        assert!(!done1);
        assert_eq!(n1.len(), 1);

        let (n2, done2) = model.apply_pipeline_event(
            PipelineEvent::Progress {
                overall_label: "Aligning".to_string(),
                overall_fraction: 0.24,
                stage_index: 2,
                step_label: "Anchor alignment".to_string(),
                completed: 24,
                total: 100,
                task_changed: true,
            },
            t0,
        );
        assert!(!done2);
        assert!(n2.iter().any(|n| n.kind == NoticeKind::StageChange(2)));
        assert!(n2.iter().any(|n| n.kind == NoticeKind::ProgressTick(20)));

        let rep = MovieJobReport {
            base_title: "Test Movie".to_string(),
            ref_path: PathBuf::from("movie.mkv"),
            ref_stream_map: "0:a:0".to_string(),
            ref_channels: 6,
            ref_sample_rate: 48000,
            target_duration: 5400.0,
            project_dir: PathBuf::from("."),
            out_dir: PathBuf::from("output"),
            scratch_dir: PathBuf::from("scratch"),
            main_deliverables: Vec::new(),
            ad_results: vec![sample_track("cross_correlation", 0.92, false)],
            final_mkv: None,
            saved_log_path: None,
            elapsed_secs: 42.0,
            skipped: false,
            log_text: String::new(),
        };
        let (n3, done3) = model.apply_pipeline_event(
            PipelineEvent::BatchCompleted {
                reports: vec![rep],
                elapsed_secs: 42.0,
            },
            t0,
        );
        assert!(done3);
        assert!(n3.iter().any(|n| matches!(n.kind, NoticeKind::Completed { warn: false })));
        assert!(model.last_was_success);
    }

    #[test]
    fn test_staging_file_classification() {
        assert!(is_video_or_surround_master(Path::new("film.mkv")));
        assert!(is_video_or_surround_master(Path::new("master.dtshd")));
        assert!(!is_video_or_surround_master(Path::new("ad.mp3")));
        assert!(is_syncable_audio(Path::new("ad.mp3")));
        assert!(is_syncable_audio(Path::new("ad.m4a")));
        assert!(!is_syncable_audio(Path::new("notes.txt")));

        let mut model = JobUiModel::new(AppConfig::default());
        assert!(!model.can_start());
        model.explicit_ref = Some(PathBuf::from("movie.mkv"));
        assert!(!model.can_start());
        model.explicit_ads.push(("AD".to_string(), PathBuf::from("ad.mp3")));
        assert!(model.can_start());
    }

    #[test]
    fn test_swap_and_return_to_setup_keeps_staged() {
        let mut model = JobUiModel::new(AppConfig::default());
        model.explicit_ref = Some(PathBuf::from("movie.mkv"));
        model.explicit_ads.push(("First".to_string(), PathBuf::from("first.mp3")));
        model.explicit_ads.push(("Second".to_string(), PathBuf::from("second.mp3")));
        model.swap_ad_tracks(0, 1);
        assert_eq!(model.explicit_ads[0].0, "Second");
        assert_eq!(model.explicit_ads[1].0, "First");

        model.staged_batch_dirs = vec![PathBuf::from("dir_a"), PathBuf::from("dir_b")];
        model.remove_batch_dir_at(0);
        assert_eq!(model.staged_batch_dirs, vec![PathBuf::from("dir_b")]);

        model.console_log = "some output".to_string();
        model.console_lines = vec!["some output".to_string()];
        model.last_was_success = true;
        model.return_to_setup_keeping_staged();
        assert!(model.reports.is_empty());
        assert!(model.console_log.is_empty());
        assert!(model.console_lines.is_empty());
        assert!(!model.last_was_success);
        assert_eq!(model.explicit_ref, Some(PathBuf::from("movie.mkv")));
        assert_eq!(model.explicit_ads.len(), 2);
    }
}
