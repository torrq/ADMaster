use super::assets::lucide_icon;
use super::charts::{render_filmstrip_map, render_offset_curve_card, HoverCallback};
use super::theme::{scaled_px, AdPalette, Breakpoint};
use super::ui_widgets::{
    action_btn, badge_pill, format_icon_square, progress_bar_row, section_card, toggle_pill,
    BtnKind,
};
use super::{AdmasterRoot, OpenDropdown};
use admaster::config::{OutputFormat, PalMode, SyncMode};
use admaster::pipeline::format_human_duration;
use admaster::ui_model::{
    build_spot_check_items, build_track_story, collect_output_items, open_folder_in_file_manager,
    reveal_in_file_manager, stage_studio_title, LogFilter, ResultsTab,
};
use gpui_kit::accesskit;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    anchored, deferred, div, px, uniform_list, Anchor, AnyElement, App, ClickEvent, Context,
    CursorStyle, InteractiveElement as _, IntoElement, ListHorizontalSizingBehavior,
    ParentElement as _, ScrollStrategy, StatefulInteractiveElement as _, Styled, Window,
};
use std::rc::Rc;

impl AdmasterRoot {
    pub fn render_studio_view(
        &mut self,
        pal: &AdPalette,
        bp: Breakpoint,
        win_w: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_running = self.model.is_running;
        let in_setup =
            self.model.reports.is_empty() && self.model.console_log.is_empty() && !is_running;

        if in_setup {
            return self
                .render_studio_setup(pal, bp, win_w, scale, cx)
                .into_any_element();
        }

        // Unified header row for Live Progress / Sync Report / Text Log
        let header_bar = self.render_studio_active_header(pal, bp, scale, cx);
        let show_full_log =
            bp != Breakpoint::Wide && self.model.results_tab == ResultsTab::TextLog;

        let left_main = if show_full_log {
            self.render_log_card(pal, scale, cx).into_any_element()
        } else if is_running {
            self.render_studio_running(pal, scale, cx).into_any_element()
        } else {
            self.render_studio_reports(pal, scale, cx).into_any_element()
        };

        let right_w = self.model.config.pane_right_width.clamp(320.0, 540.0);

        if bp == Breakpoint::Wide {
            div()
                .flex()
                .flex_col()
                .size_full()
                .p(scaled_px(16.0, scale))
                .gap(scaled_px(12.0, scale))
                .child(header_bar)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .gap(scaled_px(14.0, scale))
                        .child(
                            div()
                                .id("studio-wide-center")
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .overflow_y_scroll()
                                .child(left_main),
                        )
                        .child(
                            div()
                                .w(scaled_px(right_w, scale))
                                .flex_shrink_0()
                                .h_full()
                                .child(self.render_log_card(pal, scale, cx)),
                        ),
                )
                .into_any_element()
        } else if show_full_log {
            div()
                .flex()
                .flex_col()
                .size_full()
                .p(scaled_px(14.0, scale))
                .gap(scaled_px(12.0, scale))
                .child(header_bar)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(left_main),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .size_full()
                .p(scaled_px(14.0, scale))
                .gap(scaled_px(12.0, scale))
                .child(header_bar)
                .child(
                    div()
                        .id("studio-main-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(left_main),
                )
                .into_any_element()
        }
    }

    fn render_studio_setup(
        &mut self,
        pal: &AdPalette,
        bp: Breakpoint,
        win_w: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let sync_mode = self.model.config.sync_mode;
        let pal_mode = self.model.config.pal_mode;
        let convert_main = self.model.config.convert_main;
        let night = self.model.config.generate_night_mode;
        let mux_mkv = self.model.config.mux_final_mkv;
        let overwrite = self.model.config.overwrite;
        let cur_fmt = self.model.config.effective_output_format();
        let cur_br = self.model.config.effective_stereo_bitrate_kbps();
        let focus_border = pal.focus_ring;

        let match_open = self.open_dropdown == Some(OpenDropdown::MatchMode);
        let pal_open = self.open_dropdown == Some(OpenDropdown::PalSpeed);
        let deliv_open = self.open_dropdown == Some(OpenDropdown::Deliverables);
        let fmt_open = self.open_dropdown == Some(OpenDropdown::Format);

        let match_value_lbl = if win_w < 1020.0 {
            match sync_mode {
                SyncMode::Auto => "Auto",
                SyncMode::OffsetOnly => "Delay",
                SyncMode::ForceWarp => "Warp",
            }
        } else {
            sync_mode.short_label()
        };
        let pal_value_lbl = if win_w < 1020.0 {
            match pal_mode {
                PalMode::AutoDetect => "Auto",
                PalMode::ForcePal => "25->23.976",
                PalMode::ForceNative => "Native",
            }
        } else {
            pal_mode.short_label()
        };

        // Match Mode Select Box + Menu
        let match_menu = if match_open {
            let mut panel = div()
                .id("ws-match-menu")
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.dismiss_dropdown_from_outside(OpenDropdown::MatchMode, cx);
                }))
                .w(scaled_px(280.0, scale))
                .p(scaled_px(6.0, scale))
                .rounded(px(8.0))
                .border_1()
                .border_color(pal.border)
                .bg(pal.surface)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(scaled_px(4.0, scale));
            for (idx, &m) in SyncMode::all().iter().enumerate() {
                let selected = sync_mode == m;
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
                        .id(("ws-match-opt", idx))
                        .role(accesskit::Role::MenuItem)
                        .focusable()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(8.0, scale))
                        .px(scaled_px(10.0, scale))
                        .py(scaled_px(6.5, scale))
                        .rounded(px(6.0))
                        .bg(if selected { pal.accent } else { pal.surface })
                        .when(!selected, |d| d.hover(|s| s.bg(pal.surface_alt)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model.config.sync_mode = m;
                            let _ = this.model.config.save();
                            this.open_dropdown = None;
                            cx.notify();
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
                                        .child(m.short_label()),
                                )
                                .child(
                                    div()
                                        .text_size(scaled_px(10.5, scale))
                                        .text_color(desc_fg)
                                        .child(m.label()),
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

        let match_select = div()
            .relative()
            .child(
                div()
                    .id("ws-match-select")
                    .role(accesskit::Role::Button)
                    .aria_label(format!("Match Mode: {}", sync_mode.short_label()))
                    .focusable()
                    .flex()
                    .items_center()
                    .gap(scaled_px(5.0, scale))
                    .h(scaled_px(28.0, scale))
                    .px(scaled_px(9.0, scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if match_open { pal.accent } else { pal.border })
                    .bg(pal.surface)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.border_color(pal.accent))
                    .focus_visible(move |s| s.border_3().border_color(focus_border))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::MatchMode, cx);
                    }))
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .text_color(pal.text_muted)
                            .child("Match:"),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.text_primary)
                            .child(match_value_lbl),
                    )
                    .child(lucide_icon(IconName::ChevronDown, 12.0 * scale, pal.text_muted)),
            )
            .when_some(match_menu, |d, menu| {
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

        // PAL Speed Select Box + Menu
        let pal_menu = if pal_open {
            let mut panel = div()
                .id("ws-pal-menu")
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.dismiss_dropdown_from_outside(OpenDropdown::PalSpeed, cx);
                }))
                .w(scaled_px(290.0, scale))
                .p(scaled_px(6.0, scale))
                .rounded(px(8.0))
                .border_1()
                .border_color(pal.border)
                .bg(pal.surface)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(scaled_px(4.0, scale));
            for (idx, &pm) in PalMode::all().iter().enumerate() {
                let selected = pal_mode == pm;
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
                        .id(("ws-pal-opt", idx))
                        .role(accesskit::Role::MenuItem)
                        .focusable()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(8.0, scale))
                        .px(scaled_px(10.0, scale))
                        .py(scaled_px(6.5, scale))
                        .rounded(px(6.0))
                        .bg(if selected { pal.accent } else { pal.surface })
                        .when(!selected, |d| d.hover(|s| s.bg(pal.surface_alt)))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model.config.pal_mode = pm;
                            let _ = this.model.config.save();
                            this.open_dropdown = None;
                            cx.notify();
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
                                        .child(pm.short_label()),
                                )
                                .child(
                                    div()
                                        .text_size(scaled_px(10.5, scale))
                                        .text_color(desc_fg)
                                        .child(pm.label()),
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

        let pal_select = div()
            .relative()
            .child(
                div()
                    .id("ws-pal-select")
                    .role(accesskit::Role::Button)
                    .aria_label(format!("Speed Mode: {}", pal_mode.short_label()))
                    .focusable()
                    .flex()
                    .items_center()
                    .gap(scaled_px(5.0, scale))
                    .h(scaled_px(28.0, scale))
                    .px(scaled_px(9.0, scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if pal_open { pal.accent } else { pal.border })
                    .bg(pal.surface)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.border_color(pal.accent))
                    .focus_visible(move |s| s.border_3().border_color(focus_border))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::PalSpeed, cx);
                    }))
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .text_color(pal.text_muted)
                            .child("Speed:"),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.text_primary)
                            .child(pal_value_lbl),
                    )
                    .child(lucide_icon(IconName::ChevronDown, 12.0 * scale, pal.text_muted)),
            )
            .when_some(pal_menu, |d, menu| {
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

        // Deliverables: auto-collapse (<1080px collapses into an Options (N) popover)
        let active_deliv_count = [convert_main, night, mux_mkv, overwrite]
            .into_iter()
            .filter(|&v| v)
            .count();

        let deliverables_control: AnyElement = if win_w >= 1080.0 {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(scaled_px(5.0, scale))
                .child(deliv_toggle_chip(
                    "ws-convert-main",
                    "Main Audio",
                    convert_main,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.convert_main = !this.model.config.convert_main;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(deliv_toggle_chip(
                    "ws-night-mode",
                    "Night Mode",
                    night,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.generate_night_mode =
                            !this.model.config.generate_night_mode;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(deliv_toggle_chip(
                    "ws-mux-mkv",
                    "Merge MKV",
                    mux_mkv,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.mux_final_mkv = !this.model.config.mux_final_mkv;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .child(deliv_toggle_chip(
                    "ws-overwrite",
                    "Overwrite",
                    overwrite,
                    pal,
                    scale,
                    cx.listener(|this, _, _, cx| {
                        this.model.config.overwrite = !this.model.config.overwrite;
                        let _ = this.model.config.save();
                        cx.notify();
                    }),
                ))
                .into_any_element()
        } else {
            let deliv_menu = if deliv_open {
                let items = [
                    (
                        "Main Audio",
                        "Convert & downmix main reference track",
                        convert_main,
                        0usize,
                    ),
                    (
                        "Night Mode",
                        "Render -16 LUFS EBU R128 normalized variant",
                        night,
                        1usize,
                    ),
                    (
                        "Merge MKV",
                        "Multiplex synced AD back into MKV container",
                        mux_mkv,
                        2usize,
                    ),
                    (
                        "Overwrite",
                        "Re-encode outputs even if files exist",
                        overwrite,
                        3usize,
                    ),
                ];
                let mut panel = div()
                    .id("ws-deliv-menu")
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.dismiss_dropdown_from_outside(OpenDropdown::Deliverables, cx);
                    }))
                    .w(scaled_px(280.0, scale))
                    .p(scaled_px(8.0, scale))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.surface)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(scaled_px(6.0, scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(scaled_px(4.0, scale))
                            .child(
                                div()
                                    .text_size(scaled_px(11.0, scale))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(pal.text_muted)
                                    .child("DELIVERABLE SWITCHES"),
                            )
                            .child(action_btn(
                                "ws-deliv-done",
                                "Done",
                                None,
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                cx.listener(|this, _, _, cx| {
                                    this.open_dropdown = None;
                                    cx.notify();
                                }),
                            )),
                    );

                for (title, desc, checked, idx) in items {
                    let check_fg = if pal.high_contrast {
                        gpui_kit::black()
                    } else {
                        gpui_kit::white()
                    };
                    panel = panel.child(
                        div()
                            .id(("ws-deliv-item", idx))
                            .role(accesskit::Role::CheckBox)
                            .aria_label(title)
                            .aria_selected(checked)
                            .focusable()
                            .flex()
                            .items_start()
                            .gap(scaled_px(8.0, scale))
                            .px(scaled_px(8.0, scale))
                            .py(scaled_px(6.0, scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(if checked { pal.accent } else { pal.border })
                            .bg(if checked {
                                pal.accent.opacity(0.14)
                            } else {
                                pal.surface_alt
                            })
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match idx {
                                    0 => {
                                        this.model.config.convert_main =
                                            !this.model.config.convert_main
                                    }
                                    1 => {
                                        this.model.config.generate_night_mode =
                                            !this.model.config.generate_night_mode
                                    }
                                    2 => {
                                        this.model.config.mux_final_mkv =
                                            !this.model.config.mux_final_mkv
                                    }
                                    _ => this.model.config.overwrite = !this.model.config.overwrite,
                                }
                                let _ = this.model.config.save();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .w(scaled_px(14.0, scale))
                                    .h(scaled_px(14.0, scale))
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(if checked { pal.accent } else { pal.border })
                                    .bg(if checked { pal.accent } else { pal.well })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(checked, |d| {
                                        d.child(lucide_icon(IconName::Check, 11.0 * scale, check_fg))
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(scaled_px(1.0, scale))
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_size(scaled_px(12.0, scale))
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(pal.text_primary)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(scaled_px(10.5, scale))
                                            .text_color(pal.text_muted)
                                            .child(desc),
                                    ),
                            ),
                    );
                }
                Some(panel)
            } else {
                None
            };

            div()
                .relative()
                .child(
                    div()
                        .id("ws-deliv-select")
                        .role(accesskit::Role::Button)
                        .aria_label(format!("Options ({} enabled)", active_deliv_count))
                        .focusable()
                        .flex()
                        .items_center()
                        .gap(scaled_px(5.0, scale))
                        .h(scaled_px(28.0, scale))
                        .px(scaled_px(9.0, scale))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(if deliv_open { pal.accent } else { pal.border })
                        .bg(pal.surface)
                        .cursor(CursorStyle::PointingHand)
                        .hover(|s| s.border_color(pal.accent))
                        .focus_visible(move |s| s.border_3().border_color(focus_border))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_dropdown(OpenDropdown::Deliverables, cx);
                        }))
                        .child(lucide_icon(
                            IconName::SlidersHorizontal,
                            13.0 * scale,
                            pal.text_secondary,
                        ))
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.text_primary)
                                .child(format!("Options ({})", active_deliv_count)),
                        )
                        .child(lucide_icon(IconName::ChevronDown, 12.0 * scale, pal.text_muted)),
                )
                .when_some(deliv_menu, |d, menu| {
                    d.child(
                        div().absolute().top_full().right_0().mt(px(4.0)).child(
                            deferred(
                                anchored()
                                    .anchor(Anchor::TopRight)
                                    .snap_to_window()
                                    .child(menu),
                            )
                            .with_priority(20),
                        ),
                    )
                })
                .into_any_element()
        };

        // Format Select Box (Square-Tag icon + Categorized FormatMenu=grouped dropdown + Bitrate footer)
        let fmt_trigger_label = if cur_fmt.is_lossless() {
            format!("{} Lossless", cur_fmt.short_name().to_ascii_uppercase())
        } else {
            format!("{} {}k", cur_fmt.short_name().to_ascii_uppercase(), cur_br)
        };

        let fmt_menu = if fmt_open {
            let groups: &[(&str, &[OutputFormat])] = &[
                (
                    "DELIVERY",
                    &[OutputFormat::M4a, OutputFormat::Mp3, OutputFormat::Opus],
                ),
                (
                    "LOSSLESS",
                    &[OutputFormat::Wav, OutputFormat::W64, OutputFormat::Flac],
                ),
                ("BROADCAST", &[OutputFormat::Ac3, OutputFormat::Eac3]),
            ];
            let mut panel = div()
                .id("ws-fmt-menu")
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.dismiss_dropdown_from_outside(OpenDropdown::Format, cx);
                }))
                .w(scaled_px(355.0, scale))
                .p(scaled_px(10.0, scale))
                .rounded(px(10.0))
                .border_1()
                .border_color(pal.border)
                .bg(pal.surface)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(scaled_px(12.5, scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(pal.text_primary)
                                .child("Output Format"),
                        )
                        .child(action_btn(
                            "ws-fmt-close",
                            "Close",
                            None,
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.open_dropdown = None;
                                cx.notify();
                            }),
                        )),
                );

            for (g_idx, &(group_lbl, items)) in groups.iter().enumerate() {
                let mut row = div().flex().items_center().gap(scaled_px(6.0, scale)).w_full();
                for (i, &fmt) in items.iter().enumerate() {
                    let selected = cur_fmt == fmt;
                    row = row.child(
                        div()
                            .id(("ws-fmt-tile", g_idx * 10 + i))
                            .role(accesskit::Role::MenuItem)
                            .aria_label(fmt.label())
                            .focusable()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(scaled_px(7.0, scale))
                            .px(scaled_px(8.0, scale))
                            .py(scaled_px(6.0, scale))
                            .rounded(px(7.0))
                            .border_1()
                            .border_color(if selected { pal.accent } else { pal.border })
                            .bg(if selected {
                                pal.accent.opacity(0.16)
                            } else {
                                pal.surface_alt
                            })
                            .cursor(CursorStyle::PointingHand)
                            .hover(|s| s.border_color(pal.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.model.config.set_output_format(fmt);
                                let _ = this.model.config.save();
                                cx.notify();
                            }))
                            .child(format_icon_square(fmt, 22.0 * scale, pal))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(scaled_px(11.5, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child(fmt.short_name().to_ascii_uppercase()),
                                    )
                                    .child(
                                        div()
                                            .text_size(scaled_px(9.5, scale))
                                            .text_color(pal.text_muted)
                                            .child(fmt.extension()),
                                    ),
                            ),
                    );
                }
                panel = panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(scaled_px(4.0, scale))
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

            if !cur_fmt.is_lossless() {
                panel = panel.child(
                    div()
                        .pt(scaled_px(6.0, scale))
                        .border_t_1()
                        .border_color(pal.border)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(6.0, scale))
                        .child(
                            div()
                                .text_size(scaled_px(11.0, scale))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.text_muted)
                                .child("Bitrate:"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(scaled_px(4.0, scale))
                                .children(
                                    cur_fmt.bitrate_options().iter().copied().enumerate().map(
                                        |(i, kbps)| {
                                            toggle_pill(
                                                ("ws-fmt-br", i),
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
                                        },
                                    ),
                                ),
                        ),
                );
            } else {
                panel = panel.child(
                    div()
                        .pt(scaled_px(6.0, scale))
                        .border_t_1()
                        .border_color(pal.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(scaled_px(11.0, scale))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.success)
                                .child(cur_fmt.summary_tag(0)),
                        )
                        .child(
                            div()
                                .text_size(scaled_px(10.5, scale))
                                .text_color(pal.text_muted)
                                .child("Bitrate: N/A"),
                        ),
                );
            }

            Some(panel)
        } else {
            None
        };

        let format_select = div()
            .relative()
            .child(
                div()
                    .id("ws-fmt-select")
                    .role(accesskit::Role::Button)
                    .aria_label(format!("Output Format: {}", fmt_trigger_label))
                    .focusable()
                    .flex()
                    .items_center()
                    .gap(scaled_px(7.0, scale))
                    .h(scaled_px(28.0, scale))
                    .px(scaled_px(8.0, scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if fmt_open { pal.accent } else { pal.border })
                    .bg(pal.surface)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.border_color(pal.accent))
                    .focus_visible(move |s| s.border_3().border_color(focus_border))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::Format, cx);
                    }))
                    .child(format_icon_square(cur_fmt, 20.0 * scale, pal))
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.text_primary)
                            .child(fmt_trigger_label),
                    )
                    .child(lucide_icon(IconName::ChevronDown, 12.0 * scale, pal.text_muted)),
            )
            .when_some(fmt_menu, |d, menu| {
                d.child(
                    div().absolute().top_full().right_0().mt(px(4.0)).child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopRight)
                                .snap_to_window()
                                .child(menu),
                        )
                        .with_priority(20),
                    ),
                )
            });

        // 1. Clean 1-line Concept C Bar 2 Control Strip
        let options_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(scaled_px(8.0, scale))
            .w_full()
            .px(scaled_px(14.0, scale))
            .py(scaled_px(7.0, scale))
            .rounded(px(8.0))
            .border_1()
            .border_color(pal.border)
            .bg(pal.surface_alt)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .child(match_select)
                    .child(pal_select),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .child(deliverables_control)
                    .child(format_select),
            );

        // 2. Step 1 & Step 2 cards (always visible so users can drag/click cleanly)
        let staging_body = if bp == Breakpoint::Wide {
            div()
                .flex()
                .items_start()
                .gap(scaled_px(14.0, scale))
                .w_full()
                .child(div().flex_1().min_w_0().child(self.render_step1_card(pal, scale, cx)))
                .child(div().flex_1().min_w_0().child(self.render_step2_card(pal, scale, cx)))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(12.0, scale))
                .w_full()
                .child(self.render_step1_card(pal, scale, cx))
                .child(self.render_step2_card(pal, scale, cx))
                .into_any_element()
        };

        // 3. Sticky Bottom Launch Bar
        let launch_bar = self.render_launch_bar(pal, scale, cx);

        // Optional compact Missing Tools bar (shown only if ffmpeg is missing, or MKVToolNix is
        // missing while Merge MKV is enabled, or a download is actively running)
        let missing_ffmpeg = !self.cached_tools.has_ffmpeg_and_ffprobe();
        let missing_mkv = self.model.config.mux_final_mkv && !self.cached_tools.has_mkvtoolnix();
        let dl_busy = self.tool_dl_active.is_some();
        let show_missing_bar = missing_ffmpeg || missing_mkv || dl_busy;
        let dl_status = self.tool_dl_status.clone();

        div()
            .flex()
            .flex_col()
            .size_full()
            .p(scaled_px(14.0, scale))
            .gap(scaled_px(10.0, scale))
            .child(options_bar)
            .when(show_missing_bar, |d| {
                d.child(
                    div()
                        .w_full()
                        .px(scaled_px(12.0, scale))
                        .py(scaled_px(8.0, scale))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(if self.tool_dl_error {
                            pal.error
                        } else {
                            pal.warning
                        })
                        .bg(if self.tool_dl_error {
                            pal.error.opacity(0.12)
                        } else {
                            pal.warning.opacity(0.12)
                        })
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(8.0, scale))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scaled_px(8.0, scale))
                                .child(lucide_icon(
                                    IconName::TriangleAlert,
                                    16.0 * scale,
                                    if self.tool_dl_error {
                                        pal.error
                                    } else {
                                        pal.warning
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(scaled_px(12.0, scale))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(pal.text_primary)
                                        .child(dl_status.unwrap_or_else(|| {
                                            if missing_ffmpeg && missing_mkv {
                                                "FFmpeg and MKVToolNix were not found. Download them next to ADMaster:".to_string()
                                            } else if missing_ffmpeg {
                                                "FFmpeg / FFprobe was not found. Download it next to ADMaster:".to_string()
                                            } else {
                                                "MKVToolNix was not found (needed for Merge MKV). Download it next to ADMaster:".to_string()
                                            }
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(scaled_px(6.0, scale))
                                .when(missing_ffmpeg, |row| {
                                    row.child(action_btn(
                                        "studio-dl-ffmpeg",
                                        if self.tool_dl_active == Some(admaster::media::ToolBundle::Ffmpeg) {
                                            "Downloading FFmpeg..."
                                        } else {
                                            "Download FFmpeg"
                                        },
                                        Some(IconName::Download),
                                        BtnKind::Primary,
                                        dl_busy,
                                        pal,
                                        scale,
                                        cx.listener(|this, _, _, cx| {
                                            this.start_tool_download(
                                                admaster::media::ToolBundle::Ffmpeg,
                                                cx,
                                            );
                                        }),
                                    ))
                                })
                                .when(missing_mkv, |row| {
                                    row.child(action_btn(
                                        "studio-dl-mkv",
                                        if self.tool_dl_active == Some(admaster::media::ToolBundle::MkvToolNix) {
                                            "Downloading MKVToolNix..."
                                        } else {
                                            "Download MKVToolNix"
                                        },
                                        Some(IconName::Download),
                                        BtnKind::Secondary,
                                        dl_busy,
                                        pal,
                                        scale,
                                        cx.listener(|this, _, _, cx| {
                                            this.start_tool_download(
                                                admaster::media::ToolBundle::MkvToolNix,
                                                cx,
                                            );
                                        }),
                                    ))
                                }),
                        ),
                )
            })
            .child(
                div()
                    .id("studio-setup-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(staging_body),
            )
            .child(launch_bar)
    }

    fn render_step1_card(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_ref = self.model.explicit_ref.is_some();
        let step1_color = pal.accent;

        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(scaled_px(8.0, scale))
            .px(scaled_px(16.0, scale))
            .py(scaled_px(10.0, scale))
            .rounded_t(px(9.0))
            .bg(step1_color.opacity(if pal.dark { 0.16 } else { 0.08 }))
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(scaled_px(8.0, scale))
                    .child(badge_pill("STEP 1", step1_color, gpui_kit::white(), scale))
                    .child(
                        div()
                            .text_size(scaled_px(14.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.text_primary)
                            .child("Main Movie File"),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .text_color(pal.text_muted)
                            .child("-- The video file (.mkv, .mp4, .m2ts) your audio tracks match to"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .when(has_ref, |d| {
                        d.child(action_btn(
                            "step1-remove",
                            "Remove",
                            Some(IconName::X),
                            BtnKind::Ghost,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.explicit_ref = None;
                                this.model.probed_ref_for = None;
                                this.model.probed_ref_streams.clear();
                                this.model.update_staging_status();
                                cx.notify();
                            }),
                        ))
                    })
                    .child(action_btn(
                        "step1-choose",
                        if has_ref {
                            "Change Movie..."
                        } else {
                            "Choose Movie..."
                        },
                        Some(IconName::Film),
                        BtnKind::Secondary,
                        false,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| this.pick_reference_file(false, cx)),
                    )),
            );

        let body = if let Some(ref rp) = self.model.explicit_ref {
            let fname = rp
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Movie.mkv")
                .to_string();
            let full_path_str = rp.display().to_string();
            let ext_upper = rp
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("MKV")
                .to_ascii_uppercase();
            let streams = self.model.probed_ref_streams.clone();
            let cur_sel = self.model.config.ref_stream.clone();

            let mut stream_row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(scaled_px(6.0, scale))
                .pt(scaled_px(6.0, scale));
            if streams.is_empty() {
                stream_row = stream_row.child(
                    div()
                        .text_size(scaled_px(11.5, scale))
                        .text_color(pal.text_muted)
                        .child(if self.model.stream_probe_rx.is_some() {
                            "Probing embedded audio streams..."
                        } else {
                            "Match Against: Default stream (0:a:0)"
                        }),
                );
            } else {
                stream_row = stream_row.child(
                    div()
                        .text_size(scaled_px(11.5, scale))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.text_secondary)
                        .child("Match Against:"),
                );
                for (si, st) in streams.iter().enumerate() {
                    let sel_val = st.selector.clone();
                    let active = cur_sel == sel_val;
                    stream_row = stream_row.child(toggle_pill(
                        ("stream-pill", si),
                        st.compact_label.clone(),
                        active,
                        pal,
                        scale,
                        cx.listener(move |this, _, window, cx| {
                            this.model.config.ref_stream = sel_val.clone();
                            let _ = this.model.config.save();
                            let ent = this.inputs.ref_stream.clone();
                            this.sync_input_from_config(&ent, sel_val.clone(), window, cx);
                            cx.notify();
                        }),
                    ));
                }
            }

            div()
                .p(scaled_px(14.0, scale))
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .child(
                    div()
                        .p(scaled_px(12.0, scale))
                        .rounded(px(8.0))
                        .bg(pal.well)
                        .border_1()
                        .border_color(step1_color)
                        .flex()
                        .items_center()
                        .gap(scaled_px(10.0, scale))
                        .child(badge_pill(ext_upper, step1_color, gpui_kit::white(), scale))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(scaled_px(2.0, scale))
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(scaled_px(13.0, scale))
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(pal.text_primary)
                                        .truncate()
                                        .child(fname),
                                )
                                .child(
                                    div()
                                        .text_size(scaled_px(11.0, scale))
                                        .text_color(pal.text_muted)
                                        .truncate()
                                        .child(full_path_str),
                                ),
                        ),
                )
                .child(stream_row)
                .into_any_element()
        } else {
            div()
                .p(scaled_px(18.0, scale))
                .child(
                    div()
                        .id("step1-empty-drop")
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|this, _, _, cx| this.pick_reference_file(false, cx)))
                        .p(scaled_px(20.0, scale))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.well)
                        .hover(|s| s.bg(pal.surface_alt))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(scaled_px(6.0, scale))
                        .child(lucide_icon(IconName::Film, 24.0 * scale, step1_color))
                        .child(
                            div()
                                .text_size(scaled_px(13.0, scale))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.text_primary)
                                .child("Drop a Main Movie (.mkv, .mp4, .m2ts) or Movie Folder anywhere"),
                        )
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_muted)
                                .child("Or click here / 'Choose Movie...' above to browse"),
                        ),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .rounded(px(10.0))
            .border_1()
            .border_color(if has_ref { step1_color } else { pal.border })
            .bg(pal.surface)
            .child(header)
            .child(body)
    }

    fn render_step2_card(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total_tracks = self.model.explicit_ads.len();
        let has_ads = total_tracks > 0;
        let step2_color = pal.success;

        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(scaled_px(8.0, scale))
            .px(scaled_px(16.0, scale))
            .py(scaled_px(10.0, scale))
            .rounded_t(px(9.0))
            .bg(step2_color.opacity(if pal.dark { 0.16 } else { 0.08 }))
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(scaled_px(8.0, scale))
                    .child(badge_pill("STEP 2", step2_color, gpui_kit::white(), scale))
                    .child(
                        div()
                            .text_size(scaled_px(14.0, scale))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.text_primary)
                            .child(format!("Audio Tracks to Sync ({})", total_tracks)),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .text_color(pal.text_muted)
                            .child("-- AD / narration tracks (.mp3, .m4a, .flac, .wav)"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .when(has_ads, |d| {
                        d.child(action_btn(
                            "step2-clear",
                            "Clear All",
                            Some(IconName::Trash),
                            BtnKind::Ghost,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.explicit_ads.clear();
                                this.model.update_staging_status();
                                cx.notify();
                            }),
                        ))
                    })
                    .child(action_btn(
                        "step2-add",
                        "Add Audio Tracks...",
                        Some(IconName::Plus),
                        BtnKind::Secondary,
                        false,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| this.pick_ad_files(cx)),
                    )),
            );

        let movie_stem_preview = self
            .model
            .explicit_ref
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .filter(|s| {
                !matches!(
                    s.to_ascii_lowercase().as_str(),
                    "source" | "tosync" | "desktop"
                )
            })
            .unwrap_or("Movie");
        let mkv_stem_preview = self
            .model
            .explicit_ref
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or(movie_stem_preview);

        let body = if !has_ads {
            div()
                .p(scaled_px(18.0, scale))
                .child(
                    div()
                        .id("step2-empty-drop")
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|this, _, _, cx| this.pick_ad_files(cx)))
                        .p(scaled_px(20.0, scale))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.well)
                        .hover(|s| s.bg(pal.surface_alt))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(scaled_px(6.0, scale))
                        .child(lucide_icon(IconName::AudioLines, 24.0 * scale, step2_color))
                        .child(
                            div()
                                .text_size(scaled_px(13.0, scale))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.text_primary)
                                .child("Drop Audio Description files (.mp3, .m4a, .flac, .wav) anywhere"),
                        )
                        .child(
                            div()
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_muted)
                                .child("You can stage multiple tracks, rename their output labels, and reorder them"),
                        ),
                )
                .into_any_element()
        } else {
            let ads_snapshot = self.model.explicit_ads.clone();
            let tag_inputs: Vec<(String, String, u32)> = ads_snapshot
                .iter()
                .map(|(lbl, p)| {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    let ch = admaster::config::AppConfig::infer_channel_hint_from_name(lbl, &stem);
                    (lbl.clone(), stem, ch)
                })
                .collect();
            let mkv_tag_previews = self
                .model
                .config
                .resolve_ad_mkv_track_names_with_channels(&tag_inputs);
            let mut list = div()
                .p(scaled_px(14.0, scale))
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale));
            for (idx, (lbl, path)) in ads_snapshot.iter().enumerate() {
                let mkv_tag = mkv_tag_previews
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| "AD, Stereo".to_string());
                let save_preview = self.model.config.format_ad_filename(
                    movie_stem_preview,
                    mkv_stem_preview,
                    lbl.trim(),
                    total_tracks,
                    "Stereo",
                    "corr",
                    false,
                    "",
                );
                let src_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("audio")
                    .to_string();
                let ext_badge = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("AUD")
                    .to_ascii_uppercase();
                let label_input = self
                    .ad_label_inputs
                    .get(idx)
                    .map(|(_, ent, _)| ent.clone());

                list = list.child(
                    div()
                        .p(scaled_px(10.0, scale))
                        .rounded(px(8.0))
                        .bg(pal.well)
                        .border_1()
                        .border_color(pal.border)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(scaled_px(10.0, scale))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(scaled_px(8.0, scale))
                                .min_w(scaled_px(220.0, scale))
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(scaled_px(12.0, scale))
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(pal.text_muted)
                                        .child(format!("#{}", idx + 1)),
                                )
                                .child(badge_pill(ext_badge, step2_color, gpui_kit::white(), scale))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(scaled_px(2.0, scale))
                                        .min_w_0()
                                        .flex_1()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(scaled_px(6.0, scale))
                                                .child(
                                                    div()
                                                        .text_size(scaled_px(12.5, scale))
                                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                                        .text_color(pal.text_primary)
                                                        .truncate()
                                                        .child(src_name),
                                                )
                                                .child(badge_pill(
                                                    format!("MKV: {}", mkv_tag),
                                                    pal.accent.opacity(0.14),
                                                    pal.accent,
                                                    scale,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .font_family(self.model.config.log_font_family.clone())
                                                .text_size(scaled_px(11.0, scale))
                                                .text_color(pal.text_muted)
                                                .truncate()
                                                .child(format!("Saves as: {}", save_preview)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(scaled_px(6.0, scale))
                                .when_some(label_input, |d, ent| {
                                    d.child(
                                        div()
                                            .text_size(scaled_px(11.5, scale))
                                            .text_color(pal.text_muted)
                                            .child("Output Label:"),
                                    )
                                    .child(
                                        div()
                                            .w(scaled_px(160.0, scale))
                                            .child(Input::new(&ent)),
                                    )
                                })
                                .when(total_tracks > 1, |d| {
                                    d.child(action_btn(
                                        ("ad-up", idx),
                                        "Up",
                                        None,
                                        BtnKind::Secondary,
                                        idx == 0,
                                        pal,
                                        scale,
                                        cx.listener(move |this, _, _, cx| {
                                            if idx > 0 {
                                                this.model.swap_ad_tracks(idx, idx - 1);
                                                cx.notify();
                                            }
                                        }),
                                    ))
                                    .child(action_btn(
                                        ("ad-dn", idx),
                                        "Down",
                                        None,
                                        BtnKind::Secondary,
                                        idx + 1 >= total_tracks,
                                        pal,
                                        scale,
                                        cx.listener(move |this, _, _, cx| {
                                            this.model.swap_ad_tracks(idx, idx + 1);
                                            cx.notify();
                                        }),
                                    ))
                                })
                                .child(action_btn(
                                    ("ad-rm", idx),
                                    "Remove",
                                    Some(IconName::Trash),
                                    BtnKind::Ghost,
                                    false,
                                    pal,
                                    scale,
                                    cx.listener(move |this, _, _, cx| {
                                        this.model.remove_ad_at(idx);
                                        cx.notify();
                                    }),
                                )),
                        ),
                );
            }
            list.into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .rounded(px(10.0))
            .border_1()
            .border_color(if has_ads { step2_color } else { pal.border })
            .bg(pal.surface)
            .child(header)
            .child(body)
    }

    fn render_launch_bar(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let can_start = self.model.can_start();
        let summary = match (&self.model.explicit_ref, self.model.explicit_ads.len()) {
            (Some(r), n) if n > 0 => {
                let t_word = if n == 1 {
                    "1 audio track".to_string()
                } else {
                    format!("{} audio tracks", n)
                };
                format!(
                    "Ready to sync {} to \"{}\"",
                    t_word,
                    r.file_name().and_then(|s| s.to_str()).unwrap_or("Movie")
                )
            }
            (Some(r), 0) if self.model.config.convert_main => format!(
                "Ready to convert movie audio from \"{}\" (or add audio tracks in Step 2 above)",
                r.file_name().and_then(|s| s.to_str()).unwrap_or("Movie")
            ),
            (Some(_), 0) => {
                "Step 1 complete -- now drop or add at least one audio track (.mp3, .m4a, .flac) in Step 2 above."
                    .to_string()
            }
            (None, n) if n > 0 => {
                let t_word = if n == 1 {
                    "1 audio track".to_string()
                } else {
                    format!("{} audio tracks", n)
                };
                format!(
                    "{} added -- now drop or choose your Main Movie file (.mkv, .mp4) in Step 1 above.",
                    t_word
                )
            }
            _ => {
                "Drop a Main Movie file (.mkv) and Audio Tracks (.mp3, .m4a, .flac) above to get started."
                    .to_string()
            }
        };

        let btn_text = if self.model.explicit_ads.len() > 1 {
            format!("Start Sync ({} Tracks)", self.model.explicit_ads.len())
        } else if self.model.explicit_ads.len() == 1 {
            "Start Sync (1 Track)".to_string()
        } else {
            "Start Sync".to_string()
        };

        let has_anything_staged =
            self.model.explicit_ref.is_some() || !self.model.explicit_ads.is_empty();

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(scaled_px(12.0, scale))
            .w_full()
            .px(scaled_px(18.0, scale))
            .py(scaled_px(10.0, scale))
            .rounded(px(10.0))
            .border_1()
            .border_color(if can_start { pal.success } else { pal.border })
            .bg(pal.surface)
            .child(
                div()
                    .text_size(scaled_px(13.0, scale))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(if can_start {
                        pal.success
                    } else {
                        pal.text_muted
                    })
                    .child(summary),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(8.0, scale))
                    .when(has_anything_staged, |d| {
                        d.child(action_btn(
                            "studio-start-over",
                            "Start Over",
                            Some(IconName::RefreshCw),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.clear_staging();
                                cx.notify();
                            }),
                        ))
                    })
                    .child(action_btn(
                        "studio-start-sync",
                        btn_text,
                        Some(IconName::Play),
                        BtnKind::Primary,
                        !can_start,
                        pal,
                        scale * 1.05,
                        cx.listener(|this, _, _, cx| {
                            this.start_sync_with_announce(cx);
                        }),
                    )),
            )
    }

    fn render_studio_active_header(
        &mut self,
        pal: &AdPalette,
        bp: Breakpoint,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_running = self.model.is_running;
        let log_count = self.model.console_lines.len();
        let primary_tab_lbl = if is_running {
            let snap = self.model.progress_snapshot();
            format!("Live Progress ({}%)", snap.overall_pct)
        } else {
            let n_tracks: usize = self.model.reports.iter().map(|r| r.ad_results.len()).sum();
            if n_tracks > 0 {
                format!("Sync Report ({})", n_tracks)
            } else {
                "Sync Report".to_string()
            }
        };
        let log_tab_lbl = if log_count > 0 {
            format!("Text Log ({})", log_count)
        } else {
            "Text Log".to_string()
        };
        let out_dir = self.model.current_report().map(|r| r.out_dir.clone());
        let copy_ok = self.is_copied("log-all");

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(scaled_px(8.0, scale))
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .child(toggle_pill(
                        "rep-tab-visual",
                        primary_tab_lbl,
                        self.model.results_tab == ResultsTab::VisualInspector,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.results_tab = ResultsTab::VisualInspector;
                            cx.notify();
                        }),
                    ))
                    .when(bp != Breakpoint::Wide, |d| {
                        d.child(toggle_pill(
                            "rep-tab-log",
                            log_tab_lbl,
                            self.model.results_tab == ResultsTab::TextLog,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.results_tab = ResultsTab::TextLog;
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .when(!is_running, |d| {
                        d.child(action_btn(
                            "rep-edit-rerun",
                            "Edit & Re-run",
                            Some(IconName::ArrowLeft),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.return_to_setup_keeping_staged();
                                cx.notify();
                            }),
                        ))
                        .child(action_btn(
                            "rep-new-sync",
                            "Start Over",
                            Some(IconName::RefreshCw),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.model.clear_staging();
                                cx.notify();
                            }),
                        ))
                    })
                    .when_some(
                        if !is_running { out_dir } else { None },
                        |d, od| {
                            d.child(action_btn(
                                "rep-open-outdir",
                                "Open Output Folder",
                                Some(IconName::ExternalLink),
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                move |_, _, _| open_folder_in_file_manager(&od),
                            ))
                        },
                    )
                    .when(!self.model.console_log.is_empty(), |d| {
                        d.child(action_btn(
                            "rep-copy-log",
                            if copy_ok { "Copied!" } else { "Copy Log" },
                            Some(IconName::Copy),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                let all = this.model.console_log.clone();
                                this.copy_to_clipboard("log-all", all, cx);
                            }),
                        ))
                    }),
            )
    }

    fn render_studio_running(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = self.model.progress_snapshot();
        let show_eta = self.model.show_eta;
        let ov_time = if show_eta {
            snap.overall_eta
                .map(|s| format!("ETA: {}", format_human_duration(s)))
                .unwrap_or_else(|| format!("Elapsed: {}", format_human_duration(snap.overall_elapsed)))
        } else {
            format!("Elapsed: {}", format_human_duration(snap.overall_elapsed))
        };
        let tk_time = if show_eta {
            snap.task_eta
                .map(|s| format!("ETA: {}", format_human_duration(s)))
                .unwrap_or_else(|| format!("Elapsed: {}", format_human_duration(snap.task_elapsed)))
        } else {
            format!("Elapsed: {}", format_human_duration(snap.task_elapsed))
        };

        let ov_lbl = if self.model.overall_label.is_empty() {
            "Synchronizing...".to_string()
        } else {
            self.model.overall_label.clone()
        };
        let tk_lbl = if self.model.current_step_label.is_empty() {
            "Working...".to_string()
        } else {
            self.model.current_step_label.clone()
        };

        let active_idx = self.model.active_stage_index;
        let stage_elapsed = self.model.stage_elapsed_secs;
        let stage_started = self.model.stage_started_at;
        let mut timeline = div().flex().flex_wrap().gap(scaled_px(8.0, scale));
        for idx in 0..4 {
            let done = idx < active_idx;
            let active = idx == active_idx;
            let c = if done {
                pal.success
            } else if active {
                pal.accent
            } else {
                pal.text_muted
            };
            let dur_txt = if let Some(s) = stage_elapsed[idx] {
                format_human_duration(s)
            } else if active {
                stage_started[idx]
                    .map(|t| format_human_duration(t.elapsed().as_secs_f64()))
                    .unwrap_or_else(|| "...".to_string())
            } else {
                "Waiting".to_string()
            };
            timeline = timeline.child(
                div()
                    .flex_1()
                    .min_w(scaled_px(140.0, scale))
                    .p(scaled_px(10.0, scale))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(if active { pal.accent } else { pal.border })
                    .bg(if active {
                        pal.accent.opacity(0.12)
                    } else {
                        pal.surface_alt
                    })
                    .flex()
                    .flex_col()
                    .gap(scaled_px(3.0, scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(scaled_px(11.0, scale))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(c)
                                    .child(format!("STAGE {}", idx + 1)),
                            )
                            .child(lucide_icon(
                                if done {
                                    IconName::CircleCheck
                                } else if active {
                                    IconName::Activity
                                } else {
                                    IconName::Clock
                                },
                                14.0 * scale,
                                c,
                            )),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(12.5, scale))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.text_primary)
                            .child(stage_studio_title(idx)),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(11.0, scale))
                            .text_color(pal.text_muted)
                            .child(dur_txt),
                    ),
            );
        }

        let tracks = self.model.live_tracks.clone();
        let mut tracks_col = div().flex().flex_col().gap(scaled_px(6.0, scale));
        for tr in tracks {
            let color = if tr.done { pal.success } else { pal.accent };
            tracks_col = tracks_col.child(
                div()
                    .p(scaled_px(10.0, scale))
                    .rounded(px(8.0))
                    .bg(pal.surface_alt)
                    .border_1()
                    .border_color(pal.border)
                    .flex()
                    .flex_col()
                    .gap(scaled_px(4.0, scale))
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
                                    .child(format!("{} ({})", tr.name, tr.filename)),
                            )
                            .child(
                                div()
                                    .text_size(scaled_px(11.5, scale))
                                    .text_color(color)
                                    .child(format!(
                                        "{}% -- {}",
                                        (tr.fraction * 100.0).round() as u32,
                                        tr.note
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(scaled_px(6.0, scale))
                            .rounded(px(999.0))
                            .bg(pal.well)
                            .overflow_hidden()
                            .child(div().h_full().w(gpui_kit::relative(tr.fraction)).bg(color)),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(scaled_px(12.0, scale))
            .child(section_card(
                pal,
                scale,
                if self.model.live_movie_title.is_empty() {
                    "Sync in Progress".to_string()
                } else {
                    self.model.live_movie_title.clone()
                },
                format!("{}  {}", self.model.live_ref_filename, self.model.live_ref_summary),
                div()
                    .flex()
                    .flex_col()
                    .gap(scaled_px(12.0, scale))
                    .child(timeline)
                    .child(progress_bar_row(
                        "toggle-ov-timer",
                        "OVERALL",
                        &ov_lbl,
                        snap.overall_fraction,
                        snap.overall_pct,
                        &ov_time,
                        pal.accent,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.show_eta = !this.model.show_eta;
                            cx.notify();
                        }),
                    ))
                    .child(progress_bar_row(
                        "toggle-tk-timer",
                        "TASK",
                        &tk_lbl,
                        snap.task_fraction,
                        snap.task_pct,
                        &tk_time,
                        pal.success,
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            this.model.show_eta = !this.model.show_eta;
                            cx.notify();
                        }),
                    ))
                    .child(
                        div().flex().justify_end().child(action_btn(
                            "studio-cancel-sync",
                            "Cancel Sync",
                            Some(IconName::Square),
                            BtnKind::Danger,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, _, cx| {
                                this.cancel_with_blind_confirm(cx);
                            }),
                        )),
                    )
                    .into_any_element(),
            ))
            .when(!self.model.live_tracks.is_empty(), |d| {
                d.child(section_card(
                    pal,
                    scale,
                    "Track Pipeline Status",
                    "Per-track acoustic alignment and encode progress.",
                    tracks_col.into_any_element(),
                ))
            })
    }

    fn render_studio_reports(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rep = match self.model.current_report() {
            Some(r) => r.clone(),
            None => return div().into_any_element(),
        };

        let mut body = div().flex().flex_col().gap(scaled_px(12.0, scale));

        if self.model.reports.len() > 1 {
            let mut mrow = div().flex().flex_wrap().gap(scaled_px(6.0, scale));
            for (mi, mr) in self.model.reports.iter().enumerate() {
                mrow = mrow.child(toggle_pill(
                    ("mov-tab", mi),
                    mr.base_title.clone(),
                    mi == self.model.selected_movie_idx.min(self.model.reports.len() - 1),
                    pal,
                    scale,
                    cx.listener(move |this, _, _, cx| {
                        this.model.selected_movie_idx = mi;
                        this.model.selected_ad_idx = 0;
                        this.chart_hover_frac = None;
                        cx.notify();
                    }),
                ));
            }
            body = body.child(mrow);
        }

        if let Some(ad) = self.model.current_ad_result().cloned() {
            if rep.ad_results.len() > 1 {
                let mut trow = div().flex().flex_wrap().gap(scaled_px(6.0, scale));
                for (ai, atr) in rep.ad_results.iter().enumerate() {
                    trow = trow.child(toggle_pill(
                        ("ad-tab", ai),
                        atr.name.clone(),
                        ai == self.model.selected_ad_idx.min(rep.ad_results.len() - 1),
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.model.selected_ad_idx = ai;
                            this.chart_hover_frac = None;
                            cx.notify();
                        }),
                    ));
                }
                body = body.child(trow);
            }

            let story = build_track_story(&ad);
            let tier_color = if ad.confidence >= 0.60 {
                pal.success
            } else if ad.confidence >= 0.35 {
                pal.warning
            } else {
                pal.error
            };

            // Verdict Banner
            body = body.child(
                div()
                    .p(scaled_px(16.0, scale))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(tier_color.opacity(0.6))
                    .bg(pal.surface)
                    .flex()
                    .flex_col()
                    .gap(scaled_px(6.0, scale))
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
                                    .items_center()
                                    .gap(scaled_px(8.0, scale))
                                    .child(lucide_icon(
                                        if ad.confidence >= 0.35 {
                                            IconName::CircleCheck
                                        } else {
                                            IconName::TriangleAlert
                                        },
                                        20.0 * scale,
                                        tier_color,
                                    ))
                                    .child(
                                        div()
                                            .text_size(scaled_px(16.0, scale))
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(pal.text_primary)
                                            .child(story.headline),
                                    ),
                            )
                            .child(badge_pill(
                                story.badge,
                                tier_color.opacity(0.18),
                                tier_color,
                                scale,
                            )),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(13.0, scale))
                            .text_color(pal.text_secondary)
                            .child(story.lead),
                    )
                    .child(
                        div()
                            .text_size(scaled_px(12.0, scale))
                            .text_color(pal.text_muted)
                            .child(story.detail),
                    ),
            );

            // Responsive 4-card sync checklist
            let method_val = if ad.method == "warp" {
                "Viterbi + PCHIP Warp"
            } else {
                "Global Cross-Corr"
            };
            let speed_val = if ad.is_pal {
                "PAL -> 23.976fps"
            } else {
                "Native 1.0x"
            };
            let cuts_val = if ad.warp_cuts.len() <= 1 {
                "Continuous (1 seg)".to_string()
            } else {
                format!("{} Segments", ad.warp_cuts.len())
            };
            let gaps_val = if ad.filled_gaps.is_empty() {
                "0 Gaps Filled".to_string()
            } else {
                format!("{} Scene(s) Filled", ad.filled_gaps.len())
            };

            let cards = [
                ("Sync Engine", method_val.to_string(), IconName::GitBranch, pal.accent),
                ("Playback Speed", speed_val.to_string(), IconName::Gauge, pal.success),
                ("Timeline Cuts", cuts_val, IconName::Scissors, pal.accent_hover),
                ("Missing Scenes", gaps_val, IconName::Puzzle, pal.warning),
            ];
            let mut grid = div().flex().flex_wrap().gap(scaled_px(10.0, scale));
            for (lbl, val, ic, c) in cards {
                grid = grid.child(
                    div()
                        .flex_1()
                        .min_w(scaled_px(180.0, scale))
                        .p(scaled_px(12.0, scale))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.surface)
                        .flex()
                        .items_center()
                        .gap(scaled_px(10.0, scale))
                        .child(lucide_icon(ic, 20.0 * scale, c))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(scaled_px(11.0, scale))
                                        .text_color(pal.text_muted)
                                        .child(lbl),
                                )
                                .child(
                                    div()
                                        .text_size(scaled_px(13.0, scale))
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(pal.text_primary)
                                        .child(val),
                                ),
                        ),
                );
            }
            body = body.child(grid);

            // Linked interactive hover callback for Movie Structure Map + Alignment Curve
            let view_handle = cx.entity().clone();
            let hover_cb: HoverCallback = Rc::new(move |val, _, cx| {
                view_handle.update(cx, |this, cx| {
                    if this.chart_hover_frac != val {
                        this.chart_hover_frac = val;
                        cx.notify();
                    }
                });
            });

            body = body.child(section_card(
                pal,
                scale,
                "Timeline & Acoustic Alignment Inspector",
                "Hover over either chart to inspect offsets, anchor confidence, and filled gaps.",
                div()
                    .flex()
                    .flex_col()
                    .gap(scaled_px(14.0, scale))
                    .child(render_filmstrip_map(
                        &ad,
                        rep.target_duration,
                        self.chart_hover_frac,
                        self.filmstrip_bounds.clone(),
                        hover_cb.clone(),
                        pal,
                        scale,
                    ))
                    .child(render_offset_curve_card(
                        &ad,
                        rep.target_duration,
                        self.chart_hover_frac,
                        self.curve_bounds.clone(),
                        hover_cb,
                        pal,
                        scale,
                    ))
                    .into_any_element(),
            ));

            // Spot-check chronological list with clickable timestamp badge, 8s in-app audio
            // preview (synced AD and Movie reference A/B), and technical sub-line
            let spots = build_spot_check_items(&ad, rep.target_duration);
            if !spots.is_empty() {
                let ad_preview_path = ad
                    .deliverables
                    .first()
                    .filter(|p| p.exists())
                    .cloned();
                let movie_preview_path = if rep.ref_path.exists() {
                    Some(rep.ref_path.clone())
                } else {
                    None
                };
                let movie_stream_sel = {
                    let s = self.model.config.ref_stream.trim();
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    }
                };
                let all_text = spots
                    .iter()
                    .map(|s| format!("{} [{}] {} ({})", s.timestamp, s.badge, s.summary, s.tooltip))
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut rows = div().flex().flex_col().gap(scaled_px(6.0, scale));
                for (si, sp) in spots.iter().enumerate() {
                    let b_col = match sp.badge_kind {
                        0 => pal.warning,
                        2 => pal.accent,
                        _ => pal.text_muted,
                    };
                    let ts_copy = sp.timestamp.clone();
                    let ts_copy2 = sp.timestamp.clone();
                    let tag_key = format!("spot-{}", si);
                    let is_copied = self.is_copied(&tag_key);
                    let ad_play_tag = format!("spot-ad-{}-{}", self.model.selected_ad_idx, si);
                    let mv_play_tag = format!("spot-mv-{}-{}", self.model.selected_ad_idx, si);
                    let ad_playing = self.is_spot_preview_playing(&ad_play_tag);
                    let mv_playing = self.is_spot_preview_playing(&mv_play_tag);
                    let sp_time = sp.time_sec;

                    let mut controls = div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(4.0, scale));
                    if let Some(ad_p) = ad_preview_path.clone() {
                        let tag = ad_play_tag.clone();
                        controls = controls.child(action_btn(
                            ("play-spot-ad", si),
                            if ad_playing { "Stop" } else { "Play AD" },
                            Some(if ad_playing {
                                IconName::Square
                            } else {
                                IconName::Play
                            }),
                            if ad_playing {
                                BtnKind::Danger
                            } else {
                                BtnKind::Secondary
                            },
                            false,
                            pal,
                            scale,
                            cx.listener(move |this, _, _, cx| {
                                this.toggle_spot_preview(
                                    tag.clone(),
                                    ad_p.clone(),
                                    None,
                                    sp_time,
                                    cx,
                                );
                            }),
                        ));
                    }
                    if let Some(mv_p) = movie_preview_path.clone() {
                        let tag = mv_play_tag.clone();
                        let sel = movie_stream_sel.clone();
                        controls = controls.child(action_btn(
                            ("play-spot-mv", si),
                            if mv_playing { "Stop" } else { "Movie" },
                            Some(if mv_playing {
                                IconName::Square
                            } else {
                                IconName::Film
                            }),
                            if mv_playing {
                                BtnKind::Danger
                            } else {
                                BtnKind::Ghost
                            },
                            false,
                            pal,
                            scale,
                            cx.listener(move |this, _, _, cx| {
                                this.toggle_spot_preview(
                                    tag.clone(),
                                    mv_p.clone(),
                                    sel.clone(),
                                    sp_time,
                                    cx,
                                );
                            }),
                        ));
                    }
                    controls = controls.child(action_btn(
                        ("copy-spot", si),
                        if is_copied { "Copied!" } else { "Copy" },
                        Some(IconName::Copy),
                        BtnKind::Ghost,
                        false,
                        pal,
                        scale,
                        cx.listener(move |this, _, _, cx| {
                            this.copy_to_clipboard(
                                &format!("spot-{}", si),
                                ts_copy.clone(),
                                cx,
                            );
                        }),
                    ));

                    rows = rows.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(scaled_px(8.0, scale))
                            .p(scaled_px(9.0, scale))
                            .rounded(px(6.0))
                            .bg(pal.surface_alt)
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap(scaled_px(8.0, scale))
                                    .min_w_0()
                                    .flex_1()
                                    .child(action_btn(
                                        ("copy-spot-ts", si),
                                        sp.timestamp.clone(),
                                        None,
                                        BtnKind::Secondary,
                                        false,
                                        pal,
                                        scale,
                                        cx.listener(move |this, _, _, cx| {
                                            this.copy_to_clipboard(
                                                &format!("spot-{}", si),
                                                ts_copy2.clone(),
                                                cx,
                                            );
                                        }),
                                    ))
                                    .child(badge_pill(sp.badge, b_col.opacity(0.18), b_col, scale))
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
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(pal.text_primary)
                                                    .child(sp.summary.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(scaled_px(11.0, scale))
                                                    .text_color(pal.text_muted)
                                                    .child(sp.tooltip.clone()),
                                            ),
                                    ),
                            )
                            .child(controls),
                    );
                }

                let copy_all_copied = self.is_copied("spot-all");
                body = body.child(section_card(
                    pal,
                    scale,
                    format!("Times to Spot-Check ({})", spots.len()),
                    "Play an 8-second AD or Movie clip right around any cut/gap, or click a timestamp to copy it.",
                    div()
                        .flex()
                        .flex_col()
                        .gap(scaled_px(8.0, scale))
                        .child(rows)
                        .child(
                            div().flex().justify_end().child(action_btn(
                                "copy-all-spots",
                                if copy_all_copied {
                                    "Copied List!"
                                } else {
                                    "Copy List"
                                },
                                Some(IconName::Copy),
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.copy_to_clipboard("spot-all", all_text.clone(), cx);
                                }),
                            )),
                        )
                        .into_any_element(),
                ));
            }
        }

        // Output Files Ready
        let outputs = collect_output_items(&rep);
        let mut out_rows = div().flex().flex_col().gap(scaled_px(6.0, scale));
        for (oi, item) in outputs.iter().enumerate() {
            let p_rev = item.path.clone();
            let fname = item
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Output")
                .to_string();
            out_rows = out_rows.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(scaled_px(8.0, scale))
                    .p(scaled_px(9.0, scale))
                    .rounded(px(7.0))
                    .bg(pal.surface_alt)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(8.0, scale))
                            .min_w_0()
                            .flex_1()
                            .child(badge_pill(
                                item.tag,
                                pal.accent.opacity(0.16),
                                pal.accent,
                                scale,
                            ))
                            .child(
                                div()
                                    .text_size(scaled_px(12.5, scale))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(pal.text_primary)
                                    .truncate()
                                    .child(fname),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(8.0, scale))
                            .child(
                                div()
                                    .text_size(scaled_px(11.5, scale))
                                    .text_color(pal.text_muted)
                                    .child(item.size_label.clone()),
                            )
                            .child(action_btn(
                                ("reveal-out", oi),
                                "Reveal",
                                Some(IconName::FolderSearch),
                                BtnKind::Secondary,
                                false,
                                pal,
                                scale,
                                move |_, _, _| reveal_in_file_manager(&p_rev),
                            )),
                    ),
            );
        }

        let out_dir = rep.out_dir.clone();
        body = body.child(section_card(
            pal,
            scale,
            format!("Output Files Ready ({})", outputs.len()),
            format!("Saved in {}", out_dir.display()),
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(8.0, scale))
                .child(out_rows)
                .child(div().flex().justify_end().child(action_btn(
                    "open-output-folder",
                    "Open Output Folder",
                    Some(IconName::ExternalLink),
                    BtnKind::Primary,
                    false,
                    pal,
                    scale,
                    move |_, _, _| open_folder_in_file_manager(&out_dir),
                )))
                .into_any_element(),
        ));

        body.into_any_element()
    }

    pub fn render_log_card(
        &mut self,
        pal: &AdPalette,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let filtered = self.model.filtered_log_indices();
        let count = filtered.len();
        let text_col = pal.text_secondary;
        let ok_col = pal.success;
        let warn_col = pal.warning;
        let err_col = pal.error;
        let search_input = self.inputs.log_search.clone();
        let copy_ok = self.is_copied("log-all");
        let saved_log = self.model.current_report().and_then(|r| r.saved_log_path.clone());
        let has_search = !self.model.log_search.is_empty();
        let auto_follow = self.log_auto_follow;
        let log_font = self.model.config.log_font_family.clone();
        let log_font_sz = self.model.config.log_font_size.clamp(9.0, 20.0);
        let row_h = (log_font_sz + 7.5).max(16.0);
        let longest_filtered_idx = filtered
            .iter()
            .enumerate()
            .max_by_key(|(_, &line_idx)| self.model.console_lines[line_idx].chars().count())
            .map(|(pos, _)| pos);

        let list_elem = uniform_list(
            "studio-live-log",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                let mut rows = Vec::with_capacity(range.len());
                for r_idx in range {
                    let line_idx = filtered[r_idx];
                    let line = &this.model.console_lines[line_idx];
                    let col = if line.contains("[ERROR]") || line.contains("FAILED") {
                        err_col
                    } else if line.contains("[WARNING]") || line.contains("[FALLBACK]") {
                        warn_col
                    } else if line.contains("[OK]") || line.contains("[SUCCESS]") {
                        ok_col
                    } else {
                        text_col
                    };
                    let mut row = div()
                        .h(scaled_px(row_h, scale))
                        .pl(scaled_px(8.0, scale))
                        .pr(scaled_px(24.0, scale))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .text_size(scaled_px(log_font_sz, scale))
                        .text_color(col);
                    if !log_font.trim().is_empty()
                        && !log_font.eq_ignore_ascii_case("System Sans")
                    {
                        row = row.font_family(log_font.clone());
                    }
                    rows.push(row.child(if line.is_empty() {
                        " ".to_string()
                    } else {
                        line.clone()
                    }));
                }
                rows
            }),
        )
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(longest_filtered_idx)
        .track_scroll(&self.log_scroll_handle)
        .size_full()
        .pb(px(14.0))
        .pr(px(12.0));

        div()
            .flex()
            .flex_col()
            .size_full()
            .p(scaled_px(12.0, scale))
            .gap(scaled_px(8.0, scale))
            .rounded(px(10.0))
            .border_1()
            .border_color(pal.border)
            .bg(pal.surface)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(scaled_px(6.0, scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scaled_px(6.0, scale))
                            .child(lucide_icon(IconName::FileText, 15.0 * scale, pal.accent))
                            .child(
                                div()
                                    .text_size(scaled_px(13.0, scale))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(pal.text_primary)
                                    .child(format!("Text Log ({})", count)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(scaled_px(4.0, scale))
                            .child(toggle_pill(
                                "log-f-all",
                                "All",
                                self.model.log_filter == LogFilter::All,
                                pal,
                                scale,
                                cx.listener(|this, _, _, cx| {
                                    this.model.log_filter = LogFilter::All;
                                    cx.notify();
                                }),
                            ))
                            .child(toggle_pill(
                                "log-f-ok",
                                "Success",
                                self.model.log_filter == LogFilter::Success,
                                pal,
                                scale,
                                cx.listener(|this, _, _, cx| {
                                    this.model.log_filter = LogFilter::Success;
                                    cx.notify();
                                }),
                            ))
                            .child(toggle_pill(
                                "log-f-warn",
                                "Warnings",
                                self.model.log_filter == LogFilter::Warnings,
                                pal,
                                scale,
                                cx.listener(|this, _, _, cx| {
                                    this.model.log_filter = LogFilter::Warnings;
                                    cx.notify();
                                }),
                            ))
                            .child(toggle_pill(
                                "log-auto-follow",
                                "Auto-scroll",
                                auto_follow,
                                pal,
                                scale,
                                cx.listener(move |this, _, _, cx| {
                                    this.log_auto_follow = !this.log_auto_follow;
                                    if this.log_auto_follow && count > 0 {
                                        this.log_scroll_handle
                                            .scroll_to_item(count - 1, ScrollStrategy::Bottom);
                                    }
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scaled_px(6.0, scale))
                    .child(div().flex_1().child(Input::new(&search_input)))
                    .when(has_search, |d| {
                        d.child(action_btn(
                            "clear-log-search",
                            "Clear",
                            None,
                            BtnKind::Ghost,
                            false,
                            pal,
                            scale,
                            cx.listener(|this, _, window, cx| {
                                this.model.log_search.clear();
                                let ent = this.inputs.log_search.clone();
                                this.sync_input_from_config(&ent, String::new(), window, cx);
                                cx.notify();
                            }),
                        ))
                    })
                    .child(action_btn(
                        "copy-full-log",
                        if copy_ok { "Copied!" } else { "Copy" },
                        Some(IconName::Copy),
                        BtnKind::Secondary,
                        self.model.console_log.is_empty(),
                        pal,
                        scale,
                        cx.listener(|this, _, _, cx| {
                            let all = this.model.console_log.clone();
                            this.copy_to_clipboard("log-all", all, cx);
                        }),
                    ))
                    .when_some(saved_log, |d, lp| {
                        d.child(action_btn(
                            "reveal-saved-log",
                            "Reveal",
                            Some(IconName::FolderSearch),
                            BtnKind::Secondary,
                            false,
                            pal,
                            scale,
                            move |_, _, _| reveal_in_file_manager(&lp),
                        ))
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .w_full()
                    .rounded(px(6.0))
                    .bg(pal.well)
                    .border_1()
                    .border_color(pal.border)
                    .overflow_hidden()
                    .child(list_elem)
                    .child(
                        Scrollbar::new(&self.log_scroll_handle)
                            .id("studio-live-log-scrollbar")
                            .axis(ScrollbarAxis::Both)
                            .mode(ScrollbarMode::Always),
                    ),
            )
    }
}

fn deliv_toggle_chip(
    id: &'static str,
    label: &'static str,
    checked: bool,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let focus_border = pal.focus_ring;
    let fg = if checked {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(label)
        .aria_selected(checked)
        .focusable()
        .flex()
        .items_center()
        .gap(scaled_px(4.0, scale))
        .h(scaled_px(28.0, scale))
        .px(scaled_px(8.5, scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(if checked { pal.accent } else { pal.border })
        .bg(if checked {
            pal.accent.opacity(0.16)
        } else {
            pal.surface
        })
        .text_size(scaled_px(11.5, scale))
        .font_weight(if checked {
            gpui_kit::FontWeight::SEMIBOLD
        } else {
            gpui_kit::FontWeight::MEDIUM
        })
        .text_color(fg)
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.border_color(pal.accent))
        .focus_visible(move |s| s.border_3().border_color(focus_border))
        .on_click(on_click)
        .when(checked, |d| {
            d.child(lucide_icon(IconName::Check, 11.5 * scale, pal.accent))
        })
        .child(label)
        .into_any_element()
}
