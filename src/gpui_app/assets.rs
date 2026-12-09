use gpui_kit::assets::{icon_assets, Assets as DefaultKitAssets, IconName};
use gpui_kit::{img, svg, AssetSource, Hsla, IntoElement, Result, SharedString, Styled, px};
use std::borrow::Cow;

pub const APP_ICON_SVG_PATH: &str = "admaster/icon.svg";
static APP_ICON_SVG_BYTES: &[u8] = include_bytes!("../../assets/icon.svg");
pub const APP_ICON_64_PATH: &str = "admaster/icon_64.png";
static APP_ICON_64_BYTES: &[u8] = include_bytes!("../../assets/icon_64.png");
pub const APP_ICON_128_PATH: &str = "admaster/icon_128.png";
static APP_ICON_128_BYTES: &[u8] = include_bytes!("../../assets/icon_128.png");
pub const APP_ICON_256_PATH: &str = "admaster/icon_256.png";
static APP_ICON_256_BYTES: &[u8] = include_bytes!("../../assets/icon_256.png");

pub const FMT_WAVE_SVG_PATH: &str = "admaster/fmt_wave.svg";
static FMT_WAVE_SVG_BYTES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 10" fill="none"><rect x="2" y="3" width="2.8" height="4.5" rx="1.4" fill="currentColor"/><rect x="7.5" y="1" width="2.8" height="8.5" rx="1.4" fill="currentColor"/><rect x="13" y="2" width="2.8" height="6.5" rx="1.4" fill="currentColor"/><rect x="18.5" y="3.5" width="2.8" height="3.5" rx="1.4" fill="currentColor"/></svg>"#;

icon_assets!(
    SelectedLucideAssets,
    [
        Accessibility,
        Activity,
        ArrowLeft,
        ArrowRight,
        AudioLines,
        Check,
        ChevronDown,
        ChevronRight,
        CircleCheck,
        CircleX,
        Clock,
        Copy,
        Download,
        ExternalLink,
        Eye,
        EyeOff,
        FileMusic,
        FilePlay,
        FileText,
        Film,
        Folder,
        FolderOpen,
        FolderSearch,
        Gauge,
        GitBranch,
        Info,
        LayoutGrid,
        Monitor,
        Moon,
        Play,
        Plus,
        Puzzle,
        RefreshCw,
        Scissors,
        Search,
        Settings,
        SlidersHorizontal,
        Sparkles,
        Square,
        Sun,
        Timer,
        Trash,
        TriangleAlert,
        Upload,
        Volume2,
        VolumeX,
        X,
    ]
);

#[derive(Clone, Copy, Debug, Default)]
pub struct AdmasterAssets;

impl AssetSource for AdmasterAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == APP_ICON_SVG_PATH {
            return Ok(Some(Cow::Borrowed(APP_ICON_SVG_BYTES)));
        }
        if path == APP_ICON_64_PATH {
            return Ok(Some(Cow::Borrowed(APP_ICON_64_BYTES)));
        }
        if path == APP_ICON_128_PATH {
            return Ok(Some(Cow::Borrowed(APP_ICON_128_BYTES)));
        }
        if path == APP_ICON_256_PATH {
            return Ok(Some(Cow::Borrowed(APP_ICON_256_BYTES)));
        }
        if path == FMT_WAVE_SVG_PATH {
            return Ok(Some(Cow::Borrowed(FMT_WAVE_SVG_BYTES)));
        }
        if let Some(bytes) = SelectedLucideAssets.load(path)? {
            return Ok(Some(bytes));
        }
        DefaultKitAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = Vec::new();
        for p in [
            APP_ICON_SVG_PATH,
            APP_ICON_64_PATH,
            APP_ICON_128_PATH,
            APP_ICON_256_PATH,
            FMT_WAVE_SVG_PATH,
        ] {
            if p.starts_with(path) {
                out.push(p.into());
            }
        }
        out.extend(SelectedLucideAssets.list(path)?);
        for item in DefaultKitAssets.list(path)? {
            if !out.contains(&item) {
                out.push(item);
            }
        }
        Ok(out)
    }
}

pub fn lucide_icon(name: IconName, size_px: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(name.path())
        .flex_shrink_0()
        .size(px(size_px))
        .text_color(color)
}

pub fn app_logo_svg(size_px: f32) -> impl IntoElement {
    // Select pre-filtered 2048px -> Lanczos-downsampled PNG close to the display pixel size
    // so GPU bilinear sampling stays razor-sharp at 1x-2x DPI without aliasing jagged edges.
    let asset = if size_px <= 40.0 {
        APP_ICON_64_PATH
    } else if size_px <= 72.0 {
        APP_ICON_128_PATH
    } else {
        APP_ICON_256_PATH
    };
    img(asset)
        .flex_shrink_0()
        .size(px(size_px))
}

pub fn fmt_wave_svg(width_px: f32, height_px: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(FMT_WAVE_SVG_PATH)
        .flex_shrink_0()
        .w(px(width_px))
        .h(px(height_px))
        .text_color(color)
}
