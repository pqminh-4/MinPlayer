#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod spectrum;

use app::MinPlayerApp;
use minstudio_ui::{AppId, LayoutPreset, MoodId, StudioTheme, ThemeMode};

fn main() -> iced::Result {
    if std::env::args().any(|a| a == "--smoke-test") {
        let preset = LayoutPreset::default_for_app(AppId::MinPlayer);
        assert_eq!(preset, LayoutPreset::TactileAurora);
        for mode in ThemeMode::ALL {
            let t = StudioTheme::new(AppId::MinPlayer, mode, None);
            assert_eq!(t.palette.app, AppId::MinPlayer);
            for mood in MoodId::ALL {
                let m = StudioTheme::new(AppId::MinPlayer, mode, Some(mood));
                assert_eq!(m.palette.mood, Some(mood));
            }
        }
        assert!(
            app::load_window_icon().is_some(),
            "Embedded MinPlayer window icon failed to decode"
        );
        assert!(
            minplayer_core::updater::decode_embedded_public_key().is_ok(),
            "Embedded Ed25519 updater public key failed to decode"
        );
        println!(
            "minplayer-iced v{} smoke-test OK: AppId::MinPlayer (Borealis Emerald) x 5 modes · MinDesign v3.2 Option 4 ({}) x {} moods + {} embedded fonts + Ed25519 updater.",
            env!("CARGO_PKG_VERSION"),
            preset.label_en(),
            MoodId::ALL.len(),
            minstudio_ui::fonts::ALL_FONT_BYTES.len()
        );
        return Ok(());
    }

    let mut daemon = iced::daemon(MinPlayerApp::boot, MinPlayerApp::update, MinPlayerApp::view)
        .title(MinPlayerApp::title)
        .theme(MinPlayerApp::theme)
        .style(MinPlayerApp::style)
        .subscription(MinPlayerApp::subscription)
        .default_font(minstudio_ui::fonts::UI_REGULAR)
        .antialiasing(true);

    for font_bytes in minstudio_ui::fonts::ALL_FONT_BYTES {
        daemon = daemon.font(*font_bytes);
    }

    daemon.run()
}
