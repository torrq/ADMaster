use super::assets::lucide_icon;
use super::speech::SpeechPriority;
use super::theme::{scaled_px, AdPalette};
use super::AdmasterRoot;
use admaster::ui_model::{
    build_spot_check_items, format_eta_spoken, friendly_error_hint, open_folder_in_file_manager,
    stage_plain_label,
};
use gpui_kit::accesskit;
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, rgb, Context, CursorStyle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlindIconTone {
    Header,
    Movie,
    Audio,
    Ready,
    Waiting,
    Speak,
    SpotCheck,
    Folder,
    Reset,
    Danger,
}

impl BlindIconTone {
    /// Returns (icon_fg, badge_bg, badge_border) tuned for high visibility on both Dark and Light themes.
    fn colors(self, dark: bool) -> (Hsla, Hsla, Hsla) {
        if dark {
            match self {
                BlindIconTone::Header => (rgb(0xC4B5FD).into(), rgb(0x2E1065).into(), rgb(0xA78BFA).into()),
                BlindIconTone::Movie => (rgb(0x7DD3FC).into(), rgb(0x082F49).into(), rgb(0x38BDF8).into()),
                BlindIconTone::Audio => (rgb(0xF9A8D4).into(), rgb(0x500724).into(), rgb(0xF472B6).into()),
                BlindIconTone::Ready => (rgb(0x86EFAC).into(), rgb(0x052E16).into(), rgb(0x4ADE80).into()),
                BlindIconTone::Waiting => (rgb(0xCBD5E1).into(), rgb(0x1E293B).into(), rgb(0x94A3B8).into()),
                BlindIconTone::Speak => (rgb(0xFDE047).into(), rgb(0x422006).into(), rgb(0xFACC15).into()),
                BlindIconTone::SpotCheck => (rgb(0x5EEAD4).into(), rgb(0x042F2E).into(), rgb(0x2DD4BF).into()),
                BlindIconTone::Folder => (rgb(0xFDBA74).into(), rgb(0x431407).into(), rgb(0xFB923C).into()),
                BlindIconTone::Reset => (rgb(0xD8B4FE).into(), rgb(0x3B0764).into(), rgb(0xC084FC).into()),
                BlindIconTone::Danger => (rgb(0xFCA5A5).into(), rgb(0x450A0A).into(), rgb(0xF87171).into()),
            }
        } else {
            match self {
                BlindIconTone::Header => (rgb(0x5B21B6).into(), rgb(0xEDE9FE).into(), rgb(0x6D28D9).into()),
                BlindIconTone::Movie => (rgb(0x0369A1).into(), rgb(0xE0F2FE).into(), rgb(0x0284C7).into()),
                BlindIconTone::Audio => (rgb(0xBE185D).into(), rgb(0xFCE7F3).into(), rgb(0xDB2777).into()),
                BlindIconTone::Ready => (rgb(0x15803D).into(), rgb(0xDCFCE7).into(), rgb(0x16A34A).into()),
                BlindIconTone::Waiting => (rgb(0x334155).into(), rgb(0xE2E8F0).into(), rgb(0x475569).into()),
                BlindIconTone::Speak => (rgb(0x92400E).into(), rgb(0xFEF3C7).into(), rgb(0xD97706).into()),
                BlindIconTone::SpotCheck => (rgb(0x0F766E).into(), rgb(0xCCFBF1).into(), rgb(0x0D9488).into()),
                BlindIconTone::Folder => (rgb(0xC2410C).into(), rgb(0xFFEDD5).into(), rgb(0xEA580C).into()),
                BlindIconTone::Reset => (rgb(0x7E22CE).into(), rgb(0xF3E8FF).into(), rgb(0x9333EA).into()),
                BlindIconTone::Danger => (rgb(0xB91C1C).into(), rgb(0xFEE2E2).into(), rgb(0xDC2626).into()),
            }
        }
    }
}

fn blind_icon_badge(icon: IconName, tone: BlindIconTone, pal: &AdPalette, scale: f32) -> impl IntoElement {
    let (fg, bg, border) = tone.colors(pal.dark);
    div()
        .w(scaled_px(44.0, scale))
        .h(scaled_px(44.0, scale))
        .flex_shrink_0()
        .rounded(px(10.0))
        .bg(bg)
        .border_2()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .child(lucide_icon(icon, 26.0 * scale, fg))
}

impl AdmasterRoot {
    pub fn render_blind_view(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Guaranteed minimum readable scale in Blind mode for low-vision mirror
        let b_scale = scale.max(1.5);
        let focus_col = pal.focus_ring;

        let main_block = if self.model.is_running {
            let snap = self.model.progress_snapshot();
            let stage_idx = self.model.active_stage_index;
            let plain = stage_plain_label(stage_idx);
            let eta_spoken = snap
                .overall_eta
                .map(format_eta_spoken)
                .unwrap_or_else(|| "Estimating remaining time".to_string());

            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(scaled_px(14.0, b_scale))
                .child(
                    div()
                        .id("blind-progress-indicator")
                        .role(accesskit::Role::ProgressIndicator)
                        .aria_label(format!(
                            "Step {} of 4, {}, {} percent, {}",
                            stage_idx + 1,
                            plain,
                            snap.overall_pct,
                            eta_spoken
                        ))
                        .aria_numeric_value(snap.overall_pct as f64)
                        .aria_min_numeric_value(0.0)
                        .aria_max_numeric_value(100.0)
                        .focusable()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .p(scaled_px(16.0, b_scale))
                        .rounded(px(10.0))
                        .border_2()
                        .border_color(pal.accent)
                        .bg(pal.surface)
                        .focus_visible(move |s| s.border_3().border_color(focus_col))
                        .flex()
                        .flex_col()
                        .gap(scaled_px(8.0, b_scale))
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .items_start()
                                .gap(scaled_px(12.0, b_scale))
                                .child(blind_icon_badge(
                                    IconName::Activity,
                                    BlindIconTone::Movie,
                                    pal,
                                    b_scale,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(scaled_px(22.0, b_scale))
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(pal.text_primary)
                                        .child(format!(
                                            "Step {} of 4: {} ({}%)",
                                            stage_idx + 1,
                                            plain,
                                            snap.overall_pct
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_size(scaled_px(18.0, b_scale))
                                .text_color(pal.text_secondary)
                                .child(eta_spoken),
                        ),
                )
                .child(blind_action_btn(
                    "blind-speak-progress",
                    "Speak Live Progress [P]",
                    "Speaks the current stage, percentage, and estimated minutes left",
                    "p",
                    IconName::Volume2,
                    BlindIconTone::Speak,
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| {
                        let msg = this.model.speak_live_progress_text();
                        this.announce_assertive(msg);
                        cx.notify();
                    }),
                ))
                .child(blind_action_btn(
                    "blind-cancel-btn",
                    "Cancel Sync [Press Esc Twice]",
                    "Stops the active sync job safely",
                    "escape",
                    IconName::Square,
                    BlindIconTone::Danger,
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| this.cancel_with_blind_confirm(cx)),
                ))
                .into_any_element()
        } else if !self.model.reports.is_empty() {
            let rep = self.model.current_report().cloned();
            let out_dir = rep.as_ref().map(|r| r.out_dir.clone());
            let spots = rep
                .as_ref()
                .and_then(|r| {
                    r.ad_results
                        .first()
                        .map(|ad| build_spot_check_items(ad, r.target_duration))
                })
                .unwrap_or_default();
            let (warn, summary_spoken) = self.model.build_completion_spoken();

            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(scaled_px(14.0, b_scale))
                .child(
                    div()
                        .id("blind-result-banner")
                        .role(accesskit::Role::Heading)
                        .aria_label(summary_spoken.clone())
                        .focusable()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .p(scaled_px(16.0, b_scale))
                        .rounded(px(10.0))
                        .border_2()
                        .border_color(if warn { pal.warning } else { pal.success })
                        .bg(pal.surface)
                        .focus_visible(move |s| s.border_3().border_color(focus_col))
                        .flex()
                        .items_start()
                        .gap(scaled_px(12.0, b_scale))
                        .child(blind_icon_badge(
                            if warn {
                                IconName::TriangleAlert
                            } else {
                                IconName::CircleCheck
                            },
                            if warn {
                                BlindIconTone::Speak
                            } else {
                                BlindIconTone::Ready
                            },
                            pal,
                            b_scale,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(scaled_px(20.0, b_scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(if warn { pal.warning } else { pal.success })
                                .child(summary_spoken),
                        ),
                )
                .child(blind_action_btn(
                    "blind-speak-res",
                    "Repeat Full Result [R]",
                    "Speaks the sync verdict, confidence, and saved file count",
                    "r",
                    IconName::Volume2,
                    BlindIconTone::Speak,
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| {
                        this.handle_blind_speak_result();
                        cx.notify();
                    }),
                ))
                .when(!spots.is_empty(), |d| {
                    d.child(blind_action_btn(
                        "blind-next-spot",
                        format!("Next Spot-Check Time [T] ({} total)", spots.len()),
                        "Speaks the next spot-check timestamp in hours, minutes, seconds and copies it",
                        "t",
                        IconName::Clock,
                        BlindIconTone::SpotCheck,
                        pal,
                        b_scale,
                        cx.listener(|this, _, _, cx| {
                            this.handle_blind_next_spot_check(cx);
                            cx.notify();
                        }),
                    ))
                })
                .when_some(out_dir, |d, dir| {
                    d.child(blind_action_btn(
                        "blind-open-dir",
                        "Open Output Folder [F]",
                        "Opens the output directory in your file manager",
                        "f",
                        IconName::FolderOpen,
                        BlindIconTone::Folder,
                        pal,
                        b_scale,
                        move |_, _, _| open_folder_in_file_manager(&dir),
                    ))
                })
                .child(blind_action_btn(
                    "blind-new-movie",
                    "Clear and Prepare Next Movie",
                    "Clears the finished movie so you can select new files",
                    "",
                    IconName::RefreshCw,
                    BlindIconTone::Reset,
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.clear_staging();
                        this.announce_assertive("Cleared. Press O to choose a movie.");
                        cx.notify();
                    }),
                ))
                .into_any_element()
        } else {
            let has_movie = self.model.explicit_ref.is_some();
            let has_ad = !self.model.explicit_ads.is_empty();
            let movie_lbl = self
                .model
                .explicit_ref
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map(|s| format!("Movie Ready: {} [O]", s))
                .unwrap_or_else(|| "1. Choose Movie File [O] (Not chosen)".to_string());
            let ad_lbl = if !has_ad {
                "2. Choose Audio Description [A] (Not chosen)".to_string()
            } else {
                format!(
                    "AD Track Ready: {} ({} selected) [A]",
                    self.model.explicit_ads[0].0,
                    self.model.explicit_ads.len()
                )
            };
            let can_start = self.model.can_start();
            let err_block = if self.model.last_was_error {
                let err = self.model.status_message.clone();
                let hint = friendly_error_hint(&err);
                Some(
                    div()
                        .id("blind-error-box")
                        .role(accesskit::Role::Alert)
                        .aria_label(format!("Error: {} {}", err, hint))
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .p(scaled_px(14.0, b_scale))
                        .rounded(px(8.0))
                        .border_2()
                        .border_color(pal.error)
                        .bg(pal.surface)
                        .flex()
                        .items_start()
                        .gap(scaled_px(12.0, b_scale))
                        .child(blind_icon_badge(
                            IconName::CircleX,
                            BlindIconTone::Danger,
                            pal,
                            b_scale,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(scaled_px(18.0, b_scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(pal.error)
                                .child(format!("{} -- {}", err, hint)),
                        ),
                )
            } else {
                None
            };

            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(scaled_px(14.0, b_scale))
                .when_some(err_block, |d, eb| d.child(eb))
                .child(blind_action_btn(
                    "blind-pick-movie",
                    movie_lbl,
                    "Opens file chooser for reference movie. Auto-detects matching AD track in the same folder.",
                    "o",
                    if has_movie { IconName::CircleCheck } else { IconName::Film },
                    if has_movie { BlindIconTone::Ready } else { BlindIconTone::Movie },
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| this.pick_reference_file(true, cx)),
                ))
                .child(blind_action_btn(
                    "blind-pick-ad",
                    ad_lbl,
                    "Opens file chooser for Audio Description file.",
                    "a",
                    if has_ad { IconName::CircleCheck } else { IconName::AudioLines },
                    if has_ad { BlindIconTone::Ready } else { BlindIconTone::Audio },
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| this.pick_ad_files(cx)),
                ))
                .child(blind_action_btn(
                    "blind-start",
                    if can_start {
                        "3. Start Sync Now [S]"
                    } else {
                        "3. Start Sync [S] (Waiting for Movie & AD)"
                    },
                    "Begins aligning and rendering the Audio Description track.",
                    "s",
                    IconName::Play,
                    if can_start { BlindIconTone::Ready } else { BlindIconTone::Waiting },
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| this.start_sync_with_announce(cx)),
                ))
                .into_any_element()
        };

        div()
            .id("blind-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(scaled_px(20.0, b_scale))
            .child(
                div()
                    .mx_auto()
                    .w_full()
                    .min_w_0()
                    .max_w(scaled_px(820.0, b_scale))
                    .flex()
                    .flex_col()
                    .gap(scaled_px(16.0, b_scale))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(scaled_px(10.0, b_scale))
                            .p(scaled_px(14.0, b_scale))
                            .rounded(px(10.0))
                            .border_2()
                            .border_color(pal.border)
                            .bg(pal.surface)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scaled_px(12.0, b_scale))
                                    .child(blind_icon_badge(
                                        IconName::Accessibility,
                                        BlindIconTone::Header,
                                        pal,
                                        b_scale,
                                    ))
                                    .child(
                                        div()
                                            .text_size(scaled_px(20.0, b_scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child("ADMaster Blind Mode"),
                                    ),
                            )
                            .child(blind_compact_btn(
                                "blind-help-btn",
                                "Help [F1]",
                                "Speaks all Blind mode keyboard shortcuts aloud",
                                "f1",
                                IconName::Volume2,
                                BlindIconTone::Speak,
                                pal,
                                b_scale,
                                cx.listener(|this, _, _, cx| {
                                    this.announce_polite(
                                        "Shortcuts: O choose movie, A choose AD, S start sync, Escape twice cancel, P progress, R result, T next spot-check, L read log, F open folder, Plus Minus speech speed, Control Alt B exit Blind mode.",
                                        SpeechPriority::Interrupt,
                                    );
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(main_block)
                    .child(
                        div()
                            .p(scaled_px(14.0, b_scale))
                            .rounded(px(10.0))
                            .border_2()
                            .border_color(pal.border)
                            .bg(pal.surface)
                            .flex()
                            .flex_col()
                            .gap(scaled_px(4.0, b_scale))
                            .child(
                                div()
                                    .text_size(scaled_px(16.0, b_scale))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(pal.focus_ring)
                                    .child("Keyboard Shortcuts (Always Active)"),
                            )
                            .child(
                                div()
                                    .text_size(scaled_px(14.0, b_scale))
                                    .text_color(pal.text_primary)
                                    .child("O: Choose Movie  |  A: Choose AD  |  S: Start Sync  |  Esc x2: Cancel"),
                            )
                            .child(
                                div()
                                    .text_size(scaled_px(14.0, b_scale))
                                    .text_color(pal.text_primary)
                                    .child("P: Speak Progress  |  R: Speak Result  |  T: Next Spot-Check  |  L: Read Log  |  F: Open Folder"),
                            )
                            .child(
                                div()
                                    .text_size(scaled_px(14.0, b_scale))
                                    .text_color(pal.text_primary)
                                    .child("+ / -: Speech Rate  |  F1: Speak Help  |  Ctrl+Alt+B: Toggle Blind Mode"),
                            ),
                    ),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn blind_action_btn(
    id: &'static str,
    label: impl Into<String>,
    desc: &str,
    shortcut: &str,
    icon: IconName,
    tone: BlindIconTone,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let text: String = label.into();
    let foc = pal.focus_ring;
    let hov = pal.surface_alt;
    let (_, _, accent_border) = tone.colors(pal.dark);
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(text.clone())
        .aria_description(desc.to_string())
        .when(!shortcut.is_empty(), |d| d.aria_keyshortcuts(shortcut.to_string()))
        .focusable()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .p(scaled_px(14.0, scale))
        .rounded(px(10.0))
        .border_2()
        .border_color(accent_border)
        .bg(pal.surface)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hov))
        .focus_visible(move |s| s.border_3().border_color(foc))
        .on_click(on_click)
        .flex()
        .items_center()
        .gap(scaled_px(14.0, scale))
        .child(blind_icon_badge(icon, tone, pal, scale))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(scaled_px(18.0, scale))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(pal.text_primary)
                .child(text),
        )
}

#[allow(clippy::too_many_arguments)]
fn blind_compact_btn(
    id: &'static str,
    label: impl Into<String>,
    desc: &str,
    shortcut: &str,
    icon: IconName,
    tone: BlindIconTone,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let text: String = label.into();
    let foc = pal.focus_ring;
    let hov = pal.surface_alt;
    let (fg, bg, border) = tone.colors(pal.dark);
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(text.clone())
        .aria_description(desc.to_string())
        .when(!shortcut.is_empty(), |d| d.aria_keyshortcuts(shortcut.to_string()))
        .focusable()
        .px(scaled_px(14.0, scale))
        .py(scaled_px(10.0, scale))
        .rounded(px(10.0))
        .border_2()
        .border_color(border)
        .bg(bg)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hov))
        .focus_visible(move |s| s.border_3().border_color(foc))
        .on_click(on_click)
        .flex()
        .items_center()
        .gap(scaled_px(10.0, scale))
        .child(lucide_icon(icon, 22.0 * scale, fg))
        .child(
            div()
                .text_size(scaled_px(16.0, scale))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(fg)
                .child(text),
        )
}
