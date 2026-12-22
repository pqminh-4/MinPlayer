//! Signature 60 FPS Audio Spectrum & Tactile Sonic Disc Canvas for MinPlayer
//! (MinDesign v3.2 — Option 4: Tactile Aurora Glass).

use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::Canvas;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use minstudio_ui::StudioTheme;

/// 48-bar rounded-pill 60 FPS Audio Spectrum with tri-stop Borealis / Mood gradient,
/// optional subtle EQ profile shaping, soft lower bloom, and luminous Fresnel peak caps.
#[derive(Debug, Clone)]
pub struct SpectrumProgram {
    pub theme: StudioTheme,
    pub phase: f32,
    pub playing: bool,
    pub bands: usize,
    pub eq_gains: [f32; 5],
}

impl<Message> canvas::Program<Message> for SpectrumProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = self.bands.max(16);
        let gap = 3.5;
        let bar_w = ((bounds.width - gap * (count as f32 - 1.0)) / count as f32).max(2.5);
        let h = bounds.height.max(24.0);
        let radius = (bar_w * 0.5).clamp(2.0, 4.5);

        for i in 0..count {
            let norm_x = i as f32 / (count as f32 - 1.0);
            let env = 1.0 - (norm_x * 2.0 - 1.0).abs() * 0.36;

            // Interpolate 5-band tactile EQ multiplier across the bar span
            let eq_pos = norm_x * 4.0;
            let eq_lo = (eq_pos.floor() as usize).min(4);
            let eq_hi = (eq_lo + 1).min(4);
            let eq_frac = eq_pos - eq_lo as f32;
            let eq_gain = self.eq_gains[eq_lo] + (self.eq_gains[eq_hi] - self.eq_gains[eq_lo]) * eq_frac;

            let amp = if self.playing {
                let wave1 = ((self.phase * 2.5 + i as f32 * 0.38).sin() * 0.5 + 0.5) * 0.56;
                let wave2 = ((self.phase * 4.2 - i as f32 * 0.25).cos() * 0.5 + 0.5) * 0.34;
                let wave3 = ((self.phase * 1.4 + i as f32 * 0.14).sin() * 0.5 + 0.5) * 0.16;
                ((wave1 + wave2 + wave3) * env * eq_gain).clamp(0.12, 0.96)
            } else {
                let wave = 0.24
                    + (i as f32 * 0.44).sin().abs() * 0.34
                    + (i as f32 * 0.19).cos().abs() * 0.18;
                (wave * env * eq_gain).clamp(0.14, 0.78)
            };

            let bar_h = (amp * (h - 8.0)).max(6.0);
            let x = i as f32 * (bar_w + gap);
            let y = h - bar_h;

            // Borealis Emerald -> Laser Cyan -> Periwinkle Violet smooth triad
            let color = blend_triad(
                self.theme.accent_from,
                self.theme.accent_lobe3,
                self.theme.accent_to,
                norm_x,
            );

            // Soft aurora bloom halo behind bar on dark glossy themes
            if self.theme.is_dark && !self.theme.is_lite {
                let glow = Path::rounded_rectangle(
                    Point::new((x - 1.0).max(0.0), (y - 1.0).max(0.0)),
                    Size::new(bar_w + 2.0, bar_h + 1.0),
                    (radius + 1.0).into(),
                );
                frame.fill(&glow, Color { a: 0.16, ..color });
            }

            let bar = Path::rounded_rectangle(Point::new(x, y), Size::new(bar_w, bar_h), radius.into());
            frame.fill(&bar, color);

            // Luminous top specular tip
            let cap = Path::rounded_rectangle(
                Point::new(x, y),
                Size::new(bar_w, 3.0_f32.min(bar_h)),
                radius.into(),
            );
            frame.fill(
                &cap,
                Color::from_rgba(1.0, 1.0, 1.0, if self.theme.is_dark { 0.65 } else { 0.42 }),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Sculptural 3D Borealis Sonic Disc Canvas displayed when a track has no embedded album cover.
#[derive(Debug, Clone)]
pub struct SonicCoverProgram {
    pub theme: StudioTheme,
    pub phase: f32,
    pub playing: bool,
}

impl<Message> canvas::Program<Message> for SonicCoverProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let center = Point::new(w * 0.5, h * 0.5);
        let min_dim = w.min(h);
        let pulse = if self.playing {
            1.0 + (self.phase * 2.2).sin() * 0.045
        } else {
            1.0
        };

        // Deep crystalline backdrop tile
        let card = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), 20.0.into());
        frame.fill(
            &card,
            if self.theme.is_dark {
                Color::from_rgba(0.055, 0.115, 0.175, 0.92)
            } else {
                Color::from_rgba(0.91, 0.96, 1.0, 0.94)
            },
        );

        // Layered Ambilight Borealis aura orbs
        let orb1 = Path::circle(
            Point::new(center.x - min_dim * 0.12, center.y - min_dim * 0.14),
            min_dim * 0.34 * pulse,
        );
        frame.fill(
            &orb1,
            Color {
                a: if self.theme.is_dark { 0.34 } else { 0.22 },
                ..self.theme.accent_from
            },
        );

        let orb2 = Path::circle(
            Point::new(center.x + min_dim * 0.16, center.y + min_dim * 0.14),
            min_dim * 0.30,
        );
        frame.fill(
            &orb2,
            Color {
                a: if self.theme.is_dark { 0.28 } else { 0.18 },
                ..self.theme.accent_to
            },
        );

        // Concentric precision sonic rings
        for &(factor, alpha, width) in &[
            (0.36_f32, 0.36_f32, 1.2_f32),
            (0.25_f32, 0.58_f32, 1.5_f32),
            (0.13_f32, 0.28_f32, 1.0_f32),
        ] {
            let ring = Path::circle(center, min_dim * factor * pulse);
            frame.stroke(
                &ring,
                Stroke::default()
                    .with_color(Color::from_rgba(
                        self.theme.accent_lobe3.r,
                        self.theme.accent_lobe3.g,
                        self.theme.accent_lobe3.b,
                        alpha,
                    ))
                    .with_width(width),
            );
        }

        // Specular Fresnel bevel border
        frame.stroke(
            &card,
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, if self.theme.is_dark { 0.34 } else { 0.72 }))
                .with_width(1.2),
        );

        vec![frame.into_geometry()]
    }
}

fn blend_triad(a: Color, b: Color, c: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        let k = t * 2.0;
        Color::from_rgba(
            a.r + (b.r - a.r) * k,
            a.g + (b.g - a.g) * k,
            a.b + (b.b - a.b) * k,
            0.94,
        )
    } else {
        let k = (t - 0.5) * 2.0;
        Color::from_rgba(
            b.r + (c.r - b.r) * k,
            b.g + (c.g - b.g) * k,
            b.b + (c.b - b.b) * k,
            0.94,
        )
    }
}

pub fn spectrum_canvas<'a, Message: 'a>(
    theme: StudioTheme,
    phase: f32,
    playing: bool,
    height: f32,
    eq_gains: [f32; 5],
) -> Element<'a, Message> {
    Canvas::new(SpectrumProgram {
        theme,
        phase,
        playing,
        bands: 48,
        eq_gains,
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

pub fn sonic_cover_canvas<'a, Message: 'a>(
    theme: StudioTheme,
    phase: f32,
    playing: bool,
    size: f32,
) -> Element<'a, Message> {
    Canvas::new(SonicCoverProgram {
        theme,
        phase,
        playing,
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}
