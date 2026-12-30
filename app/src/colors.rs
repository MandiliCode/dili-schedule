//! Colours for a custom hue picked on the hue ring: the pale block fill and dark text
//! (light mode), the deep fill and pale text (dark mode), and the small colour square.
//!
//! They use the same lightness and chroma as the preset colours (measured in OKLCH from
//! the palette in `theme.slint`), so a custom course looks like it belongs. The text is
//! nudged until it reads at least 5:1 against its block, whatever the hue.

/// A colour as 8-bit sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// A colour as 8-bit sRGBA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self(r, g, b, 255)
    }

    pub const fn from_rgb(c: Rgb) -> Self {
        Self(c.0, c.1, c.2, 255)
    }

    pub const fn to_rgb(self) -> Rgb {
        Rgb(self.0, self.1, self.2)
    }

    pub fn to_slint(self) -> slint::Color {
        slint::Color::from_argb_u8(self.3, self.0, self.1, self.2)
    }
}

impl Rgb {
    pub fn to_slint(self) -> slint::Color {
        slint::Color::from_rgb_u8(self.0, self.1, self.2)
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    /// Parses `#RGB`, `#RRGGBB`, or `#RRGGBBAA`.
    pub fn parse_hex(s: &str) -> Option<Rgba> {
        let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
        match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                Some(Rgba(r, g, b, 255))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Rgba(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                Some(Rgba(r, g, b, a))
            }
            _ => None,
        }
    }

    /// Linear blend in sRGB (`t = 0.0` is `self`, `t = 1.0` is `other`).
    pub fn mix(self, other: Rgb, t: f64) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (f64::from(a) * (1.0 - t) + f64::from(b) * t).round() as u8;
        Rgb(lerp(self.0, other.0), lerp(self.1, other.1), lerp(self.2, other.2))
    }

    /// Converts sRGB to `(hue 0..=360, sat 0..=100, light 0..=100)`.
    pub fn to_hsl(self) -> (u16, u8, u8) {
        let r = f64::from(self.0) / 255.0;
        let g = f64::from(self.1) / 255.0;
        let b = f64::from(self.2) / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) / 2.0;
        let d = max - min;
        if d < 1e-6 {
            return (0, 0, (l * 100.0).round() as u8);
        }
        let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        let h = if (max - r).abs() < 1e-6 {
            ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
        } else if (max - g).abs() < 1e-6 {
            ((b - r) / d + 2.0) * 60.0
        } else {
            ((r - g) / d + 4.0) * 60.0
        };
        (
            h.round().clamp(0.0, 360.0) as u16 % 360,
            (s * 100.0).round().clamp(0.0, 100.0) as u8,
            (l * 100.0).round().clamp(0.0, 100.0) as u8,
        )
    }

    /// Converts `(hue 0..=360, sat 0..=100, light 0..=100)` to sRGB.
    pub fn from_hsl(h: u16, s: u8, l: u8) -> Rgb {
        let h = f64::from(h % 360);
        let s = f64::from(s.min(100)) / 100.0;
        let l = f64::from(l.min(100)) / 100.0;
        let a = s * l.min(1.0 - l);
        let f = |n: f64| {
            let k = (n + h / 30.0) % 12.0;
            let v = l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        };
        Rgb(f(0.0), f(8.0), f(4.0))
    }
}

/// Picks crisp light or dark ink for text sitting on `bg`.
pub fn best_on_color(bg: Rgb) -> Rgb {
    let white = Rgb(0xFF, 0xFF, 0xFF);
    let ink = Rgb(0x14, 0x14, 0x16);
    if contrast(white, bg) >= contrast(ink, bg) { white } else { ink }
}

/// Nudges `fg` lightness away from `bg` until `contrast(result, bg) >= min_ratio` (preserving hue).
pub fn nudge_contrast(fg: Rgb, bg: Rgb, min_ratio: f64) -> Rgb {
    if contrast(fg, bg) >= min_ratio {
        return fg;
    }
    let (h, s, l) = fg.to_hsl();
    let go_light = contrast(Rgb(255, 255, 255), bg) >= contrast(Rgb(0, 0, 0), bg);
    let mut cur_l = l as i32;
    let step = if go_light { 2 } else { -2 };
    while (0..=100).contains(&cur_l) {
        let candidate = Rgb::from_hsl(h, s, cur_l as u8);
        if contrast(candidate, bg) >= min_ratio {
            return candidate;
        }
        cur_l += step;
    }
    if go_light { Rgb(0xF5, 0xF5, 0xF5) } else { Rgb(0x14, 0x14, 0x16) }
}

/// All the colours one custom hue needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HueColors {
    pub fill_light: Rgb,
    pub ink_light: Rgb,
    pub fill_dark: Rgb,
    pub ink_dark: Rgb,
    pub dot: Rgb,
}

/// Lowest text contrast a custom colour is allowed (the presets are at 5.6 or more).
const MIN_CONTRAST: f64 = 5.0;

impl HueColors {
    pub fn for_hue(hue: u16) -> HueColors {
        let h = f64::from(hue % 360);
        let fill_light = oklch(0.87, 0.072, h);
        let fill_dark = oklch(0.335, 0.095, h);
        // Darken (light mode) or lighten (dark mode) the text until it reads well.
        let mut l = 0.42;
        let mut ink_light = oklch(l, 0.12, h);
        while contrast(ink_light, fill_light) < MIN_CONTRAST && l > 0.1 {
            l -= 0.02;
            ink_light = oklch(l, 0.12, h);
        }
        let mut l = 0.83;
        let mut ink_dark = oklch(l, 0.10, h);
        while contrast(ink_dark, fill_dark) < MIN_CONTRAST && l < 0.98 {
            l += 0.02;
            ink_dark = oklch(l, 0.10, h);
        }
        HueColors { fill_light, ink_light, fill_dark, ink_dark, dot: oklch(0.71, 0.13, h) }
    }
}

/// OKLCH → sRGB. Out-of-gamut colours lose chroma until they fit, keeping lightness and hue.
pub fn oklch(l: f64, c: f64, h: f64) -> Rgb {
    let mut c = c;
    loop {
        if let Some(rgb) = oklch_in_gamut(l, c, h) {
            return rgb;
        }
        c -= 0.005;
        if c <= 0.0 {
            return oklch_in_gamut(l, 0.0, h).unwrap_or(Rgb(128, 128, 128));
        }
    }
}

fn oklch_in_gamut(l: f64, c: f64, h: f64) -> Option<Rgb> {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    // OKLab → linear sRGB (Björn Ottosson's matrices).
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3;
    let g = -1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701 * s3;
    let ok = |v: f64| (-0.0005..=1.0005).contains(&v);
    if !(ok(r) && ok(g) && ok(bl)) {
        return None;
    }
    Some(Rgb(encode(r), encode(g), encode(bl)))
}

fn encode(linear: f64) -> u8 {
    let v = linear.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

fn luminance(c: Rgb) -> f64 {
    let lin = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.040_45 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

/// WCAG contrast ratio, 1–21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hue_is_readable() {
        for hue in 0..360 {
            let c = HueColors::for_hue(hue);
            assert!(contrast(c.ink_light, c.fill_light) >= MIN_CONTRAST, "light {hue}: {c:?}");
            assert!(contrast(c.ink_dark, c.fill_dark) >= MIN_CONTRAST, "dark {hue}: {c:?}");
        }
    }

    #[test]
    fn matches_the_presets_closely() {
        // Preset blue (hue 253) is #BDD9F8 / #1B4675 in light mode.
        let c = HueColors::for_hue(253);
        let close = |a: Rgb, b: Rgb| {
            (i16::from(a.0) - i16::from(b.0)).abs() < 24 && (i16::from(a.2) - i16::from(b.2)).abs() < 24
        };
        assert!(close(c.fill_light, Rgb(0xBD, 0xD9, 0xF8)), "{:?}", c.fill_light);
        assert!(close(c.ink_light, Rgb(0x1B, 0x46, 0x75)), "{:?}", c.ink_light);
    }

    #[test]
    fn white_and_black() {
        assert_eq!(oklch(1.0, 0.0, 0.0), Rgb(255, 255, 255));
        assert_eq!(oklch(0.0, 0.0, 0.0), Rgb(0, 0, 0));
        assert!((contrast(Rgb(0, 0, 0), Rgb(255, 255, 255)) - 21.0).abs() < 0.01);
    }
}
