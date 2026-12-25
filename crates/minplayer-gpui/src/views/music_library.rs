//! Music Stage (12-Style Shader/VJ Aurora Visualizer v3 + Synced LRCLIB Lyrics), Playlists, Streams, Insights & Settings views.

use crate::state::{PlayerStore, format_ms};
use crate::views::visualizer_picker::{
    render_visualizer_picker_overlay, render_visualizer_toolbar,
};
use crate::visualizer::{VisualizerStyle, render_visualizer_canvas};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    AppId, BackdropPreference, MoodId, PillTone, ThemeMode, aether_card, aether_pill,
    aether_progress_bar, app_logo,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement,
        StatefulInteractiveElement, Styled, StyledImage, div, img, linear_color_stop,
        linear_gradient, px,
        component::{
            StyledExt,
            input::{Input, InputState},
        },
    },
    theme::hex_hsla,
};

pub fn render_music_stage_view(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let cur = store.current_item.clone();
    let title = cur
        .as_ref()
        .map(|i| i.title.clone())
        .unwrap_or_else(|| "Đêm Cực Quang (Live Acoustic Session)".into());
    let subtitle = cur
        .as_ref()
        .map(|i| {
            let artist = i.artist.as_deref().unwrap_or("MinStudio Orchestra");
            let album = i.album.as_deref().unwrap_or("Album Borealis IV");
            format!("{artist} · {album} · {}", format_ms(i.duration_ms))
        })
        .unwrap_or_else(|| "MinStudio Orchestra · Album Borealis IV (2026) · 04:38".into());
    let codec_pill = cur
        .as_ref()
        .map(|i| {
            format!(
                "{} 24-bit / {:.0} kHz · {} kbps",
                i.audio_codec.as_deref().unwrap_or("FLAC"),
                i.sample_rate.unwrap_or(96_000) as f32 / 1000.0,
                i.bitrate.map(|b| b / 1000).unwrap_or(2842)
            )
        })
        .unwrap_or_else(|| "FLAC 24-bit / 96 kHz · 2.842 kbps".into());

    let viz_style = store.viz_config.style;
    let show_full_lyrics = store.viz_config.full_stage_lyrics;
    let full_stage = store.full_stage_mode;
    let picker_open = store.viz_picker_open;
    let main_surface = store.main_viz_surface.clone();
    let art = store.current_art.clone();

    let lrc_lines = store.lrc_lines.clone();
    let active_idx = store.active_lyric_index();
    let plain_lyrics = store.plain_lyrics.clone();
    let lyrics_pill = if !lrc_lines.is_empty() || store.lyrics_source == "lrclib" {
        if vi { "LRCLIB Đồng bộ" } else { "LRCLIB Synced" }
    } else if store.lyrics_source == "local" {
        if vi { "LRC Cục bộ" } else { "Local LRC" }
    } else if vi {
        "LRCLIB Đồng bộ"
    } else {
        "LRCLIB Ready"
    };

    // Always deep Obsidian Glass stage border & fill so Shader/VJ Bloom glows vividly even in Light Mode
    let obsidian_bg = hex_hsla(0x050812, 1.0);
    let obsidian_border = if t.is_dark {
        t.accent_border.opacity(0.60)
    } else {
        hex_hsla(0x0F172A, 0.34)
    };

    let render_lyrics_lines = |overlay_mode: bool| {
        let active_col = if overlay_mode {
            hex_hsla(0x6EE7B7, 1.0)
        } else {
            t.accent_text
        };
        let muted_col = if overlay_mode {
            hex_hsla(0xCBD5E1, 0.72)
        } else {
            t.text_muted
        };
        let sub_col = if overlay_mode {
            hex_hsla(0xE2E8F0, 0.84)
        } else {
            t.text_secondary
        };

        if !lrc_lines.is_empty() {
            let center = active_idx.unwrap_or(0);
            let start = center.saturating_sub(1);
            let end = (center + 2).min(lrc_lines.len());
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .children((start..end).map(|i| {
                    let line = &lrc_lines[i];
                    let is_cur = Some(i) == active_idx;
                    let target_ms = line.timestamp_ms;
                    let st = store_entity.clone();
                    div()
                        .id(("lrc-line", i))
                        .cursor_pointer()
                        .font_family(FONT_DISPLAY)
                        .text_size(if is_cur {
                            px(if overlay_mode { 20.0 } else { 17.5 })
                        } else {
                            px(12.5)
                        })
                        .font_weight(if is_cur {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if is_cur { active_col } else { muted_col })
                        .on_click(move |_, _, cx| {
                            st.update(cx, |s, cx| s.seek_to(target_ms, cx));
                        })
                        .child(line.text.clone())
                }))
                .into_any_element()
        } else if let Some(plain) = plain_lyrics.clone() {
            let lines: Vec<String> = plain
                .lines()
                .filter(|l| !l.trim().is_empty())
                .take(3)
                .map(|s| s.to_string())
                .collect();
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .children(lines.into_iter().enumerate().map(|(i, line)| {
                    let is_mid = i == 1;
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(if is_mid {
                            px(if overlay_mode { 18.5 } else { 16.0 })
                        } else {
                            px(12.0)
                        })
                        .font_weight(if is_mid {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_mid { active_col } else { muted_col })
                        .child(line)
                }))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(muted_col)
                        .child(if vi {
                            "Ánh sáng trượt qua khung kính mờ thành phố đêm tĩnh lặng..."
                        } else {
                            "Soft light drifts across the quiet midnight glass..."
                        }),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_size(px(if overlay_mode { 20.0 } else { 18.0 }))
                        .text_color(active_col)
                        .child(if vi {
                            "Giữ trọn từng nốt nhạc trong không gian cực quang xanh"
                        } else {
                            "Holding every note inside the emerald aurora stage"
                        }),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(sub_col)
                        .child(if vi {
                            "Từng nhịp trầm vang lên rõ nét không một độ trễ"
                        } else {
                            "Every low harmonic resonates cleanly with zero latency"
                        }),
                )
                .into_any_element()
        }
    };

    if full_stage {
        // Immersive Full-Bleed Shader/VJ Stage: 100% edge-to-edge Obsidian HDR Visualizer + Floating HUD & Lyrics
        return div()
            .relative()
            .size_full()
            .rounded(px(12.0))
            .bg(obsidian_bg)
            .border_1()
            .border_color(obsidian_border)
            .overflow_hidden()
            // Layer 1: Full-Bleed Live HDR Visualizer Canvas (or Minimal Resting Cover if Off)
            .child(if viz_style == VisualizerStyle::Off {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(app_logo(AppId::MinPlayer, 48.0))
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .font_bold()
                            .text_lg()
                            .text_color(hex_hsla(0xF8FAFC, 0.94))
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(hex_hsla(0x94A3B8, 0.85))
                            .child(subtitle.clone()),
                    )
                    .into_any_element()
            } else {
                render_visualizer_canvas(main_surface, 12.0).into_any_element()
            })
            // Layer 2: Floating Top Glass HUD (Track Meta + Compact Visualizer Toolbar)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .p_3()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(hex_hsla(0x03060E, 0.82), 0.0),
                        linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                    ))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .child(if let Some(a) = art {
                                        img(a)
                                            .w(px(36.0))
                                            .h(px(36.0))
                                            .rounded(px(7.0))
                                            .object_fit(ObjectFit::Cover)
                                            .into_any_element()
                                    } else {
                                        app_logo(AppId::MinPlayer, 26.0).into_any_element()
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .font_bold()
                                                    .text_sm()
                                                    .text_color(hex_hsla(0xF8FAFC, 0.98))
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(hex_hsla(0xCBD5E1, 0.80))
                                                    .child(subtitle),
                                            ),
                                    ),
                            )
                            .child(aether_pill(&t, codec_pill, PillTone::Ok)),
                    )
                    .child(render_visualizer_toolbar(store_entity, true, cx)),
            )
            // Layer 3: Floating Bottom Translucent Synced Karaoke Lyrics Scrim (toggleable via L or button)
            .child(if show_full_lyrics {
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .pt_8()
                    .pb_4()
                    .px_6()
                    .bg(linear_gradient(
                        0.0,
                        linear_color_stop(hex_hsla(0x03060E, 0.84), 0.0),
                        linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                    ))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(render_lyrics_lines(true))
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            // Layer 4: Visual Style Gallery & Tuning Popover
            .child(if picker_open {
                render_visualizer_picker_overlay(store_entity, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .into_any_element();
    }

    // Normal Music Stage Mode: Clean Breathing Hero Card + Expansive Obsidian HDR Visualizer + Synced Lyrics
    let st_open_stage = store_entity.clone();
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .gap_2p5()
        // Cleaned-up Now Playing Hero Card (Zero Button Clutter!)
        .child(
            aether_card(&t)
                .p_3()
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(t.accent_from.opacity(0.13), 0.0),
                    linear_color_stop(t.accent_to.opacity(0.08), 1.0),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_3p5()
                                // Album artwork or luminous Borealis vinyl disc with MinLogo v2.0
                                .child(if let Some(a) = art {
                                    img(a)
                                        .w(px(74.0))
                                        .h(px(74.0))
                                        .rounded(px(12.0))
                                        .object_fit(ObjectFit::Cover)
                                        .flex_shrink_0()
                                        .into_any_element()
                                } else {
                                    div()
                                        .w(px(74.0))
                                        .h(px(74.0))
                                        .rounded(px(12.0))
                                        .flex_shrink_0()
                                        .bg(linear_gradient(
                                            135.0,
                                            linear_color_stop(t.accent_from, 0.0),
                                            linear_color_stop(t.accent_to, 1.0),
                                        ))
                                        .border_1()
                                        .border_color(t.text_primary.opacity(0.22))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .w(px(50.0))
                                                .h(px(50.0))
                                                .rounded(px(99.0))
                                                .bg(t.text_primary.opacity(0.12))
                                                .border_1()
                                                .border_color(t.text_primary.opacity(0.26))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(app_logo(AppId::MinPlayer, 24.0)),
                                        )
                                        .into_any_element()
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .flex_wrap()
                                                .gap_1p5()
                                                .child(aether_pill(&t, codec_pill, PillTone::Ok))
                                                .child(aether_pill(
                                                    &t,
                                                    format!("{} EQ", store.eq_preset.label()),
                                                    PillTone::Accent,
                                                ))
                                                .child(aether_pill(&t, lyrics_pill, PillTone::Neutral)),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .font_bold()
                                                .text_size(px(19.0))
                                                .line_height(px(23.0))
                                                .text_color(t.text_primary)
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(t.text_secondary)
                                                .child(subtitle),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("hero-stage-btn")
                                .small()
                                .primary()
                                .outline()
                                .label(if vi { "Sân khấu Toàn khung" } else { "Immersive Stage" })
                                .on_click(move |_, _, cx| {
                                    st_open_stage.update(cx, |s, cx| {
                                        s.full_stage_mode = true;
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        )
        // Deep Obsidian Glass Live Shader/VJ HDR Visualizer Stage (consistent obsidian even in Light Mode)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(250.0))
                .rounded(px(12.0))
                .bg(obsidian_bg)
                .border_1()
                .border_color(obsidian_border)
                .overflow_hidden()
                .child(if viz_style == VisualizerStyle::Off {
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_1p5()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_semibold()
                                .text_sm()
                                .text_color(hex_hsla(0xCBD5E1, 0.85))
                                .child(if vi {
                                    "Sóng nhạc đang tắt · Chọn kiểu trên thanh công cụ để bật lại"
                                } else {
                                    "Visualizer Off · Pick any of the 12 Shader/VJ styles above"
                                }),
                        )
                        .into_any_element()
                } else {
                    render_visualizer_canvas(main_surface, 12.0).into_any_element()
                })
                // Compact Floating Obsidian Toolbar along top edge of Visualizer Frame
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .px_2p5()
                        .py_2()
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(hex_hsla(0x03060E, 0.72), 0.0),
                            linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                        ))
                        .child(render_visualizer_toolbar(store_entity, false, cx)),
                ),
        )
        // Sleek Centered Synced Karaoke LRCLIB Panel
        .child(
            aether_card(&t)
                .h(px(132.0))
                .flex_shrink_0()
                .bg(t.card_bg)
                .justify_center()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .font_semibold()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "LỜI BÀI HÁT ĐỒNG BỘ · LRCLIB KARAOKE (NHẤN DÒNG ĐỂ TUA NHANH)"
                        } else {
                            "SYNCED LRCLIB KARAOKE LYRICS (CLICK ANY LINE TO SEEK)"
                        }),
                )
                .child(render_lyrics_lines(false)),
        )
        // Visual Style Gallery & Shader Tuning Popover Overlay
        .child(if picker_open {
            render_visualizer_picker_overlay(store_entity, cx).into_any_element()
        } else {
            div().into_any_element()
        })
        .into_any_element()
}

pub fn render_playlists_view(
    store_entity: &Entity<PlayerStore>,
    playlist_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let playlists = store.playlists.clone();
    let st_create = store_entity.clone();
    let inp_create = playlist_input.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            aether_card(&t).child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(playlist_input)))
                    .child(
                        Button::new("pl-create")
                            .primary()
                            .label(if vi { "+ Tạo danh sách phát" } else { "+ Create Playlist" })
                            .on_click(move |_, window, cx| {
                                let name = inp_create.read(cx).value().to_string();
                                st_create.update(cx, |s, cx| s.create_playlist(name, cx));
                                inp_create.update(cx, |st, cx| st.set_value("", window, cx));
                            }),
                    ),
            ),
        )
        .child(
            aether_card(&t)
                .flex_1()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(format!(
                            "{} ({})",
                            if vi { "Danh sách phát của bạn" } else { "Your Playlists" },
                            playlists.len()
                        )),
                )
                .child(div().flex().flex_col().gap_2().children(
                    playlists.into_iter().enumerate().map(|(i, pl)| {
                        let st_add = store_entity.clone();
                        let st_del = store_entity.clone();
                        let id_add = pl.id.clone();
                        let id_del = pl.id.clone();
                        div()
                            .px_3()
                            .py_2()
                            .rounded(px(8.0))
                            .bg(t.inset_bg)
                            .border_1()
                            .border_color(t.divider)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_xs().font_semibold().child(pl.name))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.0))
                                            .text_color(t.text_muted)
                                            .child(format!("{} bài", pl.item_ids.len())),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        Button::new(("pl-add-cur", i))
                                            .label(if vi { "+ Bài đang phát" } else { "+ Current Track" })
                                            .on_click(move |_, _, cx| {
                                                st_add.update(cx, |s, cx| {
                                                    s.add_current_to_playlist(&id_add, cx)
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new(("pl-del", i))
                                            .danger()
                                            .label(if vi { "Xóa" } else { "Delete" })
                                            .on_click(move |_, _, cx| {
                                                st_del.update(cx, |s, cx| s.delete_playlist(&id_del, cx));
                                            }),
                                    ),
                            )
                    }),
                )),
        )
}

pub fn render_streams_view(
    store_entity: &Entity<PlayerStore>,
    m3u_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let entries = store.m3u_entries.clone();
    let st_imp = store_entity.clone();
    let inp_imp = m3u_input.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            aether_card(&t).child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(m3u_input)))
                    .child(
                        Button::new("m3u-parse")
                            .primary()
                            .label(if vi { "Phân tích M3U / Stream" } else { "Parse M3U / Stream" })
                            .on_click(move |_, _, cx| {
                                let raw = inp_imp.read(cx).value().to_string();
                                st_imp.update(cx, |s, cx| s.import_m3u(&raw, cx));
                            }),
                    ),
            ),
        )
        .child(
            aether_card(&t)
                .flex_1()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(format!(
                            "{} ({})",
                            if vi { "Kênh Phát Trực Tuyến M3U" } else { "Online M3U Streams" },
                            entries.len()
                        )),
                )
                .child(div().flex().flex_col().gap_1p5().children(
                    entries.into_iter().enumerate().map(|(i, e)| {
                        let st = store_entity.clone();
                        let entry = e.clone();
                        div()
                            .px_3()
                            .py_2()
                            .rounded(px(8.0))
                            .bg(t.inset_bg)
                            .border_1()
                            .border_color(t.divider)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_xs().font_semibold().child(e.title))
                                    .child(div().font_family(FONT_MONO).text_size(px(10.0)).text_color(t.text_muted).child(e.url)),
                            )
                            .child(
                                Button::new(("m3u-play", i))
                                    .primary()
                                    .label(if vi { "Phát trực tiếp" } else { "Play Stream" })
                                    .on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| s.play_stream_entry(&entry, cx));
                                    }),
                            )
                    }),
                )),
        )
}

pub fn render_insights_view(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let ins = store.insights.clone();
    let total_plays = ins.as_ref().map(|d| d.total_plays).unwrap_or(0);
    let total_dur = ins.as_ref().map(|d| format_ms(d.total_duration_ms)).unwrap_or_else(|| "00:00".into());
    let top_artists = ins.map(|d| d.top_artists).unwrap_or_default();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .gap_3()
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(div().text_xs().text_color(t.text_muted).child(if vi { "Tổng lượt phát" } else { "Total Plays" }))
                        .child(div().font_family(FONT_MONO).font_bold().text_2xl().text_color(t.accent_text).child(format!("{total_plays}"))),
                )
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(div().text_xs().text_color(t.text_muted).child(if vi { "Tổng thời lượng nghe" } else { "Listening Time" }))
                        .child(div().font_family(FONT_MONO).font_bold().text_2xl().text_color(t.ok).child(total_dur)),
                ),
        )
        .child(
            aether_card(&t)
                .flex_1()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(if vi { "Nghệ sĩ nghe nhiều nhất" } else { "Top Artists" }),
                )
                .child(if top_artists.is_empty() {
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Phát một vài bài hát để hệ thống thống kê thói quen nghe nhạc của bạn."
                        } else {
                            "Play tracks to populate your listening insights."
                        })
                        .into_any_element()
                } else {
                    let max_p = top_artists.iter().map(|a| a.plays).max().unwrap_or(1).max(1);
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(top_artists.into_iter().take(8).map(|a| {
                            let ratio = a.plays as f32 / max_p as f32;
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .text_xs()
                                        .child(a.name)
                                        .child(div().font_family(FONT_MONO).text_color(t.accent_text).child(format!("{} lượt", a.plays))),
                                )
                                .child(aether_progress_bar(&t, ratio, 5.0))
                        }))
                        .into_any_element()
                }),
        )
}

pub fn render_settings_view(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let cur_mode = store.theme_mode;
    let cur_pref = store.backdrop_pref;
    let cur_mood = store.mood;
    let folders = store.folders.clone();
    let ffmpeg_status = store
        .ffmpeg
        .read()
        .ok()
        .map(|f| {
            if f.available {
                format!("Sẵn sàng · {}", f.version.as_deref().unwrap_or("FFmpeg"))
            } else {
                "Chưa phát hiện FFmpeg trong PATH".into()
            }
        })
        .unwrap_or_default();
    let upd_status = store
        .update_status
        .clone()
        .unwrap_or_else(|| "Chưa kiểm tra cập nhật (Ed25519 Signed)".into());
    let has_update = store.update_check.as_ref().is_some_and(|u| u.available);

    let st_lang = store_entity.clone();
    let st_scan = store_entity.clone();
    let st_upd = store_entity.clone();
    let st_inst = store_entity.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            aether_card(&t)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(if vi { "Giao diện MinDesign v4 (5 Chế độ · 6 Moods · Win11 Glass)" } else { "MinDesign v4 Appearance (5 Modes · 6 Moods · Win11 Glass)" }),
                )
                .child(div().flex().flex_wrap().gap_2().children(
                    ThemeMode::ALL.into_iter().enumerate().map(|(i, m)| {
                        let st = store_entity.clone();
                        let mut b = Button::new(("set-mode", i)).label(m.short_label());
                        if cur_mode == m {
                            b = b.primary();
                        }
                        b.on_click(move |_, win, cx| {
                            st.update(cx, |s, cx| {
                                s.theme_mode = m;
                                s.sync_window_backdrop(win, cx);
                            });
                        })
                    }),
                ))
                .child(div().flex().flex_wrap().gap_2().children(
                    [
                        BackdropPreference::Win11Acrylic,
                        BackdropPreference::Win11Mica,
                        BackdropPreference::ClearGlass,
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let st = store_entity.clone();
                        let mut b = Button::new(("set-pref", i)).label(p.label_vi());
                        if cur_pref == p {
                            b = b.primary();
                        }
                        b.on_click(move |_, win, cx| {
                            st.update(cx, |s, cx| {
                                s.backdrop_pref = p;
                                s.sync_window_backdrop(win, cx);
                            });
                        })
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1p5()
                        .child({
                            let st = store_entity.clone();
                            let mut b = Button::new("mood-sig").label("Borealis Signature");
                            if cur_mood.is_none() {
                                b = b.primary();
                            }
                            b.on_click(move |_, win, cx| {
                                st.update(cx, |s, cx| {
                                    s.mood = None;
                                    s.sync_window_backdrop(win, cx);
                                });
                            })
                        })
                        .children(MoodId::ALL.into_iter().enumerate().map(|(i, md)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("mood", i)).label(md.name());
                            if cur_mood == Some(md) {
                                b = b.primary();
                            }
                            b.on_click(move |_, win, cx| {
                                st.update(cx, |s, cx| {
                                    s.mood = Some(md);
                                    s.sync_window_backdrop(win, cx);
                                });
                            })
                        }))
                        .child(
                            Button::new("toggle-vi")
                                .label(if vi { "Ngôn ngữ: Tiếng Việt" } else { "Language: English" })
                                .on_click(move |_, _, cx| {
                                    st_lang.update(cx, |s, cx| {
                                        s.is_vi = !s.is_vi;
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        )
        .child(
            aether_card(&t)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(if vi { "Thư mục Thư viện & FFmpeg Engine" } else { "Library Folders & FFmpeg Engine" }),
                        )
                        .child(
                            Button::new("set-add-dir")
                                .primary()
                                .label(if vi { "+ Quét thư mục" } else { "+ Scan Folder" })
                                .on_click(move |_, _, cx| {
                                    st_scan.update(cx, |s, cx| s.pick_and_scan_folder(cx));
                                }),
                        ),
                )
                .child(div().font_family(FONT_MONO).text_xs().text_color(t.ok).child(ffmpeg_status))
                .child(div().flex().flex_col().gap_1p5().children(
                    folders.into_iter().enumerate().map(|(i, f)| {
                        let st = store_entity.clone();
                        let fid = f.id.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(7.0))
                            .bg(t.inset_bg)
                            .child(div().font_family(FONT_MONO).text_xs().child(f.path))
                            .child(
                                Button::new(("rm-dir", i)).danger().label("Xóa").on_click(
                                    move |_, _, cx| {
                                        st.update(cx, |s, cx| s.remove_folder(&fid, cx));
                                    },
                                ),
                            )
                    }),
                )),
        )
        .child(
            aether_card(&t).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .font_bold()
                                    .text_sm()
                                    .child("Cập nhật Tự động Ed25519 (Auto-Updater)"),
                            )
                            .child(div().text_xs().text_color(t.text_secondary).child(upd_status)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("upd-check")
                                    .label(if vi { "Kiểm tra ngay" } else { "Check Updates" })
                                    .on_click(move |_, _, cx| {
                                        st_upd.update(cx, |s, cx| s.trigger_update_check(cx));
                                    }),
                            )
                            .child(if has_update {
                                Button::new("upd-install")
                                    .primary()
                                    .label("Tải & Cài đặt")
                                    .on_click(move |_, _, cx| {
                                        st_inst.update(cx, |s, cx| s.trigger_update_install(cx));
                                    })
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            }),
                    ),
            ),
        )
}
