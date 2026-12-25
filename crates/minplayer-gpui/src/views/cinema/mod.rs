//! Cinema Pro v2 — Modular Apple TV / Infuse-grade Cinema Suite:
//! - `gallery`: Poster Wall 2:3 Grid, Hero Showcase Banner, Continue Watching & Movie/Series Detail View
//! - `theater`: Unified Windowed & OS Fullscreen Theater Stage, Dual Cinema Subtitles, Canvas Gestures,
//!   Center OSD, Auto-Next Episode Countdown, 4 Clean Popovers & Slide-Over Episode/Chapter Drawer
//! - `timeline`: Unified Pro Seek Bar with MKV/MP4 Chapter Markers, A-B Loop Span & 16-Frame Hover Preview

pub mod gallery;
pub mod theater;
pub mod timeline;

use crate::state::{CinemaViewMode, PlayerStore, format_ms};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    aether_card,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
        Styled, div, px,
        component::{StyledExt, input::InputState},
    },
};

/// Top-level Cinema Pro router switching cleanly between Gallery, Detail, and full-bleed Theater Stage.
pub fn render_cinema_view(
    store_entity: &Entity<PlayerStore>,
    cinema_search_input: &Entity<InputState>,
    cx: &mut App,
) -> impl IntoElement {
    let (mode, cinema_fs, has_active_video, is_playing, cur_title, cur_pos, cur_dur, vi, t) = {
        let s = store_entity.read(cx);
        let active_vid = s.current_item.as_ref().is_some_and(|i| {
            i.media_type == "video" || (i.media_type == "stream" && s.video_engine.active)
        });
        let title = s
            .current_item
            .as_ref()
            .map(|i| i.title.clone())
            .unwrap_or_default();
        let dur = s.current_item.as_ref().map(|i| i.duration_ms).unwrap_or(0);
        (
            s.cinema_view_mode.clone(),
            s.cinema_fullscreen,
            active_vid,
            s.is_playing,
            title,
            s.position_ms,
            dur,
            s.is_vi,
            s.theme(),
        )
    };

    if cinema_fs || mode == CinemaViewMode::Theater {
        return theater::render_cinema_theater(store_entity, cx).into_any_element();
    }

    let body = match mode {
        CinemaViewMode::Gallery => {
            gallery::render_cinema_gallery(store_entity, cinema_search_input, cx).into_any_element()
        }
        CinemaViewMode::Detail(target) => {
            gallery::render_cinema_detail(store_entity, target, cx).into_any_element()
        }
        CinemaViewMode::Theater => unreachable!(),
    };

    let show_now_playing_pill = has_active_video && !cur_title.is_empty();
    let st_return = store_entity.clone();
    let st_toggle = store_entity.clone();

    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .child(body)
        .child(if show_now_playing_pill {
            aether_card(&t)
                .id("cinema-now-playing-pill")
                .absolute()
                .bottom(px(14.0))
                .right(px(16.0))
                .max_w(px(360.0))
                .px_3()
                .py_2()
                .bg(t.inspector_bg.opacity(0.96))
                .border_color(t.accent_border)
                .flex()
                .flex_row()
                .items_center()
                .gap_2p5()
                .child(
                    div()
                        .id("cinema-np-open")
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            st_return.update(cx, |s, cx| s.enter_cinema_theater(cx));
                        })
                        .child(
                            div()
                                .text_size(px(9.5))
                                .font_bold()
                                .text_color(t.accent_text)
                                .child(if is_playing {
                                    if vi { "● ĐANG CHIẾU · QUAY LẠI PHÒNG CHIẾU" } else { "● NOW PLAYING · RETURN TO THEATER" }
                                } else if vi {
                                    "⏸ ĐANG TẠM DỪNG · MỞ PHÒNG CHIẾU"
                                } else {
                                    "⏸ PAUSED · OPEN THEATER"
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_semibold()
                                .text_xs()
                                .truncate()
                                .text_color(t.text_primary)
                                .child(cur_title),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(t.text_muted)
                                .child(format!("{} / {}", format_ms(cur_pos), format_ms(cur_dur))),
                        ),
                )
                .child(
                    Button::new("cinema-np-play")
                        .xsmall()
                        .primary()
                        .label(if is_playing { "⏸" } else { "▶" })
                        .on_click(move |_, _, cx| {
                            st_toggle.update(cx, |s, cx| s.toggle_play_pause(cx));
                        }),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
        .into_any_element()
}
