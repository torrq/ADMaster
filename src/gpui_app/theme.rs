use admaster::config::{AppConfig, ThemeMode, UiMode};
use gpui_kit::component::theme::{Theme, ThemeMode as KitThemeMode};
use gpui_kit::{rgb, App, Hsla, Pixels, Window, px};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breakpoint {
    Compact, // < 900 px
    Regular, // 900 ..= 1400 px
    Wide,    // > 1400 px
}

impl Breakpoint {
    pub fn from_window(window: &Window) -> Self {
        let w: f32 = window.viewport_size().width.into();
        if w < 900.0 {
            Breakpoint::Compact
        } else if w <= 1400.0 {
            Breakpoint::Regular
        } else {
            Breakpoint::Wide
        }
    }
}

pub fn eff_scale(cfg: &AppConfig) -> f32 {
    // Slightly larger base typography (~1.07x) so default 100% scale reads comfortably.
    let base = if cfg.ui_mode == UiMode::Blind {
        cfg.ui_scale.max(1.5)
    } else {
        cfg.ui_scale.clamp(0.85, 4.0)
    };
    (base * 1.07).clamp(0.90, 4.2)
}

pub fn scaled_px(base: f32, scale: f32) -> Pixels {
    px((base * scale).round())
}

#[derive(Debug, Clone, Copy)]
pub struct AdPalette {
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_alt: Hsla,
    pub well: Hsla,
    pub border: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub focus_ring: Hsla,
    pub dark: bool,
    pub high_contrast: bool,
}

impl AdPalette {
    pub fn for_config(cfg: &AppConfig, window_dark: bool) -> Self {
        let dark = match cfg.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => window_dark,
        };
        let high_contrast = cfg.high_contrast || cfg.ui_mode == UiMode::Blind;
        if high_contrast {
            if dark {
                // WCAG AAA >= 7:1 High-Contrast Dark palette
                return Self {
                    bg: rgb(0x000000).into(),
                    surface: rgb(0x111111).into(),
                    surface_alt: rgb(0x1C1C1C).into(),
                    well: rgb(0x090909).into(),
                    border: rgb(0xFFFFFF).into(),
                    accent: rgb(0x38BDF8).into(),
                    accent_hover: rgb(0x7DD3FC).into(),
                    text_primary: rgb(0xFFFFFF).into(),
                    text_secondary: rgb(0xF1F5F9).into(),
                    text_muted: rgb(0xCBD5E1).into(),
                    success: rgb(0x4ADE80).into(),
                    warning: rgb(0xFACC15).into(),
                    error: rgb(0xF87171).into(),
                    focus_ring: rgb(0xFFE600).into(),
                    dark: true,
                    high_contrast: true,
                };
            } else {
                // WCAG AAA >= 7:1 High-Contrast Light palette
                return Self {
                    bg: rgb(0xFFFFFF).into(),
                    surface: rgb(0xF8FAFC).into(),
                    surface_alt: rgb(0xE2E8F0).into(),
                    well: rgb(0xF1F5F9).into(),
                    border: rgb(0x0F172A).into(),
                    accent: rgb(0x0369A1).into(),
                    accent_hover: rgb(0x075985).into(),
                    text_primary: rgb(0x000000).into(),
                    text_secondary: rgb(0x1E293B).into(),
                    text_muted: rgb(0x334155).into(),
                    success: rgb(0x15803D).into(),
                    warning: rgb(0xB45309).into(),
                    error: rgb(0xB91C1C).into(),
                    focus_ring: rgb(0x1D4ED8).into(),
                    dark: false,
                    high_contrast: true,
                };
            }
        }

        if dark {
            Self {
                bg: rgb(0x14171D).into(),
                surface: rgb(0x1B1F27).into(),
                surface_alt: rgb(0x232833).into(),
                well: rgb(0x111419).into(),
                border: rgb(0x303746).into(),
                accent: rgb(0x3B82F6).into(),
                accent_hover: rgb(0x60A5FA).into(),
                text_primary: rgb(0xEFF2F7).into(),
                text_secondary: rgb(0xC2CAD8).into(),
                text_muted: rgb(0x8893A8).into(),
                success: rgb(0x22C55E).into(),
                warning: rgb(0xF59E0B).into(),
                error: rgb(0xEF4444).into(),
                focus_ring: rgb(0x60A5FA).into(),
                dark: true,
                high_contrast: false,
            }
        } else {
            Self {
                bg: rgb(0xF4F6FA).into(),
                surface: rgb(0xFFFFFF).into(),
                surface_alt: rgb(0xEDF1F7).into(),
                well: rgb(0xE8EDF5).into(),
                border: rgb(0xCFD6E2).into(),
                accent: rgb(0x2563EB).into(),
                accent_hover: rgb(0x1D4ED8).into(),
                text_primary: rgb(0x161B24).into(),
                text_secondary: rgb(0x434D5E).into(),
                text_muted: rgb(0x6B7689).into(),
                success: rgb(0x15803D).into(),
                warning: rgb(0xB45309).into(),
                error: rgb(0xDC2626).into(),
                focus_ring: rgb(0x2563EB).into(),
                dark: false,
                high_contrast: false,
            }
        }
    }
}

pub fn sync_kit_theme(mode: ThemeMode, window: &mut Window, cx: &mut App) {
    let kit_mode = match mode {
        ThemeMode::Dark => KitThemeMode::Dark,
        ThemeMode::Light => KitThemeMode::Light,
        ThemeMode::System => {
            if matches!(
                window.appearance(),
                gpui_kit::WindowAppearance::Dark | gpui_kit::WindowAppearance::VibrantDark
            ) {
                KitThemeMode::Dark
            } else {
                KitThemeMode::Light
            }
        }
    };
    Theme::change(kit_mode, Some(window), cx);
}

pub fn window_is_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        gpui_kit::WindowAppearance::Dark | gpui_kit::WindowAppearance::VibrantDark
    )
}
