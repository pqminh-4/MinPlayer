//! Right Companion Panel (10-Band EQ + Queue Manager) & Modals (Sleep Timer, Command Palette Ctrl+K).

use crate::state::{
    CompanionTab, EQ_FREQUENCIES, EqPreset, PlayerStore, PlayerTab, SleepTimerMode, format_ms,
};
use crate::visualizer::{VisualizerPalette, VisualizerStyle};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_card, aether_pill,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, BoxShadow, Entity, InteractiveElement, IntoElement, ParentElement,
        StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, px, relative,
        component::{
            StyledExt,
            input::{Input, InputState},
        },
    },
};

const DEMO_QUEUE_ROWS: [(&str, &str, &str); 4] = [
    ("01. Đêm Cực Quang (Live)", "MinStudio Acoustic", "04:38"),
    ("02. Sương Sớm Hà Nội (FLAC)", "Lâm Phong Quartet", "05:12"),
    ("03. Aurora Horizon 24-bit", "Nordic Glass", "03:56"),
    ("04. Midnight Tokyo Rain", "Kenji Sato", "04:21"),
];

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
    let st_scan_demo = store_entity.clone();

    div()
        .w(px(300.0))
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
        // Body: EQ + Up Next (default, ZERO dead space!) OR Full Expanded Queue
        .child(if tab == CompanionTab::Equalizer {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap_2p5()
                .overflow_hidden()
                // Upper Half: Compact 10-Band Graphic Equalizer with circular glowing thumbs + Preamp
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
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_xs()
                                        .child(if vi { "Bộ cân bằng 10 dải tần" } else { "10-Band Graphic EQ" }),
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
                                        st_eq_tog.update(cx, |s, cx| {
                                            s.eq_enabled = !s.eq_enabled;
                                            cx.notify();
                                        });
                                    })
                                }),
                        )
                        // 6 Presets (compact pills)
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
                        // 10 Interactive Band Sliders with visible circular glowing thumbs
                        .child(div().h(px(126.0)).flex().gap_1().pt_1p5().children(
                            (0..10).map(|band| {
                                let db = eq_gains[band];
                                let pct = ((db + 12.0) / 24.0).clamp(0.10, 0.94);
                                let st_up = store_entity.clone();
                                let st_dn = store_entity.clone();
                                let thumb_shadow = if t.is_lite {
                                    Vec::new()
                                } else {
                                    vec![
                                        BoxShadow::new(px(0.0), px(0.0), t.accent_from.opacity(0.85))
                                            .blur_radius(px(5.0)),
                                    ]
                                };
                                div()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        // Interactive vertical track + glowing bar + circular glowing thumb
                                        div()
                                            .id(("eq-up", band))
                                            .flex_1()
                                            .w_full()
                                            .cursor_pointer()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .justify_end()
                                            .on_click(move |_, _, cx| {
                                                st_up.update(cx, |s, cx| s.adjust_eq_band(band, 1.5, cx));
                                            })
                                            .child(
                                                div()
                                                    .relative()
                                                    .h_full()
                                                    .w(px(12.0))
                                                    .flex()
                                                    .flex_col()
                                                    .items_center()
                                                    .justify_end()
                                                    // Rail background
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .top_0()
                                                            .bottom_0()
                                                            .w(px(4.5))
                                                            .rounded(px(99.0))
                                                            .bg(t.border_hairline.opacity(0.65)),
                                                    )
                                                    // Active bar + top circular glowing thumb
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .h(relative(pct))
                                                            .flex()
                                                            .flex_col()
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .w(px(9.0))
                                                                    .h(px(9.0))
                                                                    .flex_shrink_0()
                                                                    .rounded(px(99.0))
                                                                    .bg(t.text_primary)
                                                                    .border_2()
                                                                    .border_color(if eq_enabled {
                                                                        t.accent_from
                                                                    } else {
                                                                        t.text_muted
                                                                    })
                                                                    .shadow(thumb_shadow),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .w(px(4.5))
                                                                    .rounded(px(99.0))
                                                                    .bg(if eq_enabled {
                                                                        linear_gradient(
                                                                            0.0,
                                                                            linear_color_stop(t.accent_from, 0.0),
                                                                            linear_color_stop(t.accent_lobe3, 1.0),
                                                                        )
                                                                    } else {
                                                                        t.text_muted.opacity(0.45).into()
                                                                    }),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id(("eq-dn", band))
                                            .cursor_pointer()
                                            .font_family(FONT_MONO)
                                            .text_size(px(8.5))
                                            .text_color(t.text_muted)
                                            .hover(|s| s.text_color(t.accent_text))
                                            .on_click(move |_, _, cx| {
                                                st_dn.update(cx, |s, cx| s.adjust_eq_band(band, -1.5, cx));
                                            })
                                            .child(EQ_FREQUENCIES[band]),
                                    )
                            }),
                        ))
                        // Preamp Control Row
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
                                        .child(Button::new("pre-m").xsmall().compact().label("-").on_click(
                                            move |_, _, cx| {
                                                st_pre_m.update(cx, |s, cx| {
                                                    s.eq_preamp_db = (s.eq_preamp_db - 0.6).clamp(-12.0, 12.0);
                                                    cx.notify();
                                                });
                                            },
                                        ))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_bold()
                                                .text_size(px(11.0))
                                                .text_color(t.text_primary)
                                                .child(format!("{preamp:+.1} dB")),
                                        )
                                        .child(Button::new("pre-p").xsmall().compact().label("+").on_click(
                                            move |_, _, cx| {
                                                st_pre_p.update(cx, |s, cx| {
                                                    s.eq_preamp_db = (s.eq_preamp_db + 0.6).clamp(-12.0, 12.0);
                                                    cx.notify();
                                                });
                                            },
                                        )),
                                ),
                        ),
                )
                // Lower Half: Tiếp theo trong Hàng chờ (fills remaining height cleanly — ZERO dead space!)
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
                                        .child(if vi { "Tiếp theo trong Hàng chờ" } else { "Up Next in Queue" }),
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
                                        .child(if vi { "Kéo để sắp" } else { "Manage" }),
                                ),
                        )
                        .child(if !queue.is_empty() {
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .overflow_hidden()
                                .children(queue.into_iter().take(5).enumerate().map(|(i, item)| {
                                    let is_cur = cur_id.as_deref() == Some(item.id.as_str());
                                    let st_p = store_entity.clone();
                                    let play_item = item.clone();
                                    let artist = item.artist.as_deref().unwrap_or("MinStudio Acoustic").to_string();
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
                                .gap_1p5()
                                .overflow_hidden()
                                .children(DEMO_QUEUE_ROWS.into_iter().enumerate().map(|(i, (title, artist, dur))| {
                                    let is_first = i == 0;
                                    let st = st_scan_demo.clone();
                                    div()
                                        .id(("eq-demo-q", i))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(8.0))
                                        .bg(if is_first { t.accent_soft } else { t.inset_bg })
                                        .border_1()
                                        .border_color(if is_first { t.accent_border } else { t.divider })
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(t.accent_border))
                                        .on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.active_tab = PlayerTab::Home;
                                                cx.notify();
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
                                                        .text_color(if is_first {
                                                            t.text_primary
                                                        } else {
                                                            t.text_secondary
                                                        })
                                                        .child(title),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(9.5))
                                                        .text_color(t.text_muted)
                                                        .child(artist),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.0))
                                                .text_color(if is_first { t.accent_text } else { t.text_muted })
                                                .child(dur),
                                        )
                                }))
                                .into_any_element()
                        }),
                )
                .into_any_element()
        } else {
            // Full-Height Queue Manager with Reorder (↑/↓) & Remove (×) controls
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
                                .child(if vi { "Hàng chờ phát (Sắp xếp & Xóa)" } else { "Up Next Queue" }),
                        )
                        .child(aether_pill(&t, format!("{}", queue.len()), PillTone::Accent)),
                )
                .child(if queue.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .children(DEMO_QUEUE_ROWS.into_iter().enumerate().map(|(i, (title, artist, dur))| {
                            div()
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(7.0))
                                .bg(if i == 0 { t.accent_soft } else { t.inset_bg })
                                .border_1()
                                .border_color(if i == 0 { t.accent_border } else { t.divider })
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(div().text_size(px(11.0)).font_semibold().child(title))
                                        .child(div().text_size(px(9.5)).text_color(t.text_muted).child(artist)),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(t.text_muted)
                                        .child(dur),
                                )
                        }))
                        .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .overflow_hidden()
                        .children(queue.into_iter().take(14).enumerate().map(|(i, item)| {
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
                                        .child(div().text_size(px(11.0)).font_semibold().child(item.title))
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
    let st_close = store_entity.clone();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_center()
        .justify_center()
        .child(
            aether_card(&t)
                .w(px(380.0))
                .p_5()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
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
                                .child(if vi { "Hẹn giờ ngủ (Sleep Timer)" } else { "Sleep Timer" }),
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
    let query = cmd_input.read(cx).value().to_lowercase();
    let st_close = store_entity.clone();

    type PaletteAction = Box<dyn Fn(&mut PlayerStore, &mut minstudio_gpui::gpui_kit::Context<PlayerStore>)>;
    let mut commands: Vec<(String, PaletteAction)> = Vec::new();
    for tab in PlayerTab::ALL {
        let lbl = format!("Trang: {}", tab.label(vi));
        commands.push((
            lbl,
            Box::new(move |s, cx| {
                s.active_tab = tab;
                s.command_palette_open = false;
                cx.notify();
            }),
        ));
    }
    for style in VisualizerStyle::ALL {
        let lbl = format!("Visualizer: {} ({})", style.label(vi), style.tag(vi));
        commands.push((
            lbl,
            Box::new(move |s, cx| {
                s.set_viz_style(style, cx);
                s.active_tab = PlayerTab::Music;
                s.command_palette_open = false;
            }),
        ));
    }
    for pal in VisualizerPalette::ALL {
        let lbl = format!(
            "{}: {}",
            if vi { "Bảng màu Sóng" } else { "Visualizer Palette" },
            pal.label(vi)
        );
        commands.push((
            lbl,
            Box::new(move |s, cx| {
                s.set_viz_palette(pal, cx);
                s.active_tab = PlayerTab::Music;
                s.command_palette_open = false;
            }),
        ));
    }
    commands.push((
        if vi {
            "Visualizer: Bật / Tắt Tự đổi kiểu (Auto-Cycle)".into()
        } else {
            "Visualizer: Toggle Auto-Cycle Styles".into()
        },
        Box::new(move |s, cx| {
            s.update_viz_config(|c| c.auto_cycle = !c.auto_cycle, cx);
            s.command_palette_open = false;
        }),
    ));
    for preset in EqPreset::ALL {
        let lbl = format!("EQ Preset: {}", preset.label());
        commands.push((
            lbl,
            Box::new(move |s, cx| {
                s.set_eq_preset(preset, cx);
                s.command_palette_open = false;
            }),
        ));
    }

    let filtered: Vec<_> = commands
        .into_iter()
        .filter(|(lbl, _)| query.is_empty() || lbl.to_lowercase().contains(&query))
        .take(10)
        .collect();

    div()
        .absolute()
        .inset_0()
        .bg(t.stage_bg.opacity(0.75))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(80.0))
        .child(
            aether_card(&t)
                .w(px(520.0))
                .p_4()
                .bg(t.inspector_bg)
                .border_color(t.accent_border)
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
                                .child("Command Palette (Ctrl+K)"),
                        )
                        .child(Button::new("cmd-x").label("Esc").on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.command_palette_open = false;
                                cx.notify();
                            });
                        })),
                )
                .child(Input::new(cmd_input))
                .child(div().flex().flex_col().gap_1().children(
                    filtered.into_iter().enumerate().map(|(i, (lbl, act))| {
                        let st = store_entity.clone();
                        div()
                            .id(("cmd-row", i))
                            .px_3()
                            .py_2()
                            .rounded(px(7.0))
                            .bg(t.inset_bg)
                            .cursor_pointer()
                            .hover(|s| s.bg(t.accent_soft))
                            .text_xs()
                            .on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| act(s, cx));
                            })
                            .child(lbl)
                    }),
                )),
        )
}
