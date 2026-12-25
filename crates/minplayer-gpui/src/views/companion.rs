//! Right Companion Panel (Interactive 10-Band EQ + Balance/Night/Crossfade + Drag-Reorderable Queue with Save-to-Playlist)
//! & Modals (Sleep Timer with 10s Fade-Out + Custom Minutes, Keyboard-Navigable FTS5 Command Palette Ctrl+K).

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
        App, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
        ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
        component::{
            StyledExt,
            input::{Input, InputState},
            scroll::ScrollableElement,
        },
    },
};

#[derive(Clone)]
struct QueueDragPayload {
    index: usize,
    title: String,
}

struct QueueDragPreview {
    title: String,
}

impl Render for QueueDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2p5()
            .py_1()
            .rounded(px(6.0))
            .bg(minstudio_gpui::theme::hex_hsla(0x10B981, 0.90))
            .text_xs()
            .font_semibold()
            .text_color(minstudio_gpui::theme::hex_hsla(0x040710, 1.0))
            .child(self.title.clone())
    }
}

pub fn render_companion_panel(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let tab = store.companion_tab;
    let eq_enabled = store.eq_enabled;
    let eq_preset = store.eq_preset;
    let eq_gains = store.eq_gains_db;
    let preamp = store.eq_preamp_db;
    let balance = store.stereo_balance;
    let night_mode = store.night_mode;
    let crossfade_secs = store.crossfade_secs;
    let queue = store.queue.clone();
    let cur_id = store.current_item.as_ref().map(|c| c.id.clone());

    let st_eq_tab = store_entity.clone();
    let st_q_tab = store_entity.clone();
    let st_eq_tog = store_entity.clone();
    let st_pre_m = store_entity.clone();
    let st_pre_p = store_entity.clone();
    let st_bal_l = store_entity.clone();
    let st_bal_c = store_entity.clone();
    let st_bal_r = store_entity.clone();
    let st_night = store_entity.clone();
    let st_xf_m = store_entity.clone();
    let st_xf_p = store_entity.clone();
    let st_expand_q = store_entity.clone();
    let st_empty_scan = store_entity.clone();

    let bal_label = if balance.abs() < 0.05 {
        "C".to_string()
    } else if balance < 0.0 {
        format!("L{}%", (balance.abs() * 100.0).round() as i32)
    } else {
        format!("R{}%", (balance * 100.0).round() as i32)
    };

    div()
        .w(px(312.0))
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
        .child(if tab == CompanionTab::Equalizer {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap_2()
                .overflow_hidden()
                .child(
                    aether_card(&t)
                        .p_2p5()
                        .gap_1p5()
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
                        // All 9 Curated Audiophile Presets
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
                        // 10 Interactive Click/Drag Band Sliders (-12..+12 dB) with pointer capture
                        .child(div().h(px(124.0)).flex().gap_0p5().pt_1().children(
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
                                            300 + band as u64,
                                            &t,
                                            ratio,
                                            eq_enabled,
                                            move |r, cx| {
                                                let target_db =
                                                    (r * 24.0 - 12.0).clamp(-12.0, 12.0);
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
                        // Preamp Control Row (0ms realtime WASAPI DSP)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt_1()
                                .border_t_1()
                                .border_color(t.divider)
                                .text_size(px(10.5))
                                .child(
                                    div()
                                        .text_color(t.text_muted)
                                        .child("Preamp (0ms)"),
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
                                                .text_size(px(10.5))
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
                        )
                        // Stereo Balance + Night Mode + Crossfade DSP Row
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(10.5))
                                .child(
                                    div()
                                        .text_color(t.text_muted)
                                        .child(if vi { "Cân bằng L/R" } else { "Balance L/R" }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new("bal-l")
                                                .xsmall()
                                                .compact()
                                                .label("L")
                                                .on_click(move |_, _, cx| {
                                                    st_bal_l.update(cx, |s, cx| {
                                                        s.set_stereo_balance(
                                                            s.stereo_balance - 0.2,
                                                            cx,
                                                        )
                                                    });
                                                }),
                                        )
                                        .child(
                                            div()
                                                .id("bal-center")
                                                .cursor_pointer()
                                                .font_family(FONT_MONO)
                                                .font_bold()
                                                .text_size(px(10.0))
                                                .text_color(t.accent_text)
                                                .on_click(move |_, _, cx| {
                                                    st_bal_c.update(cx, |s, cx| {
                                                        s.set_stereo_balance(0.0, cx)
                                                    });
                                                })
                                                .child(bal_label),
                                        )
                                        .child(
                                            Button::new("bal-r")
                                                .xsmall()
                                                .compact()
                                                .label("R")
                                                .on_click(move |_, _, cx| {
                                                    st_bal_r.update(cx, |s, cx| {
                                                        s.set_stereo_balance(
                                                            s.stereo_balance + 0.2,
                                                            cx,
                                                        )
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child({
                                    let mut b = Button::new("dsp-night").xsmall().label(if vi {
                                        if night_mode { "Đêm: Bật" } else { "Chế độ Đêm" }
                                    } else if night_mode {
                                        "Night: On"
                                    } else {
                                        "Night Mode"
                                    });
                                    if night_mode {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_night.update(cx, |s, cx| s.toggle_night_mode(cx));
                                    })
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(t.text_muted)
                                                .child("Crossfade"),
                                        )
                                        .child(
                                            Button::new("xf-m")
                                                .xsmall()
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
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_bold()
                                                .text_size(px(10.0))
                                                .text_color(if crossfade_secs > 0 {
                                                    t.accent_text
                                                } else {
                                                    t.text_secondary
                                                })
                                                .child(if crossfade_secs == 0 {
                                                    "Gapless".to_string()
                                                } else {
                                                    format!("{crossfade_secs}s")
                                                }),
                                        )
                                        .child(
                                            Button::new("xf-p")
                                                .xsmall()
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
                                        .unwrap_or(if vi {
                                            "Không rõ nghệ sĩ"
                                        } else {
                                            "Unknown Artist"
                                        })
                                        .to_string();
                                    div()
                                        .id(("eq-q-row", i))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(8.0))
                                        .bg(if is_cur { t.accent_soft } else { t.inset_bg })
                                        .border_1()
                                        .border_color(if is_cur {
                                            t.accent_border
                                        } else {
                                            t.divider
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(t.accent_border))
                                        .on_click(move |_, _, cx| {
                                            st_p.update(cx, |s, cx| {
                                                s.play_item(play_item.clone(), cx)
                                            });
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
                                                .text_color(if is_cur {
                                                    t.accent_text
                                                } else {
                                                    t.text_muted
                                                })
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
                                        .label(if vi {
                                            "+ Thêm thư mục media"
                                        } else {
                                            "+ Add Media Folder"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_empty_scan
                                                .update(cx, |s, cx| s.pick_and_scan_folder(cx));
                                        }),
                                )
                                .into_any_element()
                        }),
                )
                .into_any_element()
        } else {
            // Full-Height Drag-Reorderable Queue Manager + Save-to-Playlist + Clear Queue
            let st_q_empty = store_entity.clone();
            let st_q_save = store_entity.clone();
            let st_q_clear = store_entity.clone();
            let has_q = !queue.is_empty();
            aether_card(&t)
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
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
                                            "Hàng chờ (Kéo-thả sắp xếp)"
                                        } else {
                                            "Up Next Queue (Drag to Reorder)"
                                        }),
                                )
                                .child(aether_pill(&t, format!("{}", queue.len()), PillTone::Accent)),
                        )
                        .child(if has_q {
                            div()
                                .flex()
                                .gap_1p5()
                                .child(
                                    Button::new("q-save-pl")
                                        .flex_1()
                                        .xsmall()
                                        .primary()
                                        .outline()
                                        .label(if vi {
                                            "+ Lưu thành Playlist"
                                        } else {
                                            "+ Save as Playlist"
                                        })
                                        .on_click(move |_, _, cx| {
                                            st_q_save
                                                .update(cx, |s, cx| s.save_queue_as_playlist(cx));
                                        }),
                                )
                                .child(
                                    Button::new("q-clear-all")
                                        .xsmall()
                                        .danger()
                                        .label(if vi { "Xóa hết" } else { "Clear" })
                                        .on_click(move |_, _, cx| {
                                            st_q_clear.update(cx, |s, cx| s.clear_queue(cx));
                                        }),
                                )
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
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
                            let st_drop = store_entity.clone();
                            let play_item = item.clone();
                            let drag_payload = QueueDragPayload {
                                index: i,
                                title: item.title.clone(),
                            };
                            div()
                                .id(("q-row", i))
                                .px_2()
                                .py_1p5()
                                .rounded(px(7.0))
                                .bg(if is_cur { t.accent_soft } else { t.inset_bg })
                                .border_1()
                                .border_color(if is_cur { t.accent_border } else { t.divider })
                                .on_drag(drag_payload, |payload, _pos, _win, cx| {
                                    cx.new(|_| QueueDragPreview {
                                        title: payload.title.clone(),
                                    })
                                })
                                .drag_over::<QueueDragPayload>(move |style, _, _, _| {
                                    style.border_color(t.accent_from)
                                })
                                .on_drop::<QueueDragPayload>(move |payload, _win, cx| {
                                    st_drop.update(cx, |s, cx| {
                                        s.reorder_queue_item(payload.index, i, cx)
                                    });
                                })
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.text_muted)
                                        .cursor_grab()
                                        .pr_0p5()
                                        .child("⋮⋮"),
                                )
                                .child(
                                    div()
                                        .id(("q-play", i))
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
                                                    st_u.update(cx, |s, cx| {
                                                        s.move_queue_item(i, true, cx)
                                                    });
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
                                                    st_d.update(cx, |s, cx| {
                                                        s.move_queue_item(i, false, cx)
                                                    });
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
                                                    st_r.update(cx, |s, cx| {
                                                        s.remove_queue_item(i, cx)
                                                    });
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

pub fn render_sleep_timer_modal(
    store_entity: &Entity<PlayerStore>,
    sleep_custom_input: &Entity<InputState>,
    cx: &App,
) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let cur = store.sleep_mode;
    let st_bg = store_entity.clone();
    let st_close = store_entity.clone();
    let st_custom = store_entity.clone();
    let inp_custom = sleep_custom_input.clone();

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
                .w(px(410.0))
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
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(if vi {
                            "Tự động giảm âm lượng mượt (fade-out) 10 giây cuối trước khi tạm dừng."
                        } else {
                            "Smoothly fades volume down over the final 10 seconds before pausing."
                        }),
                )
                .child(div().flex().flex_wrap().gap_2().children(
                    [
                        SleepTimerMode::Off,
                        SleepTimerMode::Minutes(15),
                        SleepTimerMode::Minutes(30),
                        SleepTimerMode::Minutes(45),
                        SleepTimerMode::Minutes(60),
                        SleepTimerMode::Minutes(90),
                        SleepTimerMode::Minutes(120),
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
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pt_1()
                        .child(div().flex_1().child(Input::new(sleep_custom_input)))
                        .child(
                            Button::new("slp-custom-apply")
                                .primary()
                                .label(if vi { "Đặt phút" } else { "Set Min" })
                                .on_click(move |_, window, cx| {
                                    let raw = inp_custom.read(cx).value().to_string();
                                    st_custom.update(cx, |s, cx| {
                                        s.set_sleep_timer_custom_minutes(&raw, cx)
                                    });
                                    inp_custom.update(cx, |st, cx| st.set_value("", window, cx));
                                }),
                        ),
                )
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

pub type PaletteAction =
    Box<dyn Fn(&mut PlayerStore, &mut Window, &mut Context<PlayerStore>)>;

pub fn build_command_palette_entries(
    store: &PlayerStore,
    raw_query: &str,
) -> Vec<(String, Option<String>, PaletteAction)> {
    let vi = store.is_vi;
    let query = raw_query.trim().to_lowercase();
    let mut commands: Vec<(String, Option<String>, PaletteAction)> = Vec::new();

    if !query.is_empty() {
        for item in store.search_library_fts(raw_query, 8) {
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
                Box::new(move |s, _win, cx| {
                    s.command_palette_open = false;
                    s.play_item(item_clone.clone(), cx);
                }),
            ));
        }
    }

    let quick_actions: Vec<(&str, &str, PaletteAction)> = vec![
        (
            "Phát / Tạm dừng (Space)",
            "Play / Pause (Space)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.toggle_play_pause(cx);
            }),
        ),
        (
            "Bài tiếp theo (N)",
            "Next Track (N)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.next_track(cx);
            }),
        ),
        (
            "Bài trước đó (P)",
            "Previous Track (P)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.prev_track(cx);
            }),
        ),
        (
            "Bật / Tắt tiếng (M)",
            "Toggle Mute (M)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.toggle_mute(cx);
            }),
        ),
        (
            "Cinema Pro: Bật / Tắt Toàn màn hình (F)",
            "Cinema Pro: Toggle Fullscreen (F)",
            Box::new(|s, win, cx| {
                s.command_palette_open = false;
                s.active_tab = PlayerTab::Cinema;
                s.toggle_cinema_fullscreen(win, cx);
            }),
        ),
        (
            "Cinema Pro: Chụp ảnh khung hình (S)",
            "Cinema Pro: Capture Screenshot (S)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.capture_cinema_screenshot(cx);
            }),
        ),
        (
            "Cinema Pro: Đổi tỉ lệ khung hình (Aspect Ratio)",
            "Cinema Pro: Cycle Aspect Ratio",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.cycle_cinema_aspect(cx);
            }),
        ),
        (
            "Cinema Pro: Mở Kho Phim (Poster Wall Gallery)",
            "Cinema Pro: Open Movie Gallery (Poster Wall)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.active_tab = PlayerTab::Cinema;
                s.open_cinema_gallery(cx);
            }),
        ),
        (
            "Cinema Pro: Chuyển chất lượng (720p / 1080p / 1440p / 4K)",
            "Cinema Pro: Cycle Canvas Quality (720p / 1080p / 1440p / 4K)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                let next = match s.cinema_quality {
                    CinemaQuality::Hd720 => CinemaQuality::FullHd1080,
                    CinemaQuality::FullHd1080 => CinemaQuality::Qhd1440,
                    CinemaQuality::Qhd1440 => CinemaQuality::Native4K,
                    CinemaQuality::Native4K => CinemaQuality::Hd720,
                };
                s.set_cinema_quality(next, cx);
            }),
        ),
        (
            "Cinema Pro: Bật / Tắt HDR→SDR Tone-Mapping",
            "Cinema Pro: Toggle HDR→SDR Tone-Mapping",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                let next = !s.cinema_hdr_tonemap;
                s.set_cinema_hdr_tonemap(next, cx);
            }),
        ),
        (
            "Cinema Pro: Đổi / Tắt phụ đề (C)",
            "Cinema Pro: Cycle Subtitles (C)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.cycle_subtitles(cx);
            }),
        ),
        (
            "Hàng chờ: Lưu hàng chờ thành Playlist",
            "Queue: Save Queue as Playlist",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.save_queue_as_playlist(cx);
            }),
        ),
        (
            "A-B Loop: Đặt điểm A ([)",
            "A-B Loop: Set Point A ([)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.set_ab_loop_a(cx);
            }),
        ),
        (
            "A-B Loop: Đặt điểm B (])",
            "A-B Loop: Set Point B (])",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.set_ab_loop_b(cx);
            }),
        ),
        (
            "A-B Loop: Xóa đoạn lặp (\\)",
            "A-B Loop: Clear Loop (\\)",
            Box::new(|s, _win, cx| {
                s.command_palette_open = false;
                s.clear_ab_loop(cx);
            }),
        ),
        (
            "Thư viện: Bật / Tắt Tự theo dõi thư mục (Auto-Watch)",
            "Library: Toggle Auto-Watch Folders",
            Box::new(|s, _win, cx| {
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

    for tab in PlayerTab::ALL {
        let lbl = format!("{}: {}", if vi { "Trang" } else { "Page" }, tab.label(vi));
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, _win, cx| {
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
                Box::new(move |s, _win, cx| {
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
            if vi { "Bảng màu Sóng" } else { "Visualizer Palette" },
            pal.label(vi)
        );
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, _win, cx| {
                    s.set_viz_palette(pal, cx);
                    s.active_tab = PlayerTab::Music;
                    s.command_palette_open = false;
                }),
            ));
        }
    }
    for preset in EqPreset::ALL {
        let lbl = format!("EQ Preset: {}", preset.label());
        if query.is_empty() || lbl.to_lowercase().contains(&query) {
            commands.push((
                lbl,
                None,
                Box::new(move |s, _win, cx| {
                    s.set_eq_preset(preset, cx);
                    s.command_palette_open = false;
                }),
            ));
        }
    }

    commands.into_iter().take(18).collect()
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
    let filtered = build_command_palette_entries(store, &raw_query);
    let selected_idx = if filtered.is_empty() {
        0
    } else {
        store.cmd_selected_idx.min(filtered.len() - 1)
    };
    let st_bg = store_entity.clone();
    let st_close = store_entity.clone();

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
                .w(px(560.0))
                .max_h(px(500.0))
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
                                    "Tìm bài hát, phim & lệnh nhanh (↑↓ · Enter · Esc)"
                                } else {
                                    "Search Tracks, Videos & Commands (↑↓ · Enter · Esc)"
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
                            let is_sel = i == selected_idx;
                            div()
                                .id(("cmd-row", i))
                                .px_3()
                                .py_2()
                                .rounded(px(7.0))
                                .bg(if is_sel { t.accent_soft } else { t.inset_bg })
                                .border_1()
                                .border_color(if is_sel { t.accent_border } else { t.divider })
                                .cursor_pointer()
                                .hover(|s| s.bg(t.accent_soft))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .on_click(move |_, win, cx| {
                                    st.update(cx, |s, cx| act(s, win, cx));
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
