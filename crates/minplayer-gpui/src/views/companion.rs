//! Right Companion Panel (Interactive 10-Band EQ + Scrollable Queue Manager)
//! & Modals (Sleep Timer, FTS5-powered Command Palette Ctrl+K).

use crate::engine::video_engine::CinemaQuality;
use crate::state::{
    CompanionTab, EQ_FREQUENCIES, EqPreset, PlayerStore, PlayerTab, SleepTimerMode, format_ms,
};
use crate::views::controls::interactive_vertical_slider;
use crate::visualizer::{VisualizerPalette, VisualizerStyle};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_card, aether_pill,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
        StatefulInteractiveElement, Styled, div, px,
        component::{
            StyledExt,
            input::{Input, InputState},
            scroll::ScrollableElement,
        },
    },
};

pub fn render_companion_panel(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let tab = store.companion_tab;
    let eq_enabled = store.eq_enabled;
    let eq_preset = store.eq_preset;
    let eq_gains = store.eq_gains_db;
    let preamp = store.eq_preamp_db;
    let queue = store.queue.clone();
    let cur_id = store.current_item.as_ref().map(|c| c.id.clone());

    let st_eq_tab = store_entity.clone();
    let st_q_tab = store_entity.clone();
    let st_eq_tog = store_entity.clone();
    let st_pre_m = store_entity.clone();
    let st_pre_p = store_entity.clone();
    let st_expand_q = store_entity.clone();
    let st_empty_scan = store_entity.clone();

    div()
        .w(px(306.0))
        .h_full()
        .flex_shrink_0()
        .bg(t.inspector_bg)
        .border_l_1()
        .border_color(t.divider)
        .p_2p5()
        .flex()
        .flex_col()
        .gap_2p5()
        .overflow_hidden()
        // Segmented Tab Switcher: EQ 10-Band | Hàng chờ (n)
        .child(
            div()
                .flex()
                .gap_1()
                .p_1()
                .rounded(px(8.0))
                .bg(t.inset_bg)
                .border_1()
                .border_color(t.divider)
                .child({
                    let mut b = Button::new("comp-eq").flex_1().small().label("EQ 10-Band");
                    if tab == CompanionTab::Equalizer {
                        b = b.primary().outline();
                    }
                    b.on_click(move |_, _, cx| {
                        st_eq_tab.update(cx, |s, cx| {
                            s.companion_tab = CompanionTab::Equalizer;
                            cx.notify();
                        });
                    })
                })
                .child({
                    let mut b = Button::new("comp-q").flex_1().small().label(format!(
                        "{} ({})",
                        if vi { "Hàng chờ" } else { "Queue" },
                        queue.len()
                    ));
                    if tab == CompanionTab::Queue {
                        b = b.primary().outline();
                    }
                    b.on_click(move |_, _, cx| {
                        st_q_tab.update(cx, |s, cx| {
                            s.companion_tab = CompanionTab::Queue;
                            cx.notify();
                        });
                    })
                }),
        )
        // Body: EQ + Up Next OR Full Scrollable Queue Manager
        .child(if tab == CompanionTab::Equalizer {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap_2p5()
                .overflow_hidden()
                // Upper Half: Interactive 10-Band Graphic Equalizer + Preamp
                .child(
                    aether_card(&t)
                        .p_2p5()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .font_bold()
                                                .text_xs()
                                                .child(if vi {
                                                    "Bộ cân bằng 10 dải tần"
                                                } else {
                                                    "10-Band Graphic EQ"
                                                }),
                                        )
                                        .child(if eq_preset == EqPreset::Custom {
                                            aether_pill(&t, "Custom", PillTone::Accent)
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        }),
                                )
                                .child({
                                    let mut b = Button::new("eq-toggle")
                                        .xsmall()
                                        .compact()
                                        .label(if eq_enabled {
                                            if vi { "Bật" } else { "On" }
                                        } else if vi {
                                            "Tắt"
                                        } else {
                                            "Off"
                                        });
                                    if eq_enabled {
                                        b = b.success();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_eq_tog.update(cx, |s, cx| s.toggle_eq(cx));
                                    })
                                }),
                        )
                        // 6 Presets
                        .child(div().flex().flex_wrap().gap_1().children(
                            EqPreset::ALL.into_iter().enumerate().map(|(i, p)| {
                                let st = store_entity.clone();
                                let mut b = Button::new(("eq-p", i))
                                    .xsmall()
                                    .compact()
                                    .label(p.label());
                                if eq_preset == p {
                                    b = b.primary().outline();
                                }
                                b.on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| s.set_eq_preset(p, cx));
                                })
                            }),
                        ))
                        // 10 Interactive Click/Drag Band Sliders (-12..+12 dB) with live dB readouts
                        .child(div().h(px(138.0)).flex().gap_0p5().pt_1().children(
                            (0..10).map(|band| {
                                let db = eq_gains[band];
                                let ratio = ((db + 12.0) / 24.0).clamp(0.0, 1.0);
                                let st_band = store_entity.clone();
                                let st_reset = store_entity.clone();
                                div()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(8.0))
                                            .text_color(if db.abs() > 0.1 {
                                                t.accent_text
                                            } else {
                                                t.text_muted
                                            })
                                            .child(format!("{:+.0}", db)),
                                    )
                                    .child(div().flex_1().w_full().child(
                                        interactive_vertical_slider(
                                            &t,
                                            ratio,
                                            eq_enabled,
                                            move |r, cx| {
                                                let target_db = (r * 24.0 - 12.0).clamp(-12.0, 12.0);
                                                st_band.update(cx, |s, cx| {
                                                    s.set_eq_band(band, target_db, cx)
                                                });
                                            },
                                        ),
                                    ))
                                    .child(
                                        div()
                                            .id(("eq-zero", band))
                                            .cursor_pointer()
                                            .font_family(FONT_MONO)
                                            .text_size(px(8.5))
                                            .text_color(t.text_muted)
                                            .hover(|s| s.text_color(t.accent_text))
                                            .on_click(move |_, _, cx| {
                                                st_reset.update(cx, |s, cx| {
                                                    s.set_eq_band(band, 0.0, cx)
                                                });
                                            })
                                            .child(EQ_FREQUENCIES[band]),
                                    )
                            }),
                        ))
                        // Preamp Control Row (wired to live playback restart!)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt_0p5()
                                .border_t_1()
                                .border_color(t.divider)
                                .text_size(px(11.0))
                                .child(
                                    div()
                                        .text_color(t.text_muted)
                                        .child(if vi { "Preamp tăng ích" } else { "Preamp Gain" }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new("pre-m")
                                                .xsmall()
                                                .compact()
                                                .label("-")
                                                .on_click(move |_, _, cx| {
                                                    st_pre_m.update(cx, |s, cx| {
                                                        s.adjust_preamp(-0.6, cx)
                                                    });
                                                }),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_bold()
                                                .text_size(px(11.0))
                                                .text_color(t.text_primary)
                                                .child(format!("{preamp:+.1} dB")),
                                        )
                                        .child(
                                            Button::new("pre-p")
                                                .xsmall()
                                                .compact()
                                                .label("+")
                                                .on_click(move |_, _, cx| {
                                                    st_pre_p.update(cx, |s, cx| {
                                                        s.adjust_preamp(0.6, cx)
                                                    });
                                                }),
                                        ),
                                ),
                        ),
                )
                // Lower Half: Up Next in Queue (Real queue or honest Empty State — zero fake songs!)
                .child(
                    aether_card(&t)
                        .flex_1()
                        .min_h_0()
                        .p_2p5()
                        .gap_1p5()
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
                                        .child(if vi {
                                            "Tiếp theo trong Hàng chờ"
                                        } else {
                                            "Up Next in Queue"
                                        }),
                                )
                                .child(
                                    div()
                                        .id("eq-expand-q")
                                        .cursor_pointer()
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .hover(|s| s.text_color(t.accent_text))
                                        .on_click(move |_, _, cx| {
                                            st_expand_q.update(cx, |s, cx| {
                                                s.companion_tab = CompanionTab::Queue;
                                                cx.notify();
                                            });
                                        })
                                        .child(if vi { "Quản lý" } else { "Manage" }),
                                ),
                        )
                        .child(if !queue.is_empty() {
                            div()
                                .id("eq-upnext-scroll")
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .overflow_y_scrollbar()
                                .children(queue.into_iter().enumerate().map(|(i, item)| {
                                    let is_cur = cur_id.as_deref() == Some(item.id.as_str());
                                    let st_p = store_entity.clone();
                                    let play_item = item.clone();
                                    let artist = item
                                        .artist
                                        .as_deref()
                                        .unwrap_or(if vi { "Không rõ nghệ sĩ" } else { "Unknown Artist" })
                                        .to_string();
                                    div()
                                        .id(("eq-q-row", i))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(8.0))
                                        .bg(if is_cur { t.accent_soft } else { t.inset_bg })
                                        .border_1()
                                        .border_color(if is_cur { t.accent_border } else { t.divider })
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(t.accent_border))
                                        .on_click(move |_, _, cx| {
                                            st_p.update(cx, |s, cx| s.play_item(play_item.clone(), cx));
                                        })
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
                                                        .text_size(px(11.0))
                                                        .font_semibold()
                                                        .truncate()
                                                        .text_color(if is_cur {
                                                            t.text_primary
                                                        } else {
                                                            t.text_secondary
                                                        })
                                                        .child(format!("{:02}. {}", i + 1, item.title)),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(9.5))
                                                        .truncate()
                                                        .text_color(t.text_muted)
                                                        .child(artist),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.0))
                                                .text_color(if is_cur { t.accent_text } else { t.text_muted })
                                                .child(format_ms(item.duration_ms)),
                                        )
                                }))
                                .into_any_element()
                        } else {
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .p_3()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_center()
                                        .text_color(t.text_muted)
                                        .child(if vi {
                                            "Hàng chờ đang trống. Quét thư mục hoặc chọn bài từ Thư viện."
                                        } else {
                                            "Queue is empty. Scan a folder or pick tracks from Library."
                                        }),
                                )
                                .child(
                                    Button::new("eq-empty-scan")
                                        .small()
                                        .primary()
                                        .outline()
                                        .label(if vi { "+ Thêm thư mục media" } else { "+ Add Media Folder" })
                                        .on_click(move |_, _, cx| {
                                            st_empty_scan.update(cx, |s, cx| s.pick_and_scan_folder(cx));
                                        }),
                                )
                                .into_any_element()
                        }),
                )
                .into_any_element()
        } else {
            // Full-Height Scrollable Queue Manager with Reorder (↑/↓) & Remove (×) controls
            let st_q_empty = store_entity.clone();
            aether_card(&t)
                .flex_1()
                .min_h_0()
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
                                .child(if vi {
                                    "Hàng chờ phát (Sắp xếp & Xóa)"
                                } else {
                                    "Up Next Queue"
                                }),
                        )
                        .child(aether_pill(&t, format!("{}", queue.len()), PillTone::Accent)),
                )
                .child(if queue.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_center()
                                .text_color(t.text_muted)
                                .child(if vi {
                                    "Chưa có bài nào trong hàng chờ."
                                } else {
                                    "No items in the playback queue yet."
                                }),
                        )
                        .child(
                            Button::new("q-open-lib")
                                .small()
                                .label(if vi { "Mở Thư viện" } else { "Open Library" })
                                .on_click(move |_, _, cx| {
                                    st_q_empty.update(cx, |s, cx| {
                                        s.active_tab = PlayerTab::Home;
                                        cx.notify();
                                    });
                                }),
                        )
                        .into_any_element()
                } else {
                    div()
                        .id("queue-full-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .overflow_y_scrollbar()
                        .children(queue.into_iter().enumerate().map(|(i, item)| {
                            let is_cur = cur_id.as_deref() == Some(item.id.as_str());
                            let st_p = store_entity.clone();
                            let st_u = store_entity.clone();
                            let st_d = store_entity.clone();
                            let st_r = store_entity.clone();
                            let play_item = item.clone();
                            div()
                                .id(("q-row", i))
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(7.0))
                                .bg(if is_cur { t.accent_soft } else { t.inset_bg })
                                .border_1()
                                .border_color(if is_cur { t.accent_border } else { t.divider })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .id(("q-play", i))
                                        .flex_1()
                                        .min_w_0()
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            st_p.update(cx, |s, cx| s.play_item(play_item.clone(), cx));
                                        })
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .font_semibold()
                                                .truncate()
                                                .child(item.title),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(9.5))
                                                .text_color(t.text_muted)
                                                .child(format_ms(item.duration_ms)),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_1()
                                        .child(
                                            div()
                                                .id(("q-up", i))
                                                .px_1()
                                                .cursor_pointer()
                                                .text_xs()
                                                .on_click(move |_, _, cx| {
                                                    st_u.update(cx, |s, cx| s.move_queue_item(i, true, cx));
                                                })
                                                .child("↑"),
                                        )
                                        .child(
                                            div()
                                                .id(("q-dn", i))
                                                .px_1()
                                                .cursor_pointer()
                                                .text_xs()
                                                .on_click(move |_, _, cx| {
                                                    st_d.update(cx, |s, cx| s.move_queue_item(i, false, cx));
                                                })
                                                .child("↓"),
                                        )
                                        .child(
                                            div()
                                                .id(("q-rm", i))
                                                .px_1()
                                                .cursor_pointer()
                                                .text_xs()
                                                .text_color(t.danger)
                                                .on_click(move |_, _, cx| {
                                                    st_r.update(cx, |s, cx| s.remove_queue_item(i, cx));
                                                })
                                                .child("×"),
                                        ),
                                )
                        }))
                        .into_any_element()
                })
                .into_any_element()
        })
}

pub fn render_sleep_timer_modal(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let cur = store.sleep_mode;
    let st_bg = store_entity.clone();
    let st_close = store_entity.clone();

    div()
        .id("sleep-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .on_click(move |_, _, cx| {
            st_bg.update(cx, |s, cx| {
                s.sleep_modal_open = false;
                cx.notify();
            });
        })
        .child(
            aether_card(&t)
                .id("sleep-modal-card")
                .w(px(380.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .child(if vi {
                                    "Hẹn giờ ngủ (Sleep Timer)"
                                } else {
                                    "Sleep Timer"
                                }),
                        )
                        .child(aether_pill(&t, cur.label(vi), PillTone::Accent)),
                )
                .child(div().flex().flex_wrap().gap_2().children(
                    [
                        SleepTimerMode::Off,
                        SleepTimerMode::Minutes(15),
                        SleepTimerMode::Minutes(30),
                        SleepTimerMode::Minutes(45),
                        SleepTimerMode::Minutes(60),
                        SleepTimerMode::EndOfTrack,
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, mode)| {
                        let st = store_entity.clone();
                        let mut b = Button::new(("slp", i)).label(mode.label(vi));
                        if cur == mode {
                            b = b.primary();
                        }
                        b.on_click(move |_, _, cx| {
                            st.update(cx, |s, cx| s.set_sleep_timer(mode, cx));
                        })
                    }),
                ))
                .child(
                    div().flex().justify_end().pt_2().child(
                        Button::new("slp-close")
                            .label(if vi { "Đóng" } else { "Close" })
                            .on_click(move |_, _, cx| {
                                st_close.update(cx, |s, cx| {
                                    s.sleep_modal_open = false;
                                    cx.notify();
                                });
                            }),
                    ),
                ),
        )
}

pub fn render_command_palette_modal(
    store_entity: &Entity<PlayerStore>,
    cmd_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let raw_query = cmd_input.read(cx).value().to_string();
    let query = raw_query.trim().to_lowercase();
    let st_bg = store_entity.clone();
    let st_close = store_entity.clone();

    type PaletteAction =
        Box<dyn Fn(&mut PlayerStore, &mut minstudio_gpui::gpui_kit::Context<PlayerStore>)>;
    let mut commands: Vec<(String, Option<String>, PaletteAction)> = Vec::new();

    // 1. Live SQLite FTS5 Media Search Results (Tracks / Movies / Streams)
    if !query.is_empty() {
        for item in store.search_library_fts(&raw_query, 8) {
            let sub = format!(
                "{} · {}",
                item.artist.as_deref().unwrap_or(&item.media_type),
                format_ms(item.duration_ms)
            );
            let lbl = format!(
                "{}: {}",
                if item.media_type == "video" {
                    if vi { "Phim" } else { "Video" }
                } else if item.media_type == "stream" {
                    "Stream"
                } else if vi {
                    "Phát nhạc"
                } else {
                    "Play Track"
                },
                item.title
            );
            let item_clone = item.clone();
            commands.push((
                lbl,
                Some(sub),
                Box::new(move |s, cx| {
                    s.command_palette_open = false;
                    s.play_item(item_clone.clone(), cx);
                }),
            ));
        }
    }

    // 2. Quick Playback, Cinema Pro, A-B Loop & Watcher Actions
    let quick_actions: Vec<(&str, &str, PaletteAction)> = vec![
        (
            "Phát / Tạm dừng (Space)",
            "Play / Pause (Space)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.toggle_play_pause(cx);
            }),
        ),
        (
            "Bài tiếp theo (N)",
            "Next Track (N)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.next_track(cx);
            }),
        ),
        (
            "Bài trước đó (P)",
            "Previous Track (P)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.prev_track(cx);
            }),
        ),
        (
            "Bật / Tắt tiếng (M)",
            "Toggle Mute (M)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.toggle_mute(cx);
            }),
        ),
        (
            "Cinema Pro: Bật / Tắt Toàn khung Phim (F)",
            "Cinema Pro: Toggle Fullscreen (F)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.active_tab = PlayerTab::Cinema;
                s.toggle_cinema_fullscreen(cx);
            }),
        ),
        (
            "Cinema Pro: Chuyển chất lượng 720p / 1080p",
            "Cinema Pro: Toggle 720p / 1080p Canvas",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                let next = match s.cinema_quality {
                    CinemaQuality::Hd720 => CinemaQuality::FullHd1080,
                    CinemaQuality::FullHd1080 => CinemaQuality::Hd720,
                };
                s.set_cinema_quality(next, cx);
            }),
        ),
        (
            "Cinema Pro: Đổi / Tắt phụ đề (C)",
            "Cinema Pro: Cycle Subtitles (C)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.cycle_subtitles(cx);
            }),
        ),
        (
            "A-B Loop: Đặt điểm A ([)",
            "A-B Loop: Set Point A ([)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.set_ab_loop_a(cx);
            }),
        ),
        (
            "A-B Loop: Đặt điểm B (])",
            "A-B Loop: Set Point B (])",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.set_ab_loop_b(cx);
            }),
        ),
        (
            "A-B Loop: Xóa đoạn lặp (\\)",
            "A-B Loop: Clear Loop (\\)",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.clear_ab_loop(cx);
            }),
        ),
        (
            "Thư viện: Bật / Tắt Tự theo dõi thư mục (Auto-Watch)",
            "Library: Toggle Auto-Watch Folders",
            Box::new(|s, cx| {
                s.command_palette_open = false;
                s.toggle_auto_watch(cx);
            }),
        ),
    ];
    for (vi_lbl, en_lbl, act) in quick_actions {
        let lbl = if vi { vi_lbl } else { en_lbl }.to_string();
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((lbl, None, act));
        }
    }

    // 3. Navigation, Visualizer & EQ Commands
    for tab in PlayerTab::ALL {
        let lbl = format!(
            "{}: {}",
            if vi { "Trang" } else { "Page" },
            tab.label(vi)
        );
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, cx| {
                    s.active_tab = tab;
                    s.command_palette_open = false;
                    cx.notify();
                }),
            ));
        }
    }
    for style in VisualizerStyle::ALL {
        let lbl = format!("Visualizer: {} ({})", style.label(vi), style.tag(vi));
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, cx| {
                    s.set_viz_style(style, cx);
                    s.active_tab = PlayerTab::Music;
                    s.command_palette_open = false;
                }),
            ));
        }
    }
    for pal in VisualizerPalette::ALL {
        let lbl = format!(
            "{}: {}",
            if vi {
                "Bảng màu Sóng"
            } else {
                "Visualizer Palette"
            },
            pal.label(vi)
        );
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, cx| {
                    s.set_viz_palette(pal, cx);
                    s.active_tab = PlayerTab::Music;
                    s.command_palette_open = false;
                }),
            ));
        }
    }
    let auto_lbl = if vi {
        "Visualizer: Bật / Tắt Tự đổi kiểu (Auto-Cycle)".to_string()
    } else {
        "Visualizer: Toggle Auto-Cycle Styles".to_string()
    };
    if query.is_empty() || auto_lbl.to_lowercase().contains(&query) {
        commands.push((
            auto_lbl,
            None,
            Box::new(move |s, cx| {
                s.update_viz_config(|c| c.auto_cycle = !c.auto_cycle, cx);
                s.command_palette_open = false;
            }),
        ));
    }
    for preset in EqPreset::ALL {
        let lbl = format!("EQ Preset: {}", preset.label());
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, cx| {
                    s.set_eq_preset(preset, cx);
                    s.command_palette_open = false;
                }),
            ));
        }
    }

    let filtered: Vec<_> = commands.into_iter().take(12).collect();

    div()
        .id("cmd-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(72.0))
        .on_click(move |_, _, cx| {
            st_bg.update(cx, |s, cx| {
                s.command_palette_open = false;
                cx.notify();
            });
        })
        .child(
            aether_card(&t)
                .id("cmd-modal-card")
                .w(px(540.0))
                .max_h(px(480.0))
                .p_4()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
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
                                    "Tìm bài hát, phim & lệnh nhanh (Ctrl+K)"
                                } else {
                                    "Search Tracks, Videos & Commands (Ctrl+K)"
                                }),
                        )
                        .child(Button::new("cmd-x").label("Esc").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.command_palette_open = false;
                                cx.notify();
                            });
                        })),
                )
                .child(Input::new(cmd_input))
                .child(
                    div()
                        .id("cmd-results-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .overflow_y_scrollbar()
                        .children(filtered.into_iter().enumerate().map(|(i, (lbl, meta, act))| {
                            let st = store_entity.clone();
                            div()
                                .id(("cmd-row", i))
                                .px_3()
                                .py_2()
                                .rounded(px(7.0))
                                .bg(t.inset_bg)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.accent_soft))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .on_click(move |_, _, cx| {
                                    st.update(cx, |s, cx| act(s, cx));
                                })
                                .child(div().text_xs().truncate().child(lbl))
                                .children(meta.map(|m| {
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(m)
                                }))
                        })),
                ),
        )
}
