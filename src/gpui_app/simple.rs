use super::assets::lucide_icon;
use super::theme::{scaled_px, AdPalette};
use super::ui_widgets::{action_btn, badge_pill, BtnKind};
use super::AdmasterRoot;
use admaster::ui_model::{
    build_spot_check_items, format_eta_spoken, friendly_error_hint, open_file_in_default_player,
    open_folder_in_file_manager, stage_plain_label,
};
use gpui_kit::accesskit;
use gpui_kit::assets::IconName;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, rgb, Context, CursorStyle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SimpleIconTone {
    Movie,
    Audio,
    Ready,
    NightMode,
    MkvMerge,
    SpotCheck,
    Folder,
    PlayResult,
    Reset,
}

impl SimpleIconTone {
    /// Returns (icon_fg, badge_bg, badge_border) tuned cleanly for both Dark and Light themes.
    fn colors(self, dark: bool) -> (Hsla, Hsla, Hsla) {
        if dark {
            match self {
                SimpleIconTone::Movie => (rgb(0x7DD3FC).into(), rgb(0x0C2D48).into(), rgb(0x38BDF8).into()),
                SimpleIconTone::Audio => (rgb(0xF9A8D4).into(), rgb(0x4A1230).into(), rgb(0xF472B6).into()),
                SimpleIconTone::Ready => (rgb(0x86EFAC).into(), rgb(0x0B321E).into(), rgb(0x22C55E).into()),
                SimpleIconTone::NightMode => (rgb(0xC4B5FD).into(), rgb(0x27174F).into(), rgb(0xA78BFA).into()),
                SimpleIconTone::MkvMerge => (rgb(0xFDBA74).into(), rgb(0x431E09).into(), rgb(0xFB923C).into()),
                SimpleIconTone::SpotCheck => (rgb(0x5EEAD4).into(), rgb(0x0B3332).into(), rgb(0x2DD4BF).into()),
                SimpleIconTone::Folder => (rgb(0xFDBA74).into(), rgb(0x431E09).into(), rgb(0xFB923C).into()),
                SimpleIconTone::PlayResult => (rgb(0x7DD3FC).into(), rgb(0x0C2D48).into(), rgb(0x38BDF8).into()),
                SimpleIconTone::Reset => (rgb(0xD8B4FE).into(), rgb(0x33144D).into(), rgb(0xC084FC).into()),
            }
        } else {
            match self {
                SimpleIconTone::Movie => (rgb(0x0369A1).into(), rgb(0xE0F2FE).into(), rgb(0x38BDF8).into()),
                SimpleIconTone::Audio => (rgb(0xBE185D).into(), rgb(0xFCE7F3).into(), rgb(0xF472B6).into()),
                SimpleIconTone::Ready => (rgb(0x15803D).into(), rgb(0xDCFCE7).into(), rgb(0x4ADE80).into()),
                SimpleIconTone::NightMode => (rgb(0x5B21B6).into(), rgb(0xEDE9FE).into(), rgb(0xA78BFA).into()),
                SimpleIconTone::MkvMerge => (rgb(0xC2410C).into(), rgb(0xFFEDD5).into(), rgb(0xFB923C).into()),
                SimpleIconTone::SpotCheck => (rgb(0x0F766E).into(), rgb(0xCCFBF1).into(), rgb(0x2DD4BF).into()),
                SimpleIconTone::Folder => (rgb(0xC2410C).into(), rgb(0xFFEDD5).into(), rgb(0xFB923C).into()),
                SimpleIconTone::PlayResult => (rgb(0x0369A1).into(), rgb(0xE0F2FE).into(), rgb(0x38BDF8).into()),
                SimpleIconTone::Reset => (rgb(0x7E22CE).into(), rgb(0xF3E8FF).into(), rgb(0xC084FC).into()),
            }
        }
    }
}

fn simple_icon_badge(
    icon: IconName,
    tone: SimpleIconTone,
    box_px: f32,
    icon_px: f32,
    pal: &AdPalette,
    scale: f32,
) -> impl IntoElement {
    let (fg, bg, border) = tone.colors(pal.dark);
    div()
        .w(scaled_px(box_px, scale))
        .h(scaled_px(box_px, scale))
        .flex_shrink_0()
        .rounded(px((box_px * 0.24).clamp(8.0, 14.0)))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .child(lucide_icon(icon, icon_px * scale, fg))
}

impl AdmasterRoot {
    pub fn render_simple_view(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content = if self.model.is_running {
            self.render_simple_working(pal, scale, cx).into_any_element()
        } else if !self.model.reports.is_empty() {
            self.render_simple_done(pal, scale, cx).into_any_element()
        } else {
            self.render_simple_choose(pal, scale, cx).into_any_element()
        };

        div()
            .id("simple-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(scaled_px(24.0, scale))
            .child(
                div()
                    .mx_auto()
                    .w_full()
                    .max_w(scaled_px(760.0, scale))
                    .flex()
                    .flex_col()
                    .gap(scaled_px(18.0, scale))
                    .child(content),
            )
    }

    fn render_simple_choose(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let movie_chosen = self
            .model
            .explicit_ref
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());
        let ad_chosen = if self.model.explicit_ads.is_empty() {
            None
        } else if self.model.explicit_ads.len() == 1 {
            Some(self.model.explicit_ads[0].0.clone())
        } else {
            Some(format!("{} AD tracks selected", self.model.explicit_ads.len()))
        };
        let can_start = self.model.can_start();
        let night = self.model.config.generate_night_mode;
        let mux_mkv = self.model.config.mux_final_mkv;

        let err_banner = if self.model.last_was_error {
            let err = self.model.status_message.clone();
            let hint = friendly_error_hint(&err);
            Some(
                div()
                    .p(scaled_px(16.0, scale))
                    .rounded(px(12.0))
                    .border_2()
                    .border_color(pal.error)
                    .bg(pal.error.opacity(0.12))
                    .flex()
                    .flex_col()
                    .gap(scaled_px(6.0, scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(8.0, scale))
                            .child(lucide_icon(IconName::CircleX, 24.0 * scale, pal.error))
                            .child(
                                div()
                                    .text_size(scaled_px(16.0, scale))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(pal.error)
                                    .child(err),
                            ),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(14.0, scale))
                            .text_color(pal.text_primary)
                            .child(hint),
                    ),
            )
        } else {
            None
        };

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(16.0, scale))
            .when_some(err_banner, |d, eb| d.child(eb))
            .child(simple_big_tile(
                "simple-pick-movie",
                "1. Choose Movie",
                movie_chosen
                    .clone()
                    .unwrap_or_else(|| "Tap here or drop your movie file (.mkv, .mp4)".to_string()),
                movie_chosen.is_some(),
                IconName::Film,
                SimpleIconTone::Movie,
                pal,
                scale,
                cx.listener(|this, _, _, cx| this.pick_reference_file(true, cx)),
            ))
            .child(simple_big_tile(
                "simple-pick-ad",
                "2. Choose Audio Description",
                ad_chosen
                    .clone()
                    .map(|s| format!("Found: {} (click to change)", s))
                    .unwrap_or_else(|| "Tap here or drop the AD audio track (.mp3, .m4a, .flac)".to_string()),
                ad_chosen.is_some(),
                IconName::AudioLines,
                SimpleIconTone::Audio,
                pal,
                scale,
                cx.listener(|this, _, _, cx| this.pick_ad_files(cx)),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(scaled_px(12.0, scale))
                    .p(scaled_px(16.0, scale))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.surface)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(12.0, scale))
                            .child(simple_icon_badge(
                                IconName::Moon,
                                SimpleIconTone::NightMode,
                                44.0,
                                24.0,
                                pal,
                                scale,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(scaled_px(16.0, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child("Make a quieter-at-night version"),
                                    )
                                    .child(
                                        div()
                                            .text_size(scaled_px(13.0, scale))
                                            .text_color(pal.text_muted)
                                            .child("Balances loud explosions and quiet dialogue alongside the standard track."),
                                    ),
                            ),
                    )
                    .child(
                        Switch::new("simple-night-toggle")
                            .checked(night)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.config.generate_night_mode =
                                    !this.model.config.generate_night_mode;
                                let _ = this.model.config.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(scaled_px(12.0, scale))
                    .p(scaled_px(16.0, scale))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.surface)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(12.0, scale))
                            .child(simple_icon_badge(
                                IconName::FilePlay,
                                SimpleIconTone::MkvMerge,
                                44.0,
                                24.0,
                                pal,
                                scale,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(scaled_px(16.0, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child("Save inside a ready-to-play MKV movie"),
                                    )
                                    .child(
                                        div()
                                            .text_size(scaled_px(13.0, scale))
                                            .text_color(pal.text_muted)
                                            .child("Adds the synced Audio Description directly into an MKV file (keeps original audio & commentary)."),
                                    ),
                            ),
                    )
                    .child(
                        Switch::new("simple-mux-toggle")
                            .checked(mux_mkv)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.config.mux_final_mkv =
                                    !this.model.config.mux_final_mkv;
                                let _ = this.model.config.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("simple-start-btn")
                    .role(accesskit::Role::Button)
                    .aria_label("Start Sync")
                    .when(can_start, |d| d.focusable())
                    .min_h(scaled_px(96.0, scale))
                    .w_full()
                    .rounded(px(14.0))
                    .border_2()
                    .border_color(if can_start { pal.success } else { pal.border })
                    .bg(if can_start {
                        if pal.dark {
                            rgb(0x16A34A).into()
                        } else {
                            rgb(0x15803D).into()
                        }
                    } else {
                        pal.surface_alt
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(scaled_px(14.0, scale))
                    .when(can_start, |d| {
                        let hov: Hsla = if pal.dark {
                            rgb(0x22C55E).into()
                        } else {
                            rgb(0x16A34A).into()
                        };
                        let foc = pal.focus_ring;
                        d.cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(hov))
                            .focus_visible(move |s| s.border_3().border_color(foc))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.start_sync_with_announce(cx);
                            }))
                    })
                    .child(lucide_icon(
                        IconName::Play,
                        36.0 * scale,
                        if can_start {
                            gpui_kit::white()
                        } else {
                            pal.text_muted
                        },
                    ))
                    .child(
                        div()
                            .text_size(scaled_px(24.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(if can_start {
                                gpui_kit::white()
                            } else {
                                pal.text_muted
                            })
                            .child(if can_start {
                                "START SYNC"
                            } else {
                                "Choose Movie & Audio Description Above"
                            }),
                    ),
            )
    }

    fn render_simple_working(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = self.model.progress_snapshot();
        let stage_idx = self.model.active_stage_index;
        let plain = stage_plain_label(stage_idx);
        let eta_txt = snap
            .overall_eta
            .map(format_eta_spoken)
            .unwrap_or_else(|| "Calculating time remaining...".to_string());
        let details = self.simple_show_details;

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(scaled_px(20.0, scale))
            .p(scaled_px(28.0, scale))
            .rounded(px(14.0))
            .border_1()
            .border_color(pal.border)
            .bg(pal.surface)
            .child(
                div()
                    .text_size(scaled_px(16.0, scale))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.text_muted)
                    .child(self.model.live_movie_title.clone()),
            )
            .child(
                ProgressCircle::new("simple-progress-ring")
                    .value(snap.overall_pct as f32)
                    .color(pal.accent)
                    .accessibility_label(format!(
                        "Sync progress {} percent, Step {} of 4",
                        snap.overall_pct,
                        stage_idx + 1
                    ))
                    .size(scaled_px(160.0, scale))
                    .child(
                        div()
                            .text_size(scaled_px(32.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.text_primary)
                            .child(format!("{}%", snap.overall_pct)),
                    ),
            )
            .child(
                div()
                    .text_size(scaled_px(21.0, scale))
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(pal.text_primary)
                    .child(format!("Step {} of 4 -- {}", stage_idx + 1, plain)),
            )
            .child(
                div()
                    .text_size(scaled_px(16.0, scale))
                    .text_color(pal.text_secondary)
                    .child(eta_txt),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(scaled_px(12.0, scale))
                    .child(action_btn(
                        "simple-cancel",
                        "Cancel Sync",
                        Some(IconName::Square),
                        BtnKind::Danger,
                        false,
                        pal,
                        scale * 1.2,
                        cx.listener(|this, _, _, cx| this.cancel_with_blind_confirm(cx)),
                    ))
                    .child(action_btn(
                        "simple-toggle-details",
                        if details { "Hide Details" } else { "Show Details" },
                        Some(IconName::FileText),
                        BtnKind::Secondary,
                        false,
                        pal,
                        scale * 1.1,
                        cx.listener(|this, _, _, cx| {
                            this.simple_show_details = !this.simple_show_details;
                            cx.notify();
                        }),
                    )),
            )
            .when(details, |d| {
                d.child(
                    div()
                        .w_full()
                        .h(scaled_px(240.0, scale))
                        .child(self.render_log_card(pal, scale, cx)),
                )
            })
    }

    fn render_simple_done(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rep = match self.model.current_report() {
            Some(r) => r.clone(),
            None => return div().into_any_element(),
        };
        let spots = rep
            .ad_results
            .first()
            .map(|ad| build_spot_check_items(ad, rep.target_duration))
            .unwrap_or_default();
        let needs_check = !spots.is_empty()
            || rep
                .ad_results
                .first()
                .map(|ad| ad.confidence < 0.35)
                .unwrap_or(false);
        let banner_col = if needs_check { pal.warning } else { pal.success };
        let banner_txt = if spots.is_empty() && !needs_check {
            "Ready!".to_string()
        } else if spots.is_empty() {
            "Ready -- quick listen check recommended".to_string()
        } else if spots.len() == 1 {
            "Ready -- please spot-check 1 moment".to_string()
        } else {
            format!("Ready -- please spot-check {} moments", spots.len())
        };

        let out_dir = rep.out_dir.clone();
        let play_target = self.primary_report_output_file();

        let mut spot_col = div().flex().flex_col().gap(scaled_px(8.0, scale));
        for (si, sp) in spots.iter().enumerate() {
            let ts = sp.timestamp.clone();
            let copied = self.is_copied(&format!("simple-spot-{}", si));
            spot_col = spot_col.child(
                div()
                    .id(("simple-spot-btn", si))
                    .role(accesskit::Role::Button)
                    .aria_label(format!("Spot-check {}: {}. Click to copy timestamp.", ts, sp.summary))
                    .focusable()
                    .p(scaled_px(14.0, scale))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.surface)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(scaled_px(10.0, scale))
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_to_clipboard(&format!("simple-spot-{}", si), ts.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(10.0, scale))
                            .child(simple_icon_badge(
                                IconName::Clock,
                                SimpleIconTone::SpotCheck,
                                32.0,
                                18.0,
                                pal,
                                scale,
                            ))
                            .child(badge_pill(sp.timestamp.clone(), pal.well, pal.text_primary, scale * 1.15))
                            .child(
                                div()
                                    .text_size(scaled_px(14.0, scale))
                                    .text_color(pal.text_primary)
                                    .child(sp.summary.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(13.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.accent)
                            .child(if copied { "Copied!" } else { "Copy" }),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(16.0, scale))
            .child(
                div()
                    .p(scaled_px(24.0, scale))
                    .rounded(px(14.0))
                    .border_2()
                    .border_color(banner_col)
                    .bg(pal.surface)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(scaled_px(8.0, scale))
                    .child(lucide_icon(
                        if needs_check {
                            IconName::TriangleAlert
                        } else {
                            IconName::CircleCheck
                        },
                        44.0 * scale,
                        banner_col,
                    ))
                    .child(
                        div()
                            .text_size(scaled_px(24.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(banner_col)
                            .child(banner_txt),
                    )
                    .child(
                        div()
                            .font_family(self.model.config.log_font_family.clone())
                            .text_size(scaled_px(13.0, scale))
                            .text_color(pal.text_secondary)
                            .child(format!("Saved in {}", out_dir.display())),
                    ),
            )
            .when(!spots.is_empty(), |d| d.child(spot_col))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(scaled_px(12.0, scale))
                    .child(simple_done_btn(
                        "simple-open-folder",
                        "Open Folder",
                        IconName::FolderOpen,
                        SimpleIconTone::Folder,
                        pal,
                        scale,
                        move |_, _, _| open_folder_in_file_manager(&out_dir),
                    ))
                    .when_some(play_target, |d, pf| {
                        d.child(simple_done_btn(
                            "simple-play-result",
                            "Play Result",
                            IconName::Play,
                            SimpleIconTone::PlayResult,
                            pal,
                            scale,
                            move |_, _, _| open_file_in_default_player(&pf),
                        ))
                    })
                    .child(simple_done_btn(
                        "simple-sync-another",
                        "Sync Another Movie",
                        IconName::RefreshCw,
                        SimpleIconTone::Reset,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.clear_staging();
                            cx.notify();
                        }),
                    )),
            )
            .into_any_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn simple_done_btn(
    id: &'static str,
    label: &'static str,
    icon: IconName,
    tone: SimpleIconTone,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let (_, _, accent_border) = tone.colors(pal.dark);
    let hov = pal.surface_alt;
    let foc = pal.focus_ring;
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(label)
        .focusable()
        .flex_1()
        .min_w(scaled_px(200.0, scale))
        .p(scaled_px(12.0, scale))
        .rounded(px(12.0))
        .border_2()
        .border_color(accent_border)
        .bg(pal.surface)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hov))
        .focus_visible(move |s| s.border_3().border_color(foc))
        .on_click(on_click)
        .flex()
        .items_center()
        .gap(scaled_px(10.0, scale))
        .child(simple_icon_badge(icon, tone, 36.0, 20.0, pal, scale))
        .child(
            div()
                .text_size(scaled_px(15.0, scale))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(pal.text_primary)
                .child(label),
        )
}

#[allow(clippy::too_many_arguments)]
fn simple_big_tile(
    id: &'static str,
    title: &str,
    subtitle: String,
    ready: bool,
    icon: IconName,
    tone: SimpleIconTone,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let active_tone = if ready { SimpleIconTone::Ready } else { tone };
    let (_, _, accent_border) = active_tone.colors(pal.dark);
    let border = if ready { pal.success } else { accent_border };
    let foc = pal.focus_ring;
    let hov = pal.surface_alt;
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(format!("{}. {}", title, subtitle))
        .focusable()
        .min_h(scaled_px(96.0, scale))
        .w_full()
        .p(scaled_px(18.0, scale))
        .rounded(px(14.0))
        .border_2()
        .border_color(border)
        .bg(pal.surface)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hov))
        .focus_visible(move |s| s.border_3().border_color(foc))
        .on_click(on_click)
        .flex()
        .items_center()
        .gap(scaled_px(16.0, scale))
        .child(simple_icon_badge(
            if ready { IconName::CircleCheck } else { icon },
            active_tone,
            56.0,
            30.0,
            pal,
            scale,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(4.0, scale))
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .text_size(scaled_px(21.0, scale))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(pal.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(scaled_px(14.0, scale))
                        .text_color(if ready { pal.success } else { pal.text_muted })
                        .truncate()
                        .child(subtitle),
                ),
        )
        .when(ready, |d| {
            d.child(lucide_icon(IconName::CircleCheck, 28.0 * scale, pal.success))
        })
}
