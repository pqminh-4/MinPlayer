//! Home & Full Library Browser + Native In-App Cinema Pro
//! (GPUI Video Canvas, Real Storyboard Thumbnails, A-B Loop, Multi-Audio, Glass Subtitles, TMDB Posters).

use crate::engine::video_engine::{CinemaQuality, render_video_canvas};
use crate::state::{LibraryFilter, PlayerStore, PlayerTab, SubtitlePosition, format_ms};
use crate::views::controls::interactive_seek_bar;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    AetherTheme, PillTone, aether_card, aether_pill,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, ObjectFit, ParentElement, SharedString,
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

pub fn render_home_view(
    store_entity: &Entity<PlayerStore>,
    library_search: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let total_audio = store
        .media_items
        .iter()
        .filter(|m| m.media_type == "audio")
        .count();
    let total_video = store
        .media_items
        .iter()
        .filter(|m| m.media_type == "video")
        .count();
    let favs = store.media_items.iter().filter(|m| m.is_favorite).count();
    let filter = store.library_filter;
    let search_q = library_search.read(cx).value().to_string();
    let filtered_items = store.filtered_media_items(&search_q);
    let cur_id = store.current_item.as_ref().map(|c| c.id.clone());
    let scanning = store.scanning;
    let tmdb_configured = store.tmdb_api_key.is_some();
    let tmdb_busy = store.tmdb_busy;

    let st_scan = store_entity.clone();
    let st_rescan = store_entity.clone();
    let st_music = store_entity.clone();
    let st_cinema = store_entity.clone();
    let has_folders = !store.folders.is_empty();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .overflow_hidden()
        // Compact Hero & Quick Actions
        .child(
            aether_card(&t)
                .p_3()
                .flex_shrink_0()
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(t.accent_from.opacity(0.16), 0.0),
                    linear_color_stop(t.accent_to.opacity(0.10), 1.0),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_lg()
                                        .child(if vi {
                                            "Thư viện Âm nhạc & Điện ảnh MinPlayer"
                                        } else {
                                            "MinPlayer Music & Cinema Library"
                                        }),
                                )
                                .child(div().text_xs().text_color(t.text_secondary).child(if vi {
                                    "Duyệt, lọc, tìm kiếm toàn bộ thư viện nhạc Hi-Res & phim MKV/MP4 của bạn."
                                } else {
                                    "Browse, filter, and play your entire Hi-Res audio and MKV/MP4 video library."
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("home-scan")
                                        .primary()
                                        .label(if scanning {
                                            if vi { "Đang quét..." } else { "Scanning..." }
                                        } else if vi {
                                            "+ Thêm thư mục"
                                        } else {
                                            "+ Add Folder"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_scan.update(cx, |s, cx| s.pick_and_scan_folder(cx));
                                        }),
                                )
                                .child(if has_folders {
                                    Button::new("home-rescan")
                                        .label(if vi { "Quét lại" } else { "Rescan" })
                                        .on_click(move |_, _, cx| {
                                            st_rescan.update(cx, |s, cx| s.rescan_all_folders(cx));
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                })
                                .child(
                                    Button::new("home-music")
                                        .label(if vi { "Sân khấu Nhạc" } else { "Music Stage" })
                                        .on_click(move |_, _, cx| {
                                            st_music.update(cx, |s, cx| {
                                                s.active_tab = PlayerTab::Music;
                                                cx.notify();
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("home-cinema")
                                        .label("Cinema Pro")
                                        .on_click(move |_, _, cx| {
                                            st_cinema.update(cx, |s, cx| {
                                                s.active_tab = PlayerTab::Cinema;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                ),
        )
        // Compact Metrics Strip
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .gap_2p5()
                .child(metric_card(
                    &t,
                    if vi { "Nhạc" } else { "Audio Tracks" },
                    format!("{total_audio}"),
                ))
                .child(metric_card(
                    &t,
                    if vi { "Phim Cinema" } else { "Cinema Videos" },
                    format!("{total_video}"),
                ))
                .child(metric_card(
                    &t,
                    if vi { "Yêu thích ★" } else { "Favorites ★" },
                    format!("{favs}"),
                ))
                .child(metric_card(
                    &t,
                    if vi { "Thư mục" } else { "Folders" },
                    format!("{}", store.folders.len()),
                )),
        )
        // Full Scrollable Library Browser with Search & Category Filter
        .child(
            aether_card(&t)
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .children(LibraryFilter::ALL.into_iter().enumerate().map(|(i, f)| {
                                    let st = store_entity.clone();
                                    let mut b = Button::new(("lib-flt", i)).small().label(f.label(vi));
                                    if filter == f {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.library_filter = f;
                                            cx.notify();
                                        });
                                    })
                                }))
                                .child(aether_pill(
                                    &t,
                                    if vi {
                                        format!("{} mục", filtered_items.len())
                                    } else {
                                        format!("{} items", filtered_items.len())
                                    },
                                    PillTone::Neutral,
                                )),
                        )
                        .child(div().w(px(260.0)).child(Input::new(library_search))),
                )
                .child(if filtered_items.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if store.media_items.is_empty() {
                            if vi {
                                "Chưa có tệp media nào. Nhấn \"+ Thêm thư mục\" để quét nhạc FLAC/MP3 và phim MKV/MP4."
                            } else {
                                "No media indexed yet. Click \"+ Add Folder\" to scan your audio and video library."
                            }
                        } else if vi {
                            "Không tìm thấy mục nào khớp với bộ lọc hiện tại."
                        } else {
                            "No media items match the active filter or search query."
                        })
                        .into_any_element()
                } else {
                    div()
                        .id("library-browser-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .overflow_y_scrollbar()
                        .children(filtered_items.into_iter().enumerate().map(|(idx, item)| {
                            let is_cur = cur_id.as_deref() == Some(item.id.as_str());
                            let st_play = store_entity.clone();
                            let st_fav = store_entity.clone();
                            let st_q = store_entity.clone();
                            let st_del = store_entity.clone();
                            let st_tmdb = store_entity.clone();
                            let is_video_item = item.media_type == "video";
                            let play_item = item.clone();
                            let q_item = item.clone();
                            let fav_id = item.id.clone();
                            let del_id = item.id.clone();
                            let tmdb_id = item.id.clone();
                            let dur = format_ms(item.duration_ms);
                            let codec = item
                                .audio_codec
                                .as_deref()
                                .or(item.video_codec.as_deref())
                                .unwrap_or(&item.media_type)
                                .to_uppercase();
                            let sub = format!(
                                "{}{}",
                                item.artist
                                    .as_deref()
                                    .or(item.album.as_deref())
                                    .unwrap_or(if vi { "Thư viện cục bộ" } else { "Local Library" }),
                                item.bitrate
                                    .map(|b| format!(" · {codec} · {b} kbps"))
                                    .unwrap_or_else(|| format!(" · {codec}"))
                            );
                            div()
                                .id(("lib-item", idx))
                                .px_3()
                                .py_1p5()
                                .rounded(px(8.0))
                                .bg(if is_cur { t.accent_soft } else { t.inset_bg })
                                .border_1()
                                .border_color(if is_cur { t.accent_border } else { t.divider })
                                .hover(|s| s.border_color(t.accent_border))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .id(("lib-play", idx))
                                        .flex_1()
                                        .min_w_0()
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            st_play.update(cx, |s, cx| {
                                                s.play_item(play_item.clone(), cx)
                                            });
                                        })
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .truncate()
                                                .child(item.title),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .truncate()
                                                .child(sub),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_xs()
                                                .text_color(t.accent_text)
                                                .pr_1()
                                                .child(dur),
                                        )
                                        .child({
                                            let mut b = Button::new(("lib-fav", idx))
                                                .xsmall()
                                                .compact()
                                                .label(if item.is_favorite { "★" } else { "☆" });
                                            if item.is_favorite {
                                                b = b.primary().outline();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_fav.update(cx, |s, cx| {
                                                    s.toggle_favorite_by_id(&fav_id, cx)
                                                });
                                            })
                                        })
                                        .child(if tmdb_configured && is_video_item {
                                            Button::new(("lib-tmdb", idx))
                                                .xsmall()
                                                .compact()
                                                .label(if tmdb_busy { "..." } else { "TMDB" })
                                                .on_click(move |_, _, cx| {
                                                    let mid = tmdb_id.clone();
                                                    st_tmdb.update(cx, |s, cx| {
                                                        s.fetch_tmdb_poster_for_item(mid, cx)
                                                    });
                                                })
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        .child(
                                            Button::new(("lib-q", idx))
                                                .xsmall()
                                                .compact()
                                                .label("+")
                                                .on_click(move |_, _, cx| {
                                                    st_q.update(cx, |s, cx| {
                                                        s.enqueue_item(q_item.clone(), cx)
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new(("lib-del", idx))
                                                .xsmall()
                                                .compact()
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

pub fn render_cinema_view(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;

    let current = store.current_item.clone();
    let current_id = current.as_ref().map(|i| i.id.clone());
    let is_video = current.as_ref().is_some_and(|i| i.media_type == "video");
    let title = current
        .as_ref()
        .map(|i| i.title.clone())
        .unwrap_or_else(|| {
            if vi {
                "Chọn tệp phim MKV / MP4 từ danh sách bên dưới để phát Cinema Pro".into()
            } else {
                "Select an MKV / MP4 video below to play in Cinema Pro".into()
            }
        });
    let codec_badge = current
        .as_ref()
        .map(|i| {
            let vc = i.video_codec.as_deref().unwrap_or("—").to_uppercase();
            match (i.video_width, i.video_height) {
                (Some(w), Some(h)) => format!("{vc} · {w}×{h}"),
                _ => format!("{vc} · {}", i.media_type.to_uppercase()),
            }
        })
        .unwrap_or_else(|| {
            if vi {
                "Chưa chọn phim".into()
            } else {
                "No Video Selected".into()
            }
        });

    let audio_tracks = current
        .as_ref()
        .map(|i| i.audio_tracks.clone())
        .unwrap_or_default();
    let sub_tracks = current
        .as_ref()
        .map(|i| i.subtitle_tracks.clone())
        .unwrap_or_default();
    let active_sub = store.current_subtitle_text().map(|s| s.to_string());
    let ext_sub_name = store.external_subtitle_name.clone();
    let duration_ms = current.as_ref().map(|i| i.duration_ms).unwrap_or(0);
    let ratio = if duration_ms > 0 {
        (store.position_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let poster = store.cinema_poster.clone();
    let storyboard_thumbs = store.storyboard_thumbs.clone();
    let videos: Vec<_> = store
        .media_items
        .iter()
        .filter(|m| m.media_type == "video")
        .cloned()
        .collect();

    let video_active = store.video_engine.active;
    let video_surface = store.video_engine.surface.clone();
    let cinema_fs = store.cinema_fullscreen;
    let cinema_quality = store.cinema_quality;
    let sub_style = store.subtitle_style;
    let selected_audio = store.selected_audio_track;
    let selected_sub = store.selected_subtitle_track;
    let speed = store.playback_speed;
    let sub_offset = store.subtitle_offset_ms;
    let show_restart = store.position_ms > 5_000 && current.is_some();
    let ab_a = store.ab_loop_a_ms;
    let ab_b = store.ab_loop_b_ms;
    let tmdb_configured = store.tmdb_api_key.is_some();
    let tmdb_busy = store.tmdb_busy;

    let st_sub_off = store_entity.clone();
    let st_sub_ext = store_entity.clone();
    let st_sub_m = store_entity.clone();
    let st_sub_p = store_entity.clone();
    let st_sub_sz = store_entity.clone();
    let st_sub_bg = store_entity.clone();
    let st_sub_col = store_entity.clone();
    let st_sub_pos = store_entity.clone();
    let st_restart = store_entity.clone();
    let st_fs = store_entity.clone();
    let st_qual = store_entity.clone();
    let st_tmdb = store_entity.clone();
    let st_ab_a = store_entity.clone();
    let st_ab_b = store_entity.clone();
    let st_ab_clr = store_entity.clone();
    let st_seek_commit = store_entity.clone();
    let st_seek_scrub = store_entity.clone();
    let supports_ab = current
        .as_ref()
        .is_some_and(|i| i.media_type != "stream" && i.duration_ms > 1_000);

    let ink_light = hex_hsla(0xF8FAFC, 0.96);
    let ink_muted = hex_hsla(0xCBD5E1, 0.80);

    // Dynamic Glass Subtitle Overlay positioned cleanly according to SubtitleStyleConfig
    let sub_overlay = if let Some(sub_text) = active_sub {
        let mut container = div()
            .absolute()
            .left_0()
            .right_0()
            .px_6()
            .flex()
            .justify_center();
        container = match sub_style.position {
            SubtitlePosition::Top => container.top(px(52.0)),
            SubtitlePosition::LowerMid => container.bottom(px(if cinema_fs { 150.0 } else { 132.0 })),
            SubtitlePosition::Bottom => container.bottom(px(if cinema_fs { 104.0 } else { 88.0 })),
        };
        container
            .child(
                div()
                    .max_w(px(760.0))
                    .px_4()
                    .py_1p5()
                    .rounded(px(9.0))
                    .bg(hex_hsla(0x03060E, sub_style.bg_opacity))
                    .border_1()
                    .border_color(t.accent_border.opacity((sub_style.bg_opacity * 0.72).clamp(0.0, 0.72)))
                    .font_family(FONT_DISPLAY)
                    .font_semibold()
                    .text_size(px(sub_style.font_size_px))
                    .text_center()
                    .text_color(hex_hsla(sub_style.color.hex(), 0.99))
                    .child(sub_text),
            )
            .into_any_element()
    } else if !store.subtitle_cues.is_empty() && !video_active {
        div()
            .absolute()
            .bottom(px(92.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(ink_muted)
                    .child(if vi {
                        format!(
                            "Đã nạp {} dòng phụ đề (đang chờ thoại)",
                            store.subtitle_cues.len()
                        )
                    } else {
                        format!(
                            "{} subtitle cues loaded (waiting for dialogue)",
                            store.subtitle_cues.len()
                        )
                    }),
            )
            .into_any_element()
    } else {
        div().into_any_element()
    };

    let next_quality = match cinema_quality {
        CinemaQuality::Hd720 => CinemaQuality::FullHd1080,
        CinemaQuality::FullHd1080 => CinemaQuality::Hd720,
    };

    let stage_viewport = div()
        .relative()
        .flex_1()
        .min_h(px(260.0))
        .rounded(px(12.0))
        .bg(hex_hsla(0x040710, 1.0))
        .border_1()
        .border_color(t.accent_border)
        .overflow_hidden()
        // Base Layer: Native GPUI Video Canvas OR Poster / Empty State
        .child(if video_active {
            render_video_canvas(video_surface, 12.0).into_any_element()
        } else {
            div()
                .size_full()
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(t.accent_from.opacity(0.16), 0.0),
                    linear_color_stop(hex_hsla(0x050812, 0.96), 0.72),
                ))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .px_6()
                .child(if let Some(p) = poster {
                    img(p)
                        .max_h(px(180.0))
                        .rounded(px(10.0))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else {
                    div()
                        .text_xs()
                        .text_center()
                        .text_color(ink_muted)
                        .child(if is_video {
                            if vi {
                                "Nhấn ▶ Phát để kích hoạt Cinema Pro Video Canvas trực tiếp trong GPUI (đồng bộ 0ms với WASAPI)."
                            } else {
                                "Press ▶ Play to start the in-app GPUI Cinema Pro Video Canvas (0ms synced to WASAPI)."
                            }
                        } else if vi {
                            "Chọn tệp video trong danh sách bên dưới hoặc quét thư mục phim để phát trực tiếp trong ứng dụng."
                        } else {
                            "Pick a video below or scan a movie folder to play natively in-app."
                        })
                        .into_any_element()
                })
                .into_any_element()
        })
        // Top Floating Header Overlay
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .px_3()
                .py_2()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(hex_hsla(0x03060E, 0.86), 0.0),
                    linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                ))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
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
                                .text_color(ink_light)
                                .truncate()
                                .child(title),
                        )
                        .child(aether_pill(&t, codec_badge, PillTone::Accent))
                        .child(if video_active {
                            aether_pill(
                                &t,
                                if vi { "GPUI Canvas Trực tiếp" } else { "Live GPUI Canvas" },
                                PillTone::Ok,
                            )
                            .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(if show_restart {
                            Button::new("cin-restart")
                                .xsmall()
                                .label(if vi { "Phát từ đầu" } else { "Restart" })
                                .on_click(move |_, _, cx| {
                                    st_restart.update(cx, |s, cx| s.seek_to(0, cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("cin-quality")
                                .xsmall()
                                .label(cinema_quality.label(vi))
                                .on_click(move |_, _, cx| {
                                    st_qual.update(cx, |s, cx| s.set_cinema_quality(next_quality, cx));
                                }),
                        )
                        .child(if let Some(mid) = current_id.filter(|_| is_video && tmdb_configured) {
                            Button::new("cin-tmdb")
                                .xsmall()
                                .label(if tmdb_busy {
                                    if vi { "Đang tải TMDB..." } else { "Fetching TMDB..." }
                                } else if vi {
                                    "Tải Poster TMDB"
                                } else {
                                    "TMDB Poster"
                                })
                                .on_click(move |_, _, cx| {
                                    let id = mid.clone();
                                    st_tmdb.update(cx, |s, cx| s.fetch_tmdb_poster_for_item(id, cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child({
                            let mut b = Button::new("cin-fs").xsmall().label(if cinema_fs {
                                if vi { "Thoát Toàn màn" } else { "Exit Fullscreen" }
                            } else if vi {
                                "Toàn khung Phim"
                            } else {
                                "Cinema Full"
                            });
                            if cinema_fs {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_fs.update(cx, |s, cx| s.toggle_cinema_fullscreen(cx));
                            })
                        }),
                ),
        )
        // Dynamic Glass Subtitle Overlay
        .child(sub_overlay)
        // Bottom Controls Overlay (Audio, Speed, A-B Loop, Subtitles, Glass Style, ±100ms)
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .px_3()
                .pt_5()
                .pb_2()
                .bg(linear_gradient(
                    0.0,
                    linear_color_stop(hex_hsla(0x03060E, 0.90), 0.0),
                    linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                ))
                .flex()
                .flex_col()
                .gap_1p5()
                // Row 1: Audio Tracks + A-B Loop + Playback Speed
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(ink_muted)
                                        .child(if vi { "Rãnh tiếng:" } else { "Audio:" }),
                                )
                                .children(if audio_tracks.is_empty() {
                                    vec![aether_pill(
                                        &t,
                                        if vi { "Mặc định" } else { "Default" },
                                        PillTone::Neutral,
                                    )
                                    .into_any_element()]
                                } else {
                                    audio_tracks
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, tr)| {
                                            let st = store_entity.clone();
                                            let lbl = tr
                                                .title
                                                .or(tr.language)
                                                .unwrap_or_else(|| format!("#{}", i + 1));
                                            let mut b = Button::new(("aud-tr", i)).xsmall().label(lbl);
                                            if selected_audio == i {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st.update(cx, |s, cx| s.select_audio_track(i, cx));
                                            })
                                            .into_any_element()
                                        })
                                        .collect()
                                })
                                // A-B Loop Controls (finite local media only)
                                .child(if supports_ab {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .pl_1p5()
                                        .child({
                                            let lbl = match ab_a {
                                                Some(a) => format!("A {}", format_ms(a)),
                                                None => if vi { "Đặt A" } else { "Set A" }.into(),
                                            };
                                            let mut b = Button::new("cin-ab-a").xsmall().label(lbl);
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
                                                None => if vi { "Đặt B" } else { "Set B" }.into(),
                                            };
                                            let mut b = Button::new("cin-ab-b").xsmall().label(lbl);
                                            if ab_b.is_some() {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_ab_b.update(cx, |s, cx| s.set_ab_loop_b(cx));
                                            })
                                        })
                                        .child(if ab_a.is_some() || ab_b.is_some() {
                                            Button::new("cin-ab-clr")
                                                .xsmall()
                                                .danger()
                                                .label("× A-B")
                                                .on_click(move |_, _, cx| {
                                                    st_ab_clr.update(cx, |s, cx| s.clear_ab_loop(cx));
                                                })
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .children([0.75f32, 1.0, 1.25, 1.5, 2.0].into_iter().enumerate().map(
                                    |(i, sp)| {
                                        let st = store_entity.clone();
                                        let mut b =
                                            Button::new(("spd", i)).xsmall().label(format!("{sp}x"));
                                        if (speed - sp).abs() < 0.05 {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| s.set_speed(sp, cx));
                                        })
                                    },
                                )),
                        ),
                )
                // Row 2: Subtitle Tracks + Glass Style Quick Cyclers + Offset ±100ms
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(ink_muted)
                                        .child(if vi { "Phụ đề:" } else { "Subtitles:" }),
                                )
                                .child({
                                    let mut b = Button::new("sub-off")
                                        .xsmall()
                                        .label(if vi { "Tắt" } else { "Off" });
                                    if selected_sub.is_none() && ext_sub_name.is_none() {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_sub_off.update(cx, |s, cx| {
                                            s.select_subtitle_track(None, cx)
                                        });
                                    })
                                })
                                .children(sub_tracks.into_iter().enumerate().map(|(i, sub)| {
                                    let st = store_entity.clone();
                                    let lbl = sub
                                        .title
                                        .or(sub.language)
                                        .unwrap_or_else(|| format!("Sub #{}", i + 1));
                                    let mut b = Button::new(("sub-tr", i)).xsmall().label(lbl);
                                    if selected_sub == Some(i) {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.select_subtitle_track(Some(i), cx)
                                        });
                                    })
                                }))
                                .children(ext_sub_name.map(|name| {
                                    aether_pill(&t, name, PillTone::Ok)
                                }))
                                .child(
                                    Button::new("sub-load-ext")
                                        .xsmall()
                                        .label("+ .srt/.ass")
                                        .on_click(move |_, _, cx| {
                                            st_sub_ext.update(cx, |s, cx| {
                                                s.pick_external_subtitle(cx)
                                            });
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("sub-sz")
                                        .xsmall()
                                        .label(format!("Aa {}px", sub_style.font_size_px as i32))
                                        .on_click(move |_, _, cx| {
                                            st_sub_sz.update(cx, |s, cx| {
                                                s.update_subtitle_style(|c| c.cycle_font_size(), cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("sub-bg")
                                        .xsmall()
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
                                    Button::new("sub-col")
                                        .xsmall()
                                        .label(sub_style.color.label(vi))
                                        .on_click(move |_, _, cx| {
                                            st_sub_col.update(cx, |s, cx| {
                                                s.update_subtitle_style(|c| c.color = c.color.next(), cx);
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("sub-pos")
                                        .xsmall()
                                        .label(sub_style.position.label(vi))
                                        .on_click(move |_, _, cx| {
                                            st_sub_pos.update(cx, |s, cx| {
                                                s.update_subtitle_style(
                                                    |c| c.position = c.position.next(),
                                                    cx,
                                                );
                                            });
                                        }),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(ink_muted)
                                        .pl_1()
                                        .child(format!("{sub_offset:+}ms")),
                                )
                                .child(Button::new("sub-minus").xsmall().label("-100").on_click(
                                    move |_, _, cx| {
                                        st_sub_m.update(cx, |s, cx| {
                                            s.subtitle_offset_ms -= 100;
                                            cx.notify();
                                        });
                                    },
                                ))
                                .child(Button::new("sub-plus").xsmall().label("+100").on_click(
                                    move |_, _, cx| {
                                        st_sub_p.update(cx, |s, cx| {
                                            s.subtitle_offset_ms += 100;
                                            cx.notify();
                                        });
                                    },
                                )),
                        ),
                ),
        );

    if cinema_fs {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(stage_viewport)
            .into_any_element();
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_2p5()
        .overflow_hidden()
        .child(stage_viewport)
        // Interactive Timeline + Real Keyframe Storyboard Thumbnails
        .child(
            aether_card(&t)
                .flex_shrink_0()
                .p_2p5()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_xs()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_semibold()
                                .child(if !storyboard_thumbs.is_empty() {
                                    if vi {
                                        "Thanh tua & Storyboard khung hình thật"
                                    } else {
                                        "Timeline & Keyframe Storyboard"
                                    }
                                } else if vi {
                                    "Thanh tua nhanh Cinema"
                                } else {
                                    "Cinema Timeline Seek"
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_color(t.accent_text)
                                .child(format!(
                                    "{} / {}",
                                    format_ms(store.position_ms),
                                    format_ms(duration_ms)
                                )),
                        ),
                )
                .child(interactive_seek_bar(
                    &t,
                    ratio,
                    6.0,
                    16.0,
                    move |r, cx| {
                        if duration_ms > 0 {
                            let target = (r as f64 * duration_ms as f64).round() as i64;
                            st_seek_commit.update(cx, |s, cx| s.seek_to(target, cx));
                        }
                    },
                    move |r, cx| {
                        if duration_ms > 0 {
                            let target = (r as f64 * duration_ms as f64).round() as i64;
                            st_seek_scrub.update(cx, |s, cx| s.seek_scrub(target, cx));
                        }
                    },
                ))
                .child(if !storyboard_thumbs.is_empty() {
                    div()
                        .flex()
                        .gap_1p5()
                        .children(storyboard_thumbs.into_iter().enumerate().map(|(slot, (ts_ms, thumb))| {
                            let st = store_entity.clone();
                            div()
                                .id(("story-thumb", slot))
                                .relative()
                                .flex_1()
                                .h(px(54.0))
                                .rounded(px(7.0))
                                .bg(hex_hsla(0x050812, 1.0))
                                .border_1()
                                .border_color(t.divider)
                                .overflow_hidden()
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_border))
                                .on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| s.seek_to(ts_ms, cx));
                                })
                                .child(img(thumb).size_full().object_fit(ObjectFit::Cover))
                                .child(
                                    div()
                                        .absolute()
                                        .bottom_1()
                                        .right_1()
                                        .px_1p5()
                                        .py(px(1.0))
                                        .rounded(px(4.0))
                                        .bg(hex_hsla(0x03060E, 0.82))
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(ink_light)
                                        .child(format_ms(ts_ms)),
                                )
                        }))
                        .into_any_element()
                } else if duration_ms > 0 {
                    div()
                        .flex()
                        .gap_1p5()
                        .children((0..6usize).map(|slot| {
                            let target_ms = (duration_ms * (slot + 1) as i64) / 7;
                            let st = store_entity.clone();
                            div()
                                .id(("story-slot", slot))
                                .flex_1()
                                .h(px(28.0))
                                .rounded(px(6.0))
                                .bg(t.inset_bg)
                                .border_1()
                                .border_color(t.divider)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_border).bg(t.accent_soft))
                                .on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| s.seek_to(target_ms, cx));
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(t.text_secondary)
                                .child(format_ms(target_ms))
                        }))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }),
        )
        // Scrollable Cinema Video Library Shelf (ALL videos, not capped at 6!)
        .child(
            aether_card(&t)
                .h(px(126.0))
                .flex_shrink_0()
                .p_2p5()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xs()
                                .child(if vi { "Danh sách Phim & Video" } else { "Video Library" }),
                        )
                        .child(aether_pill(&t, format!("{}", videos.len()), PillTone::Neutral)),
                )
                .child(if videos.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Chưa có tệp phim MKV/MP4 nào trong thư viện."
                        } else {
                            "No MKV/MP4 video files indexed yet."
                        })
                        .into_any_element()
                } else {
                    div()
                        .id("cinema-videos-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .overflow_y_scrollbar()
                        .children(videos.into_iter().enumerate().map(|(i, v)| {
                            let st = store_entity.clone();
                            let item = v.clone();
                            let dur = format_ms(v.duration_ms);
                            let res = match (v.video_width, v.video_height) {
                                (Some(w), Some(h)) => format!("{w}×{h}"),
                                _ => "Video".into(),
                            };
                            div()
                                .id(("vid-pick", i))
                                .px_2p5()
                                .py_1()
                                .rounded(px(6.0))
                                .bg(t.inset_bg)
                                .border_1()
                                .border_color(t.divider)
                                .cursor_pointer()
                                .hover(|s| s.border_color(t.accent_border).bg(t.accent_soft))
                                .on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| s.play_item(item.clone(), cx));
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(div().text_xs().font_semibold().truncate().child(v.title))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(format!("{res} · {dur}")),
                                )
                        }))
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn metric_card(t: &AetherTheme, label: impl Into<SharedString>, value: String) -> impl IntoElement {
    aether_card(t)
        .flex_1()
        .p_2p5()
        .gap_0p5()
        .child(div().text_size(px(11.0)).text_color(t.text_muted).child(label.into()))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_bold()
                .text_lg()
                .text_color(t.accent_text)
                .child(value),
        )
}
