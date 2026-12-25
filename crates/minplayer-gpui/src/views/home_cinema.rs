//! Home & Full Library Browser (with Album/Artist/Genre grouping, 48x48 Cached Thumbnails & Live Scan Progress).

use crate::state::{LibraryFilter, LibraryGroupMode, PlayerStore, PlayerTab, format_ms};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    AetherTheme, AppId, aether_card, app_logo,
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
};
use std::collections::BTreeMap;

pub fn render_home_view(
    store_entity: &Entity<PlayerStore>,
    library_search: &Entity<InputState>,
    cx: &mut App,
) -> impl IntoElement {
    let search_q = library_search.read(cx).value().to_string();
    let (
        t,
        vi,
        total_audio,
        total_video,
        favs,
        folder_count,
        filter,
        group_mode,
        selected_group,
        filtered_items,
        all_media_empty,
        cur_id,
        scanning,
        scan_progress,
        tmdb_configured,
        tmdb_busy,
    ) = {
        let store = store_entity.read(cx);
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
        (
            store.theme(),
            store.is_vi,
            total_audio,
            total_video,
            favs,
            store.folders.len(),
            store.library_filter,
            store.library_group_mode,
            store.selected_group.clone(),
            store.filtered_media_items(&search_q),
            store.media_items.is_empty(),
            store.current_item.as_ref().map(|c| c.id.clone()),
            store.scanning,
            store.scan_progress.clone(),
            store.tmdb_api_key.is_some(),
            store.tmdb_busy,
        )
    };

    let has_folders = folder_count > 0;

    // Build grouped Album / Artist / Genre summary when group_mode != Tracks
    let groups: Vec<(String, usize, Option<String>)> =
        if group_mode != LibraryGroupMode::Tracks && selected_group.is_none() {
            let mut map: BTreeMap<String, (usize, Option<String>)> = BTreeMap::new();
            for item in &filtered_items {
                let key = match group_mode {
                    LibraryGroupMode::Albums => item
                        .album
                        .clone()
                        .unwrap_or_else(|| {
                            if vi {
                                "Không rõ Album".into()
                            } else {
                                "Unknown Album".into()
                            }
                        }),
                    LibraryGroupMode::Artists => item
                        .artist
                        .clone()
                        .unwrap_or_else(|| {
                            if vi {
                                "Không rõ Nghệ sĩ".into()
                            } else {
                                "Unknown Artist".into()
                            }
                        }),
                    LibraryGroupMode::Genres => item
                        .genre
                        .clone()
                        .filter(|g| !g.trim().is_empty())
                        .unwrap_or_else(|| {
                            if vi {
                                "Chưa phân loại".into()
                            } else {
                                "Uncategorized".into()
                            }
                        }),
                    LibraryGroupMode::Tracks => String::new(),
                };
                let entry = map.entry(key).or_insert((0, None));
                entry.0 += 1;
                if entry.1.is_none() && item.artwork_path.is_some() {
                    entry.1 = item.artwork_path.clone();
                }
            }
            let mut list: Vec<_> = map
                .into_iter()
                .map(|(name, (cnt, art))| (name, cnt, art))
                .collect();
            list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            list
        } else {
            Vec::new()
        };

    // Filter track rows by selected_group if drilled down
    let display_items: Vec<_> = if let Some(ref grp) = selected_group {
        filtered_items
            .into_iter()
            .filter(|item| {
                let key = match group_mode {
                    LibraryGroupMode::Albums => item
                        .album
                        .as_deref()
                        .unwrap_or(if vi { "Không rõ Album" } else { "Unknown Album" }),
                    LibraryGroupMode::Artists => item
                        .artist
                        .as_deref()
                        .unwrap_or(if vi { "Không rõ Nghệ sĩ" } else { "Unknown Artist" }),
                    LibraryGroupMode::Genres => item
                        .genre
                        .as_deref()
                        .filter(|g| !g.trim().is_empty())
                        .unwrap_or(if vi { "Chưa phân loại" } else { "Uncategorized" }),
                    LibraryGroupMode::Tracks => "",
                };
                key == grp
            })
            .collect()
    } else {
        filtered_items
    };

    // Lazily warm up cached thumbnails for visible rows (capped at first 48 visible rows per frame)
    let row_thumbs: Vec<Option<std::sync::Arc<minstudio_gpui::gpui_kit::RenderImage>>> =
        if group_mode == LibraryGroupMode::Tracks || selected_group.is_some() {
            store_entity.update(cx, |s, _| {
                display_items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        if i < 48
                            && let Some(ref art) = item.artwork_path
                        {
                            s.get_or_load_thumb(&item.id, art)
                        } else {
                            None
                        }
                    })
                    .collect()
            })
        } else {
            Vec::new()
        };

    let st_scan = store_entity.clone();
    let st_rescan = store_entity.clone();
    let st_music = store_entity.clone();
    let st_cinema = store_entity.clone();
    let st_back_grp = store_entity.clone();

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_2p5()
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
                                    "Duyệt theo Bài hát, Album, Nghệ sĩ, Thể loại · Nhạc Hi-Res & Phim MKV/MP4."
                                } else {
                                    "Browse by Tracks, Albums, Artists, Genres · Hi-Res Audio & MKV/MP4 Cinema."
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
                )
                .children(scan_progress.map(|ev| {
                    let fname = ev.current_file.unwrap_or_default();
                    div()
                        .mt_2()
                        .px_2p5()
                        .py_1()
                        .rounded(px(6.0))
                        .bg(t.inset_bg)
                        .border_1()
                        .border_color(t.accent_border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.accent_text)
                                .truncate()
                                .child(if vi {
                                    format!(
                                        "Đang quét: {} tệp (+{} mới) · {fname}",
                                        ev.scanned_files, ev.added_or_updated
                                    )
                                } else {
                                    format!(
                                        "Scanning: {} files (+{} updated) · {fname}",
                                        ev.scanned_files, ev.added_or_updated
                                    )
                                }),
                        )
                })),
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
                    format!("{folder_count}"),
                )),
        )
        // Full Scrollable Library Browser with Type Filter, Group Mode & Search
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
                                .flex_wrap()
                                .items_center()
                                .gap_1p5()
                                .children(LibraryFilter::ALL.into_iter().enumerate().map(|(i, f)| {
                                    let st = store_entity.clone();
                                    let mut b =
                                        Button::new(("lib-flt", i)).small().label(f.label(vi));
                                    if filter == f {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.library_filter = f;
                                            s.selected_group = None;
                                            cx.notify();
                                        });
                                    })
                                }))
                                .child(div().w(px(6.0)))
                                .children(LibraryGroupMode::ALL.into_iter().enumerate().map(
                                    |(i, gm)| {
                                        let st = store_entity.clone();
                                        let mut b = Button::new(("lib-grp", i))
                                            .xsmall()
                                            .label(gm.label(vi));
                                        if group_mode == gm {
                                            b = b.primary();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.library_group_mode = gm;
                                                s.selected_group = None;
                                                cx.notify();
                                            });
                                        })
                                    },
                                ))
                                .children(selected_group.clone().map(|grp| {
                                    Button::new("lib-grp-back")
                                        .xsmall()
                                        .primary()
                                        .outline()
                                        .label(format!("← {grp}"))
                                        .on_click(move |_, _, cx| {
                                            st_back_grp.update(cx, |s, cx| {
                                                s.selected_group = None;
                                                cx.notify();
                                            });
                                        })
                                })),
                        )
                        .child(div().w(px(230.0)).child(Input::new(library_search))),
                )
                .child(if group_mode != LibraryGroupMode::Tracks && selected_group.is_none() {
                    if groups.is_empty() {
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(if vi {
                                "Chưa có nhóm dữ liệu phù hợp."
                            } else {
                                "No matching groups."
                            })
                            .into_any_element()
                    } else {
                        div()
                            .id("library-groups-scroll")
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_wrap()
                            .content_start()
                            .gap_2()
                            .overflow_y_scrollbar()
                            .children(groups.into_iter().enumerate().map(|(i, (name, cnt, _))| {
                                let st = store_entity.clone();
                                let pick = name.clone();
                                div()
                                    .id(("lib-grp-card", i))
                                    .w(px(184.0))
                                    .p_2p5()
                                    .rounded(px(9.0))
                                    .bg(t.inset_bg)
                                    .border_1()
                                    .border_color(t.divider)
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(t.accent_border).bg(t.accent_soft))
                                    .on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.selected_group = Some(pick.clone());
                                            cx.notify();
                                        });
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(div().text_xs().font_bold().truncate().child(name))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.0))
                                            .text_color(t.accent_text)
                                            .child(if vi {
                                                format!("{cnt} mục")
                                            } else {
                                                format!("{cnt} items")
                                            }),
                                    )
                            }))
                            .into_any_element()
                    }
                } else if display_items.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(if all_media_empty {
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
                        .children(display_items.into_iter().enumerate().map(|(idx, item)| {
                            let is_cur = cur_id.as_deref() == Some(item.id.as_str());
                            let thumb = row_thumbs.get(idx).cloned().flatten();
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
                                .px_2p5()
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
                                        .items_center()
                                        .gap_2p5()
                                        .child(if let Some(th) = thumb {
                                            img(th)
                                                .w(px(30.0))
                                                .h(px(30.0))
                                                .rounded(px(5.0))
                                                .object_fit(ObjectFit::Cover)
                                                .flex_shrink_0()
                                                .into_any_element()
                                        } else {
                                            div()
                                                .w(px(30.0))
                                                .h(px(30.0))
                                                .rounded(px(5.0))
                                                .bg(t.card_bg)
                                                .border_1()
                                                .border_color(t.divider)
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(app_logo(AppId::MinPlayer, 15.0))
                                                .into_any_element()
                                        })
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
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

fn metric_card(t: &AetherTheme, label: impl Into<SharedString>, value: String) -> impl IntoElement {
    aether_card(t)
        .flex_1()
        .p_2p5()
        .gap_0p5()
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .font_bold()
                .text_lg()
                .text_color(t.accent_text)
                .child(value),
        )
}
