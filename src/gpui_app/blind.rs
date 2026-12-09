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
    div, px, Context, CursorStyle, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled,
};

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
                                .text_size(scaled_px(22.0, b_scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(pal.text_primary)
                                .child(format!(
                                    "[...] Step {} of 4: {} ({}%)",
                                    stage_idx + 1,
                                    plain,
                                    snap.overall_pct
                                )),
                        )
                        .child(
                            div()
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
                .flex()
                .flex_col()
                .gap(scaled_px(14.0, b_scale))
                .child(
                    div()
                        .id("blind-result-banner")
                        .role(accesskit::Role::Heading)
                        .aria_label(summary_spoken.clone())
                        .focusable()
                        .p(scaled_px(16.0, b_scale))
                        .rounded(px(10.0))
                        .border_2()
                        .border_color(if warn { pal.warning } else { pal.success })
                        .bg(pal.surface)
                        .focus_visible(move |s| s.border_3().border_color(focus_col))
                        .child(
                            div()
                                .text_size(scaled_px(20.0, b_scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(if warn { pal.warning } else { pal.success })
                                .child(if warn {
                                    format!("[!] {}", summary_spoken)
                                } else {
                                    format!("[OK] {}", summary_spoken)
                                }),
                        ),
                )
                .child(blind_action_btn(
                    "blind-speak-res",
                    "Repeat Full Result [R]",
                    "Speaks the sync verdict, confidence, and saved file count",
                    "r",
                    IconName::Volume2,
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
            let movie_lbl = self
                .model
                .explicit_ref
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map(|s| format!("[OK] Movie: {}", s))
                .unwrap_or_else(|| "1. Choose Movie File [O] (Not chosen)".to_string());
            let ad_lbl = if self.model.explicit_ads.is_empty() {
                "2. Choose Audio Description [A] (Not chosen)".to_string()
            } else {
                format!(
                    "[OK] AD Track: {} ({} selected) [A]",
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
                        .p(scaled_px(14.0, b_scale))
                        .rounded(px(8.0))
                        .border_2()
                        .border_color(pal.error)
                        .bg(pal.surface)
                        .child(
                            div()
                                .text_size(scaled_px(18.0, b_scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(pal.error)
                                .child(format!("[X] {} -- {}", err, hint)),
                        ),
                )
            } else {
                None
            };

            div()
                .flex()
                .flex_col()
                .gap(scaled_px(14.0, b_scale))
                .when_some(err_block, |d, eb| d.child(eb))
                .child(blind_action_btn(
                    "blind-pick-movie",
                    movie_lbl,
                    "Opens file chooser for reference movie. Auto-detects matching AD track in the same folder.",
                    "o",
                    IconName::Film,
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| this.pick_reference_file(true, cx)),
                ))
                .child(blind_action_btn(
                    "blind-pick-ad",
                    ad_lbl,
                    "Opens file chooser for Audio Description file.",
                    "a",
                    IconName::AudioLines,
                    pal,
                    b_scale,
                    cx.listener(|this, _, _, cx| this.pick_ad_files(cx)),
                ))
                .child(blind_action_btn(
                    "blind-start",
                    if can_start {
                        "[OK] 3. Start Sync Now [S]"
                    } else {
                        "3. Start Sync [S] (Waiting for Movie & AD)"
                    },
                    "Begins aligning and rendering the Audio Description track.",
                    "s",
                    IconName::Play,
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
                    .max_w(scaled_px(820.0, b_scale))
                    .flex()
                    .flex_col()
                    .gap(scaled_px(16.0, b_scale))
                    .child(
                        div()
                            .flex()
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
                                    .gap(scaled_px(10.0, b_scale))
                                    .child(lucide_icon(
                                        IconName::Accessibility,
                                        26.0 * b_scale,
                                        pal.accent,
                                    ))
                                    .child(
                                        div()
                                            .text_size(scaled_px(20.0, b_scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child("ADMaster Blind Mode"),
                                    ),
                            )
                            .child(blind_action_btn(
                                "blind-help-btn",
                                "Help [F1]",
                                "Speaks all Blind mode keyboard shortcuts aloud",
                                "f1",
                                IconName::Volume2,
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
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let text: String = label.into();
    let foc = pal.focus_ring;
    let hov = pal.surface_alt;
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(text.clone())
        .aria_description(desc.to_string())
        .when(!shortcut.is_empty(), |d| d.aria_keyshortcuts(shortcut.to_string()))
        .focusable()
        .w_full()
        .p(scaled_px(14.0, scale))
        .rounded(px(10.0))
        .border_2()
        .border_color(pal.border)
        .bg(pal.surface)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hov))
        .focus_visible(move |s| s.border_3().border_color(foc))
        .on_click(on_click)
        .flex()
        .items_center()
        .gap(scaled_px(12.0, scale))
        .child(lucide_icon(icon, 24.0 * scale, pal.accent))
        .child(
            div()
                .text_size(scaled_px(18.0, scale))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(pal.text_primary)
                .child(text),
        )
}
