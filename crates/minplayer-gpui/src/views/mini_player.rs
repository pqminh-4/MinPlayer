//! Standalone Floating `MiniPlayerView` window sharing `Entity<PlayerStore>` live at 60 FPS
//! with an independent zero-VRAM-leak `mini_viz_surface` HDR Shader/VJ renderer.

use crate::state::{PlayerStore, format_ms};
use crate::visualizer::render_visualizer_canvas;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, aether_pill, aether_progress_bar, aether_titlebar, set_window_topmost,
    specular_top_rim,
    fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI},
    gpui_kit::{
        Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Window, div, px,
        component::StyledExt,
    },
    theme::hex_hsla,
};

pub struct MiniPlayerView {
    store: Entity<PlayerStore>,
    _sub: Subscription,
}

impl MiniPlayerView {
    pub fn new(store: Entity<PlayerStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let topmost = store.read(cx).mini_topmost;
        set_window_topmost(window, topmost);
        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        Self { store, _sub: sub }
    }
}

impl Render for MiniPlayerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let t = s.theme();
        let vi = s.is_vi;
        let title = s
            .current_item
            .as_ref()
            .map(|i| i.title.clone())
            .unwrap_or_else(|| "Đêm Cực Quang (Live)".into());
        let artist = s
            .current_item
            .as_ref()
            .and_then(|i| i.artist.clone())
            .unwrap_or_else(|| "MinStudio Acoustic · FLAC 96kHz".into());
        let dur = s
            .current_item
            .as_ref()
            .map(|i| i.duration_ms)
            .unwrap_or(278_000)
            .max(1);
        let ratio = (s.position_ms as f32 / dur as f32).clamp(0.0, 1.0);
        let active_lrc = s
            .active_lyric_index()
            .and_then(|idx| s.lrc_lines.get(idx))
            .map(|l| l.text.clone())
            .unwrap_or_else(|| "♪ Giữ trọn từng nốt nhạc trong không gian cực quang xanh".into());
        let is_playing = s.is_playing;
        let topmost = s.mini_topmost;
        let style_label = s.viz_config.style.label(vi);
        let mini_surface = s.mini_viz_surface.clone();
        let pos_str = format!("{} / {}", format_ms(s.position_ms), format_ms(dur));

        let st_pin = self.store.clone();
        let st_prev = self.store.clone();
        let st_play = self.store.clone();
        let st_next = self.store.clone();
        let st_viz_p = self.store.clone();
        let st_viz_n = self.store.clone();

        div()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .child(specular_top_rim(&t))
            .child(aether_titlebar(
                &t,
                "MinPlayer",
                "Mini Deck",
                div(),
                Button::new("mini-pin")
                    .label(if topmost { "Đã ghim" } else { "Ghim" })
                    .on_click(move |_, win, cx| {
                        st_pin.update(cx, |store, cx| {
                            store.mini_topmost = !store.mini_topmost;
                            set_window_topmost(win, store.mini_topmost);
                            cx.notify();
                        });
                    }),
            ))
            .child(
                div()
                    .flex_1()
                    .p_3()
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
                                    .flex()
                                    .flex_col()
                                    .child(div().font_family(FONT_DISPLAY).font_bold().text_sm().child(title))
                                    .child(div().text_xs().text_color(t.text_secondary).child(artist)),
                            )
                            .child(aether_pill(&t, style_label, PillTone::Accent)),
                    )
                    .child(
                        div()
                            .h(px(74.0))
                            .w_full()
                            .rounded(px(9.0))
                            .bg(hex_hsla(0x050812, 1.0))
                            .border_1()
                            .border_color(t.accent_border.opacity(0.65))
                            .overflow_hidden()
                            .child(render_visualizer_canvas(mini_surface, 9.0)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(FONT_DISPLAY)
                            .font_semibold()
                            .text_color(t.accent_text)
                            .child(active_lrc),
                    )
                    .child(aether_progress_bar(&t, ratio, 5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .child(pos_str),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(Button::new("m-prev").xsmall().label("◀◀").on_click(
                                        move |_, _, cx| {
                                            st_prev.update(cx, |s, cx| s.prev_track(cx));
                                        },
                                    ))
                                    .child(
                                        Button::new("m-play")
                                            .xsmall()
                                            .primary()
                                            .label(if is_playing { "❚❚" } else { "▶" })
                                            .on_click(move |_, _, cx| {
                                                st_play.update(cx, |s, cx| s.toggle_play_pause(cx));
                                            }),
                                    )
                                    .child(Button::new("m-next").xsmall().label("▶▶").on_click(
                                        move |_, _, cx| {
                                            st_next.update(cx, |s, cx| s.next_track(cx));
                                        },
                                    ))
                                    .child(Button::new("m-viz-p").xsmall().compact().label("‹").on_click(
                                        move |_, _, cx| {
                                            st_viz_p.update(cx, |s, cx| s.cycle_viz_style(false, cx));
                                        },
                                    ))
                                    .child(Button::new("m-viz-n").xsmall().compact().label("›").on_click(
                                        move |_, _, cx| {
                                            st_viz_n.update(cx, |s, cx| s.cycle_viz_style(true, cx));
                                        },
                                    )),
                            ),
                    ),
            )
    }
}
