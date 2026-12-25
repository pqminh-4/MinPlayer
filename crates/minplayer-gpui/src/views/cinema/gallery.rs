//! Cinema Pro Gallery (Apple TV / Infuse-style Hero Showcase + Continue Watching + 2:3 Poster Wall)
//! and Movie / Series Detail View (TMDB Backdrop, Rating, Overview, Season Tabs, Episode Cards & Chapters).

use crate::state::{
    CinemaDetailTarget, CinemaGalleryFilter, PlayerStore, format_ms,
};
use minplayer_core::models::MediaItem;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_card, aether_pill, aether_progress_bar,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, ObjectFit, ParentElement, RenderImage,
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
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Unified catalog card entry representing either a standalone Movie or a grouped TV Series.
struct CatalogCard {
    key: String,
    title: String,
    subtitle: String,
    target: CinemaDetailTarget,
    play_item: MediaItem,
    poster_img: Option<Arc<RenderImage>>,
    res_badge: Option<&'static str>,
    is_hdr: bool,
    rating: Option<f32>,
    year: Option<i32>,
    series_badge: Option<String>,
    watched: bool,
    resume_ratio: Option<f32>,
}

fn pick_backdrop_path(item: &MediaItem) -> Option<&str> {
    item.backdrop_path
        .as_deref()
        .or(item.artwork_path.as_deref())
}

fn format_remaining_short(duration_ms: i64, pos_ms: i64, vi: bool) -> String {
    let rem_ms = duration_ms.saturating_sub(pos_ms).max(0);
    let mins = (rem_ms / 60_000).max(1);
    if mins >= 60 {
        let h = mins / 60;
        let m = mins % 60;
        if vi {
            format!("còn {h}g {m}p")
        } else {
            format!("{h}h {m}m left")
        }
    } else if vi {
        format!("còn {mins}p")
    } else {
        format!("{mins}m left")
    }
}

pub fn render_cinema_gallery(
    store_entity: &Entity<PlayerStore>,
    cinema_search_input: &Entity<InputState>,
    cx: &mut App,
) -> impl IntoElement {
    let search_q = cinema_search_input.read(cx).value().trim().to_lowercase();

    let (
        t,
        vi,
        filter,
        tmdb_configured,
        tmdb_busy,
        tmdb_progress,
        all_videos,
    ) = {
        let s = store_entity.read(cx);
        let vids: Vec<MediaItem> = s
            .media_items
            .iter()
            .filter(|m| m.media_type == "video")
            .cloned()
            .collect();
        (
            s.theme(),
            s.is_vi,
            s.cinema_gallery_filter,
            s.tmdb_api_key.is_some(),
            s.tmdb_busy,
            s.tmdb_sync_progress,
            vids,
        )
    };

    let ink_light = hex_hsla(0xF8FAFC, 0.98);
    let ink_soft = hex_hsla(0xCBD5E1, 0.86);

    // 1. Continue Watching list (sorted by most recently played)
    let mut continue_list: Vec<MediaItem> = all_videos
        .iter()
        .filter(|v| v.resume_position_ms > 5_000 && !v.completed)
        .cloned()
        .collect();
    continue_list.sort_by_key(|a| std::cmp::Reverse(a.last_played_at));

    // 2. Hero Showcase target: prefer most recent unfinished video, else newest video with artwork/TMDB
    let hero_item: Option<MediaItem> = continue_list.first().cloned().or_else(|| {
        all_videos
            .iter()
            .max_by_key(|v| {
                (
                    v.backdrop_path.is_some() as i32,
                    v.overview.is_some() as i32,
                    v.added_at,
                )
            })
            .cloned()
    });
    let hero_backdrop: Option<Arc<RenderImage>> = hero_item.as_ref().and_then(|item| {
        let path = pick_backdrop_path(item)?;
        let key = format!("hero_{}", item.id);
        store_entity.update(cx, |s, _| s.get_or_load_backdrop(&key, path))
    });

    // Preload Continue Watching 16:9 thumbnails
    let continue_cards: Vec<(MediaItem, Option<Arc<RenderImage>>)> = continue_list
        .into_iter()
        .take(10)
        .map(|item| {
            let thumb = pick_backdrop_path(&item).and_then(|path| {
                let key = format!("cw_{}", item.id);
                store_entity.update(cx, |s, _| s.get_or_load_backdrop(&key, path))
            });
            (item, thumb)
        })
        .collect();

    // 3. Build unified 2:3 Poster Catalog (grouping Series cleanly + keeping standalone Movies)
    let mut series_map: BTreeMap<String, Vec<MediaItem>> = BTreeMap::new();
    let mut standalone_movies: Vec<MediaItem> = Vec::new();
    for v in &all_videos {
        if let Some(ref sname) = v.series_name {
            series_map.entry(sname.clone()).or_default().push(v.clone());
        } else {
            standalone_movies.push(v.clone());
        }
    }

    let mut catalog: Vec<CatalogCard> = Vec::new();

    if matches!(
        filter,
        CinemaGalleryFilter::All
            | CinemaGalleryFilter::Series
            | CinemaGalleryFilter::Unwatched
            | CinemaGalleryFilter::Watched
    ) {
        for (sname, mut eps) in series_map {
            eps.sort_by_key(|e| (e.season_number.unwrap_or(0), e.episode_number.unwrap_or(0)));
            let total_eps = eps.len();
            let watched_eps = eps.iter().filter(|e| e.completed).count();
            let all_watched = watched_eps == total_eps && total_eps > 0;
            if filter == CinemaGalleryFilter::Watched && !all_watched {
                continue;
            }
            if filter == CinemaGalleryFilter::Unwatched && all_watched {
                continue;
            }
            if !search_q.is_empty()
                && !sname.to_lowercase().contains(&search_q)
                && !eps
                    .iter()
                    .any(|e| e.title.to_lowercase().contains(&search_q))
            {
                continue;
            }
            // Pick best representative episode (first unfinished or first episode)
            let rep = eps
                .iter()
                .find(|e| e.resume_position_ms > 5_000 && !e.completed)
                .or_else(|| eps.iter().find(|e| !e.completed))
                .or_else(|| eps.first())
                .cloned();
            let Some(play_item) = rep else {
                continue;
            };
            let art_source = eps
                .iter()
                .find_map(|e| e.artwork_path.as_deref())
                .or(play_item.artwork_path.as_deref());
            let poster_img = art_source.and_then(|p| {
                let key = format!("ser_{}", play_item.id);
                store_entity.update(cx, |s, _| s.get_or_load_poster_card(&key, p))
            });
            let rating = eps.iter().find_map(|e| e.rating);
            let year = eps.iter().find_map(|e| e.year);
            let is_hdr = eps.iter().any(|e| e.is_hdr());
            let res_badge = eps.iter().find_map(|e| e.resolution_badge());
            let series_badge = Some(if watched_eps > 0 {
                if vi {
                    format!("{watched_eps}/{total_eps} tập")
                } else {
                    format!("{watched_eps}/{total_eps} eps")
                }
            } else if vi {
                format!("{total_eps} tập")
            } else {
                format!("{total_eps} eps")
            });
            let resume_ratio = if total_eps > 0 && watched_eps > 0 && !all_watched {
                Some(watched_eps as f32 / total_eps as f32)
            } else if play_item.duration_ms > 0 && play_item.resume_position_ms > 5_000 {
                Some((play_item.resume_position_ms as f32 / play_item.duration_ms as f32).clamp(0.0, 1.0))
            } else {
                None
            };
            let seasons: BTreeSet<i32> = eps.iter().filter_map(|e| e.season_number).collect();
            let subtitle = if seasons.len() > 1 {
                if vi {
                    format!("{} mùa · {} tập", seasons.len(), total_eps)
                } else {
                    format!("{} Seasons · {} Eps", seasons.len(), total_eps)
                }
            } else if let Some(y) = year {
                format!("{y} · {}", if vi { "Phim bộ" } else { "Series" })
            } else if vi {
                "Phim bộ".into()
            } else {
                "TV Series".into()
            };

            catalog.push(CatalogCard {
                key: format!("series:{sname}"),
                title: sname.clone(),
                subtitle,
                target: CinemaDetailTarget::Series(sname),
                play_item,
                poster_img,
                res_badge,
                is_hdr,
                rating,
                year,
                series_badge,
                watched: all_watched,
                resume_ratio,
            });
        }
    }

    if matches!(
        filter,
        CinemaGalleryFilter::All
            | CinemaGalleryFilter::Movies
            | CinemaGalleryFilter::Unwatched
            | CinemaGalleryFilter::Watched
    ) {
        standalone_movies.sort_by_key(|a| std::cmp::Reverse(a.added_at));
        for v in standalone_movies {
            if filter == CinemaGalleryFilter::Watched && !v.completed {
                continue;
            }
            if filter == CinemaGalleryFilter::Unwatched && v.completed {
                continue;
            }
            if !search_q.is_empty()
                && !v.title.to_lowercase().contains(&search_q)
                && !v
                    .genre
                    .as_deref()
                    .is_some_and(|g| g.to_lowercase().contains(&search_q))
            {
                continue;
            }
            let poster_img = v.artwork_path.as_deref().and_then(|p| {
                let key = format!("mov_{}", v.id);
                store_entity.update(cx, |s, _| s.get_or_load_poster_card(&key, p))
            });
            let resume_ratio = if v.duration_ms > 0 && v.resume_position_ms > 5_000 && !v.completed {
                Some((v.resume_position_ms as f32 / v.duration_ms as f32).clamp(0.0, 1.0))
            } else {
                None
            };
            let subtitle = match (v.year, v.duration_ms > 0) {
                (Some(y), true) => format!("{y} · {}", format_ms(v.duration_ms)),
                (None, true) => format_ms(v.duration_ms),
                (Some(y), false) => format!("{y}"),
                (None, false) => "Video".into(),
            };
            let id_c = v.id.clone();
            catalog.push(CatalogCard {
                key: format!("movie:{id_c}"),
                title: v.title.clone(),
                subtitle,
                target: CinemaDetailTarget::Movie(id_c),
                res_badge: v.resolution_badge(),
                is_hdr: v.is_hdr(),
                rating: v.rating,
                year: v.year,
                series_badge: None,
                watched: v.completed,
                resume_ratio,
                play_item: v,
                poster_img,
            });
        }
    }

    let st_add_folder = store_entity.clone();
    let st_tmdb_all = store_entity.clone();

    div()
        .id("cinema-gallery-scroll")
        .size_full()
        .flex()
        .flex_col()
        .gap_3p5()
        .pr_1()
        .overflow_y_scrollbar()
        // Top Cinema Action & Filter Bar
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
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .pr_1()
                                .child("Cinema Pro"),
                        )
                        .children(CinemaGalleryFilter::ALL.into_iter().enumerate().map(|(i, f)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("cg-flt", i)).xsmall().label(f.label(vi));
                            if filter == f {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    s.cinema_gallery_filter = f;
                                    cx.notify();
                                });
                            })
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().w(px(190.0)).child(Input::new(cinema_search_input)))
                        .child(if tmdb_configured {
                            let lbl = match tmdb_progress {
                                Some((done, total)) => format!("TMDB {done}/{total}"),
                                None if tmdb_busy => "TMDB...".into(),
                                None => if vi { "Đồng bộ TMDB" } else { "Sync TMDB" }.into(),
                            };
                            Button::new("cg-tmdb-all")
                                .small()
                                .label(lbl)
                                .on_click(move |_, _, cx| {
                                    st_tmdb_all.update(cx, |s, cx| s.sync_all_cinema_tmdb(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("cg-add-folder")
                                .small()
                                .primary()
                                .outline()
                                .label(if vi { "+ Thư mục phim" } else { "+ Video Folder" })
                                .on_click(move |_, _, cx| {
                                    st_add_folder.update(cx, |s, cx| s.pick_and_scan_folder(cx));
                                }),
                        ),
                ),
        )
        // Empty State when no videos indexed yet
        .child(if all_videos.is_empty() {
            let st_empty = store_entity.clone();
            aether_card(&t)
                .flex_1()
                .min_h(px(340.0))
                .p_6()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_xl()
                        .text_color(t.text_primary)
                        .child(if vi {
                            "Kho Phim Cinema Pro đang sẵn sàng"
                        } else {
                            "Your Cinema Pro Theater is Ready"
                        }),
                )
                .child(
                    div()
                        .max_w(px(480.0))
                        .text_xs()
                        .text_center()
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Thêm thư mục phim MKV / MP4 / WebM hoặc kéo-thả tệp phim trực tiếp vào cửa sổ để xem chuẩn rạp 60fps, HDR→SDR, phụ đề song ngữ và Chapter."
                        } else {
                            "Add a folder containing MKV / MP4 / WebM videos or drag & drop files onto the window for 60fps native playback, HDR→SDR tone-mapping, dual subtitles & chapters."
                        }),
                )
                .child(
                    Button::new("cg-empty-add")
                        .primary()
                        .label(if vi { "+ Chọn thư mục phim ngay" } else { "+ Pick Video Folder" })
                        .on_click(move |_, _, cx| {
                            st_empty.update(cx, |s, cx| s.pick_and_scan_folder(cx));
                        }),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap_4()
                // Hero Showcase Banner
                .child(if let Some(hero) = hero_item {
                    let st_play = store_entity.clone();
                    let st_det = store_entity.clone();
                    let hero_play = hero.clone();
                    let hero_target = if let Some(ref sn) = hero.series_name {
                        CinemaDetailTarget::Series(sn.clone())
                    } else {
                        CinemaDetailTarget::Movie(hero.id.clone())
                    };
                    let has_resume = hero.resume_position_ms > 5_000 && !hero.completed;
                    let resume_ratio = if has_resume && hero.duration_ms > 0 {
                        Some((hero.resume_position_ms as f32 / hero.duration_ms as f32).clamp(0.0, 1.0))
                    } else {
                        None
                    };
                    let hero_title = hero
                        .series_name
                        .clone()
                        .unwrap_or_else(|| hero.title.clone());
                    let hero_ep_sub = match (&hero.series_name, hero.season_number, hero.episode_number) {
                        (Some(_), Some(s), Some(e)) => {
                            Some(format!("S{s:02}E{e:02} · {}", hero.title))
                        }
                        (Some(_), None, Some(e)) => Some(format!("Ep {e:02} · {}", hero.title)),
                        _ => None,
                    };
                    let overview_text = hero.overview.clone().unwrap_or_else(|| {
                        if vi {
                            "Trải nghiệm Phòng Chiếu thuần Rust GPUI: 60fps mượt mà, đồng bộ A/V chuẩn, HDR→SDR, phụ đề song ngữ và Storyboard rê chuột.".into()
                        } else {
                            "Native Pure Rust GPUI Theater: smooth 60fps canvas, HDR→SDR tone-mapping, dual cinema subtitles, and hover storyboard scrubbing.".into()
                        }
                    });
                    let play_cta = if has_resume {
                        if vi {
                            format!("▶ Tiếp tục từ {}", format_ms(hero.resume_position_ms))
                        } else {
                            format!("▶ Resume {}", format_ms(hero.resume_position_ms))
                        }
                    } else if vi {
                        "▶ Phát trong Phòng Chiếu".into()
                    } else {
                        "▶ Play in Theater".into()
                    };

                    div()
                        .relative()
                        .h(px(248.0))
                        .rounded(px(14.0))
                        .overflow_hidden()
                        .border_1()
                        .border_color(t.accent_border)
                        .bg(hex_hsla(0x060A14, 1.0))
                        // Backdrop visual layer
                        .child(if let Some(bd) = hero_backdrop {
                            img(bd)
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .into_any_element()
                        } else {
                            div()
                                .size_full()
                                .bg(linear_gradient(
                                    135.0,
                                    linear_color_stop(t.accent_from.opacity(0.30), 0.0),
                                    linear_color_stop(hex_hsla(0x050914, 0.98), 0.78),
                                ))
                                .into_any_element()
                        })
                        // Cinematic dark gradient scrim (left & bottom)
                        .child(
                            div().absolute().inset_0().bg(linear_gradient(
                                90.0,
                                linear_color_stop(hex_hsla(0x03060E, 0.94), 0.0),
                                linear_color_stop(hex_hsla(0x03060E, 0.25), 0.82),
                            )),
                        )
                        .child(
                            div().absolute().inset_0().bg(linear_gradient(
                                0.0,
                                linear_color_stop(hex_hsla(0x03060E, 0.88), 0.0),
                                linear_color_stop(hex_hsla(0x03060E, 0.0), 0.60),
                            )),
                        )
                        // Hero Content
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .p_5()
                                .flex()
                                .flex_col()
                                .justify_end()
                                .gap_2()
                                .max_w(px(620.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1p5()
                                        .children(
                                            hero.resolution_badge()
                                                .map(|r| aether_pill(&t, r, PillTone::Accent)),
                                        )
                                        .child(if hero.is_hdr() {
                                            aether_pill(&t, "HDR", PillTone::Warn)
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        .children(hero.rating.map(|r| {
                                            aether_pill(&t, format!("★ {r:.1}"), PillTone::Ok)
                                        }))
                                        .children(hero.year.map(|y| {
                                            aether_pill(&t, format!("{y}"), PillTone::Neutral)
                                        }))
                                        .child(if let Some(fps) = hero.video_fps {
                                            aether_pill(
                                                &t,
                                                format!("{:.0}fps", fps.round()),
                                                PillTone::Neutral,
                                            )
                                            .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        }),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_2xl()
                                        .text_color(ink_light)
                                        .truncate()
                                        .child(hero_title),
                                )
                                .children(hero_ep_sub.map(|sub| {
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_xs()
                                        .text_color(t.accent_text)
                                        .child(sub)
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(ink_soft)
                                        .max_h(px(36.0))
                                        .overflow_hidden()
                                        .child(overview_text),
                                )
                                .children(resume_ratio.map(|r| {
                                    div().w(px(280.0)).child(aether_progress_bar(&t, r, 4.0))
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .pt_1()
                                        .child(
                                            Button::new("hero-play-btn")
                                                .primary()
                                                .label(play_cta)
                                                .on_click(move |_, _, cx| {
                                                    st_play.update(cx, |s, cx| {
                                                        s.play_item(hero_play.clone(), cx)
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new("hero-detail-btn")
                                                .label(if vi { "ℹ Chi tiết" } else { "ℹ Details" })
                                                .on_click(move |_, _, cx| {
                                                    st_det.update(cx, |s, cx| {
                                                        s.open_cinema_detail(hero_target.clone(), cx)
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Continue Watching Widescreen Row
                .child(if !continue_cards.is_empty() {
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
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
                                        .child(if vi {
                                            "Tiếp tục xem"
                                        } else {
                                            "Continue Watching"
                                        }),
                                )
                                .child(aether_pill(
                                    &t,
                                    format!("{}", continue_cards.len()),
                                    PillTone::Accent,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2p5()
                                .children(continue_cards.into_iter().enumerate().map(
                                    |(i, (item, thumb))| {
                                        let st_p = store_entity.clone();
                                        let play_it = item.clone();
                                        let ratio = if item.duration_ms > 0 {
                                            (item.resume_position_ms as f32
                                                / item.duration_ms as f32)
                                                .clamp(0.0, 1.0)
                                        } else {
                                            0.0
                                        };
                                        let rem_lbl = format_remaining_short(
                                            item.duration_ms,
                                            item.resume_position_ms,
                                            vi,
                                        );
                                        let ep_tag = match (item.season_number, item.episode_number)
                                        {
                                            (Some(s), Some(e)) => Some(format!("S{s:02}E{e:02}")),
                                            (None, Some(e)) => Some(format!("Ep {e:02}")),
                                            _ => None,
                                        };
                                        div()
                                            .id(("cw-card", i))
                                            .w(px(216.0))
                                            .rounded(px(10.0))
                                            .bg(t.card_bg)
                                            .border_1()
                                            .border_color(t.divider)
                                            .hover(|s| s.border_color(t.accent_border))
                                            .overflow_hidden()
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                st_p.update(cx, |s, cx| {
                                                    s.play_item(play_it.clone(), cx)
                                                });
                                            })
                                            .child(
                                                div()
                                                    .relative()
                                                    .w_full()
                                                    .h(px(116.0))
                                                    .bg(hex_hsla(0x050914, 1.0))
                                                    .child(if let Some(im) = thumb {
                                                        img(im)
                                                            .size_full()
                                                            .object_fit(ObjectFit::Cover)
                                                            .into_any_element()
                                                    } else {
                                                        div().size_full().into_any_element()
                                                    })
                                                    .child(
                                                        div().absolute().inset_0().bg(
                                                            linear_gradient(
                                                                0.0,
                                                                linear_color_stop(
                                                                    hex_hsla(0x03060E, 0.85),
                                                                    0.0,
                                                                ),
                                                                linear_color_stop(
                                                                    hex_hsla(0x03060E, 0.0),
                                                                    0.55,
                                                                ),
                                                            ),
                                                        ),
                                                    )
                                                    .children(ep_tag.map(|et| {
                                                        div()
                                                            .absolute()
                                                            .top_1p5()
                                                            .left_1p5()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(hex_hsla(0x03060E, 0.80))
                                                            .font_family(FONT_MONO)
                                                            .text_size(px(9.5))
                                                            .text_color(t.accent_text)
                                                            .child(et)
                                                    }))
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .bottom_2()
                                                            .right_1p5()
                                                            .px_1p5()
                                                            .py(px(1.0))
                                                            .rounded(px(4.0))
                                                            .bg(hex_hsla(0x03060E, 0.82))
                                                            .font_family(FONT_MONO)
                                                            .text_size(px(9.0))
                                                            .text_color(ink_light)
                                                            .child(rem_lbl),
                                                    )
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .bottom_0()
                                                            .left_0()
                                                            .right_0()
                                                            .child(aether_progress_bar(&t, ratio, 3.5)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .p_2()
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .font_semibold()
                                                            .text_xs()
                                                            .truncate()
                                                            .child(
                                                                item.series_name
                                                                    .clone()
                                                                    .unwrap_or_else(|| {
                                                                        item.title.clone()
                                                                    }),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(10.0))
                                                            .text_color(t.text_muted)
                                                            .truncate()
                                                            .child(item.title),
                                                    ),
                                            )
                                    },
                                )),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // 2:3 Poster Wall Grid
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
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
                                        .child(if vi {
                                            "Kho Phim & Phim Bộ"
                                        } else {
                                            "Movies & Series Catalog"
                                        }),
                                )
                                .child(aether_pill(
                                    &t,
                                    format!("{}", catalog.len()),
                                    PillTone::Neutral,
                                )),
                        )
                        .child(if catalog.is_empty() {
                            div()
                                .py_8()
                                .text_xs()
                                .text_center()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Không có phim nào khớp bộ lọc hiện tại."
                                } else {
                                    "No videos match the current filter."
                                })
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_3()
                                .pb_12()
                                .children(catalog.into_iter().enumerate().map(|(i, card)| {
                                    let st_det = store_entity.clone();
                                    let st_play = store_entity.clone();
                                    let target = card.target;
                                    let play_it = card.play_item;
                                    let rating_badge = card.rating.map(|r| format!("★ {r:.1}"));
                                    let _ = card.key;
                                    let _ = card.year;
                                    div()
                                        .id(("poster-card", i))
                                        .w(px(158.0))
                                        .rounded(px(11.0))
                                        .bg(t.card_bg)
                                        .border_1()
                                        .border_color(t.divider)
                                        .hover(|s| s.border_color(t.accent_border))
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            st_det.update(cx, |s, cx| {
                                                s.open_cinema_detail(target.clone(), cx)
                                            });
                                        })
                                        // 2:3 Poster Media Box
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(px(224.0))
                                                .bg(hex_hsla(0x070C18, 1.0))
                                                .child(if let Some(p) = card.poster_img {
                                                    img(p)
                                                        .size_full()
                                                        .object_fit(ObjectFit::Cover)
                                                        .into_any_element()
                                                } else {
                                                    div()
                                                        .size_full()
                                                        .bg(linear_gradient(
                                                            150.0,
                                                            linear_color_stop(
                                                                t.accent_from.opacity(0.24),
                                                                0.0,
                                                            ),
                                                            linear_color_stop(
                                                                hex_hsla(0x050914, 0.98),
                                                                0.85,
                                                            ),
                                                        ))
                                                        .p_3()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            div()
                                                                .font_family(FONT_DISPLAY)
                                                                .font_bold()
                                                                .text_xs()
                                                                .text_center()
                                                                .text_color(ink_soft)
                                                                .child(card.title.clone()),
                                                        )
                                                        .into_any_element()
                                                })
                                                // Top-left tech badges (4K / HDR)
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .top_1p5()
                                                        .left_1p5()
                                                        .flex()
                                                        .gap_1()
                                                        .children(card.res_badge.map(|rb| {
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(hex_hsla(0x03060E, 0.82))
                                                                .font_family(FONT_MONO)
                                                                .text_size(px(9.0))
                                                                .font_bold()
                                                                .text_color(ink_light)
                                                                .child(rb)
                                                        }))
                                                        .child(if card.is_hdr {
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(hex_hsla(0xD97706, 0.90))
                                                                .font_family(FONT_MONO)
                                                                .text_size(px(9.0))
                                                                .font_bold()
                                                                .text_color(hex_hsla(0x03060E, 1.0))
                                                                .child("HDR")
                                                                .into_any_element()
                                                        } else {
                                                            div().into_any_element()
                                                        }),
                                                )
                                                // Top-right Series count or Watched check
                                                .child(if let Some(sb) = card.series_badge {
                                                    div()
                                                        .absolute()
                                                        .top_1p5()
                                                        .right_1p5()
                                                        .px_1p5()
                                                        .py(px(1.0))
                                                        .rounded(px(4.0))
                                                        .bg(t.accent_from.opacity(0.90))
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(9.0))
                                                        .font_bold()
                                                        .text_color(t.cta_ink)
                                                        .child(sb)
                                                        .into_any_element()
                                                } else if card.watched {
                                                    div()
                                                        .absolute()
                                                        .top_1p5()
                                                        .right_1p5()
                                                        .w(px(18.0))
                                                        .h(px(18.0))
                                                        .rounded(px(99.0))
                                                        .bg(t.ok)
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .text_size(px(10.0))
                                                        .font_bold()
                                                        .text_color(t.cta_ink)
                                                        .child("✓")
                                                        .into_any_element()
                                                } else {
                                                    div().into_any_element()
                                                })
                                                // Bottom-left TMDB Rating + Bottom-right Quick Play pill
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .bottom_2()
                                                        .left_1p5()
                                                        .right_1p5()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .child(if let Some(rb) = rating_badge {
                                                            div()
                                                                .px_1p5()
                                                                .py(px(1.0))
                                                                .rounded(px(4.0))
                                                                .bg(hex_hsla(0x03060E, 0.84))
                                                                .font_family(FONT_MONO)
                                                                .text_size(px(9.5))
                                                                .text_color(hex_hsla(0xFDE047, 0.98))
                                                                .child(rb)
                                                                .into_any_element()
                                                        } else {
                                                            div().into_any_element()
                                                        })
                                                        .child(
                                                            div()
                                                                .id(("poster-qplay", i))
                                                                .w(px(26.0))
                                                                .h(px(26.0))
                                                                .rounded(px(99.0))
                                                                .bg(t.accent_from.opacity(0.92))
                                                                .hover(|s| s.bg(t.accent_to))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .text_size(px(11.0))
                                                                .font_bold()
                                                                .text_color(t.cta_ink)
                                                                .on_click(move |_, _, cx| {
                                                                    cx.stop_propagation();
                                                                    st_play.update(cx, |s, cx| {
                                                                        s.play_item(
                                                                            play_it.clone(),
                                                                            cx,
                                                                        )
                                                                    });
                                                                })
                                                                .child("▶"),
                                                        ),
                                                )
                                                .children(card.resume_ratio.map(|r| {
                                                    div()
                                                        .absolute()
                                                        .bottom_0()
                                                        .left_0()
                                                        .right_0()
                                                        .child(aether_progress_bar(&t, r, 3.5))
                                                })),
                                        )
                                        // Footer title + subtitle
                                        .child(
                                            div()
                                                .p_2()
                                                .flex()
                                                .flex_col()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .font_semibold()
                                                        .text_xs()
                                                        .truncate()
                                                        .text_color(t.text_primary)
                                                        .child(card.title),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(9.5))
                                                        .text_color(t.text_muted)
                                                        .truncate()
                                                        .child(card.subtitle),
                                                ),
                                        )
                                }))
                                .into_any_element()
                        }),
                )
                .into_any_element()
        })
}

/// Rich Apple TV / Infuse-style Movie & TV Series Detail View (Backdrop, Poster, TMDB Metadata,
/// Technical Specs, Season Tabs, Episode Cards with Watched Toggles & Clickable Chapters).
pub fn render_cinema_detail(
    store_entity: &Entity<PlayerStore>,
    target: CinemaDetailTarget,
    cx: &mut App,
) -> impl IntoElement {
    let (t, vi, tmdb_configured, tmdb_busy, sel_season, episodes_or_movie) = {
        let s = store_entity.read(cx);
        let list = match &target {
            CinemaDetailTarget::Movie(id) => s
                .media_items
                .iter()
                .find(|m| &m.id == id)
                .cloned()
                .into_iter()
                .collect::<Vec<_>>(),
            CinemaDetailTarget::Series(sname) => s.series_episodes_sorted(sname),
        };
        (
            s.theme(),
            s.is_vi,
            s.tmdb_api_key.is_some(),
            s.tmdb_busy,
            s.cinema_detail_season,
            list,
        )
    };

    let st_back = store_entity.clone();
    let Some(primary) = episodes_or_movie.first().cloned() else {
        return div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Button::new("det-back-empty")
                    .small()
                    .label(if vi { "← Quay lại Kho phim" } else { "← Back to Gallery" })
                    .on_click(move |_, _, cx| {
                        st_back.update(cx, |s, cx| s.open_cinema_gallery(cx));
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(t.text_muted)
                    .child(if vi { "Không tìm thấy mục phim này." } else { "Title not found." }),
            )
            .into_any_element();
    };

    let is_series = matches!(target, CinemaDetailTarget::Series(_));
    let display_title = match &target {
        CinemaDetailTarget::Series(sn) => sn.clone(),
        CinemaDetailTarget::Movie(_) => primary.title.clone(),
    };
    let play_candidate = if is_series {
        episodes_or_movie
            .iter()
            .find(|e| e.resume_position_ms > 5_000 && !e.completed)
            .or_else(|| episodes_or_movie.iter().find(|e| !e.completed))
            .cloned()
            .unwrap_or_else(|| primary.clone())
    } else {
        primary.clone()
    };

    let poster_img = episodes_or_movie
        .iter()
        .find_map(|e| e.artwork_path.as_deref())
        .and_then(|p| {
            let key = format!("det_p_{}", primary.id);
            store_entity.update(cx, |s, _| s.get_or_load_poster_card(&key, p))
        });
    let backdrop_img = episodes_or_movie
        .iter()
        .find_map(|e| pick_backdrop_path(e))
        .and_then(|p| {
            let key = format!("det_b_{}", primary.id);
            store_entity.update(cx, |s, _| s.get_or_load_backdrop(&key, p))
        });

    let overview = episodes_or_movie
        .iter()
        .find_map(|e| e.overview.clone())
        .unwrap_or_else(|| {
            if vi {
                "Chưa có tóm tắt nội dung. Nhập TMDB API Key trong Cài đặt và bấm 'Đồng bộ TMDB' để tự động tải Poster, Backdrop, Điểm đánh giá và Tóm tắt tiếng Việt.".into()
            } else {
                "No overview yet. Add a TMDB API Key in Settings and click 'Sync TMDB' to fetch Poster, Backdrop, Rating and Synopsis.".into()
            }
        });
    let rating = episodes_or_movie.iter().find_map(|e| e.rating);
    let year = episodes_or_movie.iter().find_map(|e| e.year);
    let genre = episodes_or_movie.iter().find_map(|e| e.genre.clone());
    let ink_light = hex_hsla(0xF8FAFC, 0.98);
    let ink_soft = hex_hsla(0xCBD5E1, 0.86);

    // Season grouping for Series
    let seasons: Vec<i32> = {
        let mut set = BTreeSet::new();
        for ep in &episodes_or_movie {
            set.insert(ep.season_number.unwrap_or(1));
        }
        set.into_iter().collect()
    };
    let active_season = sel_season
        .filter(|s| seasons.contains(s))
        .or_else(|| seasons.first().copied())
        .unwrap_or(1);

    let season_episodes: Vec<(MediaItem, Option<Arc<RenderImage>>)> = if is_series {
        episodes_or_movie
            .iter()
            .filter(|e| e.season_number.unwrap_or(1) == active_season)
            .cloned()
            .map(|ep| {
                let th = pick_backdrop_path(&ep).and_then(|p| {
                    let key = format!("ep_{}", ep.id);
                    store_entity.update(cx, |s, _| s.get_or_load_backdrop(&key, p))
                });
                (ep, th)
            })
            .collect()
    } else {
        Vec::new()
    };

    let has_resume = play_candidate.resume_position_ms > 5_000 && !play_candidate.completed;
    let play_label = if has_resume {
        if is_series {
            let ep_tag = play_candidate
                .episode_number
                .map(|e| format!("E{e:02} · "))
                .unwrap_or_default();
            if vi {
                format!(
                    "▶ Tiếp tục {ep_tag}{}",
                    format_ms(play_candidate.resume_position_ms)
                )
            } else {
                format!(
                    "▶ Resume {ep_tag}{}",
                    format_ms(play_candidate.resume_position_ms)
                )
            }
        } else if vi {
            format!("▶ Tiếp tục từ {}", format_ms(play_candidate.resume_position_ms))
        } else {
            format!("▶ Resume {}", format_ms(play_candidate.resume_position_ms))
        }
    } else if vi {
        "▶ Phát ngay".into()
    } else {
        "▶ Play Now".into()
    };

    let st_play = store_entity.clone();
    let st_restart = store_entity.clone();
    let st_tmdb = store_entity.clone();
    let st_watch = store_entity.clone();
    let play_item_main = play_candidate.clone();
    let play_item_restart = play_candidate.clone();
    let tmdb_id = primary.id.clone();
    let watch_id = primary.id.clone();

    div()
        .id("cinema-detail-scroll")
        .size_full()
        .flex()
        .flex_col()
        .gap_3p5()
        .pr_1()
        .pb_12()
        .overflow_y_scrollbar()
        // Top Action Bar
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    Button::new("det-back")
                        .small()
                        .label(if vi { "← Kho phim" } else { "← Gallery" })
                        .on_click(move |_, _, cx| {
                            st_back.update(cx, |s, cx| s.open_cinema_gallery(cx));
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(if !is_series {
                            let mut b = Button::new("det-watched").small().label(if primary.completed {
                                if vi { "✓ Đã xem" } else { "✓ Watched" }
                            } else if vi {
                                "Đánh dấu đã xem"
                            } else {
                                "Mark Watched"
                            });
                            if primary.completed {
                                b = b.primary().outline();
                            }
                            b.on_click(move |_, _, cx| {
                                st_watch.update(cx, |s, cx| s.toggle_media_watched(&watch_id, cx));
                            })
                            .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if tmdb_configured {
                            Button::new("det-tmdb")
                                .small()
                                .label(if tmdb_busy {
                                    "TMDB..."
                                } else if vi {
                                    "Đồng bộ TMDB"
                                } else {
                                    "Sync TMDB"
                                })
                                .on_click(move |_, _, cx| {
                                    st_tmdb.update(cx, |s, cx| {
                                        s.fetch_tmdb_poster_for_item(tmdb_id.clone(), cx)
                                    });
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                ),
        )
        // Cinematic Hero Detail Card (Backdrop + Poster + Metadata)
        .child(
            div()
                .relative()
                .min_h(px(276.0))
                .rounded(px(14.0))
                .overflow_hidden()
                .border_1()
                .border_color(t.accent_border)
                .bg(hex_hsla(0x060A14, 1.0))
                .child(if let Some(bd) = backdrop_img {
                    img(bd)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element()
                } else {
                    div()
                        .absolute()
                        .inset_0()
                        .bg(linear_gradient(
                            135.0,
                            linear_color_stop(t.accent_from.opacity(0.24), 0.0),
                            linear_color_stop(hex_hsla(0x050914, 0.98), 0.80),
                        ))
                        .into_any_element()
                })
                .child(
                    div().absolute().inset_0().bg(linear_gradient(
                        90.0,
                        linear_color_stop(hex_hsla(0x03060E, 0.94), 0.0),
                        linear_color_stop(hex_hsla(0x03060E, 0.68), 1.0),
                    )),
                )
                .child(
                    div()
                        .relative()
                        .p_5()
                        .flex()
                        .items_start()
                        .gap_5()
                        // Poster 2:3
                        .child(
                            div()
                                .w(px(162.0))
                                .h(px(236.0))
                                .flex_shrink_0()
                                .rounded(px(10.0))
                                .overflow_hidden()
                                .border_1()
                                .border_color(hex_hsla(0xFFFFFF, 0.16))
                                .bg(hex_hsla(0x080D1A, 1.0))
                                .child(if let Some(p) = poster_img {
                                    img(p)
                                        .size_full()
                                        .object_fit(ObjectFit::Cover)
                                        .into_any_element()
                                } else {
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .p_3()
                                        .text_xs()
                                        .text_center()
                                        .text_color(ink_soft)
                                        .child(display_title.clone())
                                        .into_any_element()
                                }),
                        )
                        // Metadata & CTA Column
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_2xl()
                                        .text_color(ink_light)
                                        .child(display_title),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_1p5()
                                        .children(rating.map(|r| {
                                            aether_pill(&t, format!("★ {r:.1}"), PillTone::Ok)
                                        }))
                                        .children(year.map(|y| {
                                            aether_pill(&t, format!("{y}"), PillTone::Neutral)
                                        }))
                                        .children(genre.map(|g| {
                                            aether_pill(&t, g, PillTone::Neutral)
                                        }))
                                        .children(primary.resolution_badge().map(|r| {
                                            aether_pill(&t, r, PillTone::Accent)
                                        }))
                                        .child(if primary.is_hdr() {
                                            aether_pill(&t, "HDR10 / HLG", PillTone::Warn)
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        })
                                        .children(primary.video_codec.clone().map(|vc| {
                                            aether_pill(&t, vc.to_uppercase(), PillTone::Neutral)
                                        }))
                                        .children(primary.video_fps.map(|fps| {
                                            aether_pill(
                                                &t,
                                                format!("{:.0}fps", fps.round()),
                                                PillTone::Neutral,
                                            )
                                        }))
                                        .child(aether_pill(
                                            &t,
                                            if vi {
                                                format!(
                                                    "{} tiếng · {} phụ đề",
                                                    primary.audio_tracks.len().max(1),
                                                    primary.subtitle_tracks.len()
                                                )
                                            } else {
                                                format!(
                                                    "{} audio · {} subs",
                                                    primary.audio_tracks.len().max(1),
                                                    primary.subtitle_tracks.len()
                                                )
                                            },
                                            PillTone::Neutral,
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .line_height(px(18.0))
                                        .text_color(ink_soft)
                                        .child(overview),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .pt_2()
                                        .child(
                                            Button::new("det-play-main")
                                                .primary()
                                                .label(play_label)
                                                .on_click(move |_, _, cx| {
                                                    st_play.update(cx, |s, cx| {
                                                        s.play_item(play_item_main.clone(), cx)
                                                    });
                                                }),
                                        )
                                        .child(if has_resume {
                                            Button::new("det-play-restart")
                                                .label(if vi { "↺ Xem từ đầu" } else { "↺ From Start" })
                                                .on_click(move |_, _, cx| {
                                                    st_restart.update(cx, |s, cx| {
                                                        s.play_item_from(
                                                            play_item_restart.clone(),
                                                            0,
                                                            cx,
                                                        )
                                                    });
                                                })
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        }),
                                ),
                        ),
                ),
        )
        // Body: Series Season/Episode List OR Movie Chapters & Track Summary
        .child(if is_series {
            aether_card(&t)
                .p_3p5()
                .gap_3()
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
                                .children(seasons.into_iter().enumerate().map(|(i, sn)| {
                                    let st = store_entity.clone();
                                    let mut b = Button::new(("det-season", i)).small().label(
                                        if vi {
                                            format!("Mùa {sn}")
                                        } else {
                                            format!("Season {sn}")
                                        },
                                    );
                                    if sn == active_season {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.cinema_detail_season = Some(sn);
                                            cx.notify();
                                        });
                                    })
                                })),
                        )
                        .child(aether_pill(
                            &t,
                            if vi {
                                format!("{} tập", season_episodes.len())
                            } else {
                                format!("{} episodes", season_episodes.len())
                            },
                            PillTone::Accent,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(season_episodes.into_iter().enumerate().map(
                            |(i, (ep, thumb))| {
                                let st_ep = store_entity.clone();
                                let st_w = store_entity.clone();
                                let play_ep = ep.clone();
                                let ep_id = ep.id.clone();
                                let ep_num = ep
                                    .episode_number
                                    .map(|e| format!("E{e:02}"))
                                    .unwrap_or_else(|| format!("#{}", i + 1));
                                let ratio = if ep.duration_ms > 0
                                    && ep.resume_position_ms > 5_000
                                    && !ep.completed
                                {
                                    Some(
                                        (ep.resume_position_ms as f32 / ep.duration_ms as f32)
                                            .clamp(0.0, 1.0),
                                    )
                                } else {
                                    None
                                };
                                div()
                                    .id(("ep-card", i))
                                    .p_2()
                                    .rounded(px(9.0))
                                    .bg(t.inset_bg)
                                    .border_1()
                                    .border_color(t.divider)
                                    .hover(|s| s.border_color(t.accent_border))
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    // Thumbnail click plays episode
                                    .child(
                                        div()
                                            .id(("ep-play", i))
                                            .relative()
                                            .w(px(142.0))
                                            .h(px(80.0))
                                            .flex_shrink_0()
                                            .rounded(px(7.0))
                                            .overflow_hidden()
                                            .bg(hex_hsla(0x050914, 1.0))
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                st_ep.update(cx, |s, cx| {
                                                    s.play_item(play_ep.clone(), cx)
                                                });
                                            })
                                            .child(if let Some(im) = thumb {
                                                img(im)
                                                    .size_full()
                                                    .object_fit(ObjectFit::Cover)
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .size_full()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_sm()
                                                    .text_color(t.accent_text)
                                                    .child("▶")
                                                    .into_any_element()
                                            })
                                            .child(
                                                div()
                                                    .absolute()
                                                    .top_1()
                                                    .left_1()
                                                    .px_1p5()
                                                    .py(px(1.0))
                                                    .rounded(px(4.0))
                                                    .bg(hex_hsla(0x03060E, 0.84))
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(9.5))
                                                    .font_bold()
                                                    .text_color(t.accent_text)
                                                    .child(ep_num),
                                            )
                                            .children(ratio.map(|r| {
                                                div()
                                                    .absolute()
                                                    .bottom_0()
                                                    .left_0()
                                                    .right_0()
                                                    .child(aether_progress_bar(&t, r, 3.5))
                                            })),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .font_semibold()
                                                    .text_sm()
                                                    .truncate()
                                                    .child(ep.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.0))
                                                    .text_color(t.text_muted)
                                                    .child(format_ms(ep.duration_ms))
                                                    .children(ep.resolution_badge().map(|r| {
                                                        aether_pill(&t, r, PillTone::Neutral)
                                                    }))
                                                    .child(if ep.is_hdr() {
                                                        aether_pill(&t, "HDR", PillTone::Warn)
                                                            .into_any_element()
                                                    } else {
                                                        div().into_any_element()
                                                    }),
                                            ),
                                    )
                                    .child({
                                        let mut b = Button::new(("ep-watch", i))
                                            .xsmall()
                                            .label(if ep.completed {
                                                if vi { "✓ Đã xem" } else { "✓ Watched" }
                                            } else if vi {
                                                "Chưa xem"
                                            } else {
                                                "Unwatched"
                                            });
                                        if ep.completed {
                                            b = b.primary().outline();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st_w.update(cx, |s, cx| {
                                                s.toggle_media_watched(&ep_id, cx)
                                            });
                                        })
                                    })
                            },
                        )),
                )
                .into_any_element()
        } else {
            // Movie Detail: Clickable Chapters + Track Specs
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(if !primary.chapters.is_empty() {
                    aether_card(&t)
                        .p_3p5()
                        .gap_2()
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
                                        .child(if vi {
                                            "Phân đoạn (Chapters)"
                                        } else {
                                            "Chapters"
                                        }),
                                )
                                .child(aether_pill(
                                    &t,
                                    format!("{}", primary.chapters.len()),
                                    PillTone::Accent,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .children(primary.chapters.iter().enumerate().map(|(i, ch)| {
                                    let st = store_entity.clone();
                                    let item_jump = primary.clone();
                                    let start_ms = ch.start_ms;
                                    div()
                                        .id(("det-ch", i))
                                        .w(px(210.0))
                                        .px_2p5()
                                        .py_2()
                                        .rounded(px(8.0))
                                        .bg(t.inset_bg)
                                        .border_1()
                                        .border_color(t.divider)
                                        .hover(|s| s.border_color(t.accent_border).bg(t.accent_soft))
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.play_item_from(item_jump.clone(), start_ms, cx)
                                            });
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
                                                .child(format!("{}. {}", i + 1, ch.title)),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.0))
                                                .text_color(t.accent_text)
                                                .child(format_ms(start_ms)),
                                        )
                                })),
                        )
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    aether_card(&t)
                        .p_3p5()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_sm()
                                .child(if vi {
                                    "Rãnh Âm thanh & Phụ đề trong tệp"
                                } else {
                                    "Embedded & Sidecar Tracks"
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1p5()
                                .children(primary.audio_tracks.iter().enumerate().map(|(i, a)| {
                                    let ch = match a.channels {
                                        Some(6) => "5.1",
                                        Some(8) => "7.1",
                                        Some(2) => "2.0",
                                        Some(1) => "Mono",
                                        _ => "",
                                    };
                                    let lbl = format!(
                                        "🎧 #{}: {} ({}{})",
                                        i + 1,
                                        a.title
                                            .as_deref()
                                            .or(a.language.as_deref())
                                            .unwrap_or("Audio"),
                                        a.codec.to_uppercase(),
                                        if ch.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" {ch}")
                                        }
                                    );
                                    aether_pill(&t, lbl, PillTone::Accent)
                                }))
                                .children(primary.subtitle_tracks.iter().enumerate().map(
                                    |(i, s)| {
                                        let kind = if s.is_bitmap {
                                            "PGS"
                                        } else if s.external_path.is_some() {
                                            "EXT"
                                        } else {
                                            s.codec.as_str()
                                        };
                                        let lbl = format!(
                                            "💬 #{}: {} [{}]",
                                            i + 1,
                                            s.title
                                                .as_deref()
                                                .or(s.language.as_deref())
                                                .unwrap_or("Sub"),
                                            kind.to_uppercase()
                                        );
                                        aether_pill(
                                            &t,
                                            lbl,
                                            if s.is_bitmap {
                                                PillTone::Warn
                                            } else {
                                                PillTone::Neutral
                                            },
                                        )
                                    },
                                )),
                        ),
                )
                .into_any_element()
        })
        .into_any_element()
}
