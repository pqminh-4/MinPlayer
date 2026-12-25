//! Music Stage (12-Style Shader/VJ Aurora Visualizer v3 + Synced LRCLIB Lyrics),
//! Interactive 2-Pane Playlists, Persisted M3U Streams, Full Insights & Bilingual Settings views.

use crate::engine::video_engine::CinemaQuality;
use crate::state::{
    APP_VERSION, PlayerStore, PlayerTab, backdrop_label, format_ms, is_likely_video_stream,
};
use crate::views::visualizer_picker::{
    render_visualizer_picker_overlay, render_visualizer_toolbar,
};
use crate::visualizer::{VisualizerStyle, render_visualizer_canvas};
use minplayer_core::smart_playlist::SmartPlaylistRule;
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
            scroll::ScrollableElement,
        },
    },
    theme::hex_hsla,
};

pub fn render_music_stage_view(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let cur = store.current_item.clone();
    let has_item = cur.is_some();

    let title = cur
        .as_ref()
        .map(|i| i.title.clone())
        .unwrap_or_else(|| {
            if vi {
                "Chưa có bản nhạc đang phát".into()
            } else {
                "No Track Selected".into()
            }
        });
    let subtitle = cur
        .as_ref()
        .map(|i| {
            let artist = i
                .artist
                .as_deref()
                .unwrap_or(if vi { "Không rõ nghệ sĩ" } else { "Unknown Artist" });
            let album = i
                .album
                .as_deref()
                .unwrap_or(if vi { "Thư viện cục bộ" } else { "Local Library" });
            format!("{artist} · {album} · {}", format_ms(i.duration_ms))
        })
        .unwrap_or_else(|| {
            if vi {
                "Mở tab Thư viện hoặc thêm thư mục nhạc để bắt đầu trải nghiệm Sân khấu Âm nhạc.".into()
            } else {
                "Open the Library tab or scan a music folder to start playback.".into()
            }
        });

    // Accurate codec / sample-rate / bitrate badge (bitrate is already stored in kbps!)
    let codec_pill = cur.as_ref().map(|i| {
        let codec = i
            .audio_codec
            .as_deref()
            .unwrap_or(&i.media_type)
            .to_uppercase();
        let mut parts = vec![codec];
        if let Some(sr) = i.sample_rate
            && sr > 0
        {
            parts.push(format!("{:.1} kHz", sr as f32 / 1000.0));
        }
        if let Some(br) = i.bitrate
            && br > 0
        {
            parts.push(format!("{br} kbps"));
        }
        parts.join(" · ")
    });

    let viz_style = store.viz_config.style;
    let show_full_lyrics = store.viz_config.full_stage_lyrics;
    let full_stage = store.full_stage_mode;
    let picker_open = store.viz_picker_open;
    let main_surface = store.main_viz_surface.clone();
    let art = store.current_art.clone();

    let lrc_lines = store.lrc_lines.clone();
    let active_idx = store.active_lyric_index();
    let plain_lyrics = store.plain_lyrics.clone();
    let lyrics_source = store.lyrics_source.clone();
    let lyrics_pill = match lyrics_source.as_str() {
        "local" => if vi { "LRC Cục bộ" } else { "Local LRC" },
        "embedded" => if vi { "Lời nhúng" } else { "Embedded Lyrics" },
        "lrclib" => if vi { "LRCLIB Đồng bộ" } else { "LRCLIB Synced" },
        "loading" => if vi { "Đang tìm lời..." } else { "Loading Lyrics..." },
        _ => if vi { "Chưa có lời" } else { "No Lyrics" },
    };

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
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|s| s.to_string())
                .collect();
            if overlay_mode {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .children(lines.into_iter().take(3).map(|line| {
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(14.0))
                            .text_color(muted_col)
                            .child(line)
                    }))
                    .into_any_element()
            } else {
                div()
                    .id("plain-lyrics-scroll")
                    .w_full()
                    .max_h(px(88.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .overflow_y_scrollbar()
                    .children(lines.into_iter().map(|line| {
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(12.5))
                            .text_color(t.text_secondary)
                            .child(line)
                    }))
                    .into_any_element()
            }
        } else {
            let msg = if !has_item {
                if vi {
                    "Phát một bài hát để tự động tải lời đồng bộ (.lrc cục bộ / nhúng / LRCLIB)"
                } else {
                    "Play a track to load synced lyrics (local .lrc / embedded / LRCLIB)"
                }
            } else if lyrics_source == "loading" {
                if vi {
                    "Đang tìm lời bài hát đồng bộ..."
                } else {
                    "Searching synced lyrics..."
                }
            } else if vi {
                "Không tìm thấy lời bài hát cho bản nhạc này."
            } else {
                "No lyrics found for this track."
            };
            div()
                .text_xs()
                .text_color(muted_col)
                .child(msg)
                .into_any_element()
        }
    };

    if full_stage {
        return div()
            .relative()
            .size_full()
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
                            .children(codec_pill.map(|c| aether_pill(&t, c, PillTone::Ok))),
                    )
                    .child(render_visualizer_toolbar(store_entity, true, cx)),
            )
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
            .child(if picker_open {
                render_visualizer_picker_overlay(store_entity, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .into_any_element();
    }

    let st_open_stage = store_entity.clone();
    let st_open_lib = store_entity.clone();
    let st_ab_a = store_entity.clone();
    let st_ab_b = store_entity.clone();
    let st_ab_clr = store_entity.clone();
    let ab_a = store.ab_loop_a_ms;
    let ab_b = store.ab_loop_b_ms;
    let supports_ab = cur
        .as_ref()
        .is_some_and(|i| i.media_type != "stream" && i.duration_ms > 1_000);
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .gap_2p5()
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
                                .child(if let Some(a) = art {
                                    img(a)
                                        .w(px(70.0))
                                        .h(px(70.0))
                                        .rounded(px(12.0))
                                        .object_fit(ObjectFit::Cover)
                                        .flex_shrink_0()
                                        .into_any_element()
                                } else {
                                    div()
                                        .w(px(70.0))
                                        .h(px(70.0))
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
                                        .child(app_logo(AppId::MinPlayer, 28.0))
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
                                                .children(
                                                    codec_pill.map(|c| aether_pill(&t, c, PillTone::Ok)),
                                                )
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
                                                .text_size(px(18.0))
                                                .line_height(px(22.0))
                                                .truncate()
                                                .text_color(t.text_primary)
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .truncate()
                                                .text_color(t.text_secondary)
                                                .child(subtitle),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(if supports_ab {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child({
                                            let lbl = match ab_a {
                                                Some(a) => format!("A {}", format_ms(a)),
                                                None => "A".into(),
                                            };
                                            let mut b = Button::new("mus-ab-a").xsmall().label(lbl);
                                            if ab_a.is_some() {
                                                b = b.primary().outline();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_ab_a.update(cx, |s, cx| s.set_ab_loop_a(cx));
                                            })
                                        })
                                        .child({
                                            let lbl = match ab_b {
                                                Some(b_ms) => format!("B {}", format_ms(b_ms)),
                                                None => "B".into(),
                                            };
                                            let mut b = Button::new("mus-ab-b").xsmall().label(lbl);
                                            if ab_b.is_some() {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_ab_b.update(cx, |s, cx| s.set_ab_loop_b(cx));
                                            })
                                        })
                                        .child(if ab_a.is_some() || ab_b.is_some() {
                                            Button::new("mus-ab-clr")
                                                .xsmall()
                                                .danger()
                                                .label("×")
                                                .on_click(move |_, _, cx| {
                                                    st_ab_clr.update(cx, |s, cx| s.clear_ab_loop(cx));
                                                })
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        .into_any_element()
                                } else if !has_item {
                                    Button::new("hero-open-lib")
                                        .small()
                                        .primary()
                                        .label(if vi { "Mở Thư viện" } else { "Open Library" })
                                        .on_click(move |_, _, cx| {
                                            st_open_lib.update(cx, |s, cx| {
                                                s.active_tab = PlayerTab::Home;
                                                cx.notify();
                                            });
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                })
                                .child(
                                    Button::new("hero-stage-btn")
                                        .small()
                                        .primary()
                                        .outline()
                                        .label(if vi {
                                            "Sân khấu Toàn khung"
                                        } else {
                                            "Immersive Stage"
                                        })
                                        .on_click(move |_, win, cx| {
                                            st_open_stage
                                                .update(cx, |s, cx| s.toggle_full_stage(win, cx));
                                        }),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(220.0))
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
        .child({
            let st_lrc_pick = store_entity.clone();
            let st_lrc_reload = store_entity.clone();
            let st_lrc_m = store_entity.clone();
            let st_lrc_p = store_entity.clone();
            let lrc_off = store.lyric_offset_ms;
            aether_card(&t)
                .h(px(134.0))
                .flex_shrink_0()
                .bg(t.card_bg)
                .justify_center()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .font_semibold()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "LỜI BÀI HÁT ĐỒNG BỘ · LRCLIB (NHẤN DÒNG ĐỂ TUA)"
                                } else {
                                    "SYNCED LRCLIB KARAOKE LYRICS (CLICK LINE TO SEEK)"
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("lrc-off-m")
                                        .xsmall()
                                        .compact()
                                        .label("-0.25s")
                                        .on_click(move |_, _, cx| {
                                            st_lrc_m.update(cx, |s, cx| {
                                                s.adjust_lyric_offset(-250, cx)
                                            });
                                        }),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(if lrc_off != 0 {
                                            t.accent_text
                                        } else {
                                            t.text_muted
                                        })
                                        .child(format!("{:+.2}s", lrc_off as f32 / 1000.0)),
                                )
                                .child(
                                    Button::new("lrc-off-p")
                                        .xsmall()
                                        .compact()
                                        .label("+0.25s")
                                        .on_click(move |_, _, cx| {
                                            st_lrc_p.update(cx, |s, cx| {
                                                s.adjust_lyric_offset(250, cx)
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("lrc-pick")
                                        .xsmall()
                                        .label("+ .lrc")
                                        .on_click(move |_, _, cx| {
                                            st_lrc_pick.update(cx, |s, cx| s.pick_external_lrc(cx));
                                        }),
                                )
                                .child(
                                    Button::new("lrc-reload")
                                        .xsmall()
                                        .compact()
                                        .label("↻")
                                        .on_click(move |_, _, cx| {
                                            st_lrc_reload.update(cx, |s, cx| s.reload_lyrics(cx));
                                        }),
                                ),
                        ),
                )
                .child(render_lyrics_lines(false))
        })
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
    playlist_rename_input: &Entity<InputState>,
    smart_genre_input: &Entity<InputState>,
    smart_artist_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let playlists = store.playlists.clone();
    let renaming_id = store.renaming_playlist_id.clone();
    let editing_smart_id = store.editing_smart_playlist_id.clone();
    let selected_id = store
        .selected_playlist_id
        .clone()
        .or_else(|| playlists.first().map(|p| p.id.clone()));
    let selected_pl = selected_id
        .as_deref()
        .and_then(|id| playlists.iter().find(|p| p.id == id))
        .cloned();
    let selected_tracks: Vec<_> = selected_pl
        .as_ref()
        .map(|pl| store.playlist_tracks(pl))
        .unwrap_or_default();
    let playlist_counts: Vec<usize> = playlists
        .iter()
        .map(|pl| store.playlist_tracks(pl).len())
        .collect();
    let builder_open = store.smart_builder_open;
    let draft = store.smart_draft.clone();
    let draft_genre_val = smart_genre_input.read(cx).value().to_string();
    let draft_artist_val = smart_artist_input.read(cx).value().to_string();
    let draft_preview_count = store.preview_smart_draft_count(&draft_genre_val, &draft_artist_val);

    let st_create = store_entity.clone();
    let inp_create = playlist_input.clone();
    let st_sp1 = store_entity.clone();
    let st_sp2 = store_entity.clone();
    let st_sp3 = store_entity.clone();
    let st_sp4 = store_entity.clone();
    let st_b_tog = store_entity.clone();
    let st_b_type_all = store_entity.clone();
    let st_b_type_aud = store_entity.clone();
    let st_b_type_vid = store_entity.clone();
    let st_b_fav = store_entity.clone();
    let st_b_plays = store_entity.clone();
    let st_b_days = store_entity.clone();
    let st_b_unfin = store_entity.clone();
    let st_b_sort = store_entity.clone();
    let st_b_save = store_entity.clone();
    let inp_smart_name = playlist_input.clone();
    let inp_smart_genre = smart_genre_input.clone();
    let inp_smart_artist = smart_artist_input.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_2p5()
        .overflow_hidden()
        // Create Playlist Row + 1-Click Smart Playlist Presets + Custom Smart Rule Builder
        .child(
            aether_card(&t)
                .flex_shrink_0()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(playlist_input)))
                        .child(
                            Button::new("pl-create")
                                .primary()
                                .label(if vi {
                                    "+ Tạo danh sách phát"
                                } else {
                                    "+ Create Playlist"
                                })
                                .on_click(move |_, window, cx| {
                                    let name = inp_create.read(cx).value().to_string();
                                    st_create.update(cx, |s, cx| s.create_playlist(name, cx));
                                    inp_create.update(cx, |st, cx| st.set_value("", window, cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "SMART PLAYLISTS (ĐỘNG):"
                                } else {
                                    "SMART PLAYLIST PRESETS:"
                                }),
                        )
                        .child(
                            Button::new("sp-most-played")
                                .xsmall()
                                .label(if vi { "+ Nghe nhiều nhất" } else { "+ Most Played" })
                                .on_click(move |_, _, cx| {
                                    let name = if vi { "Nghe nhiều nhất" } else { "Most Played" };
                                    st_sp1.update(cx, |s, cx| {
                                        s.create_smart_playlist_preset(
                                            name,
                                            SmartPlaylistRule::preset_most_played(),
                                            cx,
                                        )
                                    });
                                }),
                        )
                        .child(
                            Button::new("sp-favs")
                                .xsmall()
                                .label(if vi { "+ Nhạc Yêu thích ★" } else { "+ Favorites ★" })
                                .on_click(move |_, _, cx| {
                                    let name = if vi {
                                        "Nhạc Yêu thích ★"
                                    } else {
                                        "Favorite Tracks ★"
                                    };
                                    st_sp2.update(cx, |s, cx| {
                                        s.create_smart_playlist_preset(
                                            name,
                                            SmartPlaylistRule::preset_favorites_hires(),
                                            cx,
                                        )
                                    });
                                }),
                        )
                        .child(
                            Button::new("sp-recent30")
                                .xsmall()
                                .label(if vi { "+ Mới thêm 30 ngày" } else { "+ Added Last 30d" })
                                .on_click(move |_, _, cx| {
                                    let name = if vi {
                                        "Mới thêm 30 ngày"
                                    } else {
                                        "Added Last 30 Days"
                                    };
                                    st_sp3.update(cx, |s, cx| {
                                        s.create_smart_playlist_preset(
                                            name,
                                            SmartPlaylistRule::preset_recent_30_days(),
                                            cx,
                                        )
                                    });
                                }),
                        )
                        .child(
                            Button::new("sp-cinema")
                                .xsmall()
                                .label(if vi { "+ Phim xem dở" } else { "+ Unfinished Cinema" })
                                .on_click(move |_, _, cx| {
                                    let name = if vi {
                                        "Phim đang xem dở"
                                    } else {
                                        "Unfinished Cinema"
                                    };
                                    st_sp4.update(cx, |s, cx| {
                                        s.create_smart_playlist_preset(
                                            name,
                                            SmartPlaylistRule::preset_unfinished_cinema(),
                                            cx,
                                        )
                                    });
                                }),
                        )
                        .child({
                            let mut b = Button::new("sp-custom-toggle").xsmall().label(if builder_open {
                                if vi { "Ẩn bộ lọc tùy chỉnh" } else { "Hide Custom Builder" }
                            } else if vi {
                                "+ Tạo quy tắc tùy chỉnh..."
                            } else {
                                "+ Custom Rule Builder..."
                            });
                            if builder_open {
                                b = b.primary().outline();
                            }
                            b.on_click(move |_, _, cx| {
                                st_b_tog.update(cx, |s, cx| {
                                    s.smart_builder_open = !s.smart_builder_open;
                                    cx.notify();
                                });
                            })
                        }),
                )
                .child(if builder_open {
                    let cur_type = draft.media_type.as_deref();
                    let min_plays_lbl = match draft.min_play_count {
                        None => if vi { "Lượt phát: Mọi" } else { "Plays: Any" }.to_string(),
                        Some(n) => if vi { format!("≥ {n} lượt") } else { format!("≥ {n} plays") },
                    };
                    div()
                        .p_2p5()
                        .rounded(px(8.0))
                        .bg(t.inset_bg)
                        .border_1()
                        .border_color(t.accent_border.opacity(0.65))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child({
                                    let mut b = Button::new("sb-t-all")
                                        .xsmall()
                                        .label(if vi { "Tất cả" } else { "All" });
                                    if cur_type.is_none() {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_type_all.update(cx, |s, cx| {
                                            s.smart_draft.media_type = None;
                                            cx.notify();
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("sb-t-aud")
                                        .xsmall()
                                        .label(if vi { "Âm nhạc" } else { "Audio" });
                                    if cur_type == Some("audio") {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_type_aud.update(cx, |s, cx| {
                                            s.smart_draft.media_type = Some("audio".into());
                                            cx.notify();
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("sb-t-vid")
                                        .xsmall()
                                        .label(if vi { "Phim Cinema" } else { "Video" });
                                    if cur_type == Some("video") {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_type_vid.update(cx, |s, cx| {
                                            s.smart_draft.media_type = Some("video".into());
                                            cx.notify();
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("sb-fav")
                                        .xsmall()
                                        .label(if vi { "Yêu thích ★" } else { "Favorites ★" });
                                    if draft.favorites_only {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_fav.update(cx, |s, cx| {
                                            s.smart_draft.favorites_only = !s.smart_draft.favorites_only;
                                            cx.notify();
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("sb-plays").xsmall().label(min_plays_lbl);
                                    if draft.min_play_count.is_some() {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_plays.update(cx, |s, cx| {
                                            s.smart_draft.min_play_count =
                                                match s.smart_draft.min_play_count {
                                                    None => Some(1),
                                                    Some(1) => Some(5),
                                                    Some(5) => Some(10),
                                                    _ => None,
                                                };
                                            cx.notify();
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("sb-days").xsmall().label(if vi {
                                        "30 ngày qua"
                                    } else {
                                        "Last 30d"
                                    });
                                    if draft.added_within_days.is_some() {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_days.update(cx, |s, cx| {
                                            s.smart_draft.added_within_days =
                                                if s.smart_draft.added_within_days.is_some() {
                                                    None
                                                } else {
                                                    Some(30)
                                                };
                                            cx.notify();
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("sb-unfin").xsmall().label(if vi {
                                        "Chưa xem xong"
                                    } else {
                                        "Unfinished"
                                    });
                                    if draft.unfinished_only {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_b_unfin.update(cx, |s, cx| {
                                            s.smart_draft.unfinished_only = !s.smart_draft.unfinished_only;
                                            cx.notify();
                                        });
                                    })
                                })
                                .child(
                                    Button::new("sb-sort")
                                        .xsmall()
                                        .label(format!(
                                            "{}: {}",
                                            if vi { "Xếp" } else { "Sort" },
                                            draft.sort_by.label(vi)
                                        ))
                                        .on_click(move |_, _, cx| {
                                            st_b_sort.update(cx, |s, cx| {
                                                s.smart_draft.sort_by = s.smart_draft.sort_by.next();
                                                cx.notify();
                                            });
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(if vi { "Thể loại:" } else { "Genre:" }),
                                )
                                .child(div().w(px(140.0)).child(Input::new(smart_genre_input)))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(if vi { "Nghệ sĩ:" } else { "Artist:" }),
                                )
                                .child(div().w(px(150.0)).child(Input::new(smart_artist_input)))
                                .child(aether_pill(
                                    &t,
                                    if vi {
                                        format!("Khớp {draft_preview_count} mục")
                                    } else {
                                        format!("Matches {draft_preview_count}")
                                    },
                                    if draft_preview_count > 0 {
                                        PillTone::Ok
                                    } else {
                                        PillTone::Neutral
                                    },
                                ))
                                .child(
                                    Button::new("sb-save")
                                        .small()
                                        .primary()
                                        .label(if editing_smart_id.is_some() {
                                            if vi {
                                                "Cập nhật Smart Playlist"
                                            } else {
                                                "Update Smart Playlist"
                                            }
                                        } else if vi {
                                            "+ Lưu Smart Playlist"
                                        } else {
                                            "+ Save Smart Playlist"
                                        })
                                        .on_click(move |_, window, cx| {
                                            let name = inp_smart_name.read(cx).value().to_string();
                                            let genre = inp_smart_genre.read(cx).value().to_string();
                                            let artist =
                                                inp_smart_artist.read(cx).value().to_string();
                                            st_b_save.update(cx, |s, cx| {
                                                s.create_custom_smart_playlist(
                                                    name, genre, artist, cx,
                                                )
                                            });
                                            inp_smart_name
                                                .update(cx, |st, cx| st.set_value("", window, cx));
                                            inp_smart_genre
                                                .update(cx, |st, cx| st.set_value("", window, cx));
                                            inp_smart_artist
                                                .update(cx, |st, cx| st.set_value("", window, cx));
                                        }),
                                ),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                }),
        )
        // Two-Column Master/Detail Playlists View (List | Selected Playlist Tracks)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap_3()
                .overflow_hidden()
                // Left: Scrollable Playlist List
                .child(
                    aether_card(&t)
                        .w(px(300.0))
                        .h_full()
                        .flex_shrink_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(format!(
                                    "{} ({})",
                                    if vi { "Danh sách phát" } else { "Playlists" },
                                    playlists.len()
                                )),
                        )
                        .child(if playlists.is_empty() {
                            div()
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Nhập tên phía trên để tạo danh sách phát đầu tiên."
                                } else {
                                    "Enter a name above to create your first playlist."
                                })
                                .into_any_element()
                        } else {
                            div()
                                .id("playlists-list-scroll")
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .overflow_y_scrollbar()
                                .children(playlists.into_iter().enumerate().map(|(i, pl)| {
                                    let is_sel = selected_id.as_deref() == Some(pl.id.as_str());
                                    let st_sel = store_entity.clone();
                                    let st_play = store_entity.clone();
                                    let st_del = store_entity.clone();
                                    let id_sel = pl.id.clone();
                                    let id_play = pl.id.clone();
                                    let id_del = pl.id.clone();
                                    let live_count = playlist_counts.get(i).copied().unwrap_or(0);
                                    let count_lbl = if vi {
                                        format!("{live_count} bài")
                                    } else {
                                        format!("{live_count} tracks")
                                    };
                                    let is_smart = pl.is_smart;
                                    div()
                                        .id(("pl-row", i))
                                        .px_2p5()
                                        .py_2()
                                        .rounded(px(8.0))
                                        .bg(if is_sel { t.accent_soft } else { t.inset_bg })
                                        .border_1()
                                        .border_color(if is_sel { t.accent_border } else { t.divider })
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .id(("pl-sel", i))
                                                .flex_1()
                                                .min_w_0()
                                                .cursor_pointer()
                                                .on_click(move |_, _, cx| {
                                                    st_sel.update(cx, |s, cx| {
                                                        s.selected_playlist_id = Some(id_sel.clone());
                                                        cx.notify();
                                                    });
                                                })
                                                .flex()
                                                .flex_col()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_semibold()
                                                                .truncate()
                                                                .child(pl.name),
                                                        )
                                                        .child(if is_smart {
                                                            aether_pill(&t, "Smart", PillTone::Accent)
                                                                .into_any_element()
                                                        } else {
                                                            div().into_any_element()
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(10.0))
                                                        .text_color(t.text_muted)
                                                        .child(count_lbl),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .gap_1()
                                                .child(
                                                    Button::new(("pl-play", i))
                                                        .xsmall()
                                                        .primary()
                                                        .label("▶")
                                                        .on_click(move |_, _, cx| {
                                                            st_play.update(cx, |s, cx| {
                                                                s.play_playlist(&id_play, cx)
                                                            });
                                                        }),
                                                )
                                                .child(
                                                    Button::new(("pl-del", i))
                                                        .xsmall()
                                                        .danger()
                                                        .label("×")
                                                        .on_click(move |_, _, cx| {
                                                            st_del.update(cx, |s, cx| {
                                                                s.delete_playlist(&id_del, cx)
                                                            });
                                                        }),
                                                ),
                                        )
                                }))
                                .into_any_element()
                        }),
                )
                // Right: Selected Playlist Tracklist & Controls
                .child(
                    aether_card(&t)
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(if let Some(pl) = selected_pl {
                            let pl_id_add = pl.id.clone();
                            let pl_id_play = pl.id.clone();
                            let pl_id_items = pl.id.clone();
                            let pl_id_ren = pl.id.clone();
                            let pl_id_ren_save = pl.id.clone();
                            let pl_name_ren = pl.name.clone();
                            let pl_for_edit = pl.clone();
                            let is_renaming = renaming_id.as_deref() == Some(pl.id.as_str());
                            let is_smart = pl.is_smart;
                            let smart_summary = pl
                                .smart_rule
                                .as_ref()
                                .and_then(SmartPlaylistRule::from_value)
                                .map(|r| r.summary(vi));
                            let st_add = store_entity.clone();
                            let st_play = store_entity.clone();
                            let st_ren_open = store_entity.clone();
                            let st_ren_save = store_entity.clone();
                            let st_ren_cancel = store_entity.clone();
                            let st_edit_smart = store_entity.clone();
                            let inp_ren_open = playlist_rename_input.clone();
                            let inp_ren_save = playlist_rename_input.clone();
                            let inp_ed_name = playlist_input.clone();
                            let inp_ed_genre = smart_genre_input.clone();
                            let inp_ed_artist = smart_artist_input.clone();
                            div()
                                .size_full()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(if is_renaming {
                                            div()
                                                .flex_1()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .child(Input::new(playlist_rename_input)),
                                                )
                                                .child(
                                                    Button::new("pl-ren-ok")
                                                        .xsmall()
                                                        .primary()
                                                        .label(if vi { "Lưu" } else { "Save" })
                                                        .on_click(move |_, _, cx| {
                                                            let next = inp_ren_save
                                                                .read(cx)
                                                                .value()
                                                                .to_string();
                                                            st_ren_save.update(cx, |s, cx| {
                                                                s.rename_playlist(
                                                                    &pl_id_ren_save,
                                                                    &next,
                                                                    cx,
                                                                )
                                                            });
                                                        }),
                                                )
                                                .child(
                                                    Button::new("pl-ren-cancel")
                                                        .xsmall()
                                                        .label("×")
                                                        .on_click(move |_, _, cx| {
                                                            st_ren_cancel.update(cx, |s, cx| {
                                                                s.renaming_playlist_id = None;
                                                                cx.notify();
                                                            });
                                                        }),
                                                )
                                                .into_any_element()
                                        } else {
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .font_bold()
                                                        .text_sm()
                                                        .truncate()
                                                        .child(pl.name),
                                                )
                                                .child(if is_smart {
                                                    aether_pill(
                                                        &t,
                                                        if vi { "Tự động · Smart" } else { "Live Smart" },
                                                        PillTone::Accent,
                                                    )
                                                    .into_any_element()
                                                } else {
                                                    div().into_any_element()
                                                })
                                                .into_any_element()
                                        })
                                        .child(
                                            div()
                                                .flex()
                                                .gap_1p5()
                                                .child(
                                                    Button::new("pl-detail-rename")
                                                        .small()
                                                        .label(if vi { "Đổi tên" } else { "Rename" })
                                                        .on_click(move |_, win, cx| {
                                                            let cur_name = pl_name_ren.clone();
                                                            inp_ren_open.update(cx, |st, cx| {
                                                                st.set_value(cur_name, win, cx)
                                                            });
                                                            st_ren_open.update(cx, |s, cx| {
                                                                s.renaming_playlist_id =
                                                                    Some(pl_id_ren.clone());
                                                                cx.notify();
                                                            });
                                                        }),
                                                )
                                                .child(if is_smart {
                                                    Button::new("pl-detail-edit-smart")
                                                        .small()
                                                        .label(if vi {
                                                            "Sửa quy tắc"
                                                        } else {
                                                            "Edit Rules"
                                                        })
                                                        .on_click(move |_, win, cx| {
                                                            let (nm, gn, ar) = st_edit_smart
                                                                .update(cx, |s, cx| {
                                                                    s.begin_edit_smart_playlist(
                                                                        &pl_for_edit,
                                                                        cx,
                                                                    )
                                                                });
                                                            inp_ed_name.update(cx, |st, cx| {
                                                                st.set_value(nm, win, cx)
                                                            });
                                                            inp_ed_genre.update(cx, |st, cx| {
                                                                st.set_value(gn, win, cx)
                                                            });
                                                            inp_ed_artist.update(cx, |st, cx| {
                                                                st.set_value(ar, win, cx)
                                                            });
                                                        })
                                                        .into_any_element()
                                                } else {
                                                    Button::new("pl-detail-add")
                                                        .small()
                                                        .label(if vi {
                                                            "+ Thêm bài đang phát"
                                                        } else {
                                                            "+ Add Current"
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            st_add.update(cx, |s, cx| {
                                                                s.add_current_to_playlist(
                                                                    &pl_id_add, cx,
                                                                )
                                                            });
                                                        })
                                                        .into_any_element()
                                                })
                                                .child(
                                                    Button::new("pl-detail-play")
                                                        .small()
                                                        .primary()
                                                        .label(if vi {
                                                            "▶ Phát tất cả"
                                                        } else {
                                                            "▶ Play All"
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            st_play.update(cx, |s, cx| {
                                                                s.play_playlist(&pl_id_play, cx)
                                                            });
                                                        }),
                                                ),
                                        ),
                                )
                                .child(if let Some(summary) = smart_summary {
                                    div()
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(6.0))
                                        .bg(t.accent_soft)
                                        .border_1()
                                        .border_color(t.accent_border.opacity(0.6))
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(t.accent_text)
                                        .child(summary)
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                })
                                .child(if selected_tracks.is_empty() {
                                    div()
                                        .flex_1()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .child(if is_smart {
                                            if vi {
                                                "Chưa có mục media nào khớp quy tắc tự động này. Thư viện sẽ tự cập nhật khi bạn nghe hoặc đánh dấu ★."
                                            } else {
                                                "No media currently matches this smart rule. It updates automatically as you listen or favorite items."
                                            }
                                        } else if vi {
                                            "Danh sách phát chưa có bài nào. Phát một bài rồi nhấn \"+ Thêm bài đang phát\"."
                                        } else {
                                            "This playlist has no tracks yet. Play a track and click \"+ Add Current\"."
                                        })
                                        .into_any_element()
                                } else {
                                    div()
                                        .id("pl-tracks-scroll")
                                        .flex_1()
                                        .min_h_0()
                                        .flex()
                                        .flex_col()
                                        .gap_1p5()
                                        .overflow_y_scrollbar()
                                        .children(selected_tracks.into_iter().enumerate().map(
                                            |(idx, item)| {
                                                let st_p = store_entity.clone();
                                                let st_rm = store_entity.clone();
                                                let play_item = item.clone();
                                                let mid = item.id.clone();
                                                let pid = pl_id_items.clone();
                                                div()
                                                    .id(("pl-tr", idx))
                                                    .px_3()
                                                    .py_1p5()
                                                    .rounded(px(7.0))
                                                    .bg(t.inset_bg)
                                                    .border_1()
                                                    .border_color(t.divider)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .id(("pl-tr-play", idx))
                                                            .flex_1()
                                                            .min_w_0()
                                                            .cursor_pointer()
                                                            .on_click(move |_, _, cx| {
                                                                st_p.update(cx, |s, cx| {
                                                                    s.play_item(play_item.clone(), cx)
                                                                });
                                                            })
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_semibold()
                                                                    .truncate()
                                                                    .child(format!(
                                                                        "{:02}. {}",
                                                                        idx + 1,
                                                                        item.title
                                                                    )),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(10.0))
                                                                    .text_color(t.text_muted)
                                                                    .truncate()
                                                                    .child(
                                                                        item.artist
                                                                            .unwrap_or_default(),
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .child(
                                                                div()
                                                                    .font_family(FONT_MONO)
                                                                    .text_size(px(10.5))
                                                                    .text_color(t.accent_text)
                                                                    .child(format_ms(
                                                                        item.duration_ms,
                                                                    )),
                                                            )
                                                            .child(if !is_smart {
                                                                Button::new(("pl-tr-rm", idx))
                                                                    .xsmall()
                                                                    .danger()
                                                                    .label("×")
                                                                    .on_click(move |_, _, cx| {
                                                                        st_rm.update(cx, |s, cx| {
                                                                            s.remove_item_from_playlist(
                                                                                &pid, &mid, cx,
                                                                            )
                                                                        });
                                                                    })
                                                                    .into_any_element()
                                                            } else {
                                                                div().into_any_element()
                                                            }),
                                                    )
                                            },
                                        ))
                                        .into_any_element()
                                })
                                .into_any_element()
                        } else {
                            div()
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Chọn một danh sách phát ở cột bên trái để xem và phát."
                                } else {
                                    "Select a playlist on the left to inspect and play its tracks."
                                })
                                .into_any_element()
                        }),
                ),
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
    let streams = store.stream_items();
    let st_imp = store_entity.clone();
    let st_file = store_entity.clone();
    let inp_imp = m3u_input.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .overflow_hidden()
        .child(
            aether_card(&t).flex_shrink_0().child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(m3u_input)))
                    .child(
                        Button::new("m3u-parse")
                            .primary()
                            .label(if vi {
                                "Lưu M3U / URL"
                            } else {
                                "Import M3U / URL"
                            })
                            .on_click(move |_, window, cx| {
                                let raw = inp_imp.read(cx).value().to_string();
                                st_imp.update(cx, |s, cx| s.import_m3u(&raw, cx));
                                inp_imp.update(cx, |st, cx| st.set_value("", window, cx));
                            }),
                    )
                    .child(
                        Button::new("m3u-file")
                            .label(if vi {
                                "+ Mở tệp .m3u"
                            } else {
                                "+ Open .m3u File"
                            })
                            .on_click(move |_, _, cx| {
                                st_file.update(cx, |s, cx| s.pick_and_import_m3u_file(cx));
                            }),
                    ),
            ),
        )
        .child(
            aether_card(&t)
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(format!(
                            "{} ({})",
                            if vi {
                                "Kênh Phát Trực Tuyến M3U (Đã lưu SQLite)"
                            } else {
                                "Saved Online M3U Streams"
                            },
                            streams.len()
                        )),
                )
                .child(if streams.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Dán URL trực tiếp / nội dung M3U ở trên hoặc nhấn \"+ Mở tệp .m3u\" để lưu các kênh Radio / IPTV."
                        } else {
                            "Paste a direct stream URL / M3U text above or click \"+ Open .m3u File\" to save Radio / IPTV channels."
                        })
                        .into_any_element()
                } else {
                    div()
                        .id("streams-list-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .overflow_y_scrollbar()
                        .children(streams.into_iter().enumerate().map(|(i, item)| {
                            let st_play = store_entity.clone();
                            let st_del = store_entity.clone();
                            let play_item = item.clone();
                            let del_id = item.id.clone();
                            let url = item.stream_url.clone().unwrap_or_default();
                            let looks_video =
                                is_likely_video_stream(&url, item.genre.as_deref());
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
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_semibold()
                                                        .truncate()
                                                        .child(item.title),
                                                )
                                                .child(aether_pill(
                                                    &t,
                                                    if looks_video {
                                                        "IPTV / Video"
                                                    } else {
                                                        "Radio Audio"
                                                    },
                                                    if looks_video {
                                                        PillTone::Accent
                                                    } else {
                                                        PillTone::Neutral
                                                    },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .truncate()
                                                .child(url),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_1p5()
                                        .child(
                                            Button::new(("m3u-play", i))
                                                .small()
                                                .primary()
                                                .label(if vi { "Phát trực tiếp" } else { "Play Stream" })
                                                .on_click(move |_, _, cx| {
                                                    st_play.update(cx, |s, cx| {
                                                        s.play_item(play_item.clone(), cx)
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new(("m3u-del", i))
                                                .small()
                                                .danger()
                                                .label("×")
                                                .on_click(move |_, _, cx| {
                                                    st_del.update(cx, |s, cx| {
                                                        s.delete_media_item(&del_id, cx)
                                                    });
                                                }),
                                        ),
                                )
                        }))
                        .into_any_element()
                }),
        )
}

pub fn render_insights_view(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let ins = store.insights.clone();
    let total_plays = ins.as_ref().map(|d| d.total_plays).unwrap_or(0);
    let total_dur = ins
        .as_ref()
        .map(|d| format_ms(d.total_duration_ms))
        .unwrap_or_else(|| "00:00".into());
    let total_items = ins
        .as_ref()
        .map(|d| d.total_audio_count + d.total_video_count + d.total_stream_count)
        .unwrap_or(0);
    let top_artists = ins.as_ref().map(|d| d.top_artists.clone()).unwrap_or_default();
    let top_genres: Vec<_> = ins
        .as_ref()
        .map(|d| {
            d.top_genres
                .iter()
                .filter(|g| !g.name.trim().is_empty())
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let recent_activity = ins
        .as_ref()
        .map(|d| d.recent_activity.clone())
        .unwrap_or_default();
    let history_rows: Vec<(minplayer_core::models::MediaItem, i64)> = store
        .play_history
        .iter()
        .filter_map(|h| {
            store
                .media_items
                .iter()
                .find(|m| m.id == h.media_id)
                .cloned()
                .map(|m| (m, h.duration_listened_ms))
        })
        .take(12)
        .collect();

    div()
        .id("insights-scroll")
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .overflow_y_scrollbar()
        .child(
            div()
                .flex()
                .gap_3()
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Tổng lượt phát" } else { "Total Plays" }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_bold()
                                .text_2xl()
                                .text_color(t.accent_text)
                                .child(format!("{total_plays}")),
                        ),
                )
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Tổng thời lượng nghe thực"
                                } else {
                                    "Actual Listening Time"
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_bold()
                                .text_2xl()
                                .text_color(t.ok)
                                .child(total_dur),
                        ),
                )
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Tổng mục trong thư viện"
                                } else {
                                    "Indexed Media Items"
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_bold()
                                .text_2xl()
                                .text_color(t.text_primary)
                                .child(format!("{total_items}")),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .gap_3()
                // Top Artists
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(if vi {
                                    "Nghệ sĩ nghe nhiều nhất"
                                } else {
                                    "Top Artists"
                                }),
                        )
                        .child(if top_artists.is_empty() {
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Phát một vài bài hát để thống kê thói quen nghe nhạc của bạn."
                                } else {
                                    "Play tracks to populate your top artists."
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
                                    let play_lbl = if vi {
                                        format!("{} lượt · {}", a.plays, format_ms(a.duration_ms))
                                    } else {
                                        format!("{} plays · {}", a.plays, format_ms(a.duration_ms))
                                    };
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
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_color(t.accent_text)
                                                        .child(play_lbl),
                                                ),
                                        )
                                        .child(aether_progress_bar(&t, ratio, 5.0))
                                }))
                                .into_any_element()
                        }),
                )
                // Top Genres
                .child(
                    aether_card(&t)
                        .flex_1()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(if vi { "Phân bố Thể loại" } else { "Top Genres" }),
                        )
                        .child(if top_genres.is_empty() {
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Chưa có dữ liệu thẻ thể loại (Genre) trong thư viện."
                                } else {
                                    "No genre metadata indexed yet."
                                })
                                .into_any_element()
                        } else {
                            let max_g = top_genres.iter().map(|g| g.count).max().unwrap_or(1).max(1);
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .children(top_genres.into_iter().take(8).map(|g| {
                                    let ratio = g.count as f32 / max_g as f32;
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .flex()
                                                .justify_between()
                                                .text_xs()
                                                .child(g.name)
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_color(t.ok)
                                                        .child(format!("{}", g.count)),
                                                ),
                                        )
                                        .child(aether_progress_bar(&t, ratio, 5.0))
                                }))
                                .into_any_element()
                        }),
                ),
        )
        // 14-Day Daily Activity Chart
        .child(
            aether_card(&t)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(if vi {
                            "Hoạt động nghe nhạc 14 ngày gần nhất"
                        } else {
                            "14-Day Listening Activity"
                        }),
                )
                .child(if recent_activity.is_empty() {
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Chưa có lịch sử phiên nghe nào được ghi nhận."
                        } else {
                            "No listening sessions recorded yet."
                        })
                        .into_any_element()
                } else {
                    let max_plays = recent_activity
                        .iter()
                        .map(|d| d.plays)
                        .max()
                        .unwrap_or(1)
                        .max(1);
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .children(recent_activity.into_iter().map(|d| {
                            let ratio = d.plays as f32 / max_plays as f32;
                            let stat = if vi {
                                format!("{} lượt · {} phút", d.plays, d.minutes)
                            } else {
                                format!("{} plays · {} min", d.plays, d.minutes)
                            };
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .w(px(86.0))
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.5))
                                        .text_color(t.text_secondary)
                                        .child(d.day),
                                )
                                .child(div().flex_1().child(aether_progress_bar(&t, ratio, 5.5)))
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .text_right()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(stat),
                                )
                        }))
                        .into_any_element()
                }),
        )
        // Recent Play History (backed by `db.get_play_history(30)`)
        .child(
            aether_card(&t)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(if vi {
                            "Lịch sử nghe gần đây"
                        } else {
                            "Recent Listening History"
                        }),
                )
                .child(if history_rows.is_empty() {
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Chưa có lịch sử phát nào gần đây."
                        } else {
                            "No recent playback history yet."
                        })
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(history_rows.into_iter().enumerate().map(|(i, (item, dur_ms))| {
                            let st = store_entity.clone();
                            let play_it = item.clone();
                            div()
                                .id(("hist-row", i))
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(6.0))
                                .bg(t.inset_bg)
                                .border_1()
                                .border_color(t.divider)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_border))
                                .on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| s.play_item(play_it.clone(), cx));
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .truncate()
                                        .child(format!(
                                            "{} — {}",
                                            item.title,
                                            item.artist.as_deref().unwrap_or("MinPlayer")
                                        )),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(t.accent_text)
                                        .child(format_ms(dur_ms)),
                                )
                        }))
                        .into_any_element()
                }),
        )
}

pub fn render_settings_view(
    store_entity: &Entity<PlayerStore>,
    tmdb_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let cur_mode = store.theme_mode;
    let cur_pref = store.backdrop_pref;
    let cur_mood = store.mood;
    let folders = store.folders.clone();
    let has_folders = !folders.is_empty();
    let auto_watch = store.auto_watch_folders;
    let watcher_active = store.folder_watcher.is_active();
    let watched_count = store.folder_watcher.watched_count();
    let cinema_quality = store.cinema_quality;
    let sub_style = store.subtitle_style;
    let tmdb_configured = store.tmdb_api_key.is_some();
    let tmdb_masked = store.tmdb_api_key.as_deref().map(|k| {
        let chars: Vec<char> = k.chars().collect();
        if chars.len() > 4 {
            let tail: String = chars[chars.len() - 4..].iter().collect();
            format!("••••{tail}")
        } else {
            "••••".to_string()
        }
    });
    let minimize_to_tray = store.minimize_to_tray;
    let crossfade_secs = store.crossfade_secs;
    let smtc_active = store.smtc.is_active();
    let (ffmpeg_ok, ffmpeg_status) = store
        .ffmpeg
        .read()
        .ok()
        .map(|f| {
            if f.available {
                (
                    true,
                    format!(
                        "{} · {}",
                        if vi { "Sẵn sàng" } else { "Ready" },
                        f.version.as_deref().unwrap_or(&f.ffmpeg_bin)
                    ),
                )
            } else {
                (
                    false,
                    if vi {
                        "Chưa phát hiện FFmpeg trong PATH — hãy cài FFmpeg hoặc chọn thủ công ffmpeg.exe bên dưới.".into()
                    } else {
                        "FFmpeg not found in PATH — install FFmpeg or pick a custom ffmpeg.exe below.".into()
                    },
                )
            }
        })
        .unwrap_or((false, String::new()));

    let has_custom_ff = store.custom_ffmpeg_path.is_some();
    let db_path_str = store.paths.db_path.to_string_lossy().to_string();
    let cache_path_str = store.paths.cache_dir.to_string_lossy().to_string();
    let upd_status = store.update_status.clone().unwrap_or_else(|| {
        if vi {
            format!("Phiên bản hiện tại v{APP_VERSION} · Chưa kiểm tra cập nhật (Ed25519 Signed)")
        } else {
            format!("Current version v{APP_VERSION} · Not checked yet (Ed25519 Signed)")
        }
    });
    let has_update = store.update_check.as_ref().is_some_and(|u| u.available);
    let update_notes = store
        .update_check
        .as_ref()
        .and_then(|u| u.release_notes.clone())
        .filter(|n| !n.trim().is_empty());

    let st_lang = store_entity.clone();
    let st_tray = store_entity.clone();
    let st_xf_m = store_entity.clone();
    let st_xf_p = store_entity.clone();
    let st_scan = store_entity.clone();
    let st_rescan = store_entity.clone();
    let st_watch = store_entity.clone();
    let st_ff_pick = store_entity.clone();
    let st_ff_reset = store_entity.clone();
    let st_sub_sz = store_entity.clone();
    let st_sub_bg = store_entity.clone();
    let st_sub_col = store_entity.clone();
    let st_sub_pos = store_entity.clone();
    let st_tmdb_save = store_entity.clone();
    let st_tmdb_clear = store_entity.clone();
    let inp_tmdb = tmdb_input.clone();
    let st_upd = store_entity.clone();
    let st_inst = store_entity.clone();

    div()
        .id("settings-scroll")
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .overflow_y_scrollbar()
        // Appearance & i18n
        .child(
            aether_card(&t)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(if vi {
                            "Giao diện MinDesign v4 (Tự động lưu xuống SQLite)"
                        } else {
                            "MinDesign v4 Appearance (Persisted to SQLite)"
                        }),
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
                        let mut b = Button::new(("set-pref", i)).label(backdrop_label(p, vi));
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
                                .label(if vi {
                                    "Ngôn ngữ: Tiếng Việt"
                                } else {
                                    "Language: English"
                                })
                                .on_click(move |_, _, cx| {
                                    st_lang.update(cx, |s, cx| {
                                        s.is_vi = !s.is_vi;
                                        s.persist_preferences();
                                        cx.notify();
                                    });
                                }),
                        )
                        .child({
                            let mut b = Button::new("toggle-tray").label(if minimize_to_tray {
                                if vi {
                                    "Khay hệ thống: Thu nhỏ khi đóng"
                                } else {
                                    "System Tray: Minimize on Close"
                                }
                            } else if vi {
                                "Khay hệ thống: Thoát khi đóng"
                            } else {
                                "System Tray: Quit on Close"
                            });
                            if minimize_to_tray {
                                b = b.primary().outline();
                            }
                            b.on_click(move |_, _, cx| {
                                st_tray.update(cx, |s, cx| s.toggle_minimize_to_tray(cx));
                            })
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("set-xf-m")
                                        .small()
                                        .compact()
                                        .label("-")
                                        .on_click(move |_, _, cx| {
                                            st_xf_m.update(cx, |s, cx| {
                                                s.set_crossfade_secs(
                                                    s.crossfade_secs.saturating_sub(2),
                                                    cx,
                                                )
                                            });
                                        }),
                                )
                                .child(aether_pill(
                                    &t,
                                    if crossfade_secs == 0 {
                                        "Crossfade: Gapless".to_string()
                                    } else {
                                        format!("Crossfade: {crossfade_secs}s")
                                    },
                                    if crossfade_secs > 0 {
                                        PillTone::Accent
                                    } else {
                                        PillTone::Neutral
                                    },
                                ))
                                .child(
                                    Button::new("set-xf-p")
                                        .small()
                                        .compact()
                                        .label("+")
                                        .on_click(move |_, _, cx| {
                                            st_xf_p.update(cx, |s, cx| {
                                                s.set_crossfade_secs(
                                                    (s.crossfade_secs + 2).min(12),
                                                    cx,
                                                )
                                            });
                                        }),
                                ),
                        ),
                ),
        )
        // Library Folders & FFmpeg Engine
        .child(
            aether_card(&t)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(if vi {
                                    "Thư mục Thư viện & FFmpeg Engine"
                                } else {
                                    "Library Folders & FFmpeg Engine"
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .child({
                                    let mut b = Button::new("set-auto-watch").small().label(if auto_watch {
                                        if vi { "Tự theo dõi thư mục: Bật" } else { "Auto-Watch: On" }
                                    } else if vi {
                                        "Tự theo dõi thư mục: Tắt"
                                    } else {
                                        "Auto-Watch: Off"
                                    });
                                    if auto_watch {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_watch.update(cx, |s, cx| s.toggle_auto_watch(cx));
                                    })
                                })
                                .child(aether_pill(
                                    &t,
                                    if watcher_active {
                                        if vi {
                                            format!("Đang giám sát {watched_count} thư mục")
                                        } else {
                                            format!("Watching {watched_count} folder(s)")
                                        }
                                    } else if vi {
                                        "Giám sát: Chờ".to_string()
                                    } else {
                                        "Watcher: Idle".to_string()
                                    },
                                    if watcher_active { PillTone::Ok } else { PillTone::Neutral },
                                ))
                                .child(if has_folders {
                                    Button::new("set-rescan-all")
                                        .label(if vi { "Quét lại tất cả" } else { "Rescan All" })
                                        .on_click(move |_, _, cx| {
                                            st_rescan.update(cx, |s, cx| s.rescan_all_folders(cx));
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                })
                                .child(
                                    Button::new("set-add-dir")
                                        .primary()
                                        .label(if vi { "+ Quét thư mục" } else { "+ Scan Folder" })
                                        .on_click(move |_, _, cx| {
                                            st_scan.update(cx, |s, cx| s.pick_and_scan_folder(cx));
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_xs()
                                .text_color(if ffmpeg_ok { t.ok } else { t.danger })
                                .child(ffmpeg_status),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1p5()
                                .child(
                                    Button::new("ff-pick")
                                        .small()
                                        .label(if vi {
                                            "Chọn ffmpeg.exe..."
                                        } else {
                                            "Pick ffmpeg.exe..."
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_ff_pick.update(cx, |s, cx| s.pick_custom_ffmpeg(cx));
                                        }),
                                )
                                .child(if has_custom_ff {
                                    Button::new("ff-reset")
                                        .small()
                                        .label(if vi { "Mặc định PATH" } else { "Reset to PATH" })
                                        .on_click(move |_, _, cx| {
                                            st_ff_reset.update(cx, |s, cx| s.reset_custom_ffmpeg(cx));
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        ),
                )
                .child(div().flex().flex_col().gap_1p5().children(
                    folders.into_iter().enumerate().map(|(i, f)| {
                        let st = store_entity.clone();
                        let fid = f.id.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(7.0))
                            .bg(t.inset_bg)
                            .child(div().font_family(FONT_MONO).text_xs().truncate().child(f.path))
                            .child(
                                Button::new(("rm-dir", i))
                                    .xsmall()
                                    .danger()
                                    .label(if vi { "Xóa" } else { "Remove" })
                                    .on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| s.remove_folder(&fid, cx));
                                    }),
                            )
                    }),
                )),
        )
        // Cinema Pro, Subtitle Glass Style, Windows 11 SMTC & TMDB Poster API Key
        .child(
            aether_card(&t)
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(if vi {
                                    "Cinema Pro Video, Phụ đề Kính mờ, SMTC & TMDB Poster"
                                } else {
                                    "Cinema Pro Video, Glass Subtitles, SMTC & TMDB Posters"
                                }),
                        )
                        .child(aether_pill(
                            &t,
                            if smtc_active {
                                if vi { "Windows 11 SMTC: Đang hoạt động" } else { "Windows 11 SMTC: Active" }
                            } else if vi {
                                "SMTC: Chưa gắn cửa sổ"
                            } else {
                                "SMTC: Inactive"
                            },
                            if smtc_active { PillTone::Ok } else { PillTone::Neutral },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Chất lượng GPUI Canvas:" } else { "GPUI Canvas Quality:" }),
                        )
                        .children(CinemaQuality::ALL.into_iter().enumerate().map(|(i, q)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("set-cin-q", i)).small().label(q.label(vi));
                            if cinema_quality == q {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| s.set_cinema_quality(q, cx));
                            })
                        }))
                        .child(div().w(px(8.0)))
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_muted)
                                .child(if vi { "Phụ đề:" } else { "Subtitles:" }),
                        )
                        .child(
                            Button::new("set-sub-sz")
                                .small()
                                .label(format!("Aa {}px", sub_style.font_size_px as i32))
                                .on_click(move |_, _, cx| {
                                    st_sub_sz.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.cycle_font_size(), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("set-sub-bg")
                                .small()
                                .label(format!(
                                    "{} {}%",
                                    if vi { "Kính" } else { "Glass" },
                                    (sub_style.bg_opacity * 100.0).round() as i32
                                ))
                                .on_click(move |_, _, cx| {
                                    st_sub_bg.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.cycle_bg_opacity(), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("set-sub-col")
                                .small()
                                .label(sub_style.color.label(vi))
                                .on_click(move |_, _, cx| {
                                    st_sub_col.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.color = c.color.next(), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("set-sub-pos")
                                .small()
                                .label(sub_style.position.label(vi))
                                .on_click(move |_, _, cx| {
                                    st_sub_pos.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.position = c.position.next(), cx);
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child("TMDB API Key:"),
                        )
                        .child(div().flex_1().min_w(px(220.0)).child(Input::new(tmdb_input)))
                        .child(
                            Button::new("tmdb-save")
                                .small()
                                .primary()
                                .label(if vi { "Lưu khóa" } else { "Save Key" })
                                .on_click(move |_, window, cx| {
                                    let val = inp_tmdb.read(cx).value().to_string();
                                    st_tmdb_save.update(cx, |s, cx| s.set_tmdb_api_key(val, cx));
                                    inp_tmdb.update(cx, |st, cx| st.set_value("", window, cx));
                                }),
                        )
                        .child(if tmdb_configured {
                            Button::new("tmdb-clear")
                                .small()
                                .danger()
                                .label(if vi { "Xóa khóa" } else { "Clear" })
                                .on_click(move |_, _, cx| {
                                    st_tmdb_clear.update(cx, |s, cx| {
                                        s.set_tmdb_api_key(String::new(), cx)
                                    });
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(aether_pill(
                            &t,
                            if let Some(masked) = tmdb_masked {
                                if vi {
                                    format!("Đã lưu ({masked})")
                                } else {
                                    format!("Saved ({masked})")
                                }
                            } else if vi {
                                "Chưa cấu hình".to_string()
                            } else {
                                "Not Set".to_string()
                            },
                            if tmdb_configured { PillTone::Ok } else { PillTone::Neutral },
                        )),
                ),
        )
        // Canonical Storage Paths Info
        .child(
            aether_card(&t)
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .child(if vi {
                            "Đường dẫn Dữ liệu & Bộ nhớ đệm"
                        } else {
                            "User Data & Cache Locations"
                        }),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .child(format!("SQLite DB: {db_path_str}")),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(t.text_muted)
                        .child(format!("Cache:     {cache_path_str}")),
                ),
        )
        // Ed25519 Auto-Updater
        .child(
            aether_card(&t).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .font_bold()
                                    .text_sm()
                                    .child(if vi {
                                        "Cập nhật Tự động Ed25519 (Auto-Updater)"
                                    } else {
                                        "Ed25519 Signed Auto-Updater"
                                    }),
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
                                    .label(if vi {
                                        "Tải & Cài đặt"
                                    } else {
                                        "Download & Install"
                                    })
                                    .on_click(move |_, _, cx| {
                                        st_inst.update(cx, |s, cx| s.trigger_update_install(cx));
                                    })
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            }),
                    ),
            )
            .children(update_notes.map(|notes| {
                div()
                    .mt_2()
                    .p_2p5()
                    .rounded(px(7.0))
                    .bg(t.inset_bg)
                    .border_1()
                    .border_color(t.divider)
                    .text_size(px(11.0))
                    .text_color(t.text_secondary)
                    .child(notes)
            })),
        )
}
