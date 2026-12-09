use super::assets::{app_logo_svg, lucide_icon};
use super::speech::{EarconKind, SpeechPriority};
use super::theme::{scaled_px, AdPalette, Breakpoint};
use super::ui_widgets::{
    action_btn, action_btn_with_tooltip, badge_pill, format_icon_square, section_card, toggle_pill,
    BtnKind,
};
use super::AdmasterRoot;
use admaster::config::{
    default_log_font_family, AppConfig, OutputFormat, PalMode, SpeechVerbosity, SyncMode,
    ThemeMode, TimerDisplayMode, UiMode, DEFAULT_AD_FILENAME_PATTERN,
    DEFAULT_LOG_FILENAME_PATTERN, DEFAULT_MKV_AD_TRACK_PATTERN, DEFAULT_WINDOW_HEIGHT,
    DEFAULT_WINDOW_WIDTH, SURROUND_BITRATE_OPTIONS,
};
use admaster::media::{tool_install_dir, ToolBundle, ToolPaths};
use admaster::ui_model::{reveal_in_file_manager, AboutTab, ActiveView, SettingsSection};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, rgb, AnyElement, Context, CursorStyle, ElementId, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled,
};
use std::path::Path;

impl AdmasterRoot {
    pub fn render_settings_view(
        &mut self,
        pal: &AdPalette,
        bp: Breakpoint,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur = self.model.settings_section;
        let compact = bp == Breakpoint::Compact;

        let mut nav = div()
            .flex()
            .when(compact, |d| d.flex_row().flex_wrap())
            .when(!compact, |d| d.flex_col().w(scaled_px(240.0, scale)))
            .gap(scaled_px(6.0, scale))
            .flex_shrink_0();

        for (si, &sec) in SettingsSection::all().iter().enumerate() {
            let sel = cur == sec;
            let icon = match sec {
                SettingsSection::Alignment => IconName::SlidersHorizontal,
                SettingsSection::Deliverables => IconName::AudioLines,
                SettingsSection::Naming => IconName::FileText,
                SettingsSection::MkvMuxing => IconName::Film,
                SettingsSection::ToolPaths => IconName::FolderOpen,
                SettingsSection::Logs => IconName::Activity,
                SettingsSection::Appearance => IconName::Accessibility,
                SettingsSection::Speech => IconName::Volume2,
            };
            nav = nav.child(action_btn(
                ("set-nav", si),
                if compact {
                    match sec {
                        SettingsSection::Alignment => "Alignment",
                        SettingsSection::Deliverables => "Encoding",
                        SettingsSection::Naming => "Naming",
                        SettingsSection::MkvMuxing => "MKV",
                        SettingsSection::ToolPaths => "Tools",
                        SettingsSection::Logs => "Logs",
                        SettingsSection::Appearance => "UI",
                        SettingsSection::Speech => "Voice",
                    }
                } else {
                    sec.label()
                },
                Some(icon),
                if sel { BtnKind::Primary } else { BtnKind::Secondary },
                false,
                pal,
                scale,
                cx.listener(move |this, _, _, cx| {
                    this.model.settings_section = sec;
                    cx.notify();
                }),
            ));
        }

        let reset_armed = self
            .reset_defaults_armed_at
            .map(|t| t.elapsed() < std::time::Duration::from_secs(5))
            .unwrap_or(false);

        nav = nav
            .child(
                div()
                    .pt(scaled_px(8.0, scale))
                    .child(div().w_full().h(px(1.0)).bg(pal.border)),
            )
            .child(
                div().pt(scaled_px(4.0, scale)).child(action_btn_with_tooltip(
                    "set-reset-defaults",
                    if reset_armed {
                        "Confirm Reset?"
                    } else {
                        "Reset to Defaults"
                    },
                    if reset_armed {
                        "Click again within 5 seconds to reset all settings to factory defaults"
                    } else {
                        "Restores all ADMaster settings, naming patterns, and 1200x900 window defaults"
                    },
                    Some(IconName::RefreshCw),
                    if reset_armed {
                        BtnKind::Danger
                    } else {
                        BtnKind::Secondary
                    },
                    false,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        let confirmed = this
                            .reset_defaults_armed_at
                            .map(|t| t.elapsed() < std::time::Duration::from_secs(5))
                            .unwrap_or(false);
                        if confirmed {
                            this.reset_all_settings_to_defaults(window, cx);
                        } else {
                            this.reset_defaults_armed_at = Some(std::time::Instant::now());
                            cx.notify();
                        }
                    }),
                )),
            )
            .child(
                div().pt(scaled_px(4.0, scale)).child(action_btn(
                    "set-back-workspace",
                    "Back to Workspace",
                    Some(IconName::ArrowLeft),
                    BtnKind::Ghost,
                    false,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.reset_defaults_armed_at = None;
                        this.model.active_view = ActiveView::Workspace;
                        cx.notify();
                    }),
                )),
            );

        let body = match cur {
            SettingsSection::Alignment => self.render_settings_alignment(pal, scale, cx).into_any_element(),
            SettingsSection::Deliverables => self.render_settings_deliverables(pal, scale, cx).into_any_element(),
            SettingsSection::Naming => self.render_settings_naming(pal, scale, cx).into_any_element(),
            SettingsSection::MkvMuxing => self.render_settings_mkv(pal, scale, cx).into_any_element(),
            SettingsSection::ToolPaths => self.render_settings_tool_paths(pal, scale, cx).into_any_element(),
            SettingsSection::Logs => self.render_settings_logs(pal, scale, cx).into_any_element(),
            SettingsSection::Appearance => self.render_settings_appearance(pal, scale, cx).into_any_element(),
            SettingsSection::Speech => self.render_settings_speech(pal, scale, cx).into_any_element(),
        };

        div()
            .flex()
            .when(compact, |d| d.flex_col())
            .size_full()
            .p(scaled_px(16.0, scale))
            .gap(scaled_px(16.0, scale))
            .child(
                div()
                    .p(scaled_px(12.0, scale))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.surface)
                    .child(nav),
            )
            .child(
                div()
                    .id("settings-content-scroll")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .max_w(scaled_px(920.0, scale))
                            .flex()
                            .flex_col()
                            .gap(scaled_px(14.0, scale))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(scaled_px(2.0, scale))
                                    .child(
                                        div()
                                            .text_size(scaled_px(18.0, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child(cur.label()),
                                    )
                                    .child(
                                        div()
                                            .text_size(scaled_px(12.0, scale))
                                            .text_color(pal.text_muted)
                                            .child(cur.description()),
                                    ),
                            )
                            .child(body),
                    ),
            )
    }

    fn render_settings_alignment(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let sync_mode = self.model.config.sync_mode;
        let pal_mode = self.model.config.pal_mode;
        let anchors = self.model.config.anchors;
        let min_conf = self.model.config.min_confidence;
        let multiband = self.model.config.multiband;
        let speed_detect = self.model.config.speed_detect;
        let gap_fill = self.model.config.gap_fill;
        let crossfade_ms = self.model.config.crossfade_ms;
        let disc = self.model.config.discontinuity_threshold;

        let anchor_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [25usize, 50, 100, 150, 200]
                .into_iter()
                .enumerate()
                .map(|(i, n)| {
                    toggle_pill(
                        ("s-anch", i),
                        format!("{}", n),
                        anchors == n,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.anchors = n;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "s-anch",
                format!("{}", anchors),
                anchors <= 15,
                anchors >= 250,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    this.model.config.anchors =
                        this.model.config.anchors.saturating_sub(5).clamp(15, 250);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.model.config.anchors = (this.model.config.anchors + 5).clamp(15, 250);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let conf_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [0.10f64, 0.15, 0.20, 0.30]
                .into_iter()
                .enumerate()
                .map(|(i, v)| {
                    toggle_pill(
                        ("s-conf", i),
                        format!("{:.0}%", v * 100.0),
                        (min_conf - v).abs() < 0.02,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.min_confidence = v;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "s-conf",
                format!("{:.0}%", min_conf * 100.0),
                min_conf <= 0.055,
                min_conf >= 0.495,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.min_confidence - 0.05) * 100.0).round() / 100.0;
                    this.model.config.min_confidence = next.clamp(0.05, 0.50);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.min_confidence + 0.05) * 100.0).round() / 100.0;
                    this.model.config.min_confidence = next.clamp(0.05, 0.50);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let xfade_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [25u32, 50, 85, 120]
                .into_iter()
                .enumerate()
                .map(|(i, ms)| {
                    toggle_pill(
                        ("s-xfade", i),
                        format!("{} ms", ms),
                        crossfade_ms == ms,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.crossfade_ms = ms;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "s-xfade",
                format!("{} ms", crossfade_ms),
                crossfade_ms <= 10,
                crossfade_ms >= 200,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    this.model.config.crossfade_ms =
                        this.model.config.crossfade_ms.saturating_sub(5).clamp(10, 200);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    this.model.config.crossfade_ms =
                        (this.model.config.crossfade_ms + 5).clamp(10, 200);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let disc_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [0.40f64, 0.60, 0.80, 1.20]
                .into_iter()
                .enumerate()
                .map(|(i, d)| {
                    toggle_pill(
                        ("s-disc", i),
                        format!("{:.2}s", d),
                        (disc - d).abs() < 0.04,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.discontinuity_threshold = d;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "s-disc",
                format!("{:.2}s", disc),
                disc <= 0.21,
                disc >= 1.99,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.discontinuity_threshold - 0.10) * 100.0).round()
                        / 100.0;
                    this.model.config.discontinuity_threshold = next.clamp(0.20, 2.00);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.discontinuity_threshold + 0.10) * 100.0).round()
                        / 100.0;
                    this.model.config.discontinuity_threshold = next.clamp(0.20, 2.00);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let card1 = section_card(
            pal,
            scale,
            "Synchronization & Speed Mode",
            "How ADMaster matches your Audio Description track to the reference movie.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(setting_pills_row(
                    "Sync Mode",
                    "Automatic chooses Global Cross-Correlation or Time-Warp based on confidence.",
                    SyncMode::all()
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, m)| {
                            toggle_pill(
                                ("s-sync", i),
                                m.short_label(),
                                sync_mode == m,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.sync_mode = m;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "PAL Speed Correction",
                    "Use acoustic landmark ratio detection for 25fps -> 23.976fps transfers.",
                    PalMode::all()
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, m)| {
                            toggle_pill(
                                ("s-pal", i),
                                m.short_label(),
                                pal_mode == m,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.pal_mode = m;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Anchors Count",
                    "Number of timeline windows sampled by 3-band FFT correlation (15-250).",
                    anchor_controls,
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Min Consensus Confidence",
                    "Below this threshold, ADMaster automatically engages Viterbi+PCHIP Warp (5%-50%).",
                    conf_controls,
                    pal,
                    scale,
                ))
                .into_any_element(),
        );

        let card2 = section_card(
            pal,
            scale,
            "DSP Filters & Gap Filling",
            "Speech suppression, PAL probing, scene-gap filling, and warp cut sensitivity.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(switch_row(
                    "sw-multiband",
                    "3-Band Narration Speech Suppression",
                    "Downweights 250-1200 Hz speech band when matching narrator tracks.",
                    multiband,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.multiband = !this.model.config.multiband;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-speed-det",
                    "Acoustic Landmark PAL Speed Probing",
                    "Probes landmark delta histograms before running anchor correlation.",
                    speed_detect,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.speed_detect = !this.model.config.speed_detect;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-gap-fill",
                    "Reference Master Scene Gap Filling",
                    "Splices volume-matched movie audio across missing scenes >= 0.25s.",
                    gap_fill,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.gap_fill = !this.model.config.gap_fill;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(setting_pills_row(
                    "Crossfade Duration",
                    "Equal-power cosine fade length when splicing missing scene gaps (10-200 ms).",
                    xfade_controls,
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Discontinuity Cut Threshold",
                    "Offset jump threshold for splitting separate scene segments (0.20s-2.00s).",
                    disc_controls,
                    pal,
                    scale,
                ))
                .into_any_element(),
        );

        div().flex().flex_col().gap(scaled_px(12.0, scale)).child(card1).child(card2)
    }

    fn render_settings_deliverables(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur_fmt = self.model.config.effective_output_format();
        let cur_br = self.model.config.effective_stereo_bitrate_kbps();
        let cur_surr = self.model.config.effective_surround_bitrate_kbps();
        let max_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(8)
            .max(1);
        let cur_threads = self.model.config.threads.clamp(1, max_cores);
        let cur_lufs = self.model.config.target_i;
        let cur_tp = self.model.config.target_tp;
        let cur_preview = self.model.config.preview_sec;
        let has_ref_stream = !self.model.config.ref_stream.trim().is_empty();
        let ref_stream_input = self.inputs.ref_stream.clone();

        let sample_stereo = self.model.config.format_ad_filename(
            "Example Movie (2025)",
            "Example.Movie.2025.1080p",
            "Narrator",
            1,
            "Stereo",
            "warp",
            false,
            "",
        );
        let format_summary = if cur_fmt.is_lossless() {
            format!("{} Lossless (.{})", cur_fmt.short_name(), cur_fmt.extension())
        } else {
            format!(
                "{} @ {}k (.{})",
                cur_fmt.short_name(),
                cur_br,
                cur_fmt.extension()
            )
        };

        let fmt_groups: &[(&str, &[OutputFormat])] = &[
            (
                "LOSSY",
                &[
                    OutputFormat::M4a,
                    OutputFormat::Opus,
                    OutputFormat::Mp3,
                    OutputFormat::Ac3,
                    OutputFormat::Eac3,
                ],
            ),
            (
                "LOSSLESS",
                &[OutputFormat::Flac, OutputFormat::Wav, OutputFormat::W64],
            ),
        ];
        let mut fmt_selector = div()
            .flex()
            .flex_col()
            .gap(scaled_px(8.0, scale))
            .p(scaled_px(10.0, scale))
            .rounded(px(8.0))
            .bg(pal.surface_alt)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(scaled_px(2.0, scale))
                    .child(
                        div()
                            .text_size(scaled_px(12.5, scale))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.text_primary)
                            .child("Container & Codec"),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(11.0, scale))
                            .text_color(pal.text_muted)
                            .child("Default: AAC (.m4a). Lossless options (FLAC, WAV, W64) bypass compression."),
                    ),
            );
        for (gi, &(group_lbl, fmts)) in fmt_groups.iter().enumerate() {
            let mut row = div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(scaled_px(8.0, scale));
            for (fi, &fmt) in fmts.iter().enumerate() {
                let selected = cur_fmt == fmt;
                let tip = if fmt.is_lossless() {
                    fmt.label().to_string()
                } else {
                    format!(
                        "{} (default {}k stereo)",
                        fmt.label(),
                        fmt.default_bitrate_kbps()
                    )
                };
                let subtitle = match fmt {
                    OutputFormat::M4a => ".m4a * AAC",
                    OutputFormat::Opus => ".opus * Opus",
                    OutputFormat::Mp3 => ".mp3 * LAME",
                    OutputFormat::Ac3 => ".ac3 * Dolby",
                    OutputFormat::Eac3 => ".eac3 * DD+",
                    OutputFormat::Flac => ".flac * Lossless",
                    OutputFormat::Wav => ".wav * 16-bit PCM",
                    OutputFormat::W64 => ".w64 * 64-bit PCM",
                };
                row = row.child(
                    div()
                        .id(("d-fmt-card", gi * 16 + fi))
                        .flex_1()
                        .min_w(scaled_px(118.0, scale))
                        .flex()
                        .items_center()
                        .gap(scaled_px(9.0, scale))
                        .px(scaled_px(10.0, scale))
                        .py(scaled_px(8.0, scale))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(if selected { pal.accent } else { pal.border })
                        .bg(if selected {
                            pal.accent.opacity(0.16)
                        } else {
                            pal.surface
                        })
                        .cursor(CursorStyle::PointingHand)
                        .hover(|s| s.border_color(pal.accent))
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model.config.set_output_format(fmt);
                            let _ = this.model.config.save();
                            cx.notify();
                        }))
                        .child(format_icon_square(fmt, 30.0 * scale, pal))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(scaled_px(12.0, scale))
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(pal.text_primary)
                                        .truncate()
                                        .child(fmt.short_name().to_ascii_uppercase()),
                                )
                                .child(
                                    div()
                                        .text_size(scaled_px(10.0, scale))
                                        .text_color(pal.text_muted)
                                        .truncate()
                                        .child(subtitle),
                                ),
                        ),
                );
            }
            fmt_selector = fmt_selector.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(scaled_px(5.0, scale))
                    .child(
                        div()
                            .text_size(scaled_px(10.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.text_muted)
                            .child(group_lbl),
                    )
                    .child(row),
            );
        }

        let format_card = section_card(
            pal,
            scale,
            "Output Format & Bitrate",
            "Container, codec, and bitrate used for rendered Stereo and Night Mode tracks.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(fmt_selector)
                .when(!cur_fmt.is_lossless(), |d| {
                    d.child(setting_pills_row(
                        "Stereo Output Bitrate",
                        "Target bitrate for lossy Stereo and Night Mode encodes.",
                        cur_fmt
                            .bitrate_options()
                            .iter()
                            .copied()
                            .enumerate()
                            .map(|(i, kbps)| {
                                toggle_pill(
                                    ("d-br", i),
                                    format!("{}k", kbps),
                                    cur_br == kbps,
                                    pal,
                                    scale,
                                    cx.listener(move |this, _, _, cx| {
                                        this.model.config.audio_bitrate_kbps = kbps;
                                        let _ = this.model.config.save();
                                        cx.notify();
                                    }),
                                )
                                .into_any_element()
                            })
                            .collect(),
                        pal,
                        scale,
                    ))
                })
                .child(setting_pills_row(
                    "5.1 Surround AC3 Bitrate",
                    "Bitrate used when Convert Main Audio renders a 5.1 Surround .ac3 track.",
                    SURROUND_BITRATE_OPTIONS
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, kbps)| {
                            toggle_pill(
                                ("d-surr", i),
                                format!("{}k", kbps),
                                cur_surr == kbps,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.surround_bitrate_kbps = kbps;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(
                    div()
                        .p(scaled_px(10.0, scale))
                        .rounded(px(6.0))
                        .bg(pal.well)
                        .border_1()
                        .border_color(pal.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(8.0, scale))
                        .child(
                            div()
                                .font_family(self.model.config.log_font_family.clone())
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.accent)
                                .child(format!("Output preview: {}", sample_stereo)),
                        )
                        .child(badge_pill(
                            format_summary,
                            pal.surface_alt,
                            pal.text_secondary,
                            scale,
                        )),
                )
                .into_any_element(),
        );

        let mut thread_presets = vec![1usize, 2, 4, 8, 16];
        thread_presets.retain(|&n| n <= max_cores);
        if !thread_presets.contains(&max_cores) {
            thread_presets.push(max_cores);
        }
        let thread_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = thread_presets
                .into_iter()
                .enumerate()
                .map(|(i, t)| {
                    toggle_pill(
                        ("d-thr", i),
                        format!("{}", t),
                        cur_threads == t,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.threads = t.clamp(1, max_cores);
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "d-thr",
                format!("{} cores", cur_threads),
                cur_threads <= 1,
                cur_threads >= max_cores,
                pal,
                scale,
                cx.listener(move |this, _, _, cx| {
                    this.model.config.threads =
                        this.model.config.threads.saturating_sub(1).clamp(1, max_cores);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    this.model.config.threads = (this.model.config.threads + 1).clamp(1, max_cores);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let lufs_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [-20.0f64, -18.0, -16.0, -14.0]
                .into_iter()
                .enumerate()
                .map(|(i, lufs)| {
                    toggle_pill(
                        ("d-lufs", i),
                        format!("{:.0} LUFS", lufs),
                        (cur_lufs - lufs).abs() < 0.2,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.target_i = lufs;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "d-lufs",
                format!("{:.1} LUFS", cur_lufs),
                cur_lufs <= -23.9,
                cur_lufs >= -12.1,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.target_i - 0.5) * 10.0).round() / 10.0;
                    this.model.config.target_i = next.clamp(-24.0, -12.0);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.target_i + 0.5) * 10.0).round() / 10.0;
                    this.model.config.target_i = next.clamp(-24.0, -12.0);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let tp_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [-3.0f64, -2.0, -1.5, -1.0, -0.5, -0.2]
                .into_iter()
                .enumerate()
                .map(|(i, tp)| {
                    toggle_pill(
                        ("d-tp", i),
                        format!("{:.1} dBTP", tp),
                        (cur_tp - tp).abs() < 0.04,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.target_tp = tp;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "d-tp",
                format!("{:.1} dBTP", cur_tp),
                cur_tp <= -2.95,
                cur_tp >= -0.24,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.target_tp - 0.1) * 10.0).round() / 10.0;
                    this.model.config.target_tp = next.clamp(-3.0, -0.2);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.target_tp + 0.1) * 10.0).round() / 10.0;
                    this.model.config.target_tp = next.clamp(-3.0, -0.2);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let preview_options: &[(Option<f64>, &str)] = &[
            (None, "Full Movie"),
            (Some(30.0), "30s"),
            (Some(60.0), "60s"),
            (Some(120.0), "120s"),
            (Some(300.0), "300s"),
        ];

        let opts_card = section_card(
            pal,
            scale,
            "Deliverables, Downmixing & Threads",
            "Choose which stereo and surround audio deliverables are rendered into output/.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(switch_row(
                    "sw-convert-main",
                    "Convert & Downmix Main Reference Audio",
                    "Generates 5.1 AC3, True 2.0 Stereo (alimiter), and Night Mode.",
                    self.model.config.convert_main,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.convert_main = !this.model.config.convert_main;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-stereo-only",
                    "Stereo Only Mode (Skip 5.1 Surround AC3)",
                    "When converting main audio, only output 2.0 Stereo deliverables.",
                    self.model.config.stereo_only,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.stereo_only = !this.model.config.stereo_only;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-night-mode",
                    "Generate EBU R128 Night Mode Deliverables",
                    "Renders a loudness-normalized (-16 LUFS) variant alongside Stereo.",
                    self.model.config.generate_night_mode,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.generate_night_mode =
                            !this.model.config.generate_night_mode;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(scaled_px(6.0, scale))
                        .p(scaled_px(10.0, scale))
                        .rounded(px(8.0))
                        .bg(pal.surface_alt)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(scaled_px(8.0, scale))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(scaled_px(2.0, scale))
                                        .child(
                                            div()
                                                .text_size(scaled_px(12.5, scale))
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .text_color(pal.text_primary)
                                                .child("Reference Audio Stream Selector"),
                                        )
                                        .child(
                                            div()
                                                .text_size(scaled_px(11.0, scale))
                                                .text_color(pal.text_muted)
                                                .child("FFmpeg audio map selector (e.g. a:0 or a:1). Blank = auto-select main track."),
                                        ),
                                )
                                .child(badge_pill(
                                    if has_ref_stream { "Custom" } else { "Auto" },
                                    if has_ref_stream {
                                        pal.accent.opacity(0.16)
                                    } else {
                                        pal.surface
                                    },
                                    if has_ref_stream {
                                        pal.accent
                                    } else {
                                        pal.text_secondary
                                    },
                                    scale,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scaled_px(8.0, scale))
                                .child(div().flex_1().child(Input::new(&ref_stream_input)))
                                .when(has_ref_stream, |d| {
                                    d.child(action_btn(
                                        "ref-stream-clear",
                                        "Auto",
                                        None,
                                        BtnKind::Secondary,
                                        false,
                                        pal,
                                        scale,
                                        cx.listener(|this, _, window, cx| {
                                            this.model.config.ref_stream.clear();
                                            let _ = this.model.config.save();
                                            let ent = this.inputs.ref_stream.clone();
                                            this.sync_input_from_config(&ent, String::new(), window, cx);
                                            cx.notify();
                                        }),
                                    ))
                                }),
                        ),
                )
                .child(setting_pills_row(
                    "FFmpeg Thread Count",
                    "CPU threads allocated per FFmpeg encode job.",
                    thread_controls,
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Night Mode Loudness (LUFS)",
                    "EBU R128 integrated loudness target (-24 to -12 LUFS).",
                    lufs_controls,
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Night Mode True Peak Ceiling (dBTP)",
                    "Maximum true peak limit during EBU R128 loudnorm (-3.0 to -0.2 dBTP).",
                    tp_controls,
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Preview Test Render",
                    "Optional short render duration for quick sync spot-checks before full export.",
                    preview_options
                        .iter()
                        .enumerate()
                        .map(|(i, &(val, lbl))| {
                            let selected = match (cur_preview, val) {
                                (None, None) => true,
                                (Some(a), Some(b)) => (a - b).abs() < 0.5,
                                _ => false,
                            };
                            toggle_pill(
                                ("d-prev", i),
                                lbl,
                                selected,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.preview_sec = val;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .into_any_element(),
        );

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(12.0, scale))
            .child(format_card)
            .child(opts_card)
    }

    fn render_settings_naming(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let sample_stereo = self.model.config.format_ad_filename(
            "Example Movie (2025)",
            "Example.Movie.2025.1080p",
            "Narrator",
            1,
            "Stereo",
            "warp",
            false,
            "",
        );
        let sample_night = self.model.config.format_ad_filename(
            "Example Movie (2025)",
            "Example.Movie.2025.1080p",
            "Narrator",
            1,
            "Night Mode",
            "warp",
            false,
            "",
        );
        let ad_presets: &[(&str, &str)] = &[
            ("Standard", "{title}-AD{ad_tag} ({variant})"),
            ("Title + AD Name", "{title} - {ad} ({variant})"),
            (
                "Codec & Bitrate",
                "{title}-AD{ad_tag} ({variant}) [{codec} {bitrate}]",
            ),
            ("MKV Name", "{mkv}-AD{ad_tag} ({variant})"),
            ("AD Name Only", "{ad} ({variant})"),
        ];
        let ad_tokens: &[(&str, &str)] = &[
            ("{title}", "Movie title, e.g. 'Example Movie (2025)'"),
            ("{mkv}", "Original movie filename without extension, e.g. 'Example.Movie.2025.1080p'"),
            ("{ad}", "AD track label from Step 2, e.g. 'Narrator'"),
            ("{ad_tag}", "Bracketed AD label only when syncing 2+ tracks, e.g. ' [Narrator]'"),
            ("{variant}", "Mix variant name: 'Stereo' or 'Night Mode'"),
            ("{codec}", "Selected audio codec, e.g. 'AAC', 'FLAC', 'AC3', 'Opus'"),
            ("{bitrate}", "Selected bitrate or lossless tag, e.g. '256k' or 'Lossless'"),
            ("{channels}", "Output channel layout, e.g. '2.0'"),
            ("{method}", "Sync method used: 'corr' (single offset) or 'warp' (time-warp)"),
            ("{speed}", "Detected speed transfer: '1.0x' or 'PAL'"),
            ("{date}", "Current date in YYYY-MM-DD format"),
        ];
        let cur_ad_pat = self.model.config.ad_filename_pattern.trim().to_string();
        let ad_pat_input = self.inputs.ad_pattern.clone();

        let file_syntax_card = section_card(
            pal,
            scale,
            "AD Output Filename Syntax",
            "Template for naming synced Audio Description files in output/.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .child(div().flex_1().child(Input::new(&ad_pat_input)))
                        .child(action_btn(
                            "ad-pat-reset",
                            "Reset",
                            None,
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, window, cx| {
                                let def = DEFAULT_AD_FILENAME_PATTERN.to_string();
                                this.model.config.ad_filename_pattern = def.clone();
                                let _ = this.model.config.save();
                                let ent = this.inputs.ad_pattern.clone();
                                this.sync_input_from_config(&ent, def, window, cx);
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(6.0, scale))
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_muted)
                                .child("Presets:"),
                        )
                        .children(ad_presets.iter().enumerate().map(|(i, &(lbl, pat))| {
                            toggle_pill(
                                ("ad-pre", i),
                                lbl,
                                cur_ad_pat == pat,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    let p = pat.to_string();
                                    this.model.config.ad_filename_pattern = p.clone();
                                    let _ = this.model.config.save();
                                    let ent = this.inputs.ad_pattern.clone();
                                    this.sync_input_from_config(&ent, p, window, cx);
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(6.0, scale))
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_muted)
                                .child("Insert token:"),
                        )
                        .children(ad_tokens.iter().enumerate().map(|(i, &(tok, tip))| {
                            action_btn_with_tooltip(
                                ("ad-tok", i),
                                tok,
                                tip,
                                None,
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    let cur = this.model.config.ad_filename_pattern.trim_end();
                                    let next = if cur.is_empty() {
                                        tok.to_string()
                                    } else {
                                        format!("{} {}", cur, tok)
                                    };
                                    this.model.config.ad_filename_pattern = next.clone();
                                    let _ = this.model.config.save();
                                    let ent = this.inputs.ad_pattern.clone();
                                    this.sync_input_from_config(&ent, next, window, cx);
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .child(
                    div()
                        .p(scaled_px(10.0, scale))
                        .rounded(px(6.0))
                        .bg(pal.well)
                        .border_1()
                        .border_color(pal.border)
                        .flex()
                        .flex_col()
                        .gap(scaled_px(2.0, scale))
                        .font_family(self.model.config.log_font_family.clone())
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.accent)
                                .child(format!("Preview (Stereo): {}", sample_stereo)),
                        )
                        .when(self.model.config.generate_night_mode, |d| {
                            d.child(
                                div()
                                    .text_size(scaled_px(11.5, scale))
                                    .text_color(pal.text_secondary)
                                    .child(format!("Preview (Night Mode): {}", sample_night)),
                            )
                        }),
                )
                .into_any_element(),
        );

        let mkv_ad_presets: &[(&str, &str)] = &[
            ("Default", "AD, {channels}{tag_paren}"),
            ("Short", "AD{tag_paren}"),
            ("Full", "Audio Description, {channels}{tag_paren}"),
            ("With Label", "AD, {channels} ({label})"),
        ];
        let mkv_ad_tokens: &[(&str, &str)] = &[
            (
                "{channels}",
                "Detected channel layout: 'Mono', 'Stereo', 'Surround 5.1', 'Surround 7.1', etc.",
            ),
            (
                "{tag_paren}",
                "Auto region/new/number in parentheses when present: ' (US)', ' (UK New)', ' (US 1)', ' (1)', or blank",
            ),
            (
                "{tag}",
                "Auto region/new/number without parentheses: 'US', 'UK New', 'US 1', '1', or blank",
            ),
            (
                "{country}",
                "Detected region from track name: 'US', 'UK', or blank",
            ),
            (
                "{new}",
                "Outputs 'New' when track name includes New / New Description, otherwise blank",
            ),
            (
                "{num}",
                "Duplicate counter ('1', '2', ...) when multiple tracks share a region or have none, otherwise blank",
            ),
            ("{index}", "Track position number (always present): '1', '2', '3', ..."),
            ("{label}", "Your track label from Step 2, e.g. 'Movie US AD'"),
        ];
        let cur_mkv_pat = self.model.config.mkv_ad_track_pattern.trim().to_string();
        let mkv_pat_input = self.inputs.mkv_ad_pattern.clone();

        let p_us_uk = self.model.config.resolve_ad_mkv_track_names(&[
            ("Movie US AD".to_string(), "Movie.US.AD".to_string()),
            ("Movie UK AD".to_string(), "Movie.UK.AD".to_string()),
        ]);
        let p_new = self.model.config.resolve_ad_mkv_track_names(&[
            ("US New Description".to_string(), "Movie.US.New.AD".to_string()),
            ("UK New".to_string(), "Movie.UK.New.AD".to_string()),
        ]);
        let p_multi_us = self.model.config.resolve_ad_mkv_track_names(&[
            ("Movie US A".to_string(), "Movie.US.A".to_string()),
            ("Movie US B".to_string(), "Movie.US.B".to_string()),
        ]);
        let p_single_plain = self
            .model
            .config
            .resolve_ad_mkv_track_names(&[("Narrator".to_string(), "Movie_AD".to_string())]);
        let p_multi_plain = self.model.config.resolve_ad_mkv_track_names(&[
            ("Narrator A".to_string(), "Movie_AD_A".to_string()),
            ("Narrator B".to_string(), "Movie_AD_B".to_string()),
        ]);
        let p_mono = self.model.config.resolve_ad_mkv_track_names_with_channels(&[(
            "Movie Mono".to_string(),
            "Movie.AD".to_string(),
            1,
        )]);
        let p_surr_51 = self.model.config.resolve_ad_mkv_track_names_with_channels(&[
            ("Movie US 5.1".to_string(), "Movie.US.5.1".to_string(), 6),
            ("Movie UK 7.1".to_string(), "Movie.UK.7.1".to_string(), 8),
        ]);

        let mkv_tag_card = section_card(
            pal,
            scale,
            "MKV AD Track Tagging Syntax",
            "Controls how synced Audio Description tracks are named inside multiplexed MKV files (detects US, UK, New / New Description, and duplicates).",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .child(div().flex_1().child(Input::new(&mkv_pat_input)))
                        .child(action_btn(
                            "mkv-pat-reset",
                            "Reset",
                            None,
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, window, cx| {
                                let def = DEFAULT_MKV_AD_TRACK_PATTERN.to_string();
                                this.model.config.mkv_ad_track_pattern = def.clone();
                                let _ = this.model.config.save();
                                let ent = this.inputs.mkv_ad_pattern.clone();
                                this.sync_input_from_config(&ent, def, window, cx);
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(6.0, scale))
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_muted)
                                .child("Presets:"),
                        )
                        .children(mkv_ad_presets.iter().enumerate().map(|(i, &(lbl, pat))| {
                            toggle_pill(
                                ("mkv-pre", i),
                                lbl,
                                cur_mkv_pat == pat,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    let p = pat.to_string();
                                    this.model.config.mkv_ad_track_pattern = p.clone();
                                    let _ = this.model.config.save();
                                    let ent = this.inputs.mkv_ad_pattern.clone();
                                    this.sync_input_from_config(&ent, p, window, cx);
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(6.0, scale))
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_muted)
                                .child("Insert token:"),
                        )
                        .children(mkv_ad_tokens.iter().enumerate().map(|(i, &(tok, tip))| {
                            action_btn_with_tooltip(
                                ("mkv-tok", i),
                                tok,
                                tip,
                                None,
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    let cur = this.model.config.mkv_ad_track_pattern.trim_end();
                                    let next = if cur.is_empty() {
                                        tok.to_string()
                                    } else {
                                        format!("{}{}", cur, tok)
                                    };
                                    this.model.config.mkv_ad_track_pattern = next.clone();
                                    let _ = this.model.config.save();
                                    let ent = this.inputs.mkv_ad_pattern.clone();
                                    this.sync_input_from_config(&ent, next, window, cx);
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .child(
                    div()
                        .p(scaled_px(10.0, scale))
                        .rounded(px(6.0))
                        .bg(pal.well)
                        .border_1()
                        .border_color(pal.border)
                        .flex()
                        .flex_col()
                        .gap(scaled_px(3.0, scale))
                        .font_family(self.model.config.log_font_family.clone())
                        .text_size(scaled_px(11.5, scale))
                        .child(
                            div()
                                .text_color(pal.accent)
                                .child(format!("US / UK:  {}  |  {}", p_us_uk[0], p_us_uk[1])),
                        )
                        .child(
                            div()
                                .text_color(pal.text_secondary)
                                .child(format!("With 'New':  {}  |  {}", p_new[0], p_new[1])),
                        )
                        .child(
                            div()
                                .text_color(pal.text_secondary)
                                .child(format!("2x US (no New):  {}  |  {}", p_multi_us[0], p_multi_us[1])),
                        )
                        .child(
                            div()
                                .text_color(pal.text_secondary)
                                .child(format!(
                                    "No US/UK:  {}   |   Multiple:  {}  |  {}",
                                    p_single_plain[0], p_multi_plain[0], p_multi_plain[1]
                                )),
                        )
                        .child(
                            div()
                                .text_color(pal.text_secondary)
                                .child(format!(
                                    "Mono / 5.1 / 7.1:  {}  |  {}  |  {}",
                                    p_mono[0], p_surr_51[0], p_surr_51[1]
                                )),
                        ),
                )
                .into_any_element(),
        );

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(12.0, scale))
            .child(file_syntax_card)
            .child(mkv_tag_card)
    }

    fn render_settings_mkv(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_custom_mkv = !self.model.config.custom_mkv_dir.trim().is_empty();
        let mkv_card = section_card(
            pal,
            scale,
            "MKV Container Multiplexing",
            "Configure how ADMaster merges synced audio back into a final MKV container via MKVMerge.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(switch_row(
                    "sw-mux-mkv",
                    "Multiplex Final MKV Container via MKVMerge",
                    "Combines video, Main Stereo, Synced AD (visual-impaired), and English subtitles.",
                    self.model.config.mux_final_mkv,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.mux_final_mkv = !this.model.config.mux_final_mkv;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-include-commentary",
                    "Include Commentary Tracks",
                    "Preserves existing commentary audio streams from the source MKV when multiplexing.",
                    self.model.config.include_commentary,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.include_commentary =
                            !this.model.config.include_commentary;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        );

        let mkv_dest_card = section_card(
            pal,
            scale,
            "Multiplexed MKV Output Folder",
            "Optional override for final .mkv files. Blank saves next to the output deliverables.",
            dir_input_row(
                "dir-mkv",
                "Custom Multiplexed MKV Folder",
                has_custom_mkv,
                "Use Default",
                &self.inputs.custom_mkv_dir,
                pal,
                scale,
                cx.listener(|this, _, window, cx| {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        let s = p.to_string_lossy().to_string();
                        this.model.config.custom_mkv_dir = s.clone();
                        let _ = this.model.config.save();
                        let ent = this.inputs.custom_mkv_dir.clone();
                        this.sync_input_from_config(&ent, s, window, cx);
                        cx.notify();
                    }
                }),
                cx.listener(|this, _, window, cx| {
                    this.model.config.custom_mkv_dir.clear();
                    let _ = this.model.config.save();
                    let ent = this.inputs.custom_mkv_dir.clone();
                    this.sync_input_from_config(&ent, String::new(), window, cx);
                    cx.notify();
                }),
            ),
        );

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(12.0, scale))
            .child(mkv_card)
            .child(mkv_dest_card)
    }

    fn render_settings_tool_paths(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let discovered = ToolPaths::discover(&self.model.config);
        self.cached_tools = discovered.clone();
        let has_ffmpeg = discovered.has_ffmpeg_and_ffprobe();
        let has_mkv = discovered.has_mkvtoolnix();
        let dl_busy = self.tool_dl_active.is_some();
        let dl_status = self.tool_dl_status.clone();
        let dl_err = self.tool_dl_error;
        let show_dl_panel = !has_ffmpeg || !has_mkv || dl_busy || dl_status.is_some();
        let ff_dest = tool_install_dir(ToolBundle::Ffmpeg);
        let mkv_dest = tool_install_dir(ToolBundle::MkvToolNix);
        let has_ffmpeg_custom = !self.model.config.ffmpeg_path.trim().is_empty();
        let has_ffprobe_custom = !self.model.config.ffprobe_path.trim().is_empty();
        let has_mkvmerge_custom = !self.model.config.mkvmerge_path.trim().is_empty();
        let has_mkvpropedit_custom = !self.model.config.mkvpropedit_path.trim().is_empty();
        let has_mkvextract_custom = !self.model.config.mkvextract_path.trim().is_empty();
        let has_custom_out = !self.model.config.custom_output_dir.trim().is_empty();

        let tools_card = section_card(
            pal,
            scale,
            "External Media Tools",
            "Leave blank to auto-discover next to admaster, in ./bin/, Program Files, or system PATH.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .when(show_dl_panel, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(scaled_px(8.0, scale))
                            .p(scaled_px(12.0, scale))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if dl_err {
                                pal.error
                            } else if !has_ffmpeg || !has_mkv {
                                pal.warning
                            } else {
                                pal.success
                            })
                            .bg(if dl_err {
                                pal.error.opacity(0.10)
                            } else if !has_ffmpeg || !has_mkv {
                                pal.warning.opacity(0.10)
                            } else {
                                pal.success.opacity(0.10)
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(scaled_px(8.0, scale))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(scaled_px(2.0, scale))
                                            .child(
                                                div()
                                                    .text_size(scaled_px(12.5, scale))
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .text_color(pal.text_primary)
                                                    .child(if !has_ffmpeg || !has_mkv {
                                                        "Download Missing Tools"
                                                    } else {
                                                        "Tool Installer"
                                                    }),
                                            )
                                            .when(!has_ffmpeg || !has_mkv, |d2| {
                                                d2.child(
                                                    div()
                                                        .font_family(self.model.config.log_font_family.clone())
                                                        .text_size(scaled_px(11.0, scale))
                                                        .text_color(pal.text_muted)
                                                        .child(format!(
                                                            "Installs into: {}",
                                                            if !has_ffmpeg {
                                                                ff_dest.display().to_string()
                                                            } else {
                                                                mkv_dest.display().to_string()
                                                            }
                                                        )),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(scaled_px(8.0, scale))
                                            .when(!has_ffmpeg, |row| {
                                                row.child(action_btn_with_tooltip(
                                                    "dl-ffmpeg-settings",
                                                    if self.tool_dl_active == Some(ToolBundle::Ffmpeg) {
                                                        "Downloading FFmpeg..."
                                                    } else {
                                                        "Download FFmpeg"
                                                    },
                                                    format!(
                                                        "Downloads FFmpeg & FFprobe for this OS into {}",
                                                        ff_dest.display()
                                                    ),
                                                    Some(IconName::Download),
                                                    BtnKind::Primary,
                                                    dl_busy,
                                                    pal,
                                                    scale,
                                                    cx.listener(|this, _, _, cx| {
                                                        this.start_tool_download(
                                                            ToolBundle::Ffmpeg,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                            })
                                            .when(!has_mkv, |row| {
                                                row.child(action_btn_with_tooltip(
                                                    "dl-mkv-settings",
                                                    if self.tool_dl_active == Some(ToolBundle::MkvToolNix) {
                                                        "Downloading MKVToolNix..."
                                                    } else {
                                                        "Download MKVToolNix"
                                                    },
                                                    format!(
                                                        "Downloads MKVToolNix (mkvmerge, mkvpropedit, mkvextract) for this OS into {}",
                                                        mkv_dest.display()
                                                    ),
                                                    Some(IconName::Download),
                                                    if has_ffmpeg {
                                                        BtnKind::Primary
                                                    } else {
                                                        BtnKind::Secondary
                                                    },
                                                    dl_busy,
                                                    pal,
                                                    scale,
                                                    cx.listener(|this, _, _, cx| {
                                                        this.start_tool_download(
                                                            ToolBundle::MkvToolNix,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                            }),
                                    ),
                            )
                            .when_some(dl_status, |d2, msg| {
                                d2.child(
                                    div()
                                        .font_family(self.model.config.log_font_family.clone())
                                        .text_size(scaled_px(11.5, scale))
                                        .text_color(if dl_err {
                                            pal.error
                                        } else if dl_busy {
                                            pal.text_primary
                                        } else {
                                            pal.success
                                        })
                                        .child(msg),
                                )
                            }),
                    )
                })
                .child(tool_input_row(
                    "tp-ffmpeg",
                    "ffmpeg",
                    Some(discovered.ffmpeg.as_path()),
                    has_ffmpeg_custom,
                    &self.inputs.ffmpeg_path,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            let s = p.to_string_lossy().to_string();
                            this.model.config.ffmpeg_path = s.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.ffmpeg_path.clone();
                            this.sync_input_from_config(&ent, s, window, cx);
                            cx.notify();
                        }
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.model.config.ffmpeg_path.clear();
                        let _ = this.model.config.save();
                        let ent = this.inputs.ffmpeg_path.clone();
                        this.sync_input_from_config(&ent, String::new(), window, cx);
                        cx.notify();
                    }),
                ))
                .child(tool_input_row(
                    "tp-ffprobe",
                    "ffprobe",
                    Some(discovered.ffprobe.as_path()),
                    has_ffprobe_custom,
                    &self.inputs.ffprobe_path,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            let s = p.to_string_lossy().to_string();
                            this.model.config.ffprobe_path = s.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.ffprobe_path.clone();
                            this.sync_input_from_config(&ent, s, window, cx);
                            cx.notify();
                        }
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.model.config.ffprobe_path.clear();
                        let _ = this.model.config.save();
                        let ent = this.inputs.ffprobe_path.clone();
                        this.sync_input_from_config(&ent, String::new(), window, cx);
                        cx.notify();
                    }),
                ))
                .child(tool_input_row(
                    "tp-mkvmerge",
                    "mkvmerge",
                    discovered.mkvmerge.as_deref(),
                    has_mkvmerge_custom,
                    &self.inputs.mkvmerge_path,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            let s = p.to_string_lossy().to_string();
                            this.model.config.mkvmerge_path = s.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.mkvmerge_path.clone();
                            this.sync_input_from_config(&ent, s, window, cx);
                            cx.notify();
                        }
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.model.config.mkvmerge_path.clear();
                        let _ = this.model.config.save();
                        let ent = this.inputs.mkvmerge_path.clone();
                        this.sync_input_from_config(&ent, String::new(), window, cx);
                        cx.notify();
                    }),
                ))
                .child(tool_input_row(
                    "tp-mkvpropedit",
                    "mkvpropedit",
                    discovered.mkvpropedit.as_deref(),
                    has_mkvpropedit_custom,
                    &self.inputs.mkvpropedit_path,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            let s = p.to_string_lossy().to_string();
                            this.model.config.mkvpropedit_path = s.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.mkvpropedit_path.clone();
                            this.sync_input_from_config(&ent, s, window, cx);
                            cx.notify();
                        }
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.model.config.mkvpropedit_path.clear();
                        let _ = this.model.config.save();
                        let ent = this.inputs.mkvpropedit_path.clone();
                        this.sync_input_from_config(&ent, String::new(), window, cx);
                        cx.notify();
                    }),
                ))
                .child(tool_input_row(
                    "tp-mkvextract",
                    "mkvextract",
                    discovered.mkvextract.as_deref(),
                    has_mkvextract_custom,
                    &self.inputs.mkvextract_path,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            let s = p.to_string_lossy().to_string();
                            this.model.config.mkvextract_path = s.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.mkvextract_path.clone();
                            this.sync_input_from_config(&ent, s, window, cx);
                            cx.notify();
                        }
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.model.config.mkvextract_path.clear();
                        let _ = this.model.config.save();
                        let ent = this.inputs.mkvextract_path.clone();
                        this.sync_input_from_config(&ent, String::new(), window, cx);
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        );

        let folders_card = section_card(
            pal,
            scale,
            "Custom Output Folder",
            "Optional global override. Blank uses <Movie Folder>/output/.",
            dir_input_row(
                "dir-out",
                "Custom Output Folder",
                has_custom_out,
                "Use Default",
                &self.inputs.custom_out_dir,
                pal,
                scale,
                cx.listener(|this, _, window, cx| {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        let s = p.to_string_lossy().to_string();
                        this.model.config.custom_output_dir = s.clone();
                        let _ = this.model.config.save();
                        let ent = this.inputs.custom_out_dir.clone();
                        this.sync_input_from_config(&ent, s, window, cx);
                        cx.notify();
                    }
                }),
                cx.listener(|this, _, window, cx| {
                    this.model.config.custom_output_dir.clear();
                    let _ = this.model.config.save();
                    let ent = this.inputs.custom_out_dir.clone();
                    this.sync_input_from_config(&ent, String::new(), window, cx);
                    cx.notify();
                }),
            ),
        );

        div().flex().flex_col().gap(scaled_px(12.0, scale)).child(tools_card).child(folders_card)
    }

    fn render_settings_logs(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let log_pat_input = self.inputs.log_pattern.clone();
        let log_dir_input = self.inputs.log_dir.clone();
        let cur_font = self.model.config.log_font_family.clone();
        let cur_font_sz = self.model.config.log_font_size.clamp(9.0, 20.0);
        let sample_log = self.model.config.format_log_filename(
            "Example Movie (2025)",
            "Example.Movie.2025.1080p",
            2,
            "warp",
        );

        let font_presets: &[&str] = &[
            "Consolas",
            "Cascadia Mono",
            "Courier New",
            "monospace",
            "System Sans",
        ];
        let font_size_controls: Vec<AnyElement> = {
            let mut items: Vec<AnyElement> = [10.0f32, 11.5, 13.0, 14.5, 16.0]
                .into_iter()
                .enumerate()
                .map(|(i, sz)| {
                    toggle_pill(
                        ("log-fsz", i),
                        if (sz - sz.round()).abs() < 0.05 {
                            format!("{:.0}pt", sz)
                        } else {
                            format!("{:.1}pt", sz)
                        },
                        (cur_font_sz - sz).abs() < 0.35,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.config.log_font_size = sz;
                            let _ = this.model.config.save();
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect();
            items.push(stepper_group(
                "log-fsz",
                format!("{:.1}pt", cur_font_sz),
                cur_font_sz <= 9.1,
                cur_font_sz >= 19.9,
                pal,
                scale,
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.log_font_size - 0.5) * 10.0).round() / 10.0;
                    this.model.config.log_font_size = next.clamp(9.0, 20.0);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
                cx.listener(|this, _, _, cx| {
                    let next = ((this.model.config.log_font_size + 0.5) * 10.0).round() / 10.0;
                    this.model.config.log_font_size = next.clamp(9.0, 20.0);
                    let _ = this.model.config.save();
                    cx.notify();
                }),
            ));
            items
        };

        let console_card = section_card(
            pal,
            scale,
            "In-App Text Log Font & Diagnostics",
            format!(
                "Default monospace font: {} (keeps timestamps & alignment tables crisp).",
                default_log_font_family()
            ),
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(setting_pills_row(
                    "Text Log Font Family",
                    "Font used for live and saved log lines in the Studio Text Log.",
                    font_presets
                        .iter()
                        .enumerate()
                        .map(|(i, &ff)| {
                            toggle_pill(
                                ("log-ff", i),
                                ff,
                                cur_font.eq_ignore_ascii_case(ff),
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.log_font_family = ff.to_string();
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Text Log Font Size",
                    "Base point size for log lines (9pt - 20pt).",
                    font_size_controls,
                    pal,
                    scale,
                ))
                .child(switch_row(
                    "sw-debugmode",
                    "Debug Mode",
                    "Emits detailed per-anchor correlation diagnostics into logs.",
                    self.model.config.debug_mode,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.debug_mode = !this.model.config.debug_mode;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        );

        let log_presets: &[(&str, &str)] = &[
            ("Title + Date", "{title} - ADMaster Sync ({date}).log"),
            ("Timestamp + Title", "{datetime}_{title}.log"),
            ("MKV Name + Date", "{mkv} - Sync ({date}).log"),
            ("Title + Method", "{title}_{method}_{date}.log"),
        ];
        let log_tokens: &[(&str, &str)] = &[
            ("{title}", "Movie title, e.g. 'Example Movie (2025)'"),
            ("{mkv}", "Original movie filename without extension, e.g. 'Example.Movie.2025'"),
            ("{date}", "Current date: YYYY-MM-DD"),
            ("{time}", "Current time: HH-MM-SS"),
            ("{datetime}", "Date and time combined: YYYY-MM-DD_HH-MM-SS"),
            ("{tracks}", "Number of AD tracks processed, e.g. '2'"),
            ("{method}", "Primary sync method used: 'corr' or 'warp'"),
        ];
        let cur_log_pat = self.model.config.log_filename_pattern.trim().to_string();

        let has_custom_log_dir = !self.model.config.log_dir.trim().is_empty();
        let sample_log_dir = self.model.config.resolve_log_dir(
            Path::new("<MKV Folder>/Example.Movie.2025.mkv"),
            Path::new("<MKV Folder>"),
            Path::new("<MKV Folder>/output"),
            "Example Movie (2025)",
        );

        let logs_card = section_card(
            pal,
            scale,
            "Session Log Files & Naming Syntax",
            "Automatically saves each sync log without overwriting prior logs (-1, -2).",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(switch_row(
                    "sw-log-file",
                    "Save Session Log Files to Disk",
                    "Writes full sync report alongside the movie MKV unless custom folder is set.",
                    self.model.config.log_to_file,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.log_to_file = !this.model.config.log_to_file;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(dir_input_row(
                    "dir-log",
                    "Session Log Folder",
                    has_custom_log_dir,
                    "Use MKV Folder",
                    &log_dir_input,
                    pal,
                    scale,
                    cx.listener(|this, _, window, cx| {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            let s = p.to_string_lossy().to_string();
                            this.model.config.log_dir = s.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.log_dir.clone();
                            this.sync_input_from_config(&ent, s, window, cx);
                            cx.notify();
                        }
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.model.config.log_dir.clear();
                        let _ = this.model.config.save();
                        let ent = this.inputs.log_dir.clone();
                        this.sync_input_from_config(&ent, String::new(), window, cx);
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .child(div().flex_1().child(Input::new(&log_pat_input)))
                        .child(action_btn(
                            "log-pat-reset",
                            "Reset",
                            None,
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, window, cx| {
                                let def = DEFAULT_LOG_FILENAME_PATTERN.to_string();
                                this.model.config.log_filename_pattern = def.clone();
                                let _ = this.model.config.save();
                                let ent = this.inputs.log_pattern.clone();
                                this.sync_input_from_config(&ent, def, window, cx);
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(scaled_px(6.0, scale))
                        .children(log_presets.iter().enumerate().map(|(i, &(lbl, pat))| {
                            toggle_pill(
                                ("log-pre", i),
                                lbl,
                                cur_log_pat == pat,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    let p = pat.to_string();
                                    this.model.config.log_filename_pattern = p.clone();
                                    let _ = this.model.config.save();
                                    let ent = this.inputs.log_pattern.clone();
                                    this.sync_input_from_config(&ent, p, window, cx);
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(scaled_px(6.0, scale))
                        .children(log_tokens.iter().enumerate().map(|(i, &(tok, tip))| {
                            action_btn_with_tooltip(
                                ("log-tok", i),
                                tok,
                                tip,
                                None,
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    let cur = this.model.config.log_filename_pattern.trim_end();
                                    let next = if let Some(stem) = cur.strip_suffix(".log") {
                                        format!("{}_{}.log", stem, tok)
                                    } else if cur.is_empty() {
                                        format!("{}.log", tok)
                                    } else {
                                        format!("{}_{}", cur, tok)
                                    };
                                    this.model.config.log_filename_pattern = next.clone();
                                    let _ = this.model.config.save();
                                    let ent = this.inputs.log_pattern.clone();
                                    this.sync_input_from_config(&ent, next, window, cx);
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .child(
                    div()
                        .p(scaled_px(8.0, scale))
                        .rounded(px(6.0))
                        .bg(pal.well)
                        .border_1()
                        .border_color(pal.border)
                        .font_family(self.model.config.log_font_family.clone())
                        .text_size(scaled_px(11.5, scale))
                        .text_color(pal.accent)
                        .child(format!(
                            "Preview: {}{}{}",
                            sample_log_dir.display(),
                            std::path::MAIN_SEPARATOR,
                            sample_log
                        )),
                )
                .into_any_element(),
        );

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(12.0, scale))
            .child(console_card)
            .child(logs_card)
    }

    fn render_settings_appearance(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ui_mode = self.model.config.ui_mode;
        let ui_scale = self.model.config.ui_scale;
        let theme = self.model.config.theme;

        let mode_card = section_card(
            pal,
            scale,
            "Interface Mode, Theme & Readability",
            "Switch between Studio, Simple, and Blind modes or customize contrast and scaling.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(setting_pills_row(
                    "UI Mode",
                    "Global shortcut Ctrl+Alt+B toggles Blind mode from anywhere.",
                    UiMode::all()
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, m)| {
                            toggle_pill(
                                ("a-mode", i),
                                m.label(),
                                ui_mode == m,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| this.set_ui_mode(m, cx)),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Color Theme",
                    "Automatically follows OS dark/light preference unless overridden.",
                    ThemeMode::all()
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, m)| {
                            toggle_pill(
                                ("a-theme", i),
                                m.label(),
                                theme == m,
                                pal,
                                scale,
                                cx.listener(move |this, _, window, cx| {
                                    this.set_theme(m, window, cx);
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "UI Text & Control Scale",
                    "Zoom interface text and spacing up to 300% for low-vision comfort.",
                    [1.0f32, 1.25, 1.5, 2.0, 2.5, 3.0]
                        .into_iter()
                        .enumerate()
                        .map(|(i, s)| {
                            toggle_pill(
                                ("a-scale", i),
                                format!("{}%", (s * 100.0).round() as u32),
                                (ui_scale - s).abs() < 0.05,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.ui_scale = s;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(switch_row(
                    "sw-hc",
                    "High Contrast Theme (WCAG AAA 7:1)",
                    "Uses pure black surfaces, bright focus rings, and crisp white text.",
                    self.model.config.high_contrast,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.high_contrast = !this.model.config.high_contrast;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-redmot",
                    "Reduce Motion",
                    "Disables UI transitions and animated progress fills.",
                    self.model.config.reduce_motion,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.reduce_motion = !this.model.config.reduce_motion;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(setting_pills_row(
                    "Default Progress Timer",
                    "Initial readout on progress meters (click timer pill anytime to toggle).",
                    TimerDisplayMode::all()
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, tm)| {
                            toggle_pill(
                                ("a-timer", i),
                                tm.label(),
                                self.model.config.default_timer_mode == tm,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.default_timer_mode = tm;
                                    this.model.show_eta = tm == TimerDisplayMode::Eta;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(switch_row(
                    "sw-autodrop",
                    "Auto-Start Sync When Dropping a Folder",
                    "Starts processing immediately on folder drop instead of staging first.",
                    self.model.config.auto_start_on_folder_drop,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.auto_start_on_folder_drop =
                            !this.model.config.auto_start_on_folder_drop;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-overwrite",
                    "Overwrite Existing Deliverables",
                    "Re-renders outputs even if matching synced files already exist.",
                    self.model.config.overwrite,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.overwrite = !this.model.config.overwrite;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-keepscratch",
                    "Keep Temporary Scratch WAVs",
                    "Retains scratch/ files after a sync finishes (speeds up re-runs).",
                    self.model.config.keep_scratch,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.keep_scratch = !this.model.config.keep_scratch;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "sw-cleanscratch",
                    "Wipe scratch/ Before Each Run (--clean-scratch)",
                    "Deletes cached decoded WAVs before decoding fresh intermediates.",
                    self.model.config.clean_scratch,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.clean_scratch = !this.model.config.clean_scratch;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .child(action_btn(
                            "a-reset-win",
                            format!(
                                "Reset Window Size ({}x{})",
                                DEFAULT_WINDOW_WIDTH as u32, DEFAULT_WINDOW_HEIGHT as u32
                            ),
                            None,
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.config.window_x = None;
                                this.model.config.window_y = None;
                                this.model.config.window_width = DEFAULT_WINDOW_WIDTH;
                                this.model.config.window_height = DEFAULT_WINDOW_HEIGHT;
                                this.model.config.window_maximized = false;
                                this.last_saved_bounds = None;
                                let _ = this.model.config.save();
                                this.model.status_message =
                                    "Window geometry reset (takes effect on next launch).".to_string();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        );

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(12.0, scale))
            .child(mode_card)
    }

    fn render_settings_speech(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let voice_card = section_card(
            pal,
            scale,
            "Voice & Audio Cues (Blind Mode)",
            "Spoken announcements through screen reader / OS TTS plus synthesized progress chimes.",
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(switch_row(
                    "sw-speech-en",
                    "Spoken Announcements Enabled",
                    "Routes status, errors, and shortcuts to active screen reader or OS voice.",
                    self.model.config.speech_enabled,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.speech_enabled = !this.model.config.speech_enabled;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(setting_pills_row(
                    "Speech Rate",
                    "Playback speed for spoken announcements.",
                    [0.8f32, 1.0, 1.25, 1.5, 1.8]
                        .into_iter()
                        .enumerate()
                        .map(|(i, r)| {
                            toggle_pill(
                                ("v-rate", i),
                                format!("{:.2}x", r),
                                (self.model.config.speech_rate - r).abs() < 0.08,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.speech_rate = r;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Speech Verbosity",
                    "Controls how much spoken detail is read during syncing.",
                    SpeechVerbosity::all()
                        .iter()
                        .copied()
                        .enumerate()
                        .map(|(i, v)| {
                            toggle_pill(
                                ("v-verb", i),
                                v.label(),
                                self.model.config.speech_verbosity == v,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.speech_verbosity = v;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(switch_row(
                    "sw-earcons-en",
                    "Audio Progress Chimes (Earcons)",
                    "Plays rising pitch ticks, stage chords, and completion / error tones.",
                    self.model.config.earcons_enabled,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.earcons_enabled = !this.model.config.earcons_enabled;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(setting_pills_row(
                    "Earcon Volume",
                    "Volume of synthesized progress and alert chimes.",
                    [0.25f32, 0.50, 0.70, 1.0]
                        .into_iter()
                        .enumerate()
                        .map(|(i, vol)| {
                            toggle_pill(
                                ("v-vol", i),
                                format!("{}%", (vol * 100.0).round() as u32),
                                (self.model.config.earcon_volume - vol).abs() < 0.08,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.earcon_volume = vol;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(setting_pills_row(
                    "Progress Tick Interval",
                    "How often a rising tone plays while syncing.",
                    [5u32, 10, 20, 25]
                        .into_iter()
                        .enumerate()
                        .map(|(i, p)| {
                            toggle_pill(
                                ("v-tick", i),
                                format!("{}%", p),
                                self.model.config.progress_tick_percent == p,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.model.config.progress_tick_percent = p;
                                    let _ = this.model.config.save();
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                        })
                        .collect(),
                    pal,
                    scale,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(scaled_px(8.0, scale))
                        .child(action_btn(
                            "test-voice-btn",
                            "Test Voice",
                            Some(IconName::Volume2),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, _| {
                                this.speech.speak_forced(
                                    this.model.config.speech_rate,
                                    "ADMaster voice test. Step 2 of 4, matching audio description.",
                                    SpeechPriority::Interrupt,
                                );
                            }),
                        ))
                        .child(action_btn(
                            "test-chime-btn",
                            "Test Chime",
                            Some(IconName::Sparkles),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, _| {
                                this.speech
                                    .earcon_forced(this.model.config.earcon_volume, EarconKind::Success);
                            }),
                        )),
                )
                .into_any_element(),
        );
        voice_card
    }

    pub fn render_about_view(
        &mut self,
        pal: &AdPalette,
        win_h: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tab = self.model.about_tab;
        let repo_url = env!("CARGO_PKG_REPOSITORY");
        let version = env!("CARGO_PKG_VERSION");
        let license = env!("CARGO_PKG_LICENSE");
        let cfg_path = AppConfig::config_file_path();
        let url_copied = self.is_copied("about-repo-url");

        let brand_primary: Hsla = if pal.dark {
            rgb(0x00E5FF).into()
        } else {
            rgb(0x0369A1).into()
        };
        let brand_border: Hsla = if pal.dark {
            rgb(0x38BDF8).into()
        } else {
            rgb(0x0284C7).into()
        };
        let link_color = if pal.dark {
            pal.accent_hover
        } else {
            pal.accent
        };

        let max_card_w = match tab {
            AboutTab::Overview => scaled_px(660.0, scale),
            AboutTab::Credits => scaled_px(760.0, scale),
        };

        let body: AnyElement = if tab == AboutTab::Overview {
            let platform = format!(
                "v{}  --  {} ({})",
                version,
                std::env::consts::OS,
                std::env::consts::ARCH
            );

            let powered_links: &[(&str, &str)] = &[
                ("ADSync (Anilo)", "https://github.com/JohnnyTheCoder1/ADSync"),
                ("FFmpeg", "https://github.com/FFmpeg/FFmpeg"),
                ("MKVToolNix", "https://github.com/mbunkus/mkvtoolnix"),
                ("GPUI Fast", "https://github.com/longbridge/gpui-fast"),
                ("GPUI Kit", "https://github.com/longbridge/gpui-kit"),
                ("Lucide", "https://github.com/lucide-icons/lucide"),
                ("RustFFT", "https://github.com/ejmahler/RustFFT"),
                ("Rayon", "https://github.com/rayon-rs/rayon"),
                ("AccessKit", "https://github.com/AccessKit/accesskit"),
                ("Rodio", "https://github.com/RustAudio/rodio"),
            ];
            let mut powered_row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(scaled_px(6.0, scale))
                .gap_y(scaled_px(3.0, scale));
            for (idx, &(lbl, url)) in powered_links.iter().enumerate() {
                if idx > 0 {
                    powered_row = powered_row.child(
                        div()
                            .text_size(scaled_px(11.0, scale))
                            .text_color(pal.text_muted)
                            .child("*"),
                    );
                }
                powered_row = powered_row.child(about_link(
                    ("about-pw", idx),
                    lbl,
                    url,
                    link_color,
                    12.5,
                    false,
                    false,
                    scale,
                ));
            }

            let mut spec_well = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .p(scaled_px(14.0, scale))
                .rounded(px(8.0))
                .bg(pal.surface_alt)
                .border_1()
                .border_color(pal.border)
                .child(about_kv_row(
                    "GitHub",
                    pal,
                    scale,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .child(about_link(
                            "about-repo-link",
                            repo_url,
                            repo_url,
                            link_color,
                            12.5,
                            false,
                            true,
                            scale,
                        ))
                        .child(action_btn(
                            "about-copy-url",
                            if url_copied { "Copied" } else { "Copy" },
                            Some(if url_copied {
                                IconName::Check
                            } else {
                                IconName::Copy
                            }),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(move |this, _, _, cx| {
                                this.copy_to_clipboard(
                                    "about-repo-url",
                                    repo_url.to_string(),
                                    cx,
                                );
                            }),
                        ))
                        .into_any_element(),
                ))
                .child(about_kv_row(
                    "Version",
                    pal,
                    scale,
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .text_color(pal.text_primary)
                        .child(platform)
                        .into_any_element(),
                ))
                .child(about_kv_row(
                    "License",
                    pal,
                    scale,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .child(
                            div()
                                .text_size(scaled_px(12.5, scale))
                                .text_color(pal.text_primary)
                                .child(format!("{} License (Copyright (c) 2026 torrq)", license)),
                        )
                        .child(action_btn(
                            "about-view-notices",
                            "View Notices",
                            None,
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.about_tab = AboutTab::Credits;
                                cx.notify();
                            }),
                        ))
                        .into_any_element(),
                ))
                .child(about_kv_row(
                    "Alignment",
                    pal,
                    scale,
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .text_color(pal.text_primary)
                        .child("100-anchor FFT correlation + Viterbi & PCHIP spline warp")
                        .into_any_element(),
                ))
                .child(about_kv_row(
                    "Mastering",
                    pal,
                    scale,
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .text_color(pal.text_primary)
                        .child("ITU-R BS.775 True 2.0 Stereo & EBU R128 Night Mode (-16 LUFS)")
                        .into_any_element(),
                ))
                .child(about_kv_row(
                    "Accessibility",
                    pal,
                    scale,
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .text_color(pal.text_primary)
                        .child("Studio, Simple & Blind modes (AccessKit, TTS & audio chimes)")
                        .into_any_element(),
                ))
                .child(about_kv_row(
                    "Powered By",
                    pal,
                    scale,
                    powered_row.into_any_element(),
                ));

            if let Some(cp) = cfg_path {
                let cp_str = cp.display().to_string();
                spec_well = spec_well.child(about_kv_row(
                    "Config File",
                    pal,
                    scale,
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(8.0, scale))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(scaled_px(12.0, scale))
                                .text_color(pal.text_muted)
                                .child(cp_str),
                        )
                        .child(action_btn(
                            "about-reveal-cfg",
                            "Reveal",
                            Some(IconName::FolderSearch),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(move |this, _, _, _| {
                                if !cp.exists() {
                                    let _ = this.model.config.save();
                                }
                                reveal_in_file_manager(&cp);
                            }),
                        ))
                        .into_any_element(),
                ));
            }

            div()
                .flex()
                .flex_col()
                .gap(scaled_px(12.0, scale))
                .child(
                    div()
                        .text_size(scaled_px(13.0, scale))
                        .text_color(pal.text_primary)
                        .child("Automatically aligns Audio Description tracks to reference video masters, correcting 25fps PAL speedups, alternate theatrical/extended cuts, and missing scenes before rendering broadcast-ready stereo deliverables."),
                )
                .child(spec_well)
                .into_any_element()
        } else {
            struct CreditItem {
                name: &'static str,
                author_lic: &'static str,
                desc: &'static str,
                links: &'static [(&'static str, &'static str)],
            }
            let credits: &[CreditItem] = &[
                CreditItem {
                    name: "ADSync",
                    author_lic: "Anilo (JohnnyTheCoder1) -- MIT License (Copyright (c) 2026 Anilo)",
                    desc: "Non-linear Audio Description alignment architecture (3-band speech suppression, STFT landmark constellation PAL prober, second-order Viterbi candidate lattice DP, monotone Fritsch-Carlson PCHIP spline fitting, and silence-nudged cut refinement).",
                    links: &[("github.com/JohnnyTheCoder1/ADSync", "https://github.com/JohnnyTheCoder1/ADSync")],
                },
                CreditItem {
                    name: "FFmpeg & FFprobe",
                    author_lic: "The FFmpeg Developers -- LGPLv2.1+ / GPLv2+",
                    desc: "External media engine used for stream probing, audio decoding, dynamic asetrate PAL clock slowdown, ITU-R BS.775 stereo downmixing, EBU R128 loudnorm normalization, and AAC/AC3/FLAC/Opus/MP3 encoding.",
                    links: &[
                        ("ffmpeg.org", "https://ffmpeg.org"),
                        ("github.com/FFmpeg/FFmpeg", "https://github.com/FFmpeg/FFmpeg"),
                    ],
                },
                CreditItem {
                    name: "MKVToolNix",
                    author_lic: "Moritz Bunkus -- GPLv2",
                    desc: "External Matroska toolkit (mkvmerge, mkvpropedit, mkvextract) used for container multiplexing, visual-impaired & commentary track flagging, and chapter management.",
                    links: &[
                        ("mkvtoolnix.download", "https://mkvtoolnix.download"),
                        ("github.com/mbunkus/mkvtoolnix", "https://github.com/mbunkus/mkvtoolnix"),
                    ],
                },
                CreditItem {
                    name: "GPUI Fast & GPUI Kit",
                    author_lic: "Longbridge & Zed Industries -- Apache-2.0",
                    desc: "GPU-accelerated pure-Rust desktop UI framework and component suite powering Studio, Simple, and Blind modes.",
                    links: &[
                        ("github.com/longbridge/gpui-kit", "https://github.com/longbridge/gpui-kit"),
                        ("github.com/longbridge/gpui-fast", "https://github.com/longbridge/gpui-fast"),
                        ("gpui-kit.com", "https://gpui-kit.com"),
                    ],
                },
                CreditItem {
                    name: "Lucide Icons",
                    author_lic: "Lucide Contributors -- ISC License",
                    desc: "Clean open-source vector icon library embedded for crisp UI controls across all breakpoints.",
                    links: &[
                        ("lucide.dev", "https://lucide.dev"),
                        ("github.com/lucide-icons/lucide", "https://github.com/lucide-icons/lucide"),
                    ],
                },
                CreditItem {
                    name: "RustFFT",
                    author_lic: "Elliott Mahler (ejmahler) -- MIT / Apache-2.0",
                    desc: "SIMD-accelerated pure-Rust Fast Fourier Transform library for 100-anchor cross-correlation and STFT spectral analysis.",
                    links: &[("github.com/ejmahler/RustFFT", "https://github.com/ejmahler/RustFFT")],
                },
                CreditItem {
                    name: "Rayon",
                    author_lic: "Niko Matsakis & Josh Stone -- MIT / Apache-2.0",
                    desc: "Data-parallel work-stealing thread pool accelerating multi-core anchor and lattice scoring.",
                    links: &[("github.com/rayon-rs/rayon", "https://github.com/rayon-rs/rayon")],
                },
                CreditItem {
                    name: "AccessKit, tts-rs & Rodio",
                    author_lic: "Open-Source Accessibility & Audio Contributors -- MIT / Apache-2.0",
                    desc: "Native screen-reader accessibility metadata (NVDA, JAWS, Narrator, VoiceOver, Orca), cross-platform speech synthesis, and low-latency audio playback for Blind mode chimes and Spot-Check previews.",
                    links: &[
                        ("AccessKit", "https://github.com/AccessKit/accesskit"),
                        ("tts-rs", "https://github.com/ndarilek/tts-rs"),
                        ("Rodio", "https://github.com/RustAudio/rodio"),
                    ],
                },
                CreditItem {
                    name: "rfd, Crossbeam, Serde, toml-rs, Chrono & directories-rs",
                    author_lic: "Rust Open-Source Contributors -- MIT / Apache-2.0",
                    desc: "Native OS file dialogs, lock-free worker channels, TOML/JSON serialization, timestamp formatting, and cross-platform config paths.",
                    links: &[
                        ("rfd", "https://github.com/PolyMeilex/rfd"),
                        ("crossbeam", "https://github.com/crossbeam-rs/crossbeam"),
                        ("serde", "https://github.com/serde-rs/serde"),
                        ("toml-rs", "https://github.com/toml-rs/toml"),
                        ("chrono", "https://github.com/chronotope/chrono"),
                        ("directories-rs", "https://github.com/dirs-dev/directories-rs"),
                    ],
                },
            ];

            let mut cards = div()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale));
            for (ci, item) in credits.iter().enumerate() {
                let primary_url = item.links[0].1;
                let mut links_row = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(scaled_px(8.0, scale))
                    .gap_y(scaled_px(3.0, scale))
                    .pt(scaled_px(2.0, scale));
                for (li, &(lbl, url)) in item.links.iter().enumerate() {
                    if li > 0 {
                        links_row = links_row.child(
                            div()
                                .text_size(scaled_px(10.5, scale))
                                .text_color(pal.text_muted)
                                .child("*"),
                        );
                    }
                    links_row = links_row.child(about_link(
                        ("about-cr-sub", ci * 16 + li),
                        lbl,
                        url,
                        link_color,
                        11.5,
                        false,
                        true,
                        scale,
                    ));
                }

                cards = cards.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(scaled_px(3.0, scale))
                        .p(scaled_px(11.0, scale))
                        .rounded(px(8.0))
                        .bg(pal.surface_alt)
                        .border_1()
                        .border_color(pal.border)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_x(scaled_px(8.0, scale))
                                .gap_y(scaled_px(2.0, scale))
                                .child(about_link(
                                    ("about-cr-title", ci),
                                    item.name,
                                    primary_url,
                                    link_color,
                                    13.0,
                                    true,
                                    false,
                                    scale,
                                ))
                                .child(
                                    div()
                                        .text_size(scaled_px(11.5, scale))
                                        .text_color(pal.text_muted)
                                        .child(format!("-- {}", item.author_lic)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(scaled_px(12.0, scale))
                                .text_color(pal.text_primary)
                                .child(item.desc),
                        )
                        .child(links_row),
                );
            }

            let show_lic = self.about_show_license;
            let license_box = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .child(
                    div()
                        .id("about-toggle-license")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(scaled_px(6.0, scale))
                        .px(scaled_px(10.0, scale))
                        .py(scaled_px(7.0, scale))
                        .rounded(px(8.0))
                        .bg(pal.surface_alt)
                        .border_1()
                        .border_color(pal.border)
                        .hover(|s| s.border_color(pal.accent))
                        .child(lucide_icon(
                            if show_lic {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            },
                            14.0 * scale,
                            pal.text_secondary,
                        ))
                        .child(
                            div()
                                .text_size(scaled_px(12.5, scale))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.text_primary)
                                .child("Full MIT License & Third-Party Copyright Notices"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.about_show_license = !this.about_show_license;
                            cx.notify();
                        })),
                )
                .when(show_lic, |d| {
                    d.child(
                        div()
                            .w_full()
                            .p(scaled_px(12.0, scale))
                            .rounded(px(8.0))
                            .bg(pal.well)
                            .border_1()
                            .border_color(pal.border)
                            .font_family(self.model.config.log_font_family.clone())
                            .text_size(scaled_px(11.0, scale))
                            .text_color(pal.text_primary)
                            .child(include_str!("../../LICENSE")),
                    )
                });

            div()
                .flex()
                .flex_col()
                .gap(scaled_px(10.0, scale))
                .child(
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .text_color(pal.text_muted)
                        .child("ADMaster is built on open-source audio, video, and Rust projects. Click any project link below to visit its project page:"),
                )
                .child(cards)
                .child(license_box)
                .into_any_element()
        };

        let card = div()
            .w_full()
            .max_w(max_card_w)
            .flex()
            .flex_col()
            .gap(scaled_px(14.0, scale))
            .p(scaled_px(24.0, scale))
            .rounded(px(12.0))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            // Hero Header: Crisp Lanczos App Icon + Title + Version Pill + Subtitle
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(14.0, scale))
                    .child(app_logo_svg(52.0 * scale))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(scaled_px(3.0, scale))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(scaled_px(10.0, scale))
                                    .child(
                                        div()
                                            .text_size(scaled_px(24.0, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child("ADMaster"),
                                    )
                                    .child(
                                        div()
                                            .px(scaled_px(9.0, scale))
                                            .py(scaled_px(2.0, scale))
                                            .rounded(px(10.0))
                                            .bg(brand_primary.opacity(if pal.dark {
                                                0.16
                                            } else {
                                                0.10
                                            }))
                                            .border_1()
                                            .border_color(brand_border)
                                            .text_size(scaled_px(12.0, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(brand_primary)
                                            .child(format!("v{}", version)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(scaled_px(13.0, scale))
                                    .text_color(pal.text_muted)
                                    .child("Audio Description Synchronization & Mastering Studio"),
                            ),
                    ),
            )
            // Tab Switcher
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(scaled_px(8.0, scale))
                    .child(toggle_pill(
                        "ab-ov",
                        "Overview",
                        tab == AboutTab::Overview,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.about_tab = AboutTab::Overview;
                            cx.notify();
                        }),
                    ))
                    .child(toggle_pill(
                        "ab-cr",
                        "Credits & MIT Licenses",
                        tab == AboutTab::Credits,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.about_tab = AboutTab::Credits;
                            cx.notify();
                        }),
                    )),
            )
            // Divider
            .child(div().w_full().h(px(1.0)).bg(pal.border))
            // Active Tab Body
            .child(body)
            // Footer Action Row (matching v2.0.4: Open GitHub + Settings... | Back to Workspace)
            .child(
                div()
                    .pt(scaled_px(4.0, scale))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(scaled_px(8.0, scale))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(scaled_px(8.0, scale))
                            .child(action_btn(
                                "about-open-gh",
                                "Open GitHub",
                                Some(IconName::ExternalLink),
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                move |_, _, app| {
                                    app.open_url(repo_url);
                                },
                            ))
                            .child(action_btn(
                                "about-open-settings",
                                "Settings...",
                                Some(IconName::Settings),
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                cx.listener(|this, _, _, cx| {
                                    this.model.active_view = ActiveView::Settings;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(action_btn(
                        "about-back",
                        "Back to Workspace",
                        Some(IconName::ArrowLeft),
                        BtnKind::Primary,
                        false,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.active_view = ActiveView::Workspace;
                            cx.notify();
                        }),
                    )),
            );

        // Estimate available viewport height between top bar and bottom status bar so
        // Overview centers vertically inside the scroll view while still scrolling cleanly
        // when the window is smaller than the card.
        let avail_h = (win_h - 92.0 * scale).max(0.0);

        div()
            .id("about-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .min_h(px(avail_h))
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(tab == AboutTab::Overview, |d| d.justify_center())
                    .px(scaled_px(24.0, scale))
                    .py(scaled_px(24.0, scale))
                    .child(card),
            )
    }
}

fn about_kv_row(
    key: &'static str,
    pal: &AdPalette,
    scale: f32,
    value: AnyElement,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(scaled_px(12.0, scale))
        .child(
            div()
                .w(scaled_px(108.0, scale))
                .flex_shrink_0()
                .text_size(scaled_px(12.5, scale))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(pal.text_muted)
                .child(key),
        )
        .child(div().flex_1().min_w_0().child(value))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn about_link(
    id: impl Into<ElementId>,
    label: &'static str,
    url: &'static str,
    color: Hsla,
    font_size: f32,
    bold: bool,
    show_icon: bool,
    scale: f32,
) -> AnyElement {
    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(scaled_px(4.0, scale))
        .text_size(scaled_px(font_size, scale))
        .when(bold, |d| d.font_weight(gpui_kit::FontWeight::SEMIBOLD))
        .text_color(color)
        .hover(|s| s.underline())
        .child(label)
        .when(show_icon, |d| {
            d.child(lucide_icon(IconName::ExternalLink, (font_size - 1.5).max(10.0) * scale, color))
        })
        .on_click(move |_, _, app| {
            app.open_url(url);
        })
        .into_any_element()
}

fn setting_pills_row(
    title: &str,
    desc: &str,
    pills: Vec<AnyElement>,
    pal: &AdPalette,
    scale: f32,
) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(scaled_px(10.0, scale))
        .p(scaled_px(10.0, scale))
        .rounded(px(8.0))
        .bg(pal.surface_alt)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(2.0, scale))
                .min_w(scaled_px(200.0, scale))
                .flex_1()
                .child(
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(scaled_px(11.0, scale))
                        .text_color(pal.text_muted)
                        .child(desc.to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(scaled_px(5.0, scale))
                .children(pills),
        )
        .into_any_element()
}

fn switch_row(
    id: &'static str,
    title: &str,
    desc: &str,
    checked: bool,
    pal: &AdPalette,
    scale: f32,
    on_toggle: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(scaled_px(12.0, scale))
        .p(scaled_px(10.0, scale))
        .rounded(px(8.0))
        .bg(pal.surface_alt)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(2.0, scale))
                .flex_1()
                .child(
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(scaled_px(11.0, scale))
                        .text_color(pal.text_muted)
                        .child(desc.to_string()),
                ),
        )
        .child(
            Switch::new(id)
                .checked(checked)
                .on_click(move |_, w, app| on_toggle(&gpui_kit::ClickEvent::default(), w, app)),
        )
        .into_any_element()
}

fn stepper_group(
    id_prefix: &'static str,
    value_label: String,
    at_min: bool,
    at_max: bool,
    pal: &AdPalette,
    scale: f32,
    on_dec: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    on_inc: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(scaled_px(4.0, scale))
        .pl(scaled_px(4.0, scale))
        .child(action_btn(
            (id_prefix, 900usize),
            "-",
            None,
            BtnKind::Secondary,
            at_min,
            pal,
            scale,
            on_dec,
        ))
        .child(badge_pill(value_label, pal.well, pal.text_primary, scale))
        .child(action_btn(
            (id_prefix, 901usize),
            "+",
            None,
            BtnKind::Secondary,
            at_max,
            pal,
            scale,
            on_inc,
        ))
        .into_any_element()
}

fn tool_input_row(
    id: &'static str,
    label: &str,
    resolved: Option<&Path>,
    has_custom: bool,
    input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pal: &AdPalette,
    scale: f32,
    on_browse: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    on_clear: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let found = resolved.map(|p| p.exists()).unwrap_or(false);
    let resolved_text = resolved
        .filter(|p| p.exists())
        .map(|p| format!("Found: {}", p.display()))
        .unwrap_or_else(|| "Not located automatically on PATH or ./bin/".to_string());
    div()
        .flex()
        .flex_col()
        .gap(scaled_px(4.0, scale))
        .p(scaled_px(10.0, scale))
        .rounded(px(8.0))
        .bg(pal.surface_alt)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(scaled_px(12.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.text_primary)
                        .child(label.to_string()),
                )
                .child(badge_pill(
                    if found { "Found" } else { "Not found" },
                    if found {
                        pal.success.opacity(0.18)
                    } else {
                        pal.error.opacity(0.18)
                    },
                    if found { pal.success } else { pal.error },
                    scale,
                )),
        )
        .child(
            div()
                .text_size(scaled_px(10.5, scale))
                .text_color(pal.text_muted)
                .child(resolved_text),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(scaled_px(8.0, scale))
                .child(div().flex_1().child(Input::new(input)))
                .when(has_custom, |d| {
                    d.child(action_btn(
                        (id, 1usize),
                        "Auto",
                        None,
                        BtnKind::Secondary,
                        false,
                        pal,
                        scale,
                        on_clear,
                    ))
                })
                .child(action_btn(
                    (id, 0usize),
                    "Browse",
                    Some(IconName::FolderOpen),
                    BtnKind::Secondary,
                    false,
                    pal,
                    scale,
                    on_browse,
                )),
        )
        .into_any_element()
}

fn dir_input_row(
    id: &'static str,
    label: &str,
    has_custom: bool,
    clear_label: &'static str,
    input: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pal: &AdPalette,
    scale: f32,
    on_browse: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    on_clear: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(scaled_px(4.0, scale))
        .p(scaled_px(10.0, scale))
        .rounded(px(8.0))
        .bg(pal.surface_alt)
        .child(
            div()
                .text_size(scaled_px(12.5, scale))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(pal.text_primary)
                .child(label.to_string()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(scaled_px(8.0, scale))
                .child(div().flex_1().child(Input::new(input)))
                .when(has_custom, |d| {
                    d.child(action_btn(
                        (id, 1usize),
                        clear_label,
                        None,
                        BtnKind::Secondary,
                        false,
                        pal,
                        scale,
                        on_clear,
                    ))
                })
                .child(action_btn(
                    (id, 0usize),
                    "Choose Folder",
                    Some(IconName::FolderOpen),
                    BtnKind::Secondary,
                    false,
                    pal,
                    scale,
                    on_browse,
                )),
        )
        .into_any_element()
}
