use super::assets::{fmt_wave_svg, lucide_icon};
use super::theme::{scaled_px, AdPalette};
use admaster::config::OutputFormat;
use gpui_kit::accesskit;
use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, rgb, AnyElement, App, ClickEvent, CursorStyle, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled, Window,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

fn secondary_hover_bg(pal: &AdPalette) -> Hsla {
    if pal.high_contrast {
        if pal.dark {
            rgb(0x263142).into()
        } else {
            rgb(0xCBD5E1).into()
        }
    } else {
        pal.border
    }
}

#[allow(clippy::too_many_arguments)]
pub fn action_btn(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<String>,
    icon: Option<IconName>,
    kind: BtnKind,
    disabled: bool,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label_str: String = label.into();
    let (bg, fg, border, hover_bg) = match kind {
        BtnKind::Primary => (
            if disabled { pal.surface_alt } else { pal.accent },
            if disabled { pal.text_muted } else { pal.text_primary.blend(gpui_kit::white()) },
            if disabled { pal.border } else { pal.accent },
            pal.accent_hover,
        ),
        BtnKind::Danger => (
            pal.error.opacity(if pal.dark { 0.22 } else { 0.14 }),
            pal.error,
            pal.error,
            pal.error.opacity(0.32),
        ),
        BtnKind::Secondary => (
            pal.surface_alt,
            pal.text_primary,
            pal.border,
            secondary_hover_bg(pal),
        ),
        BtnKind::Ghost => (gpui_kit::transparent_black(), pal.text_secondary, gpui_kit::transparent_black(), pal.surface_alt),
    };
    let fg = if kind == BtnKind::Primary && !disabled {
        if pal.high_contrast && pal.dark {
            gpui_kit::black()
        } else {
            gpui_kit::white()
        }
    } else {
        fg
    };
    let hover_border = if kind == BtnKind::Secondary && pal.high_contrast {
        pal.accent
    } else {
        border
    };

    let focus_border = pal.focus_ring;
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(label_str.clone())
        .when(!disabled, |d| d.focusable())
        .flex()
        .items_center()
        .justify_center()
        .gap(scaled_px(6.0, scale))
        .px(scaled_px(12.0, scale))
        .py(scaled_px(6.0, scale))
        .rounded(px(6.0))
        .border(px(if pal.high_contrast { 2.0 } else { 1.0 }))
        .border_color(border)
        .bg(bg)
        .text_size(scaled_px(12.5, scale))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(fg)
        .when(!disabled, |d| {
            d.cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                .focus_visible(move |s| s.border_3().border_color(focus_border))
                .on_click(on_click)
        })
        .when_some(icon, |d, ic| d.child(lucide_icon(ic, 15.0 * scale, fg)))
        .when(!label_str.is_empty(), |d| d.child(label_str))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn action_btn_with_tooltip(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<String>,
    tooltip_text: impl Into<String>,
    icon: Option<IconName>,
    kind: BtnKind,
    disabled: bool,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label_str: String = label.into();
    let tip_str: String = tooltip_text.into();
    let (bg, fg, border, hover_bg) = match kind {
        BtnKind::Primary => (
            if disabled { pal.surface_alt } else { pal.accent },
            if disabled { pal.text_muted } else { pal.text_primary.blend(gpui_kit::white()) },
            if disabled { pal.border } else { pal.accent },
            pal.accent_hover,
        ),
        BtnKind::Danger => (
            pal.error.opacity(if pal.dark { 0.22 } else { 0.14 }),
            pal.error,
            pal.error,
            pal.error.opacity(0.32),
        ),
        BtnKind::Secondary => (
            pal.surface_alt,
            pal.text_primary,
            pal.border,
            secondary_hover_bg(pal),
        ),
        BtnKind::Ghost => (
            gpui_kit::transparent_black(),
            pal.text_secondary,
            gpui_kit::transparent_black(),
            pal.surface_alt,
        ),
    };
    let fg = if kind == BtnKind::Primary && !disabled {
        if pal.high_contrast && pal.dark {
            gpui_kit::black()
        } else {
            gpui_kit::white()
        }
    } else {
        fg
    };
    let hover_border = if kind == BtnKind::Secondary && pal.high_contrast {
        pal.accent
    } else {
        border
    };

    let focus_border = pal.focus_ring;
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(format!("{}: {}", label_str, tip_str))
        .when(!disabled, |d| d.focusable())
        .flex()
        .items_center()
        .justify_center()
        .gap(scaled_px(6.0, scale))
        .px(scaled_px(10.0, scale))
        .py(scaled_px(5.0, scale))
        .rounded(px(6.0))
        .border(px(if pal.high_contrast { 2.0 } else { 1.0 }))
        .border_color(border)
        .bg(bg)
        .text_size(scaled_px(12.0, scale))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(fg)
        .when(!disabled, |d| {
            d.cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                .focus_visible(move |s| s.border_3().border_color(focus_border))
                .on_click(on_click)
        })
        .tooltip(move |window, cx| Tooltip::new(tip_str.clone()).build(window, cx))
        .when_some(icon, |d, ic| d.child(lucide_icon(ic, 14.0 * scale, fg)))
        .when(!label_str.is_empty(), |d| d.child(label_str))
        .into_any_element()
}

pub fn badge_pill(
    label: impl Into<String>,
    fill: Hsla,
    fg: Hsla,
    scale: f32,
) -> impl IntoElement {
    let text: String = label.into();
    div()
        .px(scaled_px(8.0, scale))
        .py(scaled_px(2.5, scale))
        .rounded(px(999.0))
        .bg(fill)
        .text_size(scaled_px(11.0, scale))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(text)
}

pub fn section_card(
    pal: &AdPalette,
    scale: f32,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    body: AnyElement,
) -> impl IntoElement {
    let t: String = title.into();
    let s: String = subtitle.into();
    div()
        .flex()
        .flex_col()
        .gap(scaled_px(10.0, scale))
        .p(scaled_px(14.0, scale))
        .rounded(px(10.0))
        .border(px(if pal.high_contrast { 2.0 } else { 1.0 }))
        .border_color(pal.border)
        .bg(pal.surface)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scaled_px(2.0, scale))
                .child(
                    div()
                        .text_size(scaled_px(13.5, scale))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(pal.text_primary)
                        .child(t),
                )
                .when(!s.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(scaled_px(11.5, scale))
                            .text_color(pal.text_muted)
                            .child(s),
                    )
                }),
        )
        .child(body)
}

pub fn progress_bar_row(
    id: impl Into<gpui_kit::ElementId>,
    tag: &str,
    label: &str,
    fraction: f32,
    pct: u32,
    time_text: &str,
    accent: Hsla,
    pal: &AdPalette,
    scale: f32,
    on_toggle_timer: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let frac = fraction.clamp(0.0, 1.0);
    let focus_border = pal.focus_ring;
    div()
        .flex()
        .flex_col()
        .gap(scaled_px(5.0, scale))
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(scaled_px(8.0, scale))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .min_w_0()
                        .flex_1()
                        .child(badge_pill(tag, accent.opacity(0.18), accent, scale))
                        .child(
                            div()
                                .text_size(scaled_px(12.5, scale))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(pal.text_primary)
                                .truncate()
                                .child(label.to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled_px(8.0, scale))
                        .flex_shrink_0()
                        .child(
                            div()
                                .id(id)
                                .role(accesskit::Role::Button)
                                .aria_label(format!("Timer {}, click to toggle Elapsed or ETA", time_text))
                                .focusable()
                                .px(scaled_px(8.0, scale))
                                .py(scaled_px(2.5, scale))
                                .rounded(px(5.0))
                                .border_1()
                                .border_color(pal.border)
                                .bg(pal.surface_alt)
                                .cursor(CursorStyle::PointingHand)
                                .focus_visible(move |s| s.border_3().border_color(focus_border))
                                .on_click(on_toggle_timer)
                                .text_size(scaled_px(11.5, scale))
                                .text_color(pal.text_secondary)
                                .child(time_text.to_string()),
                        )
                        .child(
                            div()
                                .w(scaled_px(42.0, scale))
                                .text_size(scaled_px(12.5, scale))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(pal.text_primary)
                                .child(format!("{}%", pct)),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .h(scaled_px(10.0, scale))
                .rounded(px(999.0))
                .bg(pal.well)
                .border_1()
                .border_color(pal.border)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(gpui_kit::relative(frac))
                        .rounded(px(999.0))
                        .bg(accent),
                ),
        )
}

pub fn toggle_pill(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<String>,
    selected: bool,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let text: String = label.into();
    let focus_border = pal.focus_ring;
    let bg = if selected { pal.accent } else { pal.surface_alt };
    let fg = if selected {
        if pal.high_contrast && pal.dark {
            gpui_kit::black()
        } else {
            gpui_kit::white()
        }
    } else {
        pal.text_primary
    };
    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(text.clone())
        .aria_selected(selected)
        .focusable()
        .px(scaled_px(10.0, scale))
        .py(scaled_px(4.5, scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(if selected { pal.accent } else { pal.border })
        .bg(bg)
        .text_size(scaled_px(11.5, scale))
        .font_weight(if selected {
            gpui_kit::FontWeight::BOLD
        } else {
            gpui_kit::FontWeight::MEDIUM
        })
        .text_color(fg)
        .cursor(CursorStyle::PointingHand)
        .focus_visible(move |s| s.border_3().border_color(focus_border))
        .on_click(on_click)
        .child(text)
}

pub fn format_accent_color(fmt: OutputFormat) -> Hsla {
    match fmt {
        OutputFormat::M4a => rgb(0x38bdf8).into(),
        OutputFormat::Wav => rgb(0x34d399).into(),
        OutputFormat::W64 => rgb(0x10b981).into(),
        OutputFormat::Flac => rgb(0x2dd4bf).into(),
        OutputFormat::Mp3 => rgb(0xa78bfa).into(),
        OutputFormat::Ac3 => rgb(0xfbbf24).into(),
        OutputFormat::Eac3 => rgb(0xfb923c).into(),
        OutputFormat::Opus => rgb(0xf472b6).into(),
    }
}

pub fn format_icon_square(fmt: OutputFormat, size_px: f32, pal: &AdPalette) -> AnyElement {
    let color = format_accent_color(fmt);
    let tag = fmt.short_name().to_ascii_uppercase();
    let corner = (size_px * 0.20).max(3.5);
    let banner_h = (size_px * 0.44).round().max(8.0);
    let wave_w = (size_px * 0.68).max(10.0);
    let wave_h = (size_px * 0.34).max(5.0);
    let font_sz = (size_px * if tag.len() >= 4 { 0.24 } else { 0.28 }).max(5.5);

    div()
        .w(px(size_px))
        .h(px(size_px))
        .flex_shrink_0()
        .rounded(px(corner))
        .border_1()
        .border_color(if pal.dark {
            pal.border
        } else {
            color.opacity(0.65)
        })
        .bg(pal.surface_alt)
        .overflow_hidden()
        .flex()
        .flex_col()
        .justify_between()
        .items_center()
        .child(
            div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(fmt_wave_svg(wave_w, wave_h, color)),
        )
        .child(
            div()
                .w_full()
                .h(px(banner_h))
                .rounded_b(px((corner - 1.0).max(2.0)))
                .bg(color)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(font_sz))
                .line_height(px(banner_h - 1.0))
                .font_weight(gpui_kit::FontWeight::EXTRA_BOLD)
                .text_color(rgb(0x080d14))
                .child(tag),
        )
        .into_any_element()
}

pub fn icon_util_btn(
    id: impl Into<gpui_kit::ElementId>,
    aria: impl Into<String>,
    label_opt: Option<&str>,
    icon: IconName,
    active: bool,
    pal: &AdPalette,
    scale: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let fg = if active {
        pal.accent
    } else {
        pal.text_secondary
    };
    let bg = if active {
        pal.accent.opacity(0.14)
    } else {
        gpui_kit::transparent_black()
    };
    let border = if active {
        pal.accent
    } else {
        gpui_kit::transparent_black()
    };
    let hover_bg = pal.surface_alt;
    let hover_border = pal.border;
    let focus_border = pal.focus_ring;

    div()
        .id(id)
        .role(accesskit::Role::Button)
        .aria_label(aria.into())
        .focusable()
        .flex()
        .items_center()
        .justify_center()
        .gap(scaled_px(5.0, scale))
        .h(scaled_px(28.0, scale))
        .when(label_opt.is_some(), |d| d.px(scaled_px(9.0, scale)))
        .when(label_opt.is_none(), |d| d.w(scaled_px(28.0, scale)))
        .rounded(px(6.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(scaled_px(12.0, scale))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .focus_visible(move |s| s.border_3().border_color(focus_border))
        .on_click(on_click)
        .child(lucide_icon(icon, 15.0 * scale, fg))
        .when_some(label_opt, |d, lbl| d.child(lbl.to_string()))
        .into_any_element()
}
