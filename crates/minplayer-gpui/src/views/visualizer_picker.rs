//! Compact Visualizer Stage Toolbar + Visual Style Gallery (12 procedural mini-previews)
//! & Shader/VJ Tuning Overlay (8 HDR palettes, Sensitivity, Smoothing, Bloom, Trails, Quality).

use crate::state::PlayerStore;
use crate::visualizer::{
    TapStatus, VisualizerCategory, VisualizerPalette, VisualizerPickerTab, VisualizerQuality,
    VisualizerStyle, resolve_palette,
};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Bounds, Entity, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
        PathBuilder, StatefulInteractiveElement, Styled, canvas, div, fill, linear_color_stop,
        linear_gradient, point, px, relative, size,
        component::StyledExt,
    },
    theme::hex_hsla,
};

/// Compact obsidian-glass toolbar anchored cleanly on top of the visualizer canvas
/// (reused in both Normal Music Stage and Immersive Full Stage).
pub fn render_visualizer_toolbar(
    store_entity: &Entity<PlayerStore>,
    in_full_stage: bool,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let cfg = &s.viz_config;
    let style = cfg.style;
    let palette = cfg.palette;
    let auto_cycle = cfg.auto_cycle;
    let show_lyrics = cfg.full_stage_lyrics;
    let picker_open = s.viz_picker_open;
    let picker_tab = s.viz_picker_tab;

    let dom = s.current_item.as_ref().and_then(|i| i.dominant_color.as_deref());
    let acc = s.current_item.as_ref().and_then(|i| i.accent_color.as_deref());
    let resolved_pal = resolve_palette(palette, &t, dom, acc);
    let (p1, p2, p3) = resolved_pal.preview_hsla;

    let tap_status = s.dsp.snapshot.tap_status;
    let has_live = s.dsp.snapshot.has_live_audio;
    let status_dot = if has_live || tap_status == TapStatus::DirectEngine {
        hex_hsla(0x10B981, 1.0)
    } else if tap_status == TapStatus::Reconnecting {
        hex_hsla(0xF59E0B, 1.0)
    } else {
        hex_hsla(0x64748B, 0.9)
    };
    let status_text = if !style.is_active() {
        if vi {
            "Đã tắt sóng".to_string()
        } else {
            "Visualizer Off".to_string()
        }
    } else if has_live {
        format!("{} · 60 FPS", tap_status.label(vi))
    } else if s.is_playing {
        tap_status.label(vi).to_string()
    } else if vi {
        "Thở tĩnh · 60 FPS".to_string()
    } else {
        "Ambient Idle".to_string()
    };

    let st_prev = store_entity.clone();
    let st_next = store_entity.clone();
    let st_styles = store_entity.clone();
    let st_pal = store_entity.clone();
    let st_tune = store_entity.clone();
    let st_auto = store_entity.clone();
    let st_lrc = store_entity.clone();
    let st_stage = store_entity.clone();

    let pill_bg = hex_hsla(0x0B1224, 0.78);
    let pill_border = hex_hsla(0x94A3B8, 0.22);
    let ink_light = hex_hsla(0xF8FAFC, 0.96);
    let ink_muted = hex_hsla(0xCBD5E1, 0.78);

    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        // Left: Live FFT Signal Badge + [◀ Style Picker ▾ ▶]
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                // Live status indicator pill
                .child(
                    div()
                        .h(px(26.0))
                        .px_2p5()
                        .rounded(px(99.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(pill_border)
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(div().w(px(6.5)).h(px(6.5)).rounded(px(99.0)).bg(status_dot))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(ink_muted)
                                .child(status_text),
                        ),
                )
                // Quick Style Stepper + Gallery Popover Trigger
                .child(
                    div()
                        .h(px(26.0))
                        .rounded(px(99.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(if picker_open && picker_tab == VisualizerPickerTab::Styles {
                            p1.opacity(0.85)
                        } else {
                            pill_border
                        })
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .child(
                            div()
                                .id("viz-tb-prev")
                                .h_full()
                                .px_2()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(10.0))
                                .text_color(ink_muted)
                                .hover(|s| s.bg(hex_hsla(0xFFFFFF, 0.10)).text_color(ink_light))
                                .on_click(move |_, _, cx| {
                                    st_prev.update(cx, |s, cx| s.cycle_viz_style(false, cx));
                                })
                                .child("◀"),
                        )
                        .child(
                            div()
                                .id("viz-tb-gallery")
                                .h_full()
                                .px_2p5()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .hover(|s| s.bg(hex_hsla(0xFFFFFF, 0.10)))
                                .on_click(move |_, _, cx| {
                                    st_styles.update(cx, |s, cx| {
                                        s.toggle_viz_picker(VisualizerPickerTab::Styles, cx);
                                    });
                                })
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .font_semibold()
                                        .text_size(px(11.0))
                                        .text_color(ink_light)
                                        .child(style.label(vi)),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(ink_muted)
                                        .child("▾"),
                                ),
                        )
                        .child(
                            div()
                                .id("viz-tb-next")
                                .h_full()
                                .px_2()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(10.0))
                                .text_color(ink_muted)
                                .hover(|s| s.bg(hex_hsla(0xFFFFFF, 0.10)).text_color(ink_light))
                                .on_click(move |_, _, cx| {
                                    st_next.update(cx, |s, cx| s.cycle_viz_style(true, cx));
                                })
                                .child("▶"),
                        ),
                ),
        )
        // Right: Palette Swatch Pill + Auto-Cycle + Shader Tuning + (Full Stage Lyrics & Expand)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                // Palette Gradient Pill
                .child(
                    div()
                        .id("viz-tb-palette")
                        .h(px(26.0))
                        .px_2p5()
                        .rounded(px(99.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(if picker_open && picker_tab == VisualizerPickerTab::Tuning {
                            p1.opacity(0.85)
                        } else {
                            pill_border
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(hex_hsla(0x131D36, 0.90)))
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .on_click(move |_, _, cx| {
                            st_pal.update(cx, |s, cx| {
                                s.toggle_viz_picker(VisualizerPickerTab::Tuning, cx);
                            });
                        })
                        .child(
                            div()
                                .w(px(18.0))
                                .h(px(9.0))
                                .rounded(px(99.0))
                                .bg(linear_gradient(
                                    90.0,
                                    linear_color_stop(p1, 0.0),
                                    linear_color_stop(p3, 1.0),
                                ))
                                .border_1()
                                .border_color(p2.opacity(0.65)),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(ink_light)
                                .child(palette.label(vi)),
                        ),
                )
                // Auto-Cycle Pill
                .child(
                    div()
                        .id("viz-tb-auto")
                        .h(px(26.0))
                        .px_2()
                        .rounded(px(99.0))
                        .bg(if auto_cycle { p1.opacity(0.24) } else { pill_bg })
                        .border_1()
                        .border_color(if auto_cycle { p1.opacity(0.75) } else { pill_border })
                        .cursor_pointer()
                        .hover(|s| s.bg(p1.opacity(0.28)))
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .text_color(if auto_cycle { ink_light } else { ink_muted })
                        .on_click(move |_, _, cx| {
                            st_auto.update(cx, |s, cx| {
                                s.update_viz_config(|c| c.auto_cycle = !c.auto_cycle, cx);
                            });
                        })
                        .child(if vi { "Tự đổi" } else { "Auto" }),
                )
                // Shader Tuning Trigger
                .child(
                    div()
                        .id("viz-tb-tune")
                        .h(px(26.0))
                        .px_2()
                        .rounded(px(99.0))
                        .bg(pill_bg)
                        .border_1()
                        .border_color(pill_border)
                        .cursor_pointer()
                        .hover(|s| s.bg(hex_hsla(0x131D36, 0.90)).text_color(ink_light))
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .text_color(ink_muted)
                        .on_click(move |_, _, cx| {
                            st_tune.update(cx, |s, cx| {
                                s.toggle_viz_picker(VisualizerPickerTab::Tuning, cx);
                            });
                        })
                        .child(if vi { "Tinh chỉnh" } else { "Tune" }),
                )
                // Lyrics Toggle (only in Immersive Full Stage)
                .child(if in_full_stage {
                    div()
                        .id("viz-tb-lyrics")
                        .h(px(26.0))
                        .px_2()
                        .rounded(px(99.0))
                        .bg(if show_lyrics { p1.opacity(0.24) } else { pill_bg })
                        .border_1()
                        .border_color(if show_lyrics { p1.opacity(0.75) } else { pill_border })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .text_color(if show_lyrics { ink_light } else { ink_muted })
                        .on_click(move |_, _, cx| {
                            st_lrc.update(cx, |s, cx| {
                                s.update_viz_config(|c| c.full_stage_lyrics = !c.full_stage_lyrics, cx);
                            });
                        })
                        .child(if vi {
                            if show_lyrics { "Lời: Bật" } else { "Lời: Ẩn" }
                        } else if show_lyrics {
                            "Lyrics: On"
                        } else {
                            "Lyrics: Off"
                        })
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Expand / Exit Full Stage
                .child(
                    div()
                        .id("viz-tb-stage")
                        .h(px(26.0))
                        .px_2p5()
                        .rounded(px(99.0))
                        .bg(if in_full_stage { p1.opacity(0.30) } else { pill_bg })
                        .border_1()
                        .border_color(if in_full_stage { p1.opacity(0.85) } else { pill_border })
                        .cursor_pointer()
                        .hover(|s| s.bg(p1.opacity(0.32)).text_color(ink_light))
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .font_semibold()
                        .text_color(ink_light)
                        .on_click(move |_, _, cx| {
                            st_stage.update(cx, |s, cx| {
                                s.full_stage_mode = !s.full_stage_mode;
                                cx.notify();
                            });
                        })
                        .child(if in_full_stage {
                            if vi { "Thoát Full Stage" } else { "Exit Stage" }
                        } else {
                            "Full Stage"
                        }),
                ),
        )
}

/// Visual Style Gallery (12 categorized procedural mini-previews) & Shader/VJ Tuning Overlay.
pub fn render_visualizer_picker_overlay(
    store_entity: &Entity<PlayerStore>,
    cx: &App,
) -> impl IntoElement {
    let s = store_entity.read(cx);
    let t = s.theme();
    let vi = s.is_vi;
    let cfg = s.viz_config.clone();
    let active_tab = s.viz_picker_tab;

    let dom = s.current_item.as_ref().and_then(|i| i.dominant_color.as_deref());
    let acc = s.current_item.as_ref().and_then(|i| i.accent_color.as_deref());
    let active_pal = resolve_palette(cfg.palette, &t, dom, acc);
    let (p1, p2, p3) = active_pal.preview_hsla;

    let panel_bg = hex_hsla(0x090F1E, 0.96);
    let card_bg = hex_hsla(0x10182C, 0.92);
    let card_hover = hex_hsla(0x182542, 0.96);
    let border_dim = hex_hsla(0xBAD6FF, 0.18);
    let ink_primary = hex_hsla(0xF8FAFC, 0.98);
    let ink_secondary = hex_hsla(0xCBD5E1, 0.85);
    let ink_muted = hex_hsla(0x94A3B8, 0.82);

    let st_bg_close = store_entity.clone();
    let st_x_close = store_entity.clone();
    let st_tab_styles = store_entity.clone();
    let st_tab_tuning = store_entity.clone();
    let st_off = store_entity.clone();
    let st_auto = store_entity.clone();
    let st_reset = store_entity.clone();

    // Backdrop scrim + centered frosted obsidian gallery modal
    div()
        .id("viz-picker-backdrop")
        .absolute()
        .inset_0()
        .bg(hex_hsla(0x02040A, 0.66))
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .on_click(move |_, _, cx| {
            st_bg_close.update(cx, |s, cx| {
                s.viz_picker_open = false;
                cx.notify();
            });
        })
        .child(
            div()
                .id("viz-picker-panel")
                .w(px(740.0))
                .max_w_full()
                .max_h(px(560.0))
                .rounded(px(14.0))
                .bg(panel_bg)
                .border_1()
                .border_color(p1.opacity(0.45))
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                .overflow_hidden()
                // Stop clicks inside panel from propagating to backdrop and closing the modal
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                // Header Row: Title + Segmented Tabs + Off/Auto + Close
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_sm()
                                        .text_color(ink_primary)
                                        .child("Aurora Visualizer v3 · Shader/VJ"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_1()
                                        .p_0p5()
                                        .rounded(px(8.0))
                                        .bg(hex_hsla(0x050914, 0.90))
                                        .border_1()
                                        .border_color(border_dim)
                                        .child({
                                            let mut b = Button::new("vp-tab-styles")
                                                .xsmall()
                                                .label(if vi { "12 Kiểu sóng" } else { "12 Styles" });
                                            if active_tab == VisualizerPickerTab::Styles {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_tab_styles.update(cx, |s, cx| {
                                                    s.viz_picker_tab = VisualizerPickerTab::Styles;
                                                    cx.notify();
                                                });
                                            })
                                        })
                                        .child({
                                            let mut b = Button::new("vp-tab-tuning")
                                                .xsmall()
                                                .label(if vi { "Màu & Hiệu ứng" } else { "Palettes & Tuning" });
                                            if active_tab == VisualizerPickerTab::Tuning {
                                                b = b.primary();
                                            }
                                            b.on_click(move |_, _, cx| {
                                                st_tab_tuning.update(cx, |s, cx| {
                                                    s.viz_picker_tab = VisualizerPickerTab::Tuning;
                                                    cx.notify();
                                                });
                                            })
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child({
                                    let mut b = Button::new("vp-auto")
                                        .xsmall()
                                        .label(if vi { "Tự đổi kiểu" } else { "Auto-Cycle" });
                                    if cfg.auto_cycle {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_auto.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.auto_cycle = !c.auto_cycle, cx);
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("vp-off")
                                        .xsmall()
                                        .label(if vi { "Tắt sóng" } else { "Off" });
                                    if cfg.style == VisualizerStyle::Off {
                                        b = b.danger();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_off.update(cx, |s, cx| {
                                            let next = if s.viz_config.style == VisualizerStyle::Off {
                                                VisualizerStyle::AuroraSilk
                                            } else {
                                                VisualizerStyle::Off
                                            };
                                            s.set_viz_style(next, cx);
                                        });
                                    })
                                })
                                .child(
                                    Button::new("vp-close")
                                        .xsmall()
                                        .compact()
                                        .label("✕")
                                        .on_click(move |_, _, cx| {
                                            st_x_close.update(cx, |s, cx| {
                                                s.viz_picker_open = false;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                // Main Body: Either 12-Style Categorized Visual Gallery OR 8-Palette & Shader Tuning
                .child(if active_tab == VisualizerPickerTab::Styles {
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_2p5()
                        .overflow_hidden()
                        .children(VisualizerCategory::ALL.into_iter().map(|cat| {
                            let styles = VisualizerStyle::by_category(cat);
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .font_bold()
                                        .text_color(ink_muted)
                                        .child(cat.label(vi).to_uppercase()),
                                )
                                .child(div().flex().gap_2().children(styles.iter().map(|&style| {
                                    let is_sel = cfg.style == style;
                                    let st_pick = store_entity.clone();
                                    div()
                                        .id(("vp-card", style as usize))
                                        .flex_1()
                                        .h(px(80.0))
                                        .p_2()
                                        .rounded(px(9.0))
                                        .bg(if is_sel { p1.opacity(0.16) } else { card_bg })
                                        .border_1()
                                        .border_color(if is_sel { p1.opacity(0.92) } else { border_dim })
                                        .cursor_pointer()
                                        .hover(|s| s.bg(card_hover).border_color(p1.opacity(0.65)))
                                        .on_click(move |_, _, cx| {
                                            st_pick.update(cx, |s, cx| s.set_viz_style(style, cx));
                                        })
                                        .flex()
                                        .flex_col()
                                        .justify_between()
                                        .gap_1()
                                        // Procedural mini visual preview canvas
                                        .child(
                                            div()
                                                .w_full()
                                                .h(px(36.0))
                                                .rounded(px(5.5))
                                                .bg(hex_hsla(0x040710, 0.96))
                                                .border_1()
                                                .border_color(hex_hsla(0x94A3B8, 0.14))
                                                .overflow_hidden()
                                                .child(render_style_mini_preview(style, p1, p2, p3)),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .font_semibold()
                                                        .text_size(px(11.0))
                                                        .text_color(ink_primary)
                                                        .child(style.label(vi)),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(9.0))
                                                        .text_color(if is_sel { p1 } else { ink_muted })
                                                        .child(style.tag(vi)),
                                                ),
                                        )
                                })))
                        }))
                        .into_any_element()
                } else {
                    // Tab 2: 8 Palettes Grid + 5 Shader/DSP Tuning Controls
                    let st_sens_m = store_entity.clone();
                    let st_sens_p = store_entity.clone();
                    let st_sm_m = store_entity.clone();
                    let st_sm_p = store_entity.clone();
                    let st_bl_m = store_entity.clone();
                    let st_bl_p = store_entity.clone();
                    let st_tr_m = store_entity.clone();
                    let st_tr_p = store_entity.clone();

                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_3()
                        // 8 Palettes Section (2 rows x 4)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .font_bold()
                                        .text_color(ink_muted)
                                        .child(if vi {
                                            "8 BẢNG MÀU HDR (BÌA NHẠC TRÍCH XUẤT MÀU THẬT)"
                                        } else {
                                            "8 HDR PALETTES (LIVE ALBUM-ART EXTRACTION)"
                                        }),
                                )
                                .child(div().flex().flex_col().gap_1p5().children(
                                    [&VisualizerPalette::ALL[0..4], &VisualizerPalette::ALL[4..8]]
                                        .into_iter()
                                        .map(|row| {
                                            div().flex().gap_2().children(row.iter().map(|&pal| {
                                                let resolved = resolve_palette(pal, &t, dom, acc);
                                                let (c1, c2, c3) = resolved.preview_hsla;
                                                let is_sel = cfg.palette == pal;
                                                let st_p = store_entity.clone();
                                                div()
                                                    .id(("vp-pal", pal as usize))
                                                    .flex_1()
                                                    .p_2()
                                                    .rounded(px(9.0))
                                                    .bg(if is_sel { c1.opacity(0.18) } else { card_bg })
                                                    .border_1()
                                                    .border_color(if is_sel { c1.opacity(0.92) } else { border_dim })
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(card_hover))
                                                    .on_click(move |_, _, cx| {
                                                        st_p.update(cx, |s, cx| s.set_viz_palette(pal, cx));
                                                    })
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .h(px(12.0))
                                                            .rounded(px(99.0))
                                                            .bg(linear_gradient(
                                                                90.0,
                                                                linear_color_stop(c1, 0.0),
                                                                linear_color_stop(c3, 1.0),
                                                            ))
                                                            .border_1()
                                                            .border_color(c2.opacity(0.55)),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .font_semibold()
                                                            .text_size(px(11.0))
                                                            .text_color(ink_primary)
                                                            .child(pal.label(vi)),
                                                    )
                                            }))
                                        }),
                                )),
                        )
                        // Shader/DSP Parameter Sliders
                        .child(
                            div()
                                .p_3()
                                .rounded(px(10.0))
                                .bg(card_bg)
                                .border_1()
                                .border_color(border_dim)
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .font_bold()
                                        .text_color(ink_muted)
                                        .child(if vi {
                                            "TINH CHỈNH SHADER / VJ & PHẢN HỒI FFT"
                                        } else {
                                            "SHADER / VJ & FFT RESPONSE TUNING"
                                        }),
                                )
                                .child(tuning_slider_row(
                                    "sens",
                                    if vi { "Độ nhạy FFT (Sensitivity)" } else { "FFT Sensitivity" },
                                    format!("{:.2}x", cfg.sensitivity),
                                    (cfg.sensitivity - 0.5) / 1.5,
                                    p1,
                                    p3,
                                    ink_secondary,
                                    move |cx| {
                                        st_sens_m.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.sensitivity -= 0.15, cx);
                                        });
                                    },
                                    move |cx| {
                                        st_sens_p.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.sensitivity += 0.15, cx);
                                        });
                                    },
                                ))
                                .child(tuning_slider_row(
                                    "smooth",
                                    if vi { "Độ mượt quán tính (Smoothing)" } else { "Ballistic Smoothing" },
                                    format!("{}%", (cfg.smoothing * 100.0).round() as i32),
                                    (cfg.smoothing - 0.25) / 0.65,
                                    p1,
                                    p3,
                                    ink_secondary,
                                    move |cx| {
                                        st_sm_m.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.smoothing -= 0.08, cx);
                                        });
                                    },
                                    move |cx| {
                                        st_sm_p.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.smoothing += 0.08, cx);
                                        });
                                    },
                                ))
                                .child(tuning_slider_row(
                                    "bloom",
                                    if vi { "Cường độ phát sáng (HDR Bloom)" } else { "HDR Bloom Intensity" },
                                    format!("{}%", (cfg.bloom_intensity * 100.0).round() as i32),
                                    cfg.bloom_intensity / 1.5,
                                    p1,
                                    p3,
                                    ink_secondary,
                                    move |cx| {
                                        st_bl_m.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.bloom_intensity -= 0.15, cx);
                                        });
                                    },
                                    move |cx| {
                                        st_bl_p.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.bloom_intensity += 0.15, cx);
                                        });
                                    },
                                ))
                                .child(tuning_slider_row(
                                    "trail",
                                    if vi { "Hậu ảnh kéo dài (Feedback Trails)" } else { "Motion Trail Persistence" },
                                    format!("{}%", (cfg.trail_persistence * 100.0).round() as i32),
                                    cfg.trail_persistence / 0.92,
                                    p1,
                                    p3,
                                    ink_secondary,
                                    move |cx| {
                                        st_tr_m.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.trail_persistence -= 0.12, cx);
                                        });
                                    },
                                    move |cx| {
                                        st_tr_p.update(cx, |s, cx| {
                                            s.update_viz_config(|c| c.trail_persistence += 0.12, cx);
                                        });
                                    },
                                ))
                                // Render Quality Row
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .pt_1()
                                        .border_t_1()
                                        .border_color(border_dim)
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(ink_secondary)
                                                .child(if vi { "Chất lượng khung hình" } else { "Render Resolution" }),
                                        )
                                        .child(div().flex().gap_1p5().children(
                                            VisualizerQuality::ALL.into_iter().enumerate().map(|(i, q)| {
                                                let st_q = store_entity.clone();
                                                let mut b = Button::new(("vp-qual", i))
                                                    .xsmall()
                                                    .label(q.label(vi));
                                                if cfg.quality == q {
                                                    b = b.primary();
                                                }
                                                b.on_click(move |_, _, cx| {
                                                    st_q.update(cx, |s, cx| {
                                                        s.update_viz_config(|c| c.quality = q, cx);
                                                    });
                                                })
                                            }),
                                        )),
                                ),
                        )
                        .into_any_element()
                })
                // Footer: Shortcut legend + Reset to defaults
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt_1()
                        .border_t_1()
                        .border_color(border_dim)
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(ink_muted)
                                .child(if vi {
                                    "Phím tắt: [V] Đổi kiểu · [F] Full Stage · [L] Lời nổi · [Esc] Đóng"
                                } else {
                                    "Shortcuts: [V] Cycle Style · [F] Full Stage · [L] Overlay Lyrics · [Esc] Close"
                                }),
                        )
                        .child(
                            Button::new("vp-reset")
                                .xsmall()
                                .label(if vi { "Đặt lại mặc định" } else { "Reset Defaults" })
                                .on_click(move |_, _, cx| {
                                    st_reset.update(cx, |s, cx| s.reset_viz_config(cx));
                                }),
                        ),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn tuning_slider_row(
    id: &'static str,
    label: &'static str,
    value_str: String,
    ratio: f32,
    c1: Hsla,
    c3: Hsla,
    ink_secondary: Hsla,
    on_dec: impl Fn(&mut App) + 'static,
    on_inc: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let ratio = ratio.clamp(0.0, 1.0);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .w(px(210.0))
                .text_size(px(11.0))
                .text_color(ink_secondary)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .h(px(6.0))
                .rounded(px(99.0))
                .bg(hex_hsla(0x1E293B, 0.90))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(ratio))
                        .rounded(px(99.0))
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(c1, 0.0),
                            linear_color_stop(c3, 1.0),
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Button::new((id, 1usize))
                        .xsmall()
                        .compact()
                        .label("-")
                        .on_click(move |_, _, cx| on_dec(cx)),
                )
                .child(
                    div()
                        .w(px(46.0))
                        .text_center()
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(hex_hsla(0xF8FAFC, 0.95))
                        .child(value_str),
                )
                .child(
                    Button::new((id, 2usize))
                        .xsmall()
                        .compact()
                        .label("+")
                        .on_click(move |_, _, cx| on_inc(cx)),
                ),
        )
}

/// Draws a distinctive procedural mini preview glyph for each of the 12 styles in the active palette.
fn render_style_mini_preview(
    style: VisualizerStyle,
    c1: Hsla,
    c2: Hsla,
    c3: Hsla,
) -> impl IntoElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            if w < 10.0 || h < 10.0 {
                return;
            }
            let cx = ox + w * 0.5;
            let cy = oy + h * 0.5;

            match style {
                VisualizerStyle::PrismBars => {
                    let heights = [0.35, 0.68, 0.92, 0.78, 0.54, 0.85, 0.62, 0.48, 0.72, 0.38, 0.55, 0.30];
                    let n = heights.len();
                    let gap = 3.0;
                    let bw = ((w - 12.0 - gap * (n - 1) as f32) / n as f32).max(2.0);
                    for (i, &bh_r) in heights.iter().enumerate() {
                        let bh = (h * 0.76 * bh_r).max(3.0);
                        let x = ox + 6.0 + i as f32 * (bw + gap);
                        let col = if i < n / 2 { c1 } else { c3 };
                        window.paint_quad(
                            fill(Bounds::new(point(px(x), px(oy + h - 4.0 - bh)), size(px(bw), px(bh))), col)
                                .corner_radii(px(1.5)),
                        );
                        window.paint_quad(fill(
                            Bounds::new(point(px(x), px(oy + h - 7.0 - bh)), size(px(bw), px(1.5))),
                            hex_hsla(0xFFFFFF, 0.9),
                        ));
                    }
                }
                VisualizerStyle::MirrorPulse => {
                    let heights = [0.22, 0.42, 0.64, 0.88, 0.96, 0.72, 0.92, 0.84, 0.58, 0.38, 0.24];
                    let n = heights.len();
                    let gap = 3.0;
                    let bw = ((w - 14.0 - gap * (n - 1) as f32) / n as f32).max(2.0);
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox + 4.0), px(cy - 0.5)), size(px(w - 8.0), px(1.0))),
                        c2.opacity(0.6),
                    ));
                    for (i, &hr) in heights.iter().enumerate() {
                        let hh = (h * 0.42 * hr).max(2.0);
                        let x = ox + 7.0 + i as f32 * (bw + gap);
                        let col = if (i as f32 - 5.0).abs() < 2.5 { c1 } else { c3 };
                        window.paint_quad(
                            fill(Bounds::new(point(px(x), px(cy - hh)), size(px(bw), px(hh * 2.0))), col)
                                .corner_radii(px(bw * 0.5)),
                        );
                    }
                }
                VisualizerStyle::LedMatrix => {
                    let cols = 10usize;
                    let rows = 5usize;
                    let levels = [2, 4, 5, 3, 4, 5, 3, 2, 4, 2];
                    let cw = (w - 16.0 - (cols - 1) as f32 * 2.5) / cols as f32;
                    let ch = (h - 8.0 - (rows - 1) as f32 * 2.0) / rows as f32;
                    for (c, &lvl) in levels.iter().enumerate().take(cols) {
                        for r in 0..rows {
                            let x = ox + 8.0 + c as f32 * (cw + 2.5);
                            let y = oy + h - 4.0 - (r as f32 + 1.0) * ch - r as f32 * 2.0;
                            let col = if r < lvl {
                                if r == 4 { c3 } else if r >= 2 { c2 } else { c1 }
                            } else {
                                hex_hsla(0xFFFFFF, 0.08)
                            };
                            window.paint_quad(
                                fill(Bounds::new(point(px(x), px(y)), size(px(cw), px(ch))), col)
                                    .corner_radii(px(1.0)),
                            );
                        }
                    }
                }
                VisualizerStyle::AuroraSilk => {
                    for (layer, col) in [(0, c1.opacity(0.65)), (1, c2.opacity(0.55)), (2, c3.opacity(0.45))] {
                        let mut pb = PathBuilder::fill();
                        pb.move_to(point(px(ox), px(oy + h)));
                        let steps = 16usize;
                        for s in 0..=steps {
                            let u = s as f32 / steps as f32;
                            let y = oy + h * (0.28 + layer as f32 * 0.16)
                                + (u * std::f32::consts::TAU * 1.4 + layer as f32 * 1.2).sin() * h * 0.20;
                            pb.line_to(point(px(ox + u * w), px(y)));
                        }
                        pb.line_to(point(px(ox + w), px(oy + h)));
                        pb.close();
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, col);
                        }
                    }
                }
                VisualizerStyle::LiquidWave => {
                    for (phase, col) in [(0.0f32, c1), (0.8, c2), (1.7, c3)] {
                        let mut pb = PathBuilder::stroke(px(1.8));
                        let steps = 28usize;
                        for s in 0..=steps {
                            let u = s as f32 / steps as f32;
                            let env = (u * std::f32::consts::PI).sin();
                            let y = cy + (u * std::f32::consts::TAU * 2.5 + phase).sin() * h * 0.34 * env;
                            let pt = point(px(ox + u * w), px(y));
                            if s == 0 {
                                pb.move_to(pt);
                            } else {
                                pb.line_to(pt);
                            }
                        }
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, col);
                        }
                    }
                }
                VisualizerStyle::PlasmaFlame => {
                    let cols = 16usize;
                    let cw = w / cols as f32;
                    for i in 0..cols {
                        let u = i as f32 / (cols - 1) as f32;
                        let center = 1.0 - (u - 0.5).abs() * 1.6;
                        let fh = h * (0.28 + center.max(0.1) * 0.62 * ((i * 7 % 5) as f32 * 0.14 + 0.5));
                        let col = if center > 0.5 { c1 } else { c2 };
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(ox + i as f32 * cw), px(oy + h - fh)), size(px(cw + 1.0), px(fh))),
                                col.opacity(0.65),
                            )
                            .corner_radii(px(cw * 0.5)),
                        );
                    }
                }
                VisualizerStyle::SolarHalo => {
                    let r0 = h * 0.22;
                    window.paint_quad(
                        fill(Bounds::new(point(px(cx - r0), px(cy - r0)), size(px(r0 * 2.0), px(r0 * 2.0))), c1.opacity(0.45))
                            .corner_radii(px(r0)),
                    );
                    let rays = 18usize;
                    let mut pb = PathBuilder::stroke(px(1.5));
                    for i in 0..rays {
                        let a = i as f32 / rays as f32 * std::f32::consts::TAU;
                        let len = r0 + h * (0.14 + (i % 3) as f32 * 0.08);
                        pb.move_to(point(px(cx + a.cos() * r0), px(cy + a.sin() * r0)));
                        pb.line_to(point(px(cx + a.cos() * len), px(cy + a.sin() * len)));
                    }
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, c2);
                    }
                }
                VisualizerStyle::VinylBloom => {
                    let r = h * 0.36;
                    let rays = 20usize;
                    let mut pb = PathBuilder::stroke(px(1.2));
                    for i in 0..rays {
                        let a = i as f32 / rays as f32 * std::f32::consts::TAU;
                        let len = r + 3.0 + (i % 4) as f32 * 2.2;
                        pb.move_to(point(px(cx + a.cos() * r), px(cy + a.sin() * r)));
                        pb.line_to(point(px(cx + a.cos() * len), px(cy + a.sin() * len)));
                    }
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, c3);
                    }
                    window.paint_quad(
                        fill(Bounds::new(point(px(cx - r), px(cy - r)), size(px(r * 2.0), px(r * 2.0))), hex_hsla(0x0F172A, 1.0))
                            .corner_radii(px(r)),
                    );
                    let lr = r * 0.62;
                    window.paint_quad(
                        fill(Bounds::new(point(px(cx - lr), px(cy - lr)), size(px(lr * 2.0), px(lr * 2.0))), c1)
                            .corner_radii(px(lr)),
                    );
                    let sr = r * 0.18;
                    window.paint_quad(
                        fill(Bounds::new(point(px(cx - sr), px(cy - sr)), size(px(sr * 2.0), px(sr * 2.0))), hex_hsla(0x050812, 1.0))
                            .corner_radii(px(sr)),
                    );
                }
                VisualizerStyle::OrbitalRings => {
                    for (idx, col) in [(0, c1), (1, c2), (2, c3)] {
                        let mut pb = PathBuilder::stroke(px(1.5));
                        let rx = h * (0.28 + idx as f32 * 0.14);
                        let ry = rx * 0.55;
                        let rot = idx as f32 * 0.72;
                        let segs = 20usize;
                        for s in 0..=segs {
                            let a = s as f32 / segs as f32 * std::f32::consts::TAU;
                            let lx = a.cos() * rx;
                            let ly = a.sin() * ry;
                            let px_x = cx + lx * rot.cos() - ly * rot.sin();
                            let px_y = cy + lx * rot.sin() + ly * rot.cos();
                            if s == 0 {
                                pb.move_to(point(px(px_x), px(px_y)));
                            } else {
                                pb.line_to(point(px(px_x), px(px_y)));
                            }
                        }
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, col);
                        }
                    }
                }
                VisualizerStyle::NebulaParticles => {
                    let pts = [
                        (0.18, 0.30, 3.5, c1),
                        (0.32, 0.65, 4.0, c2),
                        (0.48, 0.28, 5.0, c3),
                        (0.64, 0.55, 4.2, c1),
                        (0.80, 0.32, 3.8, c2),
                        (0.72, 0.76, 3.2, c3),
                    ];
                    let mut pb = PathBuilder::stroke(px(1.0));
                    for i in 0..pts.len() - 1 {
                        pb.move_to(point(px(ox + pts[i].0 * w), px(oy + pts[i].1 * h)));
                        pb.line_to(point(px(ox + pts[i + 1].0 * w), px(oy + pts[i + 1].1 * h)));
                    }
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, c2.opacity(0.45));
                    }
                    for (ux, uy, sz, col) in pts {
                        window.paint_quad(
                            fill(
                                Bounds::new(point(px(ox + ux * w - sz * 0.5), px(oy + uy * h - sz * 0.5)), size(px(sz), px(sz))),
                                col,
                            )
                            .corner_radii(px(sz * 0.5)),
                        );
                    }
                }
                VisualizerStyle::HyperTunnel => {
                    for (ring, col) in [(0.18f32, c3), (0.36, c2), (0.58, c1), (0.84, c2.opacity(0.75))] {
                        let mut pb = PathBuilder::stroke(px(1.4));
                        let rx = w * 0.44 * ring;
                        let ry = h * 0.46 * ring;
                        let sides = 6usize;
                        for s in 0..=sides {
                            let a = s as f32 / sides as f32 * std::f32::consts::TAU + ring * 0.4;
                            let pt = point(px(cx + a.cos() * rx), px(cy + a.sin() * ry));
                            if s == 0 {
                                pb.move_to(pt);
                            } else {
                                pb.line_to(pt);
                            }
                        }
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, col);
                        }
                    }
                }
                VisualizerStyle::CyberTerrain => {
                    let hor = oy + h * 0.36;
                    // Horizon sun + grid
                    window.paint_quad(
                        fill(Bounds::new(point(px(cx - 7.0), px(hor - 8.0)), size(px(14.0), px(14.0))), c1.opacity(0.75))
                            .corner_radii(px(7.0)),
                    );
                    let mut pb = PathBuilder::stroke(px(1.2));
                    // Perspective radiating lines
                    for k in -3..=3 {
                        pb.move_to(point(px(cx + k as f32 * 4.0), px(hor)));
                        pb.line_to(point(px(cx + k as f32 * (w * 0.22)), px(oy + h)));
                    }
                    // Mountain ridge rows
                    for r in 0..4 {
                        let ry = hor + (r as f32 + 0.5) * (h * 0.16);
                        pb.move_to(point(px(ox), px(ry - 5.0)));
                        pb.line_to(point(px(ox + w * 0.28), px(ry - 7.0)));
                        pb.line_to(point(px(cx), px(ry)));
                        pb.line_to(point(px(ox + w * 0.72), px(ry - 7.0)));
                        pb.line_to(point(px(ox + w), px(ry - 5.0)));
                    }
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, c3);
                    }
                }
                VisualizerStyle::Off => {}
            }
        },
    )
    .size_full()
}
