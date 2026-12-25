//! HDR Palette resolution with real Album-Art Adaptive extraction, obsidian contrast boosting,
//! linear-light interpolation and animated spectrum rainbow sampling.

use super::config::VisualizerPalette;
use minstudio_gpui::{
    AetherTheme,
    gpui_kit::{Hsla, Rgba},
};

pub type Rgb3 = [f32; 3];

#[derive(Debug, Clone, Copy)]
pub struct ResolvedPalette {
    pub c1: Rgb3,
    pub c2: Rgb3,
    pub c3: Rgb3,
    pub srgb1: Rgb3,
    pub srgb2: Rgb3,
    pub srgb3: Rgb3,
    pub is_rainbow: bool,
    pub preview_hsla: (Hsla, Hsla, Hsla),
}

#[inline]
fn srgb_to_linear_rgb(c: Rgb3) -> Rgb3 {
    [
        c[0].clamp(0.0, 1.0).powf(2.15),
        c[1].clamp(0.0, 1.0).powf(2.15),
        c[2].clamp(0.0, 1.0).powf(2.15),
    ]
}

impl ResolvedPalette {
    /// Samples a vibrant linear-light HDR RGB color at normalized position `t` in `[0, 1]`.
    #[inline]
    pub fn sample(&self, t: f32, time: f32) -> Rgb3 {
        let t = t.clamp(0.0, 1.0);
        if self.is_rainbow {
            let hue = (0.50 + t * 0.72 + time * 0.045).fract();
            return srgb_to_linear_rgb(hsl_to_rgb(hue, 0.96, 0.56));
        }
        if t < 0.5 {
            lerp_rgb(self.c1, self.c2, t * 2.0)
        } else {
            lerp_rgb(self.c2, self.c3, (t - 0.5) * 2.0)
        }
    }

    #[inline]
    pub fn sample_scaled(&self, t: f32, time: f32, intensity: f32) -> Rgb3 {
        let c = self.sample(t, time);
        [c[0] * intensity, c[1] * intensity, c[2] * intensity]
    }

    /// Samples a vibrant sRGB color directly as `Hsla` for Native HiDPI GPUI vector layers.
    #[inline]
    pub fn sample_hsla(&self, t: f32, time: f32, alpha: f32) -> Hsla {
        let rgb = self.sample_srgb(t, time);
        Hsla::from(Rgba {
            r: rgb[0].clamp(0.0, 1.0),
            g: rgb[1].clamp(0.0, 1.0),
            b: rgb[2].clamp(0.0, 1.0),
            a: alpha.clamp(0.0, 1.0),
        })
    }

    /// Samples a crystal-lifted sRGB color blended slightly toward pure white (`lift` in `0..=1`)
    /// for incandescent OLED neon cores and specular crown highlights.
    #[inline]
    pub fn sample_hsla_lifted(&self, t: f32, time: f32, lift: f32, alpha: f32) -> Hsla {
        let rgb = self.sample_srgb(t, time);
        let l = lift.clamp(0.0, 1.0);
        Hsla::from(Rgba {
            r: (rgb[0] + (1.0 - rgb[0]) * l).clamp(0.0, 1.0),
            g: (rgb[1] + (1.0 - rgb[1]) * l).clamp(0.0, 1.0),
            b: (rgb[2] + (1.0 - rgb[2]) * l).clamp(0.0, 1.0),
            a: alpha.clamp(0.0, 1.0),
        })
    }

    #[inline]
    pub fn sample_srgb(&self, t: f32, time: f32) -> Rgb3 {
        let t = t.clamp(0.0, 1.0);
        if self.is_rainbow {
            let hue = (0.50 + t * 0.72 + time * 0.045).fract();
            return hsl_to_rgb(hue, 0.96, 0.58);
        }
        if t < 0.5 {
            lerp_rgb(self.srgb1, self.srgb2, t * 2.0)
        } else {
            lerp_rgb(self.srgb2, self.srgb3, (t - 0.5) * 2.0)
        }
    }
}

#[inline]
pub fn lerp_rgb(a: Rgb3, b: Rgb3, t: f32) -> Rgb3 {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn hex_rgb(hex: u32) -> Rgb3 {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
fn rgb_to_hsla(c: Rgb3) -> Hsla {
    Hsla::from(Rgba {
        r: c[0].clamp(0.0, 1.0),
        g: c[1].clamp(0.0, 1.0),
        b: c[2].clamp(0.0, 1.0),
        a: 1.0,
    })
}

#[inline]
fn hsla_to_rgb3(h: Hsla) -> Rgb3 {
    let r = h.to_rgb();
    [r.r, r.g, r.b]
}

/// Parses `#RRGGBB` or `RRGGBB` into normalized RGB `[0..1]`.
pub fn parse_hex_rgb(raw: &str) -> Option<Rgb3> {
    let s = raw.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let val = u32::from_str_radix(s, 16).ok()?;
    Some(hex_rgb(val))
}

fn rgb_to_hsl(c: Rgb3) -> (f32, f32, f32) {
    let r = c[0].clamp(0.0, 1.0);
    let g = c[1].clamp(0.0, 1.0);
    let b = c[2].clamp(0.0, 1.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min).max(1e-5)
    } else {
        d / (max + min).max(1e-5)
    };
    let h = if (max - r).abs() < 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h.fract(), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Rgb3 {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s < 1e-5 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    [
        hue2rgb(h + 1.0 / 3.0),
        hue2rgb(h),
        hue2rgb(h - 1.0 / 3.0),
    ]
}

/// Ensures extracted album artwork colors glow vibrantly against the deep Obsidian glass stage.
pub fn boost_for_obsidian(rgb: Rgb3) -> Rgb3 {
    let (h, s, l) = rgb_to_hsl(rgb);
    let boosted_s = if s < 0.10 {
        // Near-monochrome artwork -> give subtle icy cyan tint so it feels crystalline
        0.18
    } else {
        s.clamp(0.66, 0.96)
    };
    let boosted_l = l.clamp(0.54, 0.72);
    hsl_to_rgb(if s < 0.10 { 0.55 } else { h }, boosted_s, boosted_l)
}

fn derive_third_color(c1: Rgb3, c2: Rgb3) -> Rgb3 {
    let (h1, _, _) = rgb_to_hsl(c1);
    let (h2, s2, l2) = rgb_to_hsl(c2);
    // Rotate away from both h1 and h2 for luminous multi-tone bloom
    let h3 = (h2 + 0.14 + if (h2 - h1).abs() < 0.08 { 0.12 } else { 0.0 }).rem_euclid(1.0);
    hsl_to_rgb(h3, s2.clamp(0.76, 0.96), l2.clamp(0.58, 0.74))
}

/// Resolves any of the 8 palettes into HDR-ready RGB triplets + UI preview `Hsla` swatches.
pub fn resolve_palette(
    palette: VisualizerPalette,
    theme: &AetherTheme,
    dominant_hex: Option<&str>,
    accent_hex: Option<&str>,
) -> ResolvedPalette {
    let (c1, c2, c3, is_rainbow) = match palette {
        VisualizerPalette::Theme => (
            boost_for_obsidian(hsla_to_rgb3(theme.accent_from)),
            boost_for_obsidian(hsla_to_rgb3(theme.accent_lobe3)),
            boost_for_obsidian(hsla_to_rgb3(theme.accent_to)),
            false,
        ),
        VisualizerPalette::Adaptive => {
            let parsed_dom = dominant_hex.and_then(parse_hex_rgb);
            let parsed_acc = accent_hex.and_then(parse_hex_rgb);
            match (parsed_dom, parsed_acc) {
                (Some(d), Some(a)) => {
                    let b1 = boost_for_obsidian(d);
                    let b2 = boost_for_obsidian(a);
                    let b3 = derive_third_color(b1, b2);
                    (b1, b2, b3, false)
                }
                (Some(d), None) | (None, Some(d)) => {
                    let b1 = boost_for_obsidian(d);
                    let (h, s, l) = rgb_to_hsl(b1);
                    let b2 = hsl_to_rgb((h + 0.11).rem_euclid(1.0), s, (l + 0.05).min(0.75));
                    let b3 = hsl_to_rgb((h + 0.24).rem_euclid(1.0), s, l);
                    (b1, b2, b3, false)
                }
                (None, None) => (
                    hex_rgb(0x2DD4BF),
                    hex_rgb(0x38BDF8),
                    hex_rgb(0xA855F7),
                    false,
                ),
            }
        }
        VisualizerPalette::Borealis => (
            hex_rgb(0x10B981),
            hex_rgb(0x06B6D4),
            hex_rgb(0x3B82F6),
            false,
        ),
        VisualizerPalette::Neon => (
            hex_rgb(0x00F5D4),
            hex_rgb(0xFF2A85),
            hex_rgb(0x8B5CF6),
            false,
        ),
        VisualizerPalette::Sunset => (
            hex_rgb(0xFBBF24),
            hex_rgb(0xFB7185),
            hex_rgb(0xA855F7),
            false,
        ),
        VisualizerPalette::Synthwave => (
            hex_rgb(0xFF007F),
            hex_rgb(0xA855F7),
            hex_rgb(0x00E5FF),
            false,
        ),
        VisualizerPalette::Rainbow => (
            hex_rgb(0x22D3EE),
            hex_rgb(0xFACC15),
            hex_rgb(0xEC4899),
            true,
        ),
        VisualizerPalette::Mono => (
            hex_rgb(0xF8FAFC),
            hex_rgb(0xBAE6FD),
            hex_rgb(0x64748B),
            false,
        ),
    };

    ResolvedPalette {
        c1: srgb_to_linear_rgb(c1),
        c2: srgb_to_linear_rgb(c2),
        c3: srgb_to_linear_rgb(c3),
        srgb1: c1,
        srgb2: c2,
        srgb3: c3,
        is_rainbow,
        preview_hsla: (rgb_to_hsla(c1), rgb_to_hsla(c2), rgb_to_hsla(c3)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minstudio_gpui::{AppId, BackdropStatus, ThemeMode};

    #[test]
    fn dark_album_hex_gets_obsidian_visibility_boost() {
        let dark = parse_hex_rgb("#10141c").expect("valid hex");
        let boosted = boost_for_obsidian(dark);
        let (_, _, l) = rgb_to_hsl(boosted);
        assert!(l >= 0.50, "expected boosted lightness >= 0.50, got {l}");
    }

    #[test]
    fn adaptive_palette_uses_real_album_colors() {
        let theme = AetherTheme::resolve(
            AppId::MinPlayer,
            ThemeMode::VisionGlass,
            None,
            BackdropStatus::Disabled,
        );
        let red_album = resolve_palette(
            VisualizerPalette::Adaptive,
            &theme,
            Some("#e11d48"),
            Some("#f59e0b"),
        );
        let blue_album = resolve_palette(
            VisualizerPalette::Adaptive,
            &theme,
            Some("#0284c7"),
            Some("#22d3ee"),
        );
        assert!(red_album.c1[0] > blue_album.c1[0]);
        assert!(blue_album.c1[2] > red_album.c1[2]);
    }

    #[test]
    fn rainbow_samples_distinct_hues() {
        let theme = AetherTheme::resolve(
            AppId::MinPlayer,
            ThemeMode::VisionGlass,
            None,
            BackdropStatus::Disabled,
        );
        let pal = resolve_palette(VisualizerPalette::Rainbow, &theme, None, None);
        let a = pal.sample(0.0, 0.0);
        let b = pal.sample(0.5, 0.0);
        let dist = (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs();
        assert!(dist > 0.2);
    }
}
