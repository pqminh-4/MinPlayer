//! Configuration, style catalog (12 flagship Shader/VJ styles + Off), 8 HDR palettes & quality tiers.

use serde::{Deserialize, Serialize};

pub const VISUALIZER_SETTINGS_KEY: &str = "visualizer_v3_config";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualizerCategory {
    Spectrum,
    Waves,
    Radial,
    Cosmic3D,
}

impl VisualizerCategory {
    pub const ALL: [Self; 4] = [Self::Spectrum, Self::Waves, Self::Radial, Self::Cosmic3D];

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::Spectrum, true) => "Phổ tần",
            (Self::Spectrum, false) => "Spectrum",
            (Self::Waves, true) => "Sóng & Cực quang",
            (Self::Waves, false) => "Waves & Aurora",
            (Self::Radial, true) => "Đĩa tròn & Nghệ thuật",
            (Self::Radial, false) => "Radial & Vinyl",
            (Self::Cosmic3D, true) => "Vũ trụ & 3D VJ",
            (Self::Cosmic3D, false) => "Cosmic & 3D VJ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualizerStyle {
    // Spectrum
    PrismBars,
    MirrorPulse,
    LedMatrix,
    // Waves & Aurora
    AuroraSilk,
    LiquidWave,
    PlasmaFlame,
    // Radial & Vinyl
    SolarHalo,
    VinylBloom,
    OrbitalRings,
    // Cosmic & 3D VJ
    NebulaParticles,
    HyperTunnel,
    CyberTerrain,
    // Disabled
    Off,
}

impl VisualizerStyle {
    #[cfg(test)]
    pub const ALL_ACTIVE: [Self; 12] = [
        Self::PrismBars,
        Self::MirrorPulse,
        Self::LedMatrix,
        Self::AuroraSilk,
        Self::LiquidWave,
        Self::PlasmaFlame,
        Self::SolarHalo,
        Self::VinylBloom,
        Self::OrbitalRings,
        Self::NebulaParticles,
        Self::HyperTunnel,
        Self::CyberTerrain,
    ];

    pub const ALL: [Self; 13] = [
        Self::PrismBars,
        Self::MirrorPulse,
        Self::LedMatrix,
        Self::AuroraSilk,
        Self::LiquidWave,
        Self::PlasmaFlame,
        Self::SolarHalo,
        Self::VinylBloom,
        Self::OrbitalRings,
        Self::NebulaParticles,
        Self::HyperTunnel,
        Self::CyberTerrain,
        Self::Off,
    ];

    pub const fn by_category(cat: VisualizerCategory) -> &'static [Self] {
        match cat {
            VisualizerCategory::Spectrum => &[Self::PrismBars, Self::MirrorPulse, Self::LedMatrix],
            VisualizerCategory::Waves => &[Self::AuroraSilk, Self::LiquidWave, Self::PlasmaFlame],
            VisualizerCategory::Radial => &[Self::SolarHalo, Self::VinylBloom, Self::OrbitalRings],
            VisualizerCategory::Cosmic3D => &[
                Self::NebulaParticles,
                Self::HyperTunnel,
                Self::CyberTerrain,
            ],
        }
    }

    #[cfg(test)]
    pub const fn category(self) -> Option<VisualizerCategory> {
        match self {
            Self::PrismBars | Self::MirrorPulse | Self::LedMatrix => {
                Some(VisualizerCategory::Spectrum)
            }
            Self::AuroraSilk | Self::LiquidWave | Self::PlasmaFlame => {
                Some(VisualizerCategory::Waves)
            }
            Self::SolarHalo | Self::VinylBloom | Self::OrbitalRings => {
                Some(VisualizerCategory::Radial)
            }
            Self::NebulaParticles | Self::HyperTunnel | Self::CyberTerrain => {
                Some(VisualizerCategory::Cosmic3D)
            }
            Self::Off => None,
        }
    }

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::PrismBars, true) => "Cột Phổ Pha Lê",
            (Self::PrismBars, false) => "Prism Spectrum",
            (Self::MirrorPulse, true) => "Sóng Đối Xứng",
            (Self::MirrorPulse, false) => "Mirror Pulse",
            (Self::LedMatrix, true) => "Đèn LED Hi-Fi",
            (Self::LedMatrix, false) => "Hi-Fi LED",
            (Self::AuroraSilk, true) => "Dải Lụa Cực Quang",
            (Self::AuroraSilk, false) => "Aurora Silk",
            (Self::LiquidWave, true) => "Sóng Thực Studio",
            (Self::LiquidWave, false) => "Liquid Scope",
            (Self::PlasmaFlame, true) => "Ngọn Lửa Plasma",
            (Self::PlasmaFlame, false) => "Plasma Flame",
            (Self::SolarHalo, true) => "Vòng Hào Quang",
            (Self::SolarHalo, false) => "Solar Halo",
            (Self::VinylBloom, true) => "Đĩa Than Bìa Nhạc",
            (Self::VinylBloom, false) => "Vinyl Bloom",
            (Self::OrbitalRings, true) => "Vòng Năng Lượng",
            (Self::OrbitalRings, false) => "Orbital Plasma",
            (Self::NebulaParticles, true) => "Hạt Vũ Trụ",
            (Self::NebulaParticles, false) => "Nebula Field",
            (Self::HyperTunnel, true) => "Đường Hầm 3D",
            (Self::HyperTunnel, false) => "Hyper Tunnel",
            (Self::CyberTerrain, true) => "Lưới Địa Hình 3D",
            (Self::CyberTerrain, false) => "Cyber Terrain",
            (Self::Off, true) => "Tắt sóng",
            (Self::Off, false) => "Off",
        }
    }

    pub const fn tag(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::PrismBars, true) => "Pha lê · Gương",
            (Self::PrismBars, false) => "Crystal · Mirror",
            (Self::MirrorPulse, true) => "Tia lửa · Bass",
            (Self::MirrorPulse, false) => "Sparks · Bass",
            (Self::LedMatrix, true) => "Phòng thu Hi-Fi",
            (Self::LedMatrix, false) => "Studio Rack",
            (Self::AuroraSilk, true) => "Cực quang mượt",
            (Self::AuroraSilk, false) => "Northern Lights",
            (Self::LiquidWave, true) => "Oscilloscope L/R",
            (Self::LiquidWave, false) => "Stereo Scope",
            (Self::PlasmaFlame, true) => "Lửa năng lượng",
            (Self::PlasmaFlame, false) => "Fluid Fire",
            (Self::SolarHalo, true) => "Xung kích bass",
            (Self::SolarHalo, false) => "Shockwave Corona",
            (Self::VinylBloom, true) => "Bìa nhạc xoay",
            (Self::VinylBloom, false) => "Spinning Art",
            (Self::OrbitalRings, true) => "Quỹ đạo 3D",
            (Self::OrbitalRings, false) => "3D Plasma Orbits",
            (Self::NebulaParticles, true) => "Chòm sao 3D",
            (Self::NebulaParticles, false) => "Starfield Links",
            (Self::HyperTunnel, true) => "Không gian Warp",
            (Self::HyperTunnel, false) => "3D Warp Tunnel",
            (Self::CyberTerrain, true) => "Núi Synthwave",
            (Self::CyberTerrain, false) => "Synthwave Grid",
            (Self::Off, true) => "Tối giản",
            (Self::Off, false) => "Minimal",
        }
    }

    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub const fn next(self) -> Self {
        match self {
            Self::PrismBars => Self::MirrorPulse,
            Self::MirrorPulse => Self::LedMatrix,
            Self::LedMatrix => Self::AuroraSilk,
            Self::AuroraSilk => Self::LiquidWave,
            Self::LiquidWave => Self::PlasmaFlame,
            Self::PlasmaFlame => Self::SolarHalo,
            Self::SolarHalo => Self::VinylBloom,
            Self::VinylBloom => Self::OrbitalRings,
            Self::OrbitalRings => Self::NebulaParticles,
            Self::NebulaParticles => Self::HyperTunnel,
            Self::HyperTunnel => Self::CyberTerrain,
            Self::CyberTerrain | Self::Off => Self::PrismBars,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::PrismBars | Self::Off => Self::CyberTerrain,
            Self::MirrorPulse => Self::PrismBars,
            Self::LedMatrix => Self::MirrorPulse,
            Self::AuroraSilk => Self::LedMatrix,
            Self::LiquidWave => Self::AuroraSilk,
            Self::PlasmaFlame => Self::LiquidWave,
            Self::SolarHalo => Self::PlasmaFlame,
            Self::VinylBloom => Self::SolarHalo,
            Self::OrbitalRings => Self::VinylBloom,
            Self::NebulaParticles => Self::OrbitalRings,
            Self::HyperTunnel => Self::NebulaParticles,
            Self::CyberTerrain => Self::HyperTunnel,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualizerPalette {
    Theme,
    Adaptive,
    Borealis,
    Neon,
    Sunset,
    Synthwave,
    Rainbow,
    Mono,
}

impl VisualizerPalette {
    pub const ALL: [Self; 8] = [
        Self::Theme,
        Self::Adaptive,
        Self::Borealis,
        Self::Neon,
        Self::Sunset,
        Self::Synthwave,
        Self::Rainbow,
        Self::Mono,
    ];

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::Theme, true) => "Theme Aurora",
            (Self::Theme, false) => "Aurora Theme",
            (Self::Adaptive, true) => "Bìa nhạc",
            (Self::Adaptive, false) => "Album Art",
            (Self::Borealis, true) => "Cực Quang Lục",
            (Self::Borealis, false) => "Borealis",
            (Self::Neon, true) => "Cyber Neon",
            (Self::Neon, false) => "Cyber Neon",
            (Self::Sunset, true) => "Hoàng Hôn",
            (Self::Sunset, false) => "Sunset",
            (Self::Synthwave, true) => "Synthwave 84",
            (Self::Synthwave, false) => "Synthwave 84",
            (Self::Rainbow, true) => "Cầu Vồng Phổ",
            (Self::Rainbow, false) => "Spectrum",
            (Self::Mono, true) => "Pha Lê Bạc",
            (Self::Mono, false) => "Crystal Silver",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualizerQuality {
    Performance,
    Balanced,
    Ultra,
}

impl VisualizerQuality {
    pub const ALL: [Self; 3] = [Self::Performance, Self::Balanced, Self::Ultra];

    pub const fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Performance => (480, 270),
            Self::Balanced => (640, 360),
            Self::Ultra => (880, 496),
        }
    }

    /// Computes exact aspect-ratio-matched underlay dimensions for any viewport (Normal / Full Stage / Ultrawide).
    /// Prevents 2:1 stretching distortion on circular & 3D styles while keeping 60 FPS smooth.
    pub fn aspect_matched_dimensions(self, viewport_w: f32, viewport_h: f32) -> (u32, u32) {
        let max_edge = match self {
            Self::Performance => 480.0f32,
            Self::Balanced => 640.0f32,
            Self::Ultra => 880.0f32,
        };
        let vw = viewport_w.max(64.0);
        let vh = viewport_h.max(64.0);
        let aspect = (vw / vh).clamp(0.45, 4.5);
        let (rw, rh) = if aspect >= 1.0 {
            let w = max_edge;
            let h = (w / aspect).clamp(128.0, max_edge);
            (w, h)
        } else {
            let h = max_edge;
            let w = (h * aspect).clamp(128.0, max_edge);
            (w, h)
        };
        // Round to multiples of 8 for clean 1/4-res bloom alignment
        let w = (((rw / 8.0).round() as u32) * 8).max(128);
        let h = (((rh / 8.0).round() as u32) * 8).max(96);
        (w, h)
    }

    pub const fn label(self, is_vi: bool) -> &'static str {
        match (self, is_vi) {
            (Self::Performance, true) => "Tiết kiệm · Vector HiDPI",
            (Self::Performance, false) => "Eco · Vector HiDPI",
            (Self::Balanced, true) => "Cân bằng · OLED HiDPI",
            (Self::Balanced, false) => "Balanced · OLED HiDPI",
            (Self::Ultra, true) => "Siêu nét · Ultra OLED",
            (Self::Ultra, false) => "Ultra · Studio OLED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualizerPickerTab {
    Styles,
    Tuning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualizerConfig {
    pub style: VisualizerStyle,
    pub palette: VisualizerPalette,
    pub sensitivity: f32,
    pub smoothing: f32,
    pub bloom_intensity: f32,
    pub trail_persistence: f32,
    pub quality: VisualizerQuality,
    pub auto_cycle: bool,
    pub full_stage_lyrics: bool,
}

impl Default for VisualizerConfig {
    fn default() -> Self {
        Self {
            style: VisualizerStyle::AuroraSilk,
            palette: VisualizerPalette::Theme,
            sensitivity: 1.05,
            smoothing: 0.66,
            bloom_intensity: 1.0,
            trail_persistence: 0.62,
            quality: VisualizerQuality::Balanced,
            auto_cycle: false,
            full_stage_lyrics: true,
        }
    }
}

impl VisualizerConfig {
    pub fn clamped(mut self) -> Self {
        self.sensitivity = self.sensitivity.clamp(0.5, 2.0);
        self.smoothing = self.smoothing.clamp(0.25, 0.90);
        self.bloom_intensity = self.bloom_intensity.clamp(0.0, 1.5);
        self.trail_persistence = self.trail_persistence.clamp(0.0, 0.92);
        self
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(raw: &str) -> Self {
        serde_json::from_str::<Self>(raw)
            .map(Self::clamped)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_12_active_styles_and_8_palettes_valid() {
        assert_eq!(VisualizerStyle::ALL_ACTIVE.len(), 12);
        assert_eq!(VisualizerStyle::ALL.len(), 13);
        assert_eq!(VisualizerPalette::ALL.len(), 8);

        let mut total_cat = 0usize;
        for cat in VisualizerCategory::ALL {
            assert!(!cat.label(true).is_empty());
            assert!(!cat.label(false).is_empty());
            let members = VisualizerStyle::by_category(cat);
            for &m in members {
                assert_eq!(m.category(), Some(cat));
            }
            total_cat += members.len();
        }
        assert_eq!(VisualizerStyle::Off.category(), None);
        assert_eq!(total_cat, 12);

        let mut cur = VisualizerStyle::PrismBars;
        for _ in 0..12 {
            assert!(!cur.label(true).is_empty());
            assert!(!cur.label(false).is_empty());
            assert!(!cur.tag(true).is_empty());
            assert_eq!(cur.next().prev(), cur);
            cur = cur.next();
        }
        assert_eq!(cur, VisualizerStyle::PrismBars);
    }

    #[test]
    fn config_json_roundtrip_and_clamping() {
        let cfg = VisualizerConfig {
            style: VisualizerStyle::CyberTerrain,
            palette: VisualizerPalette::Synthwave,
            sensitivity: 9.9,
            smoothing: 0.01,
            bloom_intensity: 3.0,
            trail_persistence: -1.0,
            quality: VisualizerQuality::Ultra,
            auto_cycle: true,
            full_stage_lyrics: false,
        };
        let parsed = VisualizerConfig::from_json(&cfg.to_json());
        assert_eq!(parsed.style, VisualizerStyle::CyberTerrain);
        assert_eq!(parsed.palette, VisualizerPalette::Synthwave);
        assert!((parsed.sensitivity - 2.0).abs() < 1e-5);
        assert!((parsed.smoothing - 0.25).abs() < 1e-5);
        assert!((parsed.bloom_intensity - 1.5).abs() < 1e-5);
        assert!((parsed.trail_persistence - 0.0).abs() < 1e-5);
        assert!(parsed.auto_cycle);
        assert!(!parsed.full_stage_lyrics);
    }
}
