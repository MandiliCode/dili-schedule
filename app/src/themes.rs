//! Built-in and custom theme resolution, WCAG contrast helpers, and Konami code tracker.
//!
//! Rust is the single source of truth for all theme palettes (Default, Mica, OLED Black,
//! High Contrast, Retro Pixel, Windows accent tint, and `<data-dir>/themes/*.toml`), pushing
//! resolved colours and radii straight into Slint's `Theme` global.

use dili_platform::{WindowBackdrop, WindowChrome};
use dili_storage::{CustomTheme, ThemeMode, ThemeStyle, ThemeTokens};

use crate::colors::{Rgb, Rgba, best_on_color, contrast, nudge_contrast};

/// The 9 preset course colours in `CourseColor::ALL` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoursePalette {
    pub fill: [Rgb; 9],
    pub ink: [Rgb; 9],
    pub dot: [Rgb; 9],
}

/// A fully resolved theme ready to apply to Slint's `Theme` global and Windows DWM.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTheme {
    pub dark: bool,
    pub mica: bool,
    pub backdrop: WindowBackdrop,
    pub retro: bool,
    pub high_contrast: bool,
    pub oled: bool,

    // Surfaces
    pub bg: Rgba,
    /// Root `AppWindow` background (opaque `bg` for normal themes; translucent shell veil for Mica).
    pub window_bg: Rgba,
    pub sidebar: Rgba,
    pub divider: Rgba,
    pub surface: Rgba,
    pub card_edge: Rgba,
    pub surface_2: Rgba,
    pub track: Rgba,
    pub thumb: Rgba,
    pub field: Rgba,

    // Text
    pub text: Rgba,
    pub text_2: Rgba,
    pub muted: Rgba,
    pub faint: Rgba,

    // Lines
    pub line: Rgba,
    pub line_strong: Rgba,
    pub col_line: Rgba,
    pub today_col: Rgba,
    pub progress_track: Rgba,

    // Accent / interactive
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub accent_fill: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,

    // Signal / status
    pub now: Rgba,
    pub now_text: Rgba,
    pub on_now: Rgba,
    pub danger: Rgba,
    pub warn_fill: Rgba,
    pub warn_ink: Rgba,
    pub scrim: Rgba,
    pub shadow: Rgba,

    // Toasts / tooltips
    pub toast_bg: Rgba,
    pub toast_fg: Rgba,
    pub toast_action: Rgba,
    pub toast_action_fg: Rgba,

    // Shapes
    pub radius: f32,
    pub radius_small: f32,
    pub radius_block: f32,
    pub border_width: f32,
    pub block_border: f32,

    // Course colours (9 presets)
    pub courses: CoursePalette,
}

impl ResolvedTheme {
    pub fn window_chrome(&self) -> WindowChrome {
        WindowChrome { dark: self.dark, backdrop: self.backdrop, sharp_corners: self.retro }
    }

    #[cfg(test)]
    pub fn text_surface_contrast(&self) -> f64 {
        crate::colors::contrast(self.text.to_rgb(), self.surface.to_rgb())
    }
}

const DEFAULT_COURSES_LIGHT: CoursePalette = CoursePalette {
    fill: [
        Rgb(0xE8, 0xE6, 0xE0),
        Rgb(0xD3, 0xCB, 0xFD),
        Rgb(0xB0, 0xE5, 0xD2),
        Rgb(0xFA, 0xC5, 0xA9),
        Rgb(0xF8, 0xC0, 0xD5),
        Rgb(0xBD, 0xD9, 0xF8),
        Rgb(0xF6, 0xD6, 0x81),
        Rgb(0xCA, 0xE4, 0xA8),
        Rgb(0xFB, 0xC3, 0xBC),
    ],
    ink: [
        Rgb(0x45, 0x43, 0x3F),
        Rgb(0x3A, 0x2F, 0x86),
        Rgb(0x0E, 0x55, 0x41),
        Rgb(0x85, 0x31, 0x0F),
        Rgb(0x7A, 0x23, 0x43),
        Rgb(0x1B, 0x46, 0x75),
        Rgb(0x69, 0x47, 0x00),
        Rgb(0x33, 0x5A, 0x15),
        Rgb(0x8A, 0x1F, 0x17),
    ],
    dot: [
        Rgb(0xB9, 0xB6, 0xAE),
        Rgb(0x8E, 0x80, 0xE8),
        Rgb(0x4D, 0xB8, 0x92),
        Rgb(0xE0, 0x84, 0x58),
        Rgb(0xDB, 0x70, 0x99),
        Rgb(0x6E, 0x9F, 0xD8),
        Rgb(0xE3, 0xB3, 0x41),
        Rgb(0x9C, 0xC9, 0x83),
        Rgb(0xE0, 0x66, 0x5C),
    ],
};

const DEFAULT_COURSES_DARK: CoursePalette = CoursePalette {
    fill: [
        Rgb(0x26, 0x26, 0x2A),
        Rgb(0x33, 0x28, 0x79),
        Rgb(0x00, 0x45, 0x38),
        Rgb(0x5C, 0x23, 0x0C),
        Rgb(0x59, 0x15, 0x34),
        Rgb(0x0F, 0x38, 0x70),
        Rgb(0x4B, 0x35, 0x00),
        Rgb(0x1E, 0x40, 0x0B),
        Rgb(0x5C, 0x16, 0x14),
    ],
    ink: [
        Rgb(0xD4, 0xD2, 0xCB),
        Rgb(0xCF, 0xC8, 0xFF),
        Rgb(0x86, 0xDD, 0xBC),
        Rgb(0xF7, 0xAA, 0x86),
        Rgb(0xF4, 0xA5, 0xC4),
        Rgb(0xA3, 0xC8, 0xF7),
        Rgb(0xF0, 0xC3, 0x5A),
        Rgb(0xAE, 0xDC, 0x93),
        Rgb(0xF7, 0xA5, 0x9D),
    ],
    dot: [
        Rgb(0x8C, 0x89, 0x7F),
        Rgb(0x8E, 0x80, 0xE8),
        Rgb(0x4D, 0xB8, 0x92),
        Rgb(0xE0, 0x84, 0x58),
        Rgb(0xDB, 0x70, 0x99),
        Rgb(0x6E, 0x9F, 0xD8),
        Rgb(0xE3, 0xB3, 0x41),
        Rgb(0x8C, 0xC8, 0x70),
        Rgb(0xE0, 0x66, 0x5C),
    ],
};

const HC_COURSES_LIGHT: CoursePalette = CoursePalette {
    fill: [
        Rgb(0xEE, 0xEE, 0xEE),
        Rgb(0xEC, 0xE8, 0xFF),
        Rgb(0xD7, 0xF7, 0xEE),
        Rgb(0xFF, 0xE6, 0xD6),
        Rgb(0xFF, 0xE3, 0xEE),
        Rgb(0xDC, 0xEE, 0xFF),
        Rgb(0xFF, 0xF3, 0xC4),
        Rgb(0xE2, 0xF7, 0xD5),
        Rgb(0xFF, 0xE0, 0xDC),
    ],
    ink: [
        Rgb(0x11, 0x11, 0x11),
        Rgb(0x24, 0x00, 0x7A),
        Rgb(0x00, 0x40, 0x33),
        Rgb(0x5E, 0x1B, 0x00),
        Rgb(0x6B, 0x00, 0x2F),
        Rgb(0x00, 0x2B, 0x66),
        Rgb(0x4F, 0x32, 0x00),
        Rgb(0x14, 0x40, 0x00),
        Rgb(0x70, 0x00, 0x00),
    ],
    dot: [
        Rgb(0x44, 0x44, 0x44),
        Rgb(0x4B, 0x24, 0xB8),
        Rgb(0x00, 0x7A, 0x62),
        Rgb(0xB5, 0x3A, 0x00),
        Rgb(0xB8, 0x00, 0x58),
        Rgb(0x00, 0x50, 0xB8),
        Rgb(0x99, 0x66, 0x00),
        Rgb(0x26, 0x73, 0x00),
        Rgb(0xB8, 0x00, 0x00),
    ],
};

const HC_COURSES_DARK: CoursePalette = CoursePalette {
    fill: [
        Rgb(0x18, 0x18, 0x18),
        Rgb(0x21, 0x0B, 0x5C),
        Rgb(0x00, 0x33, 0x29),
        Rgb(0x3D, 0x14, 0x00),
        Rgb(0x45, 0x00, 0x22),
        Rgb(0x00, 0x1F, 0x4D),
        Rgb(0x38, 0x26, 0x00),
        Rgb(0x0C, 0x33, 0x00),
        Rgb(0x47, 0x00, 0x00),
    ],
    ink: [
        Rgb(0xFF, 0xFF, 0xFF),
        Rgb(0xE0, 0xD6, 0xFF),
        Rgb(0xA8, 0xFF, 0xE8),
        Rgb(0xFF, 0xD1, 0xB8),
        Rgb(0xFF, 0xC2, 0xDE),
        Rgb(0xB8, 0xDC, 0xFF),
        Rgb(0xFF, 0xE8, 0x85),
        Rgb(0xC4, 0xFF, 0xAD),
        Rgb(0xFF, 0xC2, 0xBA),
    ],
    dot: [
        Rgb(0xCC, 0xCC, 0xCC),
        Rgb(0xB8, 0xA3, 0xFF),
        Rgb(0x33, 0xFF, 0xCC),
        Rgb(0xFF, 0x99, 0x66),
        Rgb(0xFF, 0x70, 0xB8),
        Rgb(0x66, 0xB2, 0xFF),
        Rgb(0xFF, 0xE6, 0x00),
        Rgb(0x70, 0xFF, 0x66),
        Rgb(0xFF, 0x66, 0x66),
    ],
};

const RETRO_COURSES_LIGHT: CoursePalette = CoursePalette {
    fill: [
        Rgb(0xC4, 0xCF, 0x9F),
        Rgb(0xC8, 0xBC, 0xEE),
        Rgb(0x9E, 0xD9, 0xC5),
        Rgb(0xF0, 0xC6, 0x8C),
        Rgb(0xEC, 0xB3, 0xC8),
        Rgb(0xA5, 0xCB, 0xE8),
        Rgb(0xE8, 0xD8, 0x7A),
        Rgb(0xAE, 0xD9, 0x9A),
        Rgb(0xEE, 0xB2, 0xAA),
    ],
    ink: [
        Rgb(0x0F, 0x38, 0x0F),
        Rgb(0x26, 0x15, 0x5E),
        Rgb(0x09, 0x3D, 0x2D),
        Rgb(0x4A, 0x21, 0x00),
        Rgb(0x52, 0x10, 0x2B),
        Rgb(0x0A, 0x2C, 0x4D),
        Rgb(0x45, 0x31, 0x00),
        Rgb(0x15, 0x40, 0x08),
        Rgb(0x59, 0x0E, 0x0A),
    ],
    dot: [
        Rgb(0x5A, 0x73, 0x48),
        Rgb(0x5D, 0x47, 0xA6),
        Rgb(0x27, 0x80, 0x66),
        Rgb(0xA6, 0x52, 0x00),
        Rgb(0xA8, 0x32, 0x62),
        Rgb(0x29, 0x69, 0x9E),
        Rgb(0x9C, 0x7B, 0x00),
        Rgb(0x3B, 0x7A, 0x28),
        Rgb(0xB3, 0x2C, 0x22),
    ],
};

const RETRO_COURSES_DARK: CoursePalette = CoursePalette {
    fill: [
        Rgb(0x25, 0x1D, 0x45),
        Rgb(0x2E, 0x1B, 0x6E),
        Rgb(0x09, 0x3D, 0x38),
        Rgb(0x4A, 0x1C, 0x0A),
        Rgb(0x4F, 0x12, 0x3A),
        Rgb(0x0D, 0x29, 0x59),
        Rgb(0x42, 0x31, 0x05),
        Rgb(0x12, 0x3D, 0x1C),
        Rgb(0x4F, 0x11, 0x22),
    ],
    ink: [
        Rgb(0xF0, 0xF6, 0xE8),
        Rgb(0xD7, 0xC7, 0xFF),
        Rgb(0x73, 0xFF, 0xE8),
        Rgb(0xFF, 0xB8, 0x7A),
        Rgb(0xFF, 0x9E, 0xD2),
        Rgb(0x8E, 0xD0, 0xFF),
        Rgb(0xFF, 0xDF, 0x70),
        Rgb(0x8D, 0xFF, 0x9E),
        Rgb(0xFF, 0x99, 0xAE),
    ],
    dot: [
        Rgb(0x8E, 0x9E, 0xC2),
        Rgb(0x9F, 0x80, 0xFF),
        Rgb(0x00, 0xE5, 0xC3),
        Rgb(0xFF, 0x8A, 0x3D),
        Rgb(0xFF, 0x5C, 0xB8),
        Rgb(0x47, 0xA8, 0xFF),
        Rgb(0xFF, 0xC8, 0x3D),
        Rgb(0x3C, 0xE0, 0x68),
        Rgb(0xFF, 0x3B, 0x6B),
    ],
};

pub fn default_palette(dark: bool) -> ResolvedTheme {
    if dark {
        ResolvedTheme {
            dark: true,
            mica: false,
            backdrop: WindowBackdrop::None,
            retro: false,
            high_contrast: false,
            oled: false,
            bg: Rgba::rgb(0x0F, 0x0F, 0x11),
            window_bg: Rgba::rgb(0x0F, 0x0F, 0x11),
            sidebar: Rgba::rgb(0x15, 0x15, 0x18),
            divider: Rgba::rgb(0x22, 0x22, 0x27),
            surface: Rgba::rgb(0x18, 0x18, 0x1B),
            card_edge: Rgba::rgb(0x25, 0x25, 0x2A),
            surface_2: Rgba::rgb(0x20, 0x20, 0x25),
            track: Rgba::rgb(0x1C, 0x1C, 0x20),
            thumb: Rgba::rgb(0x2C, 0x2C, 0x31),
            field: Rgba::rgb(0x13, 0x13, 0x16),
            text: Rgba::rgb(0xEC, 0xEB, 0xE6),
            text_2: Rgba::rgb(0xA6, 0xA3, 0x9B),
            muted: Rgba::rgb(0x94, 0x91, 0x88),
            faint: Rgba::rgb(0x7C, 0x79, 0x71),
            line: Rgba::rgb(0x23, 0x23, 0x27),
            line_strong: Rgba::rgb(0x34, 0x34, 0x3B),
            col_line: Rgba::rgb(0x1D, 0x1D, 0x21),
            today_col: Rgba::rgb(0x15, 0x15, 0x18),
            progress_track: Rgba::rgb(0x26, 0x26, 0x2B),
            accent: Rgba::rgb(0xEC, 0xEB, 0xE6),
            on_accent: Rgba::rgb(0x0F, 0x0F, 0x11),
            accent_fill: Rgba::rgb(0x23, 0x23, 0x28),
            hover: Rgba(0xFF, 0xFF, 0xFF, 0x0D),
            pressed: Rgba(0xFF, 0xFF, 0xFF, 0x17),
            now: Rgba::rgb(0xFF, 0x5B, 0x3D),
            now_text: Rgba::rgb(0xFF, 0x6A, 0x4D),
            on_now: Rgba::rgb(0x0F, 0x0F, 0x11),
            danger: Rgba::rgb(0xF2, 0x78, 0x6C),
            warn_fill: Rgba::rgb(0x3F, 0x2D, 0x05),
            warn_ink: Rgba::rgb(0xF0, 0xC3, 0x5A),
            scrim: Rgba(0x00, 0x00, 0x00, 0xA0),
            shadow: Rgba(0x00, 0x00, 0x00, 0x80),
            toast_bg: Rgba::rgb(0xEC, 0xEB, 0xE6),
            toast_fg: Rgba::rgb(0x14, 0x14, 0x16),
            toast_action: Rgba::rgb(0x14, 0x14, 0x16),
            toast_action_fg: Rgba::rgb(0xEC, 0xEB, 0xE6),
            radius: 14.0,
            radius_small: 9.0,
            radius_block: 7.0,
            border_width: 1.0,
            block_border: 0.0,
            courses: DEFAULT_COURSES_DARK,
        }
    } else {
        // #57: light-mode contrast >= 4.5:1 on text, muted placeholders, now-text (#C23720),
        // and >= 3:1 on off-switch tracks.
        ResolvedTheme {
            dark: false,
            mica: false,
            backdrop: WindowBackdrop::None,
            retro: false,
            high_contrast: false,
            oled: false,
            bg: Rgba::rgb(0xF5, 0xF4, 0xF0),
            window_bg: Rgba::rgb(0xF5, 0xF4, 0xF0),
            sidebar: Rgba::rgb(0xFF, 0xFF, 0xFF),
            divider: Rgba::rgb(0xE2, 0xDF, 0xD8),
            surface: Rgba::rgb(0xFF, 0xFF, 0xFF),
            card_edge: Rgba::rgb(0xE2, 0xDF, 0xD8),
            surface_2: Rgba::rgb(0xF2, 0xF0, 0xEB),
            track: Rgba::rgb(0xE8, 0xE6, 0xE0),
            thumb: Rgba::rgb(0xFF, 0xFF, 0xFF),
            field: Rgba::rgb(0xFA, 0xF9, 0xF7),
            text: Rgba::rgb(0x14, 0x14, 0x16),
            text_2: Rgba::rgb(0x56, 0x54, 0x4F),
            muted: Rgba::rgb(0x69, 0x66, 0x60),
            faint: Rgba::rgb(0x7C, 0x79, 0x71),
            line: Rgba::rgb(0xE3, 0xE0, 0xD9),
            line_strong: Rgba::rgb(0xD6, 0xD2, 0xC9),
            col_line: Rgba::rgb(0xE8, 0xE5, 0xDF),
            today_col: Rgba::rgb(0xEF, 0xED, 0xE7),
            progress_track: Rgba::rgb(0xEF, 0xED, 0xE8),
            accent: Rgba::rgb(0x14, 0x14, 0x16),
            on_accent: Rgba::rgb(0xF5, 0xF4, 0xF0),
            accent_fill: Rgba::rgb(0xEA, 0xE8, 0xE2),
            hover: Rgba(0x14, 0x14, 0x16, 0x0A),
            pressed: Rgba(0x14, 0x14, 0x16, 0x14),
            now: Rgba::rgb(0xD9, 0x3D, 0x24),
            now_text: Rgba::rgb(0xC2, 0x37, 0x20),
            on_now: Rgba::rgb(0xFF, 0xFF, 0xFF),
            danger: Rgba::rgb(0xB3, 0x26, 0x1E),
            warn_fill: Rgba::rgb(0xF5, 0xE3, 0xB5),
            warn_ink: Rgba::rgb(0x69, 0x47, 0x00),
            scrim: Rgba(0x14, 0x14, 0x16, 0x55),
            shadow: Rgba(0x14, 0x14, 0x16, 0x1F),
            toast_bg: Rgba::rgb(0x14, 0x14, 0x16),
            toast_fg: Rgba::rgb(0xF5, 0xF4, 0xF0),
            toast_action: Rgba::rgb(0xF5, 0xF4, 0xF0),
            toast_action_fg: Rgba::rgb(0x14, 0x14, 0x16),
            radius: 14.0,
            radius_small: 9.0,
            radius_block: 7.0,
            border_width: 1.0,
            block_border: 0.0,
            courses: DEFAULT_COURSES_LIGHT,
        }
    }
}

pub fn mica_palette(dark: bool, transparency: u8) -> ResolvedTheme {
    let mut t = default_palette(dark);
    let level = transparency.min(100);
    let frac = f64::from(level) / 100.0;
    t.mica = true;
    // Lower values use subtle Mica Alt; higher values step up to Windows 11 native Acrylic
    // frosted glass so the transparency slider produces a genuinely visible range.
    t.backdrop = if level <= 30 { WindowBackdrop::MicaAlt } else { WindowBackdrop::Acrylic };
    let shell_alpha = ((1.0 - (frac / 0.70).min(1.0)) * 185.0).round() as u8;
    let side_alpha = (245.0 - 120.0 * frac).round() as u8;
    let surf_alpha = (252.0 - 67.0 * frac).round() as u8;
    let surf2_alpha = (252.0 - 52.0 * frac).round() as u8;
    if dark {
        // `bg` stays 100% opaque for full-screen overlays (LanguageMoment, SettingsSheet, cards);
        // `window_bg` carries the translucent veil over Windows 11's DWM backdrop.
        t.bg = Rgba::rgb(0x1C, 0x1E, 0x26);
        t.window_bg = Rgba(0x16, 0x18, 0x22, shell_alpha);
        t.sidebar = Rgba(0x1B, 0x1E, 0x28, side_alpha);
        t.surface = Rgba(0x1D, 0x20, 0x2B, surf_alpha);
        t.surface_2 = Rgba(0x26, 0x2A, 0x38, surf2_alpha);
        t.divider = Rgba(0xFF, 0xFF, 0xFF, 0x1C);
        t.card_edge = Rgba(0xFF, 0xFF, 0xFF, 0x1E);
        t.track = Rgba(0xFF, 0xFF, 0xFF, 0x14);
        t.thumb = Rgba(0x36, 0x3C, 0x4F, 0xF5);
        t.today_col = Rgba(0x27, 0x2C, 0x3D, 0xB8);
    } else {
        t.bg = Rgba::rgb(0xF3, 0xF5, 0xFA);
        t.window_bg = Rgba(0xF3, 0xF5, 0xFA, shell_alpha);
        t.sidebar = Rgba(0xFF, 0xFF, 0xFF, side_alpha);
        t.surface = Rgba(0xFF, 0xFF, 0xFF, surf_alpha);
        t.surface_2 = Rgba(0xEE, 0xF1, 0xF8, surf2_alpha);
        t.divider = Rgba(0x14, 0x18, 0x22, 0x1B);
        t.card_edge = Rgba(0x14, 0x18, 0x22, 0x1B);
        t.track = Rgba(0x14, 0x18, 0x22, 0x12);
        t.today_col = Rgba(0xE8, 0xEE, 0xFA, 0xB8);
    }
    t
}

pub fn oled_palette() -> ResolvedTheme {
    let mut t = default_palette(true);
    t.oled = true;
    t.bg = Rgba::rgb(0x00, 0x00, 0x00);
    t.window_bg = t.bg;
    t.sidebar = Rgba::rgb(0x08, 0x08, 0x0B);
    t.surface = Rgba::rgb(0x0A, 0x0A, 0x0D);
    t.surface_2 = Rgba::rgb(0x14, 0x14, 0x19);
    t.field = Rgba::rgb(0x06, 0x06, 0x08);
    t.divider = Rgba::rgb(0x1F, 0x1F, 0x25);
    t.card_edge = Rgba::rgb(0x24, 0x24, 0x2B);
    t.track = Rgba::rgb(0x14, 0x14, 0x18);
    t.thumb = Rgba::rgb(0x26, 0x26, 0x2E);
    t.line = Rgba::rgb(0x1B, 0x1B, 0x21);
    t.line_strong = Rgba::rgb(0x30, 0x30, 0x38);
    t.col_line = Rgba::rgb(0x16, 0x16, 0x1B);
    t.today_col = Rgba::rgb(0x0F, 0x0F, 0x15);
    t.text = Rgba::rgb(0xF5, 0xF5, 0xF7);
    t.accent = Rgba::rgb(0xF5, 0xF5, 0xF7);
    t.on_accent = Rgba::rgb(0x00, 0x00, 0x00);
    t.accent_fill = Rgba::rgb(0x1A, 0x1A, 0x22);
    t.on_now = Rgba::rgb(0x00, 0x00, 0x00);
    t.toast_bg = Rgba::rgb(0xF5, 0xF5, 0xF7);
    t.toast_fg = Rgba::rgb(0x00, 0x00, 0x00);
    t.toast_action = Rgba::rgb(0x00, 0x00, 0x00);
    t.toast_action_fg = Rgba::rgb(0xF5, 0xF5, 0xF7);
    t
}

pub fn high_contrast_palette(dark: bool) -> ResolvedTheme {
    let mut t = default_palette(dark);
    t.high_contrast = true;
    t.radius = 10.0;
    t.radius_small = 6.0;
    t.radius_block = 6.0;
    t.border_width = 2.0;
    t.block_border = 2.0;
    if dark {
        t.bg = Rgba::rgb(0x00, 0x00, 0x00);
        t.window_bg = t.bg;
        t.sidebar = Rgba::rgb(0x00, 0x00, 0x00);
        t.surface = Rgba::rgb(0x00, 0x00, 0x00);
        t.surface_2 = Rgba::rgb(0x14, 0x14, 0x14);
        t.field = Rgba::rgb(0x00, 0x00, 0x00);
        t.divider = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.card_edge = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.track = Rgba::rgb(0x14, 0x14, 0x14);
        t.thumb = Rgba::rgb(0x2B, 0x2B, 0x2B);
        t.text = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.text_2 = Rgba::rgb(0xF2, 0xF2, 0xF2);
        t.muted = Rgba::rgb(0xE0, 0xE0, 0xE0);
        t.faint = Rgba::rgb(0xC8, 0xC8, 0xC8);
        t.line = Rgba::rgb(0x8C, 0x8C, 0x8C);
        t.line_strong = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.col_line = Rgba::rgb(0x8C, 0x8C, 0x8C);
        t.today_col = Rgba::rgb(0x16, 0x16, 0x00);
        t.accent = Rgba::rgb(0xFF, 0xE6, 0x00);
        t.on_accent = Rgba::rgb(0x00, 0x00, 0x00);
        t.accent_fill = Rgba::rgb(0x2B, 0x26, 0x00);
        t.now = Rgba::rgb(0xFF, 0x6E, 0x6E);
        t.now_text = Rgba::rgb(0xFF, 0x80, 0x80);
        t.on_now = Rgba::rgb(0x00, 0x00, 0x00);
        t.danger = Rgba::rgb(0xFF, 0x7A, 0x7A);
        t.warn_fill = Rgba::rgb(0x3D, 0x2D, 0x00);
        t.warn_ink = Rgba::rgb(0xFF, 0xE6, 0x00);
        t.toast_bg = Rgba::rgb(0xFF, 0xE6, 0x00);
        t.toast_fg = Rgba::rgb(0x00, 0x00, 0x00);
        t.toast_action = Rgba::rgb(0x00, 0x00, 0x00);
        t.toast_action_fg = Rgba::rgb(0xFF, 0xE6, 0x00);
        t.courses = HC_COURSES_DARK;
    } else {
        t.bg = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.window_bg = t.bg;
        t.sidebar = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.surface = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.surface_2 = Rgba::rgb(0xED, 0xED, 0xED);
        t.field = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.divider = Rgba::rgb(0x00, 0x00, 0x00);
        t.card_edge = Rgba::rgb(0x00, 0x00, 0x00);
        t.track = Rgba::rgb(0xD8, 0xD8, 0xD8);
        t.thumb = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.text = Rgba::rgb(0x00, 0x00, 0x00);
        t.text_2 = Rgba::rgb(0x14, 0x14, 0x14);
        t.muted = Rgba::rgb(0x26, 0x26, 0x26);
        t.faint = Rgba::rgb(0x40, 0x40, 0x40);
        t.line = Rgba::rgb(0x55, 0x55, 0x55);
        t.line_strong = Rgba::rgb(0x00, 0x00, 0x00);
        t.col_line = Rgba::rgb(0x55, 0x55, 0x55);
        t.today_col = Rgba::rgb(0xEB, 0xF2, 0xFF);
        t.accent = Rgba::rgb(0x00, 0x37, 0xA6);
        t.on_accent = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.accent_fill = Rgba::rgb(0xDC, 0xEA, 0xFF);
        t.now = Rgba::rgb(0xA8, 0x00, 0x00);
        t.now_text = Rgba::rgb(0xA8, 0x00, 0x00);
        t.on_now = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.danger = Rgba::rgb(0xA8, 0x00, 0x00);
        t.warn_fill = Rgba::rgb(0xFF, 0xF0, 0xB3);
        t.warn_ink = Rgba::rgb(0x3D, 0x24, 0x00);
        t.toast_bg = Rgba::rgb(0x00, 0x00, 0x00);
        t.toast_fg = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.toast_action = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.toast_action_fg = Rgba::rgb(0x00, 0x00, 0x00);
        t.courses = HC_COURSES_LIGHT;
    }
    t
}

pub fn retro_palette(dark: bool) -> ResolvedTheme {
    let mut t = default_palette(dark);
    t.retro = true;
    t.radius = 0.0;
    t.radius_small = 0.0;
    t.radius_block = 0.0;
    t.border_width = 2.0;
    t.block_border = 2.0;
    if dark {
        t.bg = Rgba::rgb(0x0D, 0x0A, 0x1A);
        t.window_bg = t.bg;
        t.sidebar = Rgba::rgb(0x16, 0x11, 0x2B);
        t.surface = Rgba::rgb(0x1B, 0x15, 0x33);
        t.surface_2 = Rgba::rgb(0x26, 0x1E, 0x47);
        t.field = Rgba::rgb(0x12, 0x0D, 0x24);
        t.divider = Rgba::rgb(0x5C, 0x49, 0xAD);
        t.card_edge = Rgba::rgb(0x5C, 0x49, 0xAD);
        t.track = Rgba::rgb(0x14, 0x0F, 0x26);
        t.thumb = Rgba::rgb(0x37, 0x2B, 0x66);
        t.text = Rgba::rgb(0xF0, 0xF6, 0xE8);
        t.text_2 = Rgba::rgb(0xB9, 0xC8, 0xDC);
        t.muted = Rgba::rgb(0x9A, 0xAA, 0xCE);
        t.faint = Rgba::rgb(0x7A, 0x86, 0xB3);
        t.line = Rgba::rgb(0x32, 0x27, 0x5E);
        t.line_strong = Rgba::rgb(0x6D, 0x59, 0xC4);
        t.col_line = Rgba::rgb(0x2B, 0x21, 0x52);
        t.today_col = Rgba::rgb(0x23, 0x1B, 0x45);
        t.accent = Rgba::rgb(0x00, 0xE5, 0xA0);
        t.on_accent = Rgba::rgb(0x0D, 0x0A, 0x1A);
        t.accent_fill = Rgba::rgb(0x12, 0x3D, 0x33);
        t.now = Rgba::rgb(0xFF, 0x3B, 0x6B);
        t.now_text = Rgba::rgb(0xFF, 0x6B, 0x91);
        t.on_now = Rgba::rgb(0x0D, 0x0A, 0x1A);
        t.toast_bg = Rgba::rgb(0x00, 0xE5, 0xA0);
        t.toast_fg = Rgba::rgb(0x0D, 0x0A, 0x1A);
        t.toast_action = Rgba::rgb(0x0D, 0x0A, 0x1A);
        t.toast_action_fg = Rgba::rgb(0x00, 0xE5, 0xA0);
        t.courses = RETRO_COURSES_DARK;
    } else {
        t.bg = Rgba::rgb(0xD7, 0xDF, 0xBD);
        t.window_bg = t.bg;
        t.sidebar = Rgba::rgb(0xE5, 0xEC, 0xCE);
        t.surface = Rgba::rgb(0xE5, 0xEC, 0xCE);
        t.surface_2 = Rgba::rgb(0xC6, 0xD1, 0xA3);
        t.field = Rgba::rgb(0xEC, 0xF2, 0xD8);
        t.divider = Rgba::rgb(0x30, 0x62, 0x30);
        t.card_edge = Rgba::rgb(0x30, 0x62, 0x30);
        t.track = Rgba::rgb(0xBA, 0xC6, 0x92);
        t.thumb = Rgba::rgb(0xE5, 0xEC, 0xCE);
        t.text = Rgba::rgb(0x0F, 0x38, 0x0F);
        t.text_2 = Rgba::rgb(0x21, 0x4A, 0x21);
        t.muted = Rgba::rgb(0x2D, 0x5A, 0x2D);
        t.faint = Rgba::rgb(0x42, 0x6E, 0x42);
        t.line = Rgba::rgb(0x9E, 0xB0, 0x7A);
        t.line_strong = Rgba::rgb(0x30, 0x62, 0x30);
        t.col_line = Rgba::rgb(0xA9, 0xB9, 0x86);
        t.today_col = Rgba::rgb(0xD8, 0xE3, 0xB5);
        t.accent = Rgba::rgb(0x0F, 0x38, 0x0F);
        t.on_accent = Rgba::rgb(0xE5, 0xEC, 0xCE);
        t.accent_fill = Rgba::rgb(0xC6, 0xD4, 0xA3);
        t.now = Rgba::rgb(0xB8, 0x22, 0x16);
        t.now_text = Rgba::rgb(0x9E, 0x1B, 0x10);
        t.on_now = Rgba::rgb(0xFF, 0xFF, 0xFF);
        t.toast_bg = Rgba::rgb(0x0F, 0x38, 0x0F);
        t.toast_fg = Rgba::rgb(0xE5, 0xEC, 0xCE);
        t.toast_action = Rgba::rgb(0xE5, 0xEC, 0xCE);
        t.toast_action_fg = Rgba::rgb(0x0F, 0x38, 0x0F);
        t.courses = RETRO_COURSES_LIGHT;
    }
    t
}

/// Applies optional `.toml` token overrides onto a base palette, harmoniously deriving any
/// omitted secondary shades (`text_2`, `muted`, `divider`, `line`, `on_accent`, etc.).
pub fn resolve_from_tokens(base_dark: bool, tokens: &ThemeTokens) -> ResolvedTheme {
    let mut t = default_palette(base_dark);

    let parse = |opt: &Option<String>| opt.as_deref().and_then(Rgb::parse_hex);

    if let Some(c) = parse(&tokens.bg) {
        t.bg = c;
        t.window_bg = c;
    }
    if let Some(c) = parse(&tokens.sidebar) {
        t.sidebar = c;
    } else if tokens.surface.is_some()
        && let Some(s) = parse(&tokens.surface)
    {
        t.sidebar = s;
    }
    if let Some(c) = parse(&tokens.surface) {
        t.surface = c;
    }
    if let Some(c) = parse(&tokens.text) {
        t.text = c;
    }
    if let Some(c) = parse(&tokens.accent) {
        t.accent = c;
    }
    if let Some(c) = parse(&tokens.now) {
        t.now = c;
    }

    // Derive coherent secondary tokens when custom core colours were set.
    let bg_rgb = t.bg.to_rgb();
    let surf_rgb = t.surface.to_rgb();
    let text_rgb = t.text.to_rgb();
    let accent_rgb = t.accent.to_rgb();
    let now_rgb = t.now.to_rgb();

    if tokens.surface_2.is_none() && (tokens.surface.is_some() || tokens.bg.is_some()) {
        t.surface_2 = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.08 } else { 0.05 }));
    }
    if tokens.field.is_none() && tokens.surface.is_some() {
        t.field = Rgba::from_rgb(surf_rgb.mix(bg_rgb, 0.5));
    }
    if tokens.track.is_none() && (tokens.bg.is_some() || tokens.surface.is_some()) {
        t.track = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.10 } else { 0.08 }));
    }
    if tokens.thumb.is_none() && tokens.surface.is_some() {
        t.thumb = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.16 } else { 0.0 }));
    }
    if tokens.divider.is_none() && (tokens.bg.is_some() || tokens.text.is_some()) {
        t.divider = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.14 } else { 0.13 }));
    }
    if tokens.card_edge.is_none() && (tokens.surface.is_some() || tokens.text.is_some()) {
        t.card_edge = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.16 } else { 0.14 }));
    }
    if tokens.line.is_none() && (tokens.surface.is_some() || tokens.text.is_some()) {
        t.line = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.12 } else { 0.11 }));
    }
    if tokens.line_strong.is_none() && (tokens.surface.is_some() || tokens.text.is_some()) {
        t.line_strong = Rgba::from_rgb(surf_rgb.mix(text_rgb, if base_dark { 0.22 } else { 0.20 }));
    }
    if tokens.col_line.is_none() && tokens.surface.is_some() {
        t.col_line = Rgba::from_rgb(surf_rgb.mix(text_rgb, 0.09));
    }
    if tokens.today_col.is_none() && (tokens.surface.is_some() || tokens.accent.is_some()) {
        t.today_col = Rgba::from_rgb(surf_rgb.mix(accent_rgb, if base_dark { 0.08 } else { 0.06 }));
    }
    if tokens.text_2.is_none() && (tokens.text.is_some() || tokens.surface.is_some()) {
        t.text_2 = Rgba::from_rgb(nudge_contrast(text_rgb.mix(surf_rgb, 0.28), surf_rgb, 4.5));
    }
    if tokens.muted.is_none() && (tokens.text.is_some() || tokens.surface.is_some()) {
        t.muted = Rgba::from_rgb(nudge_contrast(text_rgb.mix(surf_rgb, 0.40), surf_rgb, 4.5));
    }
    if tokens.faint.is_none() && (tokens.text.is_some() || tokens.surface.is_some()) {
        t.faint = Rgba::from_rgb(nudge_contrast(text_rgb.mix(surf_rgb, 0.52), surf_rgb, 3.0));
    }
    if tokens.on_accent.is_none() && tokens.accent.is_some() {
        t.on_accent = Rgba::from_rgb(best_on_color(accent_rgb));
    }
    if tokens.accent.is_some() {
        t.accent_fill = Rgba::from_rgb(surf_rgb.mix(accent_rgb, if base_dark { 0.22 } else { 0.14 }));
    }
    if tokens.now_text.is_none() && tokens.now.is_some() {
        t.now_text = Rgba::from_rgb(nudge_contrast(now_rgb, surf_rgb, 4.5));
    }
    if tokens.on_now.is_none() && tokens.now.is_some() {
        t.on_now = Rgba::from_rgb(best_on_color(now_rgb));
    }
    if tokens.toast_bg.is_none() && tokens.text.is_some() {
        t.toast_bg = t.text;
        t.toast_fg = Rgba::from_rgb(best_on_color(text_rgb));
        t.toast_action = t.toast_fg;
        t.toast_action_fg = t.toast_bg;
    }

    // Apply any explicit advanced overrides from hand-edited TOML files.
    macro_rules! set_opt {
        ($field:ident) => {
            if let Some(c) = parse(&tokens.$field) {
                t.$field = c;
            }
        };
    }
    set_opt!(surface_2);
    set_opt!(divider);
    set_opt!(card_edge);
    set_opt!(track);
    set_opt!(thumb);
    set_opt!(field);
    set_opt!(text_2);
    set_opt!(muted);
    set_opt!(faint);
    set_opt!(line);
    set_opt!(line_strong);
    set_opt!(col_line);
    set_opt!(today_col);
    set_opt!(on_accent);
    set_opt!(now_text);
    set_opt!(on_now);
    set_opt!(danger);
    set_opt!(toast_bg);
    set_opt!(toast_fg);
    if tokens.toast_bg.is_some() || tokens.toast_fg.is_some() {
        t.toast_action = t.toast_fg;
        t.toast_action_fg = t.toast_bg;
    }
    t
}

/// Applies Windows' accent colour to interactive controls — plus toasts and tooltips whenever
/// contrast is at least 4.5:1 — while keeping the vermilion "Now" line intact.
fn apply_windows_accent(theme: &mut ResolvedTheme, rgb: (u8, u8, u8)) {
    if theme.high_contrast {
        return;
    }
    let accent = Rgb(rgb.0, rgb.1, rgb.2);
    let surf = theme.surface.to_rgb();
    // Ensure accent stays distinguishable on the current surface and legible with its foreground.
    let accent = nudge_contrast(accent, surf, 3.0);
    let on_accent = best_on_color(accent);
    theme.accent = Rgba::from_rgb(accent);
    theme.on_accent = Rgba::from_rgb(on_accent);
    theme.accent_fill = Rgba::from_rgb(surf.mix(accent, if theme.dark { 0.24 } else { 0.14 }));

    // Also tint toasts and tooltips across every theme (including Retro Pixel) as long as
    // text on the accent meets WCAG AA (>= 4.5:1).
    let toast_fg = if contrast(on_accent, accent) >= 4.5 {
        on_accent
    } else if contrast(Rgb(0xFF, 0xFF, 0xFF), accent) >= contrast(Rgb(0x00, 0x00, 0x00), accent) {
        Rgb(0xFF, 0xFF, 0xFF)
    } else {
        Rgb(0x00, 0x00, 0x00)
    };
    if contrast(toast_fg, accent) >= 4.5 {
        theme.toast_bg = Rgba::from_rgb(accent);
        theme.toast_fg = Rgba::from_rgb(toast_fg);
        theme.toast_action = Rgba::from_rgb(toast_fg);
        theme.toast_action_fg = Rgba::from_rgb(accent);
    }
}

/// Resolves the active theme from settings, system state, optional Windows accent, and custom theme.
#[allow(clippy::too_many_arguments)]
pub fn resolve_theme(
    style: ThemeStyle,
    mode: ThemeMode,
    system_dark: bool,
    system_high_contrast: bool,
    win_accent: Option<(u8, u8, u8)>,
    use_windows_accent: bool,
    mica_transparency: u8,
    custom: Option<&CustomTheme>,
) -> ResolvedTheme {
    let dark_pref = match mode {
        ThemeMode::System => system_dark,
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
    };

    // Auto-enable High Contrast when Windows High Contrast is active and Mode is System.
    let effective_style = if system_high_contrast && mode == ThemeMode::System && style == ThemeStyle::Default {
        ThemeStyle::HighContrast
    } else {
        style
    };

    let mut theme = match effective_style {
        ThemeStyle::Default => default_palette(dark_pref),
        ThemeStyle::Mica => mica_palette(dark_pref, mica_transparency),
        ThemeStyle::Oled => oled_palette(),
        ThemeStyle::HighContrast => high_contrast_palette(dark_pref),
        ThemeStyle::Retro => retro_palette(dark_pref),
        ThemeStyle::Custom => match custom {
            Some(ct) => {
                let dark = ct.resolves_dark(dark_pref);
                resolve_from_tokens(dark, &ct.tokens_for(dark))
            }
            None => default_palette(dark_pref),
        },
    };

    if use_windows_accent && let Some(rgb) = win_accent {
        apply_windows_accent(&mut theme, rgb);
    }

    theme
}

/// Tracks the Konami code (`↑ ↑ ↓ ↓ ← → ← → B A`) to permanently unlock Retro Pixel.
#[derive(Debug, Default)]
pub struct KonamiTracker {
    progress: usize,
}

const KONAMI: [&str; 10] = ["up", "up", "down", "down", "left", "right", "left", "right", "b", "a"];

impl KonamiTracker {
    /// Feeds a normalized key token (`"up"`, `"down"`, `"left"`, `"right"`, `"b"`, `"a"`, or anything else).
    /// Returns `true` when the full 10-key sequence completes.
    pub fn push(&mut self, token: &str) -> bool {
        if token == KONAMI[self.progress] {
            self.progress += 1;
            if self.progress == KONAMI.len() {
                self.progress = 0;
                return true;
            }
            return false;
        }
        // Prefix fallback: e.g. Up, Up, Up stays at 2; any unmatched Up starts at 1.
        self.progress = if self.progress == 2 && token == "up" {
            2
        } else if token == "up" {
            1
        } else {
            0
        };
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::contrast;
    use dili_storage::ThemeBase;

    #[test]
    fn all_builtin_themes_meet_contrast() {
        let built_ins = [
            ("default light", default_palette(false), 4.5),
            ("default dark", default_palette(true), 4.5),
            ("mica light", mica_palette(false, 60), 4.5),
            ("mica dark", mica_palette(true, 60), 4.5),
            ("oled", oled_palette(), 4.5),
            ("hc light", high_contrast_palette(false), 7.0),
            ("hc dark", high_contrast_palette(true), 7.0),
            ("retro light", retro_palette(false), 4.5),
            ("retro dark", retro_palette(true), 4.5),
        ];
        for (name, t, min) in built_ins {
            assert!(t.text_surface_contrast() >= min, "{name}: text/surface {:.2} < {min}", t.text_surface_contrast());
            let on_acc = contrast(t.on_accent.to_rgb(), t.accent.to_rgb());
            assert!(on_acc >= 4.5, "{name}: on_accent/accent {on_acc:.2} < 4.5");
            let thumb = contrast(t.text.to_rgb(), t.thumb.to_rgb());
            assert!(thumb >= min, "{name}: text/thumb {thumb:.2} < {min}");
            let muted = contrast(t.muted.to_rgb(), t.surface.to_rgb());
            assert!(muted >= 4.5, "{name}: muted/surface {muted:.2} < 4.5");
            let now_txt = contrast(t.now_text.to_rgb(), t.surface.to_rgb());
            assert!(now_txt >= 4.5, "{name}: now_text/surface {now_txt:.2} < 4.5");
            for i in 0..9 {
                let c = contrast(t.courses.ink[i], t.courses.fill[i]);
                assert!(c >= 4.5, "{name}: course {i} contrast {c:.2} < 4.5");
            }
        }
    }

    #[test]
    fn oled_is_always_dark() {
        let t = resolve_theme(ThemeStyle::Oled, ThemeMode::Light, false, false, None, false, 60, None);
        assert!(t.dark);
        assert!(t.oled);
        assert_eq!(t.bg, Rgba::rgb(0, 0, 0));
    }

    #[test]
    fn windows_accent_recolours_accent_and_toasts_keeps_vermilion_now_and_skips_high_contrast() {
        let base = resolve_theme(ThemeStyle::Default, ThemeMode::Light, false, false, None, false, 60, None);
        let tinted = resolve_theme(
            ThemeStyle::Default,
            ThemeMode::Light,
            false,
            false,
            Some((0x00, 0x67, 0xC0)),
            true,
            60,
            None,
        );
        assert_ne!(tinted.accent, base.accent);
        assert_eq!(tinted.now, base.now);
        assert_eq!(tinted.toast_bg, tinted.accent);
        assert!(contrast(tinted.on_accent.to_rgb(), tinted.accent.to_rgb()) >= 4.5);
        assert!(contrast(tinted.toast_fg.to_rgb(), tinted.toast_bg.to_rgb()) >= 4.5);

        let retro =
            resolve_theme(ThemeStyle::Retro, ThemeMode::Dark, true, false, Some((0x00, 0x67, 0xC0)), true, 60, None);
        assert_eq!(retro.toast_bg, retro.accent);
        assert!(contrast(retro.toast_fg.to_rgb(), retro.toast_bg.to_rgb()) >= 4.5);

        let hc_plain = resolve_theme(ThemeStyle::HighContrast, ThemeMode::Dark, true, false, None, false, 60, None);
        let hc_acc = resolve_theme(
            ThemeStyle::HighContrast,
            ThemeMode::Dark,
            true,
            false,
            Some((0x00, 0x67, 0xC0)),
            true,
            60,
            None,
        );
        assert_eq!(hc_plain.accent, hc_acc.accent);
        assert_eq!(hc_plain.toast_bg, hc_acc.toast_bg);
    }

    #[test]
    fn system_high_contrast_auto_enables_on_system_mode() {
        let auto = resolve_theme(ThemeStyle::Default, ThemeMode::System, false, true, None, false, 60, None);
        assert!(auto.high_contrast);

        let manual = resolve_theme(ThemeStyle::Default, ThemeMode::Light, false, true, None, false, 60, None);
        assert!(!manual.high_contrast);
    }

    #[test]
    fn custom_theme_single_and_dual_mode() {
        let single = CustomTheme {
            name: "Matcha".into(),
            base: ThemeBase::Light,
            colors: ThemeTokens {
                bg: Some("#E8F0E5".into()),
                surface: Some("#F6FAF4".into()),
                text: Some("#173021".into()),
                accent: Some("#1B5E3A".into()),
                ..Default::default()
            },
            light: None,
            dark: None,
        };
        let resolved = resolve_theme(ThemeStyle::Custom, ThemeMode::Dark, true, false, None, false, 60, Some(&single));
        // Single-mode light custom theme stays light even when Dark mode is selected.
        assert!(!resolved.dark);
        assert_eq!(resolved.bg, Rgba::rgb(0xE8, 0xF0, 0xE5));

        let dual = CustomTheme {
            name: "Dual".into(),
            base: ThemeBase::Light,
            colors: ThemeTokens::default(),
            light: Some(ThemeTokens { bg: Some("#FAFAFA".into()), ..Default::default() }),
            dark: Some(ThemeTokens { bg: Some("#101018".into()), ..Default::default() }),
        };
        let d_light = resolve_theme(ThemeStyle::Custom, ThemeMode::Light, false, false, None, false, 60, Some(&dual));
        let d_dark = resolve_theme(ThemeStyle::Custom, ThemeMode::Dark, true, false, None, false, 60, Some(&dual));
        assert!(!d_light.dark);
        assert_eq!(d_light.bg, Rgba::rgb(0xFA, 0xFA, 0xFA));
        assert!(d_dark.dark);
        assert_eq!(d_dark.bg, Rgba::rgb(0x10, 0x10, 0x18));
    }

    #[test]
    fn nudge_contrast_fixes_unreadable_text() {
        let fixed = nudge_contrast(Rgb(0xCC, 0xCC, 0xCC), Rgb(0xFF, 0xFF, 0xFF), 4.5);
        assert!(contrast(fixed, Rgb(0xFF, 0xFF, 0xFF)) >= 4.5);
    }

    #[test]
    fn mica_bg_stays_opaque_for_overlays_and_transparency_scales_glass() {
        for dark in [false, true] {
            let low = mica_palette(dark, 10);
            let high = mica_palette(dark, 90);
            assert!(low.mica && high.mica);
            assert_eq!(low.backdrop, WindowBackdrop::MicaAlt);
            assert_eq!(high.backdrop, WindowBackdrop::Acrylic);
            assert_eq!(low.bg.3, 255);
            assert_eq!(high.bg.3, 255);
            assert!(high.window_bg.3 < low.window_bg.3);
            assert!(high.sidebar.3 < low.sidebar.3);
            assert!(high.surface.3 < low.surface.3);
        }
    }

    #[test]
    fn konami_sequence_unlocks_even_with_leading_noise() {
        let mut k = KonamiTracker::default();
        assert!(!k.push("up"));
        assert!(!k.push("up"));
        // Extra "up" still counts as two ups at the start of the sequence.
        for tok in ["up", "down", "down", "left", "right", "left", "right", "b"] {
            assert!(!k.push(tok));
        }
        assert!(k.push("a"));
        // Reset after completion.
        assert!(!k.push("a"));
    }
}
