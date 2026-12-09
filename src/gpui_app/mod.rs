pub mod assets;
pub mod blind;
pub mod charts;
pub mod settings;
pub mod simple;
pub mod speech;
pub mod studio;
pub mod theme;
pub mod ui_widgets;

use self::assets::{app_logo_svg, lucide_icon, AdmasterAssets};
use self::speech::{detect_screen_reader, EarconKind, SpeechAndAudio, SpeechPriority};
use self::theme::{eff_scale, scaled_px, sync_kit_theme, window_is_dark, AdPalette, Breakpoint};
use self::ui_widgets::{action_btn, badge_pill, icon_util_btn, BtnKind};
use admaster::config::{AppConfig, ThemeMode, UiMode};
use admaster::pipeline::JobTarget;
use admaster::ui_model::{
    build_spot_check_items, friendly_error_hint, open_folder_in_file_manager, stage_plain_label,
    ActiveView, JobUiModel, ModelNotice, NoticeKind,
};
use gpui_kit::accesskit;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    actions, anchored, deferred, div, point, px, size, Anchor, App, AppContext as _, Bounds,
    ClipboardItem, Context, CursorStyle, DisplayId, Entity, ExternalPaths, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Pixels, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled, Subscription,
    TaskExt as _, TitlebarOptions, UniformListScrollHandle, Window, WindowBounds, WindowOptions,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

actions!(
    admaster,
    [
        ToggleBlindMode,
        OpenSettings,
        OpenMovieFolder,
        EscapeAction,
        BlindPickMovie,
        BlindPickAd,
        BlindStart,
        BlindSpeakProgress,
        BlindSpeakResult,
        BlindNextSpotCheck,
        BlindReadLog,
        BlindOpenFolder,
        BlindRateUp,
        BlindRateDown,
        BlindHelp,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenDropdown {
    Mode,
    MatchMode,
    PalSpeed,
    Deliverables,
    Format,
}

pub enum ToolDownloadEvent {
    Status(String),
    Finished(admaster::media::ToolBundle, Result<PathBuf, String>),
}

pub struct SettingsInputs {
    pub log_search: Entity<InputState>,
    pub ad_pattern: Entity<InputState>,
    pub mkv_ad_pattern: Entity<InputState>,
    pub log_pattern: Entity<InputState>,
    pub log_dir: Entity<InputState>,
    pub custom_out_dir: Entity<InputState>,
    pub custom_mkv_dir: Entity<InputState>,
    pub ref_stream: Entity<InputState>,
    pub ffmpeg_path: Entity<InputState>,
    pub ffprobe_path: Entity<InputState>,
    pub mkvmerge_path: Entity<InputState>,
    pub mkvpropedit_path: Entity<InputState>,
    pub mkvextract_path: Entity<InputState>,
}

pub struct AdmasterRoot {
    pub model: JobUiModel,
    pub speech: SpeechAndAudio,
    pub focus_handle: FocusHandle,
    pub log_scroll_handle: UniformListScrollHandle,
    pub log_auto_follow: bool,
    pub inputs: SettingsInputs,
    pub ad_label_inputs: Vec<(PathBuf, Entity<InputState>, Subscription)>,
    pub _subscriptions: Vec<Subscription>,

    pub chart_hover_frac: Option<f32>,
    pub filmstrip_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub curve_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub open_dropdown: Option<OpenDropdown>,
    pub dismissed_dropdown_at: Option<(OpenDropdown, Instant)>,

    pub polite_announcement: SharedString,
    pub assertive_announcement: SharedString,
    pub screen_reader_banner: bool,
    pub simple_show_details: bool,
    pub about_show_license: bool,
    pub reset_defaults_armed_at: Option<Instant>,
    pub copied_hint: Option<(String, Instant)>,
    pub playing_preview: Option<(String, u64, Instant)>,
    pub cached_tools: admaster::media::ToolPaths,
    pub tool_dl_active: Option<admaster::media::ToolBundle>,
    pub tool_dl_status: Option<String>,
    pub tool_dl_error: bool,
    pub tool_dl_rx: Option<crossbeam_channel::Receiver<ToolDownloadEvent>>,
    pub last_heartbeat_at: Option<Instant>,
    pub window_save_pending_at: Option<Instant>,
    pub last_saved_bounds: Option<(f32, f32, f32, f32, bool)>,
}

impl AdmasterRoot {
    pub fn new(
        initial_cfg: AppConfig,
        initial_target: Option<JobTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        sync_kit_theme(initial_cfg.theme, window, cx);

        let sr_detected = detect_screen_reader();
        let show_sr_banner = !initial_cfg.ui_mode_explicitly_set
            && sr_detected
            && initial_cfg.ui_mode != UiMode::Blind;

        let make_input = |val: &str, hint: &str, window: &mut Window, cx: &mut Context<Self>| {
            let v = val.to_string();
            let h = hint.to_string();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(v)
                    .placeholder(h)
            })
        };

        let log_search = make_input("", "Filter log lines...", window, cx);
        let ad_pattern = make_input(
            &initial_cfg.ad_filename_pattern,
            admaster::config::DEFAULT_AD_FILENAME_PATTERN,
            window,
            cx,
        );
        let mkv_ad_pattern = make_input(
            &initial_cfg.mkv_ad_track_pattern,
            admaster::config::DEFAULT_MKV_AD_TRACK_PATTERN,
            window,
            cx,
        );
        let log_pattern = make_input(
            &initial_cfg.log_filename_pattern,
            admaster::config::DEFAULT_LOG_FILENAME_PATTERN,
            window,
            cx,
        );
        let log_dir = make_input(&initial_cfg.log_dir, "<Movie Folder> (default)", window, cx);
        let custom_out_dir = make_input(
            &initial_cfg.custom_output_dir,
            "<Movie Folder>/output (default)",
            window,
            cx,
        );
        let custom_mkv_dir = make_input(
            &initial_cfg.custom_mkv_dir,
            "<Movie Folder>/output (default)",
            window,
            cx,
        );
        let ref_stream = make_input(&initial_cfg.ref_stream, "0:a:0", window, cx);
        let ffmpeg_path = make_input(&initial_cfg.ffmpeg_path, "Auto-discover ffmpeg", window, cx);
        let ffprobe_path = make_input(
            &initial_cfg.ffprobe_path,
            "Auto-discover ffprobe",
            window,
            cx,
        );
        let mkvmerge_path = make_input(
            &initial_cfg.mkvmerge_path,
            "Auto-discover mkvmerge",
            window,
            cx,
        );
        let mkvpropedit_path = make_input(
            &initial_cfg.mkvpropedit_path,
            "Auto-discover mkvpropedit",
            window,
            cx,
        );
        let mkvextract_path = make_input(
            &initial_cfg.mkvextract_path,
            "Auto-discover mkvextract",
            window,
            cx,
        );

        let mut subs = Vec::new();
        subs.push(cx.subscribe(&log_search, |this, state, ev, cx| {
            if matches!(ev, InputEvent::Change) {
                this.model.log_search = state.read(cx).value().to_string();
                cx.notify();
            }
        }));

        macro_rules! bind_cfg_input {
            ($ent:expr, $field:ident) => {
                subs.push(cx.subscribe(&$ent, |this, state, ev, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.model.config.$field = state.read(cx).value().to_string();
                        let _ = this.model.config.save();
                        cx.notify();
                    }
                }));
            };
        }

        bind_cfg_input!(ad_pattern, ad_filename_pattern);
        bind_cfg_input!(mkv_ad_pattern, mkv_ad_track_pattern);
        bind_cfg_input!(log_pattern, log_filename_pattern);
        bind_cfg_input!(log_dir, log_dir);
        bind_cfg_input!(custom_out_dir, custom_output_dir);
        bind_cfg_input!(custom_mkv_dir, custom_mkv_dir);
        bind_cfg_input!(ref_stream, ref_stream);
        bind_cfg_input!(ffmpeg_path, ffmpeg_path);
        bind_cfg_input!(ffprobe_path, ffprobe_path);
        bind_cfg_input!(mkvmerge_path, mkvmerge_path);
        bind_cfg_input!(mkvpropedit_path, mkvpropedit_path);
        bind_cfg_input!(mkvextract_path, mkvextract_path);

        // Observe OS window moves, resizes, and maximize/restore transitions immediately
        subs.push(cx.observe_window_bounds(window, |this, window, _cx| {
            this.record_window_bounds(window);
        }));
        subs.push(cx.on_release(|this, _cx| {
            if this.window_save_pending_at.take().is_some() {
                let _ = this.model.config.save();
            }
        }));

        let inputs = SettingsInputs {
            log_search,
            ad_pattern,
            mkv_ad_pattern,
            log_pattern,
            log_dir,
            custom_out_dir,
            custom_mkv_dir,
            ref_stream,
            ffmpeg_path,
            ffprobe_path,
            mkvmerge_path,
            mkvpropedit_path,
            mkvextract_path,
        };

        let mut model = JobUiModel::new(initial_cfg);
        if let Some(target) = initial_target {
            model.start_job(target);
        }

        let speech = SpeechAndAudio::new();
        let focus_handle = cx.focus_handle();
        let cached_tools = admaster::media::ToolPaths::discover(&model.config);

        let mut root = Self {
            model,
            speech,
            focus_handle,
            log_scroll_handle: UniformListScrollHandle::new(),
            log_auto_follow: true,
            inputs,
            ad_label_inputs: Vec::new(),
            _subscriptions: subs,
            chart_hover_frac: None,
            filmstrip_bounds: Rc::new(Cell::new(None)),
            curve_bounds: Rc::new(Cell::new(None)),
            open_dropdown: None,
            dismissed_dropdown_at: None,
            polite_announcement: SharedString::default(),
            assertive_announcement: SharedString::default(),
            screen_reader_banner: show_sr_banner,
            simple_show_details: false,
            about_show_license: false,
            reset_defaults_armed_at: None,
            copied_hint: None,
            playing_preview: None,
            cached_tools,
            tool_dl_active: None,
            tool_dl_status: None,
            tool_dl_error: false,
            tool_dl_rx: None,
            last_heartbeat_at: None,
            window_save_pending_at: None,
            last_saved_bounds: None,
        };

        if show_sr_banner {
            root.announce_polite(
                "ADMaster. Screen reader detected. Press Control Alt B for Blind mode.",
                SpeechPriority::Interrupt,
            );
        } else if root.model.config.ui_mode == UiMode::Blind {
            root.announce_polite(
                "ADMaster Blind mode ready. Press O for movie, A for audio description, S to start, F1 for help.",
                SpeechPriority::Interrupt,
            );
        }

        // Background event loop for pipeline updates & async stream probe
        cx.spawn(async move |this, cx| {
            loop {
                let is_busy = this
                    .read_with(cx, |root, _| {
                        root.model.is_running
                            || root.model.stream_probe_rx.is_some()
                            || root.tool_dl_rx.is_some()
                    })
                    .unwrap_or(false);
                let delay = if is_busy {
                    Duration::from_millis(60)
                } else {
                    Duration::from_millis(250)
                };
                cx.background_executor().timer(delay).await;

                let ok = this.update(cx, |root, cx| {
                    let prev_lines = root.model.console_lines.len();
                    let probe_changed = root.model.poll_stream_probe();
                    let notices = root.model.poll_job_events();
                    let had_notices = !notices.is_empty();
                    let new_lines = root.model.console_lines.len();

                    if new_lines > prev_lines && root.log_auto_follow {
                        let count = root.model.filtered_log_indices().len();
                        if count > 0 {
                            root.log_scroll_handle
                                .scroll_to_item(count - 1, ScrollStrategy::Bottom);
                        }
                    }

                    for notice in notices {
                        root.handle_model_notice(&notice);
                    }

                    // Quiet heartbeat earcon every 30s in Blind mode while running
                    if root.model.is_running && root.model.config.ui_mode == UiMode::Blind {
                        let now = Instant::now();
                        let should_ping = root
                            .last_heartbeat_at
                            .map(|t| now.saturating_duration_since(t) >= Duration::from_secs(30))
                            .unwrap_or(false);
                        if should_ping {
                            root.last_heartbeat_at = Some(now);
                            root.speech.earcon(&root.model.config, EarconKind::Heartbeat);
                        } else if root.last_heartbeat_at.is_none() {
                            root.last_heartbeat_at = Some(now);
                        }
                    } else {
                        root.last_heartbeat_at = None;
                    }

                    if let Some(since) = root.window_save_pending_at {
                        if since.elapsed() >= Duration::from_millis(250) {
                            root.window_save_pending_at = None;
                            let _ = root.model.config.save();
                        }
                    }

                    let mut preview_cleared = false;
                    if let Some((_, pid, started)) = root.playing_preview {
                        if started.elapsed() >= Duration::from_secs_f64(8.8)
                            || !root.speech.is_preview_playing(pid)
                        {
                            root.playing_preview = None;
                            preview_cleared = true;
                        }
                    }

                    let dl_events: Vec<ToolDownloadEvent> = root
                        .tool_dl_rx
                        .as_ref()
                        .map(|rx| rx.try_iter().collect())
                        .unwrap_or_default();
                    let dl_changed = !dl_events.is_empty();
                    let mut dl_done = false;
                    for ev in dl_events {
                        match ev {
                            ToolDownloadEvent::Status(msg) => {
                                root.tool_dl_status = Some(msg);
                                root.tool_dl_error = false;
                            }
                            ToolDownloadEvent::Finished(bundle, res) => {
                                dl_done = true;
                                root.tool_dl_active = None;
                                match res {
                                    Ok(dest_dir) => {
                                        // Clear any stale non-existent custom overrides for this bundle
                                        match bundle {
                                            admaster::media::ToolBundle::Ffmpeg => {
                                                if !root.model.config.ffmpeg_path.is_empty()
                                                    && !std::path::Path::new(&root.model.config.ffmpeg_path).exists()
                                                {
                                                    root.model.config.ffmpeg_path.clear();
                                                }
                                                if !root.model.config.ffprobe_path.is_empty()
                                                    && !std::path::Path::new(&root.model.config.ffprobe_path).exists()
                                                {
                                                    root.model.config.ffprobe_path.clear();
                                                }
                                            }
                                            admaster::media::ToolBundle::MkvToolNix => {
                                                if !root.model.config.mkvmerge_path.is_empty()
                                                    && !std::path::Path::new(&root.model.config.mkvmerge_path).exists()
                                                {
                                                    root.model.config.mkvmerge_path.clear();
                                                }
                                                if !root.model.config.mkvpropedit_path.is_empty()
                                                    && !std::path::Path::new(&root.model.config.mkvpropedit_path).exists()
                                                {
                                                    root.model.config.mkvpropedit_path.clear();
                                                }
                                                if !root.model.config.mkvextract_path.is_empty()
                                                    && !std::path::Path::new(&root.model.config.mkvextract_path).exists()
                                                {
                                                    root.model.config.mkvextract_path.clear();
                                                }
                                            }
                                        }
                                        let _ = root.model.config.save();
                                        root.cached_tools =
                                            admaster::media::ToolPaths::discover(&root.model.config);
                                        let ok_msg = format!(
                                            "{} installed into {}",
                                            bundle.label(),
                                            dest_dir.display()
                                        );
                                        root.tool_dl_status = Some(ok_msg.clone());
                                        root.tool_dl_error = false;
                                        root.announce_polite(ok_msg, SpeechPriority::Interrupt);
                                    }
                                    Err(err) => {
                                        let err_msg = format!(
                                            "{} download failed: {}",
                                            bundle.label(),
                                            err
                                        );
                                        root.tool_dl_status = Some(err_msg.clone());
                                        root.tool_dl_error = true;
                                        root.announce_assertive(err_msg);
                                    }
                                }
                            }
                        }
                    }
                    if dl_done {
                        root.tool_dl_rx = None;
                    }

                    if probe_changed
                        || had_notices
                        || root.model.is_running
                        || preview_cleared
                        || dl_changed
                    {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        root
    }

    pub fn announce_polite(&mut self, text: impl Into<String>, prio: SpeechPriority) {
        let s: String = text.into();
        if s.trim().is_empty() {
            return;
        }
        self.polite_announcement = s.clone().into();
        if self.model.config.ui_mode == UiMode::Blind || self.screen_reader_banner {
            self.speech.speak(&self.model.config, s, prio);
        }
    }

    pub fn announce_assertive(&mut self, text: impl Into<String>) {
        let s: String = text.into();
        if s.trim().is_empty() {
            return;
        }
        self.assertive_announcement = s.clone().into();
        if self.model.config.ui_mode == UiMode::Blind || self.screen_reader_banner {
            self.speech
                .speak(&self.model.config, s, SpeechPriority::Interrupt);
        }
    }

    fn handle_model_notice(&mut self, notice: &ModelNotice) {
        let is_blind = self.model.config.ui_mode == UiMode::Blind;
        match notice.kind {
            NoticeKind::StageChange(stage_idx) => {
                self.polite_announcement = notice.spoken.clone().into();
                if is_blind {
                    self.speech
                        .earcon(&self.model.config, EarconKind::StageStart(stage_idx));
                    self.speech.speak(
                        &self.model.config,
                        notice.spoken.clone(),
                        SpeechPriority::Polite,
                    );
                }
            }
            NoticeKind::ProgressTick(pct) => {
                if is_blind {
                    self.speech
                        .earcon(&self.model.config, EarconKind::ProgressTick(pct));
                    if self.model.config.speech_verbosity == admaster::config::SpeechVerbosity::Detailed
                    {
                        self.polite_announcement = notice.spoken.clone().into();
                        self.speech.speak(
                            &self.model.config,
                            notice.spoken.clone(),
                            SpeechPriority::Polite,
                        );
                    }
                }
            }
            NoticeKind::Completed { warn } => {
                self.assertive_announcement = notice.spoken.clone().into();
                if is_blind {
                    self.speech.earcon(
                        &self.model.config,
                        if warn {
                            EarconKind::Warning
                        } else {
                            EarconKind::Success
                        },
                    );
                    self.speech.speak(
                        &self.model.config,
                        notice.spoken.clone(),
                        SpeechPriority::Interrupt,
                    );
                }
            }
            NoticeKind::Cancelled => {
                self.assertive_announcement = notice.spoken.clone().into();
                if is_blind {
                    self.speech.earcon(&self.model.config, EarconKind::Warning);
                    self.speech.speak(
                        &self.model.config,
                        notice.spoken.clone(),
                        SpeechPriority::Interrupt,
                    );
                }
            }
            NoticeKind::Error => {
                self.assertive_announcement = notice.spoken.clone().into();
                if is_blind {
                    self.speech.earcon(&self.model.config, EarconKind::Error);
                    self.speech.speak(
                        &self.model.config,
                        notice.spoken.clone(),
                        SpeechPriority::Interrupt,
                    );
                }
            }
            NoticeKind::Info => {
                self.polite_announcement = notice.spoken.clone().into();
                if is_blind
                    && self.model.config.speech_verbosity
                        != admaster::config::SpeechVerbosity::Brief
                {
                    self.speech.speak(
                        &self.model.config,
                        notice.spoken.clone(),
                        SpeechPriority::Polite,
                    );
                }
            }
        }
    }

    pub fn set_ui_mode(&mut self, mode: UiMode, cx: &mut Context<Self>) {
        if self.model.config.ui_mode == mode && self.model.config.ui_mode_explicitly_set {
            return;
        }
        self.model.config.ui_mode = mode;
        self.model.config.ui_mode_explicitly_set = true;
        self.screen_reader_banner = false;
        let _ = self.model.config.save();
        if mode == UiMode::Blind {
            self.announce_assertive(
                "Blind mode enabled. Press O for movie, A for audio description, S to start, F1 for all keyboard shortcuts.",
            );
        } else {
            self.announce_polite(format!("{} mode enabled.", mode.label()), SpeechPriority::Polite);
        }
        cx.notify();
    }

    pub fn set_theme(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        self.model.config.theme = mode;
        let _ = self.model.config.save();
        sync_kit_theme(mode, window, cx);
        cx.notify();
    }

    pub fn copy_to_clipboard(&mut self, tag: &str, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied_hint = Some((tag.to_string(), Instant::now()));
        cx.notify();
    }

    pub fn is_copied(&self, tag: &str) -> bool {
        self.copied_hint
            .as_ref()
            .map(|(t, at)| t == tag && at.elapsed() < Duration::from_secs(2))
            .unwrap_or(false)
    }

    pub fn start_tool_download(
        &mut self,
        bundle: admaster::media::ToolBundle,
        cx: &mut Context<Self>,
    ) {
        if self.tool_dl_active.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded::<ToolDownloadEvent>();
        self.tool_dl_active = Some(bundle);
        self.tool_dl_status = Some(format!("Starting {} download...", bundle.label()));
        self.tool_dl_error = false;
        self.tool_dl_rx = Some(rx);
        self.announce_polite(
            format!("Downloading {}. Please wait.", bundle.label()),
            SpeechPriority::Interrupt,
        );
        std::thread::spawn(move || {
            let tx_status = tx.clone();
            let res = admaster::media::download_and_install_tool(bundle, move |msg| {
                let _ = tx_status.send(ToolDownloadEvent::Status(msg));
            });
            let _ = tx.send(ToolDownloadEvent::Finished(bundle, res));
        });
        cx.notify();
    }

    pub fn is_spot_preview_playing(&self, tag: &str) -> bool {
        self.playing_preview
            .as_ref()
            .map(|(t, pid, started)| {
                t == tag
                    && started.elapsed() < Duration::from_secs_f64(8.8)
                    && self.speech.is_preview_playing(*pid)
            })
            .unwrap_or(false)
    }

    pub fn stop_spot_preview(&mut self, cx: &mut Context<Self>) {
        self.speech.stop_preview_clip();
        if self.playing_preview.take().is_some() {
            cx.notify();
        }
    }

    pub fn toggle_spot_preview(
        &mut self,
        tag: String,
        audio_path: PathBuf,
        stream_selector: Option<String>,
        center_sec: f64,
        cx: &mut Context<Self>,
    ) {
        if self.is_spot_preview_playing(&tag) {
            self.stop_spot_preview(cx);
            return;
        }
        let ffmpeg_bin = admaster::media::ToolPaths::discover(&self.model.config).ffmpeg;
        let start_sec = (center_sec - 1.5).max(0.0);
        let id = self
            .speech
            .play_preview_clip(ffmpeg_bin, audio_path, stream_selector, start_sec, 8.0);
        self.playing_preview = Some((tag, id, Instant::now()));
        cx.notify();
    }

    pub fn sync_input_from_config(
        &self,
        entity: &Entity<InputState>,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        entity.update(cx, |st, cx| {
            st.set_value(value, window, cx);
        });
    }

    pub fn reset_all_settings_to_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let def = AppConfig::default();
        self.model.config = def.clone();
        let _ = self.model.config.save();
        self.last_saved_bounds = None;
        self.reset_defaults_armed_at = None;

        let pairs = [
            (self.inputs.ad_pattern.clone(), def.ad_filename_pattern.clone()),
            (self.inputs.mkv_ad_pattern.clone(), def.mkv_ad_track_pattern.clone()),
            (self.inputs.log_pattern.clone(), def.log_filename_pattern.clone()),
            (self.inputs.log_dir.clone(), def.log_dir.clone()),
            (self.inputs.custom_out_dir.clone(), def.custom_output_dir.clone()),
            (self.inputs.custom_mkv_dir.clone(), def.custom_mkv_dir.clone()),
            (self.inputs.ref_stream.clone(), def.ref_stream.clone()),
            (self.inputs.ffmpeg_path.clone(), def.ffmpeg_path.clone()),
            (self.inputs.ffprobe_path.clone(), def.ffprobe_path.clone()),
            (self.inputs.mkvmerge_path.clone(), def.mkvmerge_path.clone()),
            (self.inputs.mkvpropedit_path.clone(), def.mkvpropedit_path.clone()),
            (self.inputs.mkvextract_path.clone(), def.mkvextract_path.clone()),
        ];
        for (ent, val) in pairs {
            self.sync_input_from_config(&ent, val, window, cx);
        }

        sync_kit_theme(self.model.config.theme, window, cx);
        self.cached_tools = admaster::media::ToolPaths::discover(&self.model.config);
        self.model.status_message = "All settings reset to defaults.".to_string();
        self.announce_polite("All settings reset to defaults.", SpeechPriority::Interrupt);
        cx.notify();
    }

    pub fn sync_ad_label_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let same_order = self.ad_label_inputs.len() == self.model.explicit_ads.len()
            && self
                .ad_label_inputs
                .iter()
                .zip(self.model.explicit_ads.iter())
                .all(|((p_a, _, _), (_, p_b))| p_a == p_b);
        if same_order {
            return;
        }

        let mut next = Vec::with_capacity(self.model.explicit_ads.len());
        let ads = self.model.explicit_ads.clone();
        for (lbl, path) in ads {
            if let Some(pos) = self
                .ad_label_inputs
                .iter()
                .position(|(p, _, _)| p == &path)
            {
                let item = self.ad_label_inputs.remove(pos);
                next.push(item);
            } else {
                let lbl_init = lbl.clone();
                let ent = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(lbl_init)
                        .placeholder("e.g. AD or UK-AD")
                });
                let path_key = path.clone();
                let sub = cx.subscribe(&ent, move |this, state, ev, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let new_lbl = state.read(cx).value().to_string();
                        if let Some(idx) = this
                            .model
                            .explicit_ads
                            .iter()
                            .position(|(_, p)| p == &path_key)
                        {
                            this.model.rename_ad_at(idx, new_lbl);
                            cx.notify();
                        }
                    }
                });
                next.push((path, ent, sub));
            }
        }
        self.ad_label_inputs = next;
    }

    pub fn pick_movie_folder(&mut self, cx: &mut Context<Self>) {
        self.open_dropdown = None;
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.model.stage_dropped_directories(vec![dir]);
            let msg = self.model.status_message.clone();
            self.announce_polite(msg, SpeechPriority::Interrupt);
            cx.notify();
        }
    }

    pub fn toggle_dropdown(&mut self, which: OpenDropdown, cx: &mut Context<Self>) {
        if let Some((prev, at)) = self.dismissed_dropdown_at.take() {
            if prev == which && at.elapsed() < Duration::from_millis(300) {
                self.open_dropdown = None;
                cx.notify();
                return;
            }
        }
        self.open_dropdown = if self.open_dropdown == Some(which) {
            None
        } else {
            Some(which)
        };
        cx.notify();
    }

    pub fn dismiss_dropdown_from_outside(&mut self, which: OpenDropdown, cx: &mut Context<Self>) {
        if self.open_dropdown == Some(which) {
            self.dismissed_dropdown_at = Some((which, Instant::now()));
            self.open_dropdown = None;
            cx.notify();
        }
    }

    pub fn pick_reference_file(&mut self, auto_discover: bool, cx: &mut Context<Self>) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(
                "Reference Video / Surround Master",
                &[
                    "mkv", "mp4", "m2ts", "ts", "mov", "dts", "dtshd", "thd", "ac3", "eac3",
                    "flac", "wav",
                ],
            )
            .pick_file()
        {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Movie")
                .to_string();
            self.model.stage_reference_file(p, auto_discover);
            let spoken = if self.model.explicit_ads.is_empty() {
                format!("Selected movie: {}. Now choose the audio description file.", name)
            } else {
                format!(
                    "Selected movie: {}. Found {} audio description track. Press S to start sync.",
                    name,
                    self.model.explicit_ads.len()
                )
            };
            self.announce_polite(spoken, SpeechPriority::Interrupt);
            cx.notify();
        }
    }

    pub fn pick_ad_files(&mut self, cx: &mut Context<Self>) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(
                "Syncable Audio Tracks",
                &[
                    "mp3", "m4a", "flac", "aac", "ogg", "opus", "wav", "w64", "ac3", "eac3",
                    "mka", "dts", "thd",
                ],
            )
            .pick_files()
        {
            let count = files.len();
            self.model.add_ad_files(files);
            let spoken = format!(
                "Added {} audio description track{}. Press S to start sync.",
                count,
                if count == 1 { "" } else { "s" }
            );
            self.announce_polite(spoken, SpeechPriority::Interrupt);
            cx.notify();
        }
    }

    pub fn start_sync_with_announce(&mut self, cx: &mut Context<Self>) {
        self.speech.stop_preview_clip();
        self.playing_preview = None;
        if self.model.start_staged_job() {
            let title = self.model.live_movie_title.clone();
            self.announce_polite(format!("Starting sync for {}.", title), SpeechPriority::Interrupt);
        } else {
            self.announce_assertive(
                "Cannot start yet. Choose both a movie file and an audio description file.",
            );
        }
        cx.notify();
    }

    pub fn cancel_with_blind_confirm(&mut self, cx: &mut Context<Self>) {
        if !self.model.is_running {
            return;
        }
        if self.model.config.ui_mode == UiMode::Blind {
            let confirmed = self
                .model
                .blind_cancel_armed_at
                .map(|t| t.elapsed() < Duration::from_secs(5))
                .unwrap_or(false);
            if confirmed {
                self.model.cancel_active_job();
                self.announce_assertive("Cancelling sync.");
            } else {
                self.model.blind_cancel_armed_at = Some(Instant::now());
                self.announce_assertive("Press Escape again within 5 seconds to cancel sync.");
            }
        } else {
            self.model.cancel_active_job();
        }
        cx.notify();
    }

    pub fn primary_report_output_file(&self) -> Option<PathBuf> {
        let rep = self.model.current_report()?;
        for ad in &rep.ad_results {
            if let Some(first) = ad.deliverables.first() {
                return Some(first.clone());
            }
        }
        rep.main_deliverables.first().cloned().or_else(|| rep.final_mkv.clone())
    }

    fn record_window_bounds(&mut self, window: &Window) {
        let (x, y, w, h, maximized) = capture_window_bounds(window);
        if !x.is_finite()
            || !y.is_finite()
            || !w.is_finite()
            || !h.is_finite()
            || w < admaster::config::MIN_WINDOW_WIDTH
            || h < admaster::config::MIN_WINDOW_HEIGHT
        {
            return;
        }
        let changed = match self.last_saved_bounds {
            Some((ox, oy, ow, oh, omax)) => {
                (ox - x).abs() > 1.0
                    || (oy - y).abs() > 1.0
                    || (ow - w).abs() > 1.0
                    || (oh - h).abs() > 1.0
                    || omax != maximized
            }
            None => true,
        };
        if changed {
            self.last_saved_bounds = Some((x, y, w, h, maximized));
            self.model.config.window_x = Some(x.round());
            self.model.config.window_y = Some(y.round());
            self.model.config.window_width = w.round();
            self.model.config.window_height = h.round();
            self.model.config.window_maximized = maximized;
            self.window_save_pending_at = Some(Instant::now());
        }
    }

    fn handle_blind_speak_result(&mut self) {
        if self.model.last_was_error {
            let err = self.model.status_message.clone();
            let hint = friendly_error_hint(&err);
            self.announce_assertive(format!("{} {}", err, hint));
        } else {
            let (_, spoken) = self.model.build_completion_spoken();
            self.announce_assertive(spoken);
        }
    }

    fn handle_blind_next_spot_check(&mut self, cx: &mut Context<Self>) {
        let Some(rep) = self.model.current_report() else {
            self.announce_polite("No sync report yet.", SpeechPriority::Interrupt);
            return;
        };
        let Some(ad) = rep.ad_results.first() else {
            self.announce_polite("No AD alignment report yet.", SpeechPriority::Interrupt);
            return;
        };
        let items = build_spot_check_items(ad, rep.target_duration);
        if items.is_empty() {
            self.announce_polite(
                "No spot-checks needed for this movie.",
                SpeechPriority::Interrupt,
            );
            return;
        }
        let idx = self.model.blind_spot_idx % items.len();
        self.model.blind_spot_idx = (idx + 1) % items.len();
        let item = &items[idx];
        cx.write_to_clipboard(ClipboardItem::new_string(item.timestamp.clone()));
        self.announce_polite(
            format!(
                "Spot check {} of {}: {}. {}. {}. Copied timestamp to clipboard.",
                idx + 1,
                items.len(),
                item.spoken_time,
                item.badge,
                item.summary
            ),
            SpeechPriority::Interrupt,
        );
    }

    fn render_top_bar(
        &mut self,
        pal: &AdPalette,
        win_w: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_view = self.model.active_view;
        let ui_mode = self.model.config.ui_mode;
        let cur_theme = self.model.config.theme;
        let is_running = self.model.is_running;
        let is_about = active_view == ActiveView::About;
        let mode_open = self.open_dropdown == Some(OpenDropdown::Mode);
        let focus_border = pal.focus_ring;

        let mode_menu = if mode_open {
            let modes = [
                (UiMode::Studio, "Studio Mode", "Full waveform charts, multi-track staging & logs"),
                (UiMode::Simple, "Simple Mode", "Large buttons & automatic AD discovery"),
                (UiMode::Blind, "Blind Mode", "Screen-reader shortcuts, voice & progress chimes"),
            ];
            let mut panel = div()
                .id("mode-dropdown-panel")
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.dismiss_dropdown_from_outside(OpenDropdown::Mode, cx);
                }))
                .w(scaled_px(270.0, scale))
                .p(scaled_px(6.0, scale))
                .rounded(px(8.0))
                .border_1()
                .border_color(pal.border)
                .bg(pal.surface)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(scaled_px(4.0, scale));

            for (idx, (m, title, desc)) in modes.into_iter().enumerate() {
                let selected = ui_mode == m && active_view == ActiveView::Workspace;
                let item_fg = if selected {
                    if pal.high_contrast {
                        gpui_kit::black()
                    } else {
                        gpui_kit::white()
                    }
                } else {
                    pal.text_primary
                };
                let desc_fg = if selected { item_fg } else { pal.text_muted };
                panel = panel.child(
                    div()
                        .id(("mode-menu-item", idx))
                        .role(accesskit::Role::MenuItem)
                        .aria_label(title)
                        .focusable()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(8.0, scale))
                        .px(scaled_px(10.0, scale))
                        .py(scaled_px(7.0, scale))
                        .rounded(px(6.0))
                        .bg(if selected { pal.accent } else { pal.surface })
                        .when(!selected, |d| d.hover(|s| s.bg(pal.surface_alt)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_dropdown = None;
                            this.model.active_view = ActiveView::Workspace;
                            this.set_ui_mode(m, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(scaled_px(1.5, scale))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(scaled_px(12.0, scale))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(item_fg)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(scaled_px(10.5, scale))
                                        .text_color(desc_fg)
                                        .child(desc),
                                ),
                        )
                        .when(selected, |d| {
                            d.child(lucide_icon(IconName::Check, 14.0 * scale, item_fg))
                        }),
                );
            }
            Some(panel)
        } else {
            None
        };

        let mode_dropdown = div()
            .relative()
            .child(
                div()
                    .id("nav-mode-select")
                    .role(accesskit::Role::Button)
                    .aria_label(format!("UI Mode: {} Mode", ui_mode.label()))
                    .focusable()
                    .flex()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .h(scaled_px(28.0, scale))
                    .px(scaled_px(10.0, scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if mode_open { pal.accent } else { pal.border })
                    .bg(pal.surface_alt)
                    .text_size(scaled_px(12.0, scale))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.text_primary)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.border_color(pal.accent))
                    .focus_visible(move |s| s.border_3().border_color(focus_border))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::Mode, cx);
                    }))
                    .child(format!("{} Mode", ui_mode.label()))
                    .child(lucide_icon(IconName::ChevronDown, 13.0 * scale, pal.text_muted)),
            )
            .when_some(mode_menu, |d, menu| {
                d.child(
                    div().absolute().top_full().left_0().mt(px(4.0)).child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopLeft)
                                .snap_to_window()
                                .child(menu),
                        )
                        .with_priority(20),
                    ),
                )
            });

        let open_folder_btn = if ui_mode == UiMode::Studio {
            Some(action_btn(
                "top-open-folder",
                "Open Movie...",
                Some(IconName::FolderOpen),
                BtnKind::Primary,
                false,
                pal,
                scale,
                cx.listener(|this, _, _, cx| this.pick_movie_folder(cx)),
            ))
        } else {
            None
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(scaled_px(10.0, scale))
            .w_full()
            .px(scaled_px(16.0, scale))
            .py(scaled_px(6.0, scale))
            .bg(pal.surface)
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(10.0, scale))
                    .min_w_0()
                    .child(
                        div()
                            .id("nav-brand-about")
                            .cursor(CursorStyle::PointingHand)
                            .px(scaled_px(5.0, scale))
                            .py(px(0.0))
                            .rounded(px(6.0))
                            .bg(if is_about {
                                pal.accent.opacity(0.16)
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .border_1()
                            .border_color(if is_about {
                                pal.accent
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(|s| s.bg(pal.surface_alt))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_dropdown = None;
                                this.model.active_view =
                                    if this.model.active_view == ActiveView::About {
                                        ActiveView::Workspace
                                    } else {
                                        ActiveView::About
                                    };
                                cx.notify();
                            }))
                            .flex()
                            .items_center()
                            .gap(scaled_px(8.0, scale))
                            .child(app_logo_svg(32.0 * scale))
                            .child(
                                div()
                                    .text_size(scaled_px(14.5, scale))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(pal.text_primary)
                                    .child("ADMaster"),
                            )
                            .when(win_w >= 1060.0, |d| {
                                d.child(badge_pill(
                                    format!("v{}", env!("CARGO_PKG_VERSION")),
                                    pal.surface_alt,
                                    pal.text_muted,
                                    scale,
                                ))
                            }),
                    )
                    .child(mode_dropdown)
                    .when(active_view != ActiveView::Workspace, |d| {
                        d.child(action_btn(
                            "nav-back-workspace",
                            "Back",
                            Some(IconName::ArrowLeft),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.open_dropdown = None;
                                this.model.active_view = ActiveView::Workspace;
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .flex_shrink_0()
                    .when(is_running && ui_mode == UiMode::Studio, |d| {
                        d.child(action_btn(
                            "top-cancel-sync",
                            "Cancel",
                            Some(IconName::Square),
                            BtnKind::Danger,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.open_dropdown = None;
                                this.cancel_with_blind_confirm(cx);
                            }),
                        ))
                    })
                    .when_some(open_folder_btn, |d, btn| d.child(btn))
                    .child(icon_util_btn(
                        "nav-theme-cycle",
                        format!("Theme: {} (click to switch)", cur_theme.label()),
                        None,
                        match cur_theme {
                            ThemeMode::System => IconName::Monitor,
                            ThemeMode::Dark => IconName::Moon,
                            ThemeMode::Light => IconName::Sun,
                        },
                        false,
                        pal,
                        scale,
                        cx.listener(|this, _, window, cx| {
                            this.open_dropdown = None;
                            let next = this.model.config.theme.next();
                            this.set_theme(next, window, cx);
                        }),
                    ))
                    .child(icon_util_btn(
                        "nav-settings",
                        "Settings",
                        if win_w >= 1160.0 {
                            Some("Settings")
                        } else {
                            None
                        },
                        IconName::Settings,
                        active_view == ActiveView::Settings,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.open_dropdown = None;
                            this.model.active_view =
                                if this.model.active_view == ActiveView::Settings {
                                    ActiveView::Workspace
                                } else {
                                    ActiveView::Settings
                                };
                            cx.notify();
                        }),
                    ))
                    .child(icon_util_btn(
                        "nav-about",
                        "About ADMaster",
                        None,
                        IconName::Info,
                        active_view == ActiveView::About,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.open_dropdown = None;
                            this.model.active_view =
                                if this.model.active_view == ActiveView::About {
                                    ActiveView::Workspace
                                } else {
                                    ActiveView::About
                                };
                            cx.notify();
                        }),
                    )),
            )
    }

    fn render_bottom_bar(&self, pal: &AdPalette, bp: Breakpoint, scale: f32) -> impl IntoElement {
        let status_color = if self.model.last_was_error {
            pal.error
        } else if self.model.last_was_success {
            pal.success
        } else {
            pal.text_secondary
        };
        let icon = if self.model.last_was_error {
            IconName::CircleX
        } else if self.model.last_was_success {
            IconName::CircleCheck
        } else if self.model.is_running {
            IconName::Activity
        } else {
            IconName::Info
        };
        let is_running = self.model.is_running;
        let has_reports = !self.model.reports.is_empty();
        let is_staged = self.model.can_start() || self.model.explicit_ref.is_some();
        let step_idx = if has_reports && !is_running {
            if self.model.last_was_success {
                3usize
            } else {
                2usize
            }
        } else if is_running {
            1
        } else {
            0
        };

        let footer_stepper = if bp == Breakpoint::Compact {
            let cur_icon = match step_idx {
                0 => IconName::FolderOpen,
                1 => IconName::Activity,
                2 => IconName::Eye,
                _ => IconName::CircleCheck,
            };
            div()
                .flex()
                .items_center()
                .gap(scaled_px(5.0, scale))
                .child(lucide_icon(cur_icon, 13.0 * scale, pal.accent))
                .child(
                    div()
                        .text_size(scaled_px(11.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.accent)
                        .child(format!(
                            "Step {}/4: {}",
                            step_idx + 1,
                            stage_plain_label(step_idx)
                        )),
                )
                .into_any_element()
        } else {
            let steps = [
                ("Stage", IconName::FolderOpen),
                ("Sync", IconName::Activity),
                ("Review", IconName::Eye),
                ("Done", IconName::CircleCheck),
            ];
            let mut row = div()
                .flex()
                .items_center()
                .gap(scaled_px(5.0, scale));
            for (idx, (lbl, step_icon)) in steps.iter().enumerate() {
                if idx > 0 {
                    row = row.child(lucide_icon(
                        IconName::ChevronRight,
                        11.0 * scale,
                        pal.text_muted,
                    ));
                }
                let done = idx < step_idx;
                let active = idx == step_idx;
                let color = if active {
                    pal.accent
                } else if done {
                    pal.success
                } else {
                    pal.text_muted
                };
                let ic = if done && !active {
                    IconName::Check
                } else {
                    *step_icon
                };
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(4.0, scale))
                        .px(scaled_px(6.0, scale))
                        .py(scaled_px(2.0, scale))
                        .rounded(px(5.0))
                        .when(active, |d| d.bg(pal.accent.opacity(0.14)))
                        .text_size(scaled_px(11.5, scale))
                        .font_weight(if active {
                            gpui_kit::FontWeight::BOLD
                        } else {
                            gpui_kit::FontWeight::MEDIUM
                        })
                        .text_color(color)
                        .child(lucide_icon(ic, 12.0 * scale, color))
                        .child(if idx == 0 && is_staged && !is_running && !has_reports {
                            format!("{} *", lbl)
                        } else {
                            (*lbl).to_string()
                        }),
                );
            }
            row.into_any_element()
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(scaled_px(12.0, scale))
            .w_full()
            .px(scaled_px(16.0, scale))
            .py(scaled_px(6.5, scale))
            .bg(pal.surface)
            .border_t_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(8.0, scale))
                    .min_w_0()
                    .flex_1()
                    .child(lucide_icon(icon, 14.0 * scale, status_color))
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .text_color(status_color)
                            .truncate()
                            .child(self.model.status_message.clone()),
                    ),
            )
            .child(div().flex_shrink_0().child(footer_stepper))
    }
}

impl Render for AdmasterRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_ad_label_inputs(window, cx);
        let pal = AdPalette::for_config(&self.model.config, window_is_dark(window));
        let bp = Breakpoint::from_window(window);
        let win_w: f32 = window.viewport_size().width.into();
        let win_h: f32 = window.viewport_size().height.into();
        let scale = eff_scale(&self.model.config);
        let ui_mode = self.model.config.ui_mode;
        let active_view = self.model.active_view;

        let main_body = match active_view {
            ActiveView::Settings => self.render_settings_view(&pal, bp, scale, cx).into_any_element(),
            ActiveView::About => self.render_about_view(&pal, win_h, scale, cx).into_any_element(),
            ActiveView::Workspace => match ui_mode {
                UiMode::Studio => self.render_studio_view(&pal, bp, win_w, scale, cx).into_any_element(),
                UiMode::Simple => self.render_simple_view(&pal, scale, cx).into_any_element(),
                UiMode::Blind => self.render_blind_view(&pal, scale, cx).into_any_element(),
            },
        };

        div()
            .id("admaster-root")
            .track_focus(&self.focus_handle)
            .when(
                ui_mode == UiMode::Blind && active_view == ActiveView::Workspace,
                |d| d.key_context("BlindWorkspace"),
            )
            .flex()
            .flex_col()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.text_primary)
            // Global shortcuts
            .on_action(cx.listener(|this, _: &ToggleBlindMode, _, cx| {
                let next = if this.model.config.ui_mode == UiMode::Blind {
                    UiMode::Studio
                } else {
                    UiMode::Blind
                };
                this.model.active_view = ActiveView::Workspace;
                this.set_ui_mode(next, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                this.model.active_view = if this.model.active_view == ActiveView::Settings {
                    ActiveView::Workspace
                } else {
                    ActiveView::Settings
                };
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenMovieFolder, _, cx| {
                this.pick_movie_folder(cx);
            }))
            .on_action(cx.listener(|this, _: &EscapeAction, _, cx| {
                if this.open_dropdown.is_some() {
                    this.open_dropdown = None;
                    cx.notify();
                } else if this.model.is_running {
                    this.cancel_with_blind_confirm(cx);
                } else if this.model.active_view != ActiveView::Workspace {
                    this.model.active_view = ActiveView::Workspace;
                    cx.notify();
                }
            }))
            // Blind mode shortcuts
            .on_action(cx.listener(|this, _: &BlindPickMovie, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind && !this.model.is_running {
                    this.pick_reference_file(true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &BlindPickAd, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind && !this.model.is_running {
                    this.pick_ad_files(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &BlindStart, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    this.start_sync_with_announce(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &BlindSpeakProgress, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    let msg = this.model.speak_live_progress_text();
                    this.announce_assertive(msg);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindSpeakResult, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    this.handle_blind_speak_result();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindNextSpotCheck, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    this.handle_blind_next_spot_check(cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindReadLog, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    let lines: Vec<&str> = this
                        .model
                        .console_lines
                        .iter()
                        .rev()
                        .filter(|l| !l.trim().is_empty())
                        .take(5)
                        .map(|s| s.as_str())
                        .collect();
                    let msg = if lines.is_empty() {
                        "The log is currently empty.".to_string()
                    } else {
                        let rev: Vec<&str> = lines.into_iter().rev().collect();
                        format!("Last log lines: {}", rev.join(". "))
                    };
                    this.announce_assertive(msg);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindOpenFolder, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    if let Some(rep) = this.model.current_report() {
                        open_folder_in_file_manager(&rep.out_dir);
                        this.announce_assertive("Opened output folder.");
                    } else {
                        this.announce_assertive("No output folder yet.");
                    }
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindRateUp, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    this.model.config.speech_rate =
                        (this.model.config.speech_rate + 0.15).clamp(0.5, 2.5);
                    let _ = this.model.config.save();
                    let r = this.model.config.speech_rate;
                    this.announce_assertive(format!("Speech rate {:.2}x", r));
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindRateDown, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    this.model.config.speech_rate =
                        (this.model.config.speech_rate - 0.15).clamp(0.5, 2.5);
                    let _ = this.model.config.save();
                    let r = this.model.config.speech_rate;
                    this.announce_assertive(format!("Speech rate {:.2}x", r));
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &BlindHelp, _, cx| {
                if this.model.config.ui_mode == UiMode::Blind {
                    this.announce_assertive(
                        "Shortcuts: O choose movie, A choose audio description, S start sync, Escape twice cancel, P speak progress, R speak result, T next spot-check timestamp, L read last log lines, F open output folder, Plus and Minus adjust speech rate, Control Alt B switch modes.",
                    );
                    cx.notify();
                }
            }))
            // Drag and drop anywhere in the window
            .on_drop::<ExternalPaths>(cx.listener(|this, ext: &ExternalPaths, _, cx| {
                let paths: Vec<PathBuf> = ext.0.iter().cloned().collect();
                this.model.stage_dropped_paths(paths);
                let msg = this.model.status_message.clone();
                this.announce_polite(msg, SpeechPriority::Interrupt);
                cx.notify();
            }))
            // Screen-reader live regions (always mounted with stable IDs)
            .child(
                LiveRegion::new("admaster-live-polite", self.polite_announcement.clone())
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            )
            .child(
                LiveRegion::new("admaster-live-assertive", self.assertive_announcement.clone())
                    .assertive()
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            )
            // Sticky top bar
            .child(self.render_top_bar(&pal, win_w, scale, cx))
            // Optional screen-reader first-launch prompt
            .when(self.screen_reader_banner, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(10.0, scale))
                        .px(scaled_px(16.0, scale))
                        .py(scaled_px(8.0, scale))
                        .bg(pal.accent.opacity(0.18))
                        .border_b_1()
                        .border_color(pal.accent)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scaled_px(8.0, scale))
                                .child(lucide_icon(IconName::Accessibility, 18.0 * scale, pal.accent))
                                .child(
                                    div()
                                        .text_size(scaled_px(12.5, scale))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(pal.text_primary)
                                        .child("Screen reader detected. Enable Blind Mode for full keyboard + voice + audio cues?"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scaled_px(8.0, scale))
                                .child(action_btn(
                                    "sr-enable-blind",
                                    "Enable Blind Mode",
                                    Some(IconName::Accessibility),
                                    BtnKind::Primary,
                                    false,
                                    &pal,
                                    scale,
                                    cx.listener(|this, _, _, cx| {
                                        this.set_ui_mode(UiMode::Blind, cx);
                                    }),
                                ))
                                .child(action_btn(
                                    "sr-dismiss",
                                    "Keep Studio Mode",
                                    None,
                                    BtnKind::Secondary,
                                    false,
                                    &pal,
                                    scale,
                                    cx.listener(|this, _, _, cx| {
                                        this.screen_reader_banner = false;
                                        this.model.config.ui_mode_explicitly_set = true;
                                        let _ = this.model.config.save();
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
            })
            // Main flexible workspace/settings/about region
            .child(div().flex_1().min_h_0().w_full().overflow_hidden().child(main_body))
            // Bottom status bar with stage stepper
            .child(self.render_bottom_bar(&pal, bp, scale))
    }
}

pub fn run(initial_cfg: AppConfig, initial_target: Option<JobTarget>) {
    gpui_kit::application()
        .with_assets(AdmasterAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            cx.bind_keys([
                KeyBinding::new("ctrl-alt-b", ToggleBlindMode, None),
                KeyBinding::new("ctrl-,", OpenSettings, None),
                KeyBinding::new("cmd-,", OpenSettings, None),
                KeyBinding::new("ctrl-shift-o", OpenMovieFolder, None),
                KeyBinding::new("cmd-shift-o", OpenMovieFolder, None),
                KeyBinding::new("escape", EscapeAction, None),
                KeyBinding::new("o", BlindPickMovie, Some("BlindWorkspace")),
                KeyBinding::new("a", BlindPickAd, Some("BlindWorkspace")),
                KeyBinding::new("s", BlindStart, Some("BlindWorkspace")),
                KeyBinding::new("p", BlindSpeakProgress, Some("BlindWorkspace")),
                KeyBinding::new("r", BlindSpeakResult, Some("BlindWorkspace")),
                KeyBinding::new("t", BlindNextSpotCheck, Some("BlindWorkspace")),
                KeyBinding::new("l", BlindReadLog, Some("BlindWorkspace")),
                KeyBinding::new("f", BlindOpenFolder, Some("BlindWorkspace")),
                KeyBinding::new("=", BlindRateUp, Some("BlindWorkspace")),
                KeyBinding::new("+", BlindRateUp, Some("BlindWorkspace")),
                KeyBinding::new("-", BlindRateDown, Some("BlindWorkspace")),
                KeyBinding::new("f1", BlindHelp, Some("BlindWorkspace")),
            ]);

            let (win_bounds, display_id) = resolve_startup_bounds(&initial_cfg, cx);

            let window_title = format!(
                "ADMaster -- Audio Description Sync & Mastering Engine v{}",
                env!("CARGO_PKG_VERSION")
            );
            let options = WindowOptions {
                window_bounds: Some(win_bounds),
                display_id,
                titlebar: Some(TitlebarOptions {
                    title: Some(window_title.clone().into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                app_id: Some("admaster".to_string()),
                is_resizable: true,
                is_minimizable: true,
                window_min_size: Some(size(
                    px(admaster::config::MIN_WINDOW_WIDTH),
                    px(admaster::config::MIN_WINDOW_HEIGHT),
                )),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title(&window_title);
                let view = cx.new(|cx| AdmasterRoot::new(initial_cfg, initial_target, window, cx));
                let fh = view.read(cx).focus_handle.clone();
                window.focus(&fh, cx);
                view
            })
            .detach_and_log_err(cx);
        });
}

fn capture_window_bounds(window: &Window) -> (f32, f32, f32, f32, bool) {
    let (b, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) => (b, true),
        WindowBounds::Fullscreen(b) => (b, true),
    };
    (
        b.origin.x.into(),
        b.origin.y.into(),
        b.size.width.into(),
        b.size.height.into(),
        maximized,
    )
}

fn resolve_startup_bounds(cfg: &AppConfig, cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let fallback = WindowBounds::centered(
        None,
        size(
            px(admaster::config::DEFAULT_WINDOW_WIDTH),
            px(admaster::config::DEFAULT_WINDOW_HEIGHT),
        ),
        cx,
    );
    let (Some(x), Some(y)) = (cfg.window_x, cfg.window_y) else {
        return (fallback, None);
    };
    let w = cfg.window_width;
    let h = cfg.window_height;
    if !x.is_finite()
        || !y.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || w < admaster::config::MIN_WINDOW_WIDTH
        || h < admaster::config::MIN_WINDOW_HEIGHT
    {
        return (fallback, None);
    }

    let rect = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    let displays = cx.displays();
    let matched_display = if !displays.is_empty() {
        let center = rect.center();
        displays
            .iter()
            .find(|d| d.bounds().contains(&center))
            .or_else(|| {
                displays.iter().find(|d| {
                    let vis = d.visible_bounds();
                    let r_right = rect.origin.x + rect.size.width;
                    let r_bottom = rect.origin.y + rect.size.height;
                    let v_right = vis.origin.x + vis.size.width;
                    let v_bottom = vis.origin.y + vis.size.height;
                    r_right > vis.origin.x + px(40.0)
                        && rect.origin.x < v_right - px(40.0)
                        && r_bottom > vis.origin.y + px(40.0)
                        && rect.origin.y < v_bottom - px(40.0)
                })
            })
            .map(|d| d.id())
    } else {
        None
    };

    // Guard against unplugged monitors so the window never opens off-screen
    if !displays.is_empty() && matched_display.is_none() {
        return (fallback, None);
    }

    let wb = if cfg.window_maximized {
        WindowBounds::Maximized(rect)
    } else {
        WindowBounds::Windowed(rect)
    };
    (wb, matched_display)
}
