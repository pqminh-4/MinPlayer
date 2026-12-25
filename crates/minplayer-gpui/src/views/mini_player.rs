//! Standalone Floating `MiniPlayerView` window sharing `Entity<PlayerStore>` live at 60 FPS
//! with an independent zero-VRAM-leak `mini_viz_surface` HDR Shader/VJ renderer and clean lifecycle teardown.

use crate::state::{PlayerStore, format_ms};
use crate::views::controls::{interactive_horizontal_bar, interactive_seek_bar};
use crate::visualizer::render_visualizer_canvas;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    AppId, PillTone, aether_pill, aether_titlebar, app_logo, apply_window_backdrop,
    set_window_topmost, specular_top_rim,
    fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI},
    gpui_kit::{
        Context, Entity, IntoElement, ObjectFit, ParentElement, Render, Styled, StyledImage,
        Subscription, Window, div, img, px,
        component::StyledExt,
    },
    theme::hex_hsla,
};

pub struct MiniPlayerView {
    store: Entity<PlayerStore>,
    last_backdrop_rev: u64,
    _sub: Subscription,
    _release_sub: Subscription,
}

impl MiniPlayerView {
    pub fn new(store: Entity<PlayerStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (topmost, mode, pref, rev) = {
            let s = store.read(cx);
            (s.mini_topmost, s.theme_mode, s.backdrop_pref, s.backdrop_revision)
        };
        let _ = apply_window_backdrop(mode, pref, window);
        set_window_topmost(window, topmost);
        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        let release_sub = cx.on_release(|view: &mut Self, cx| {
            view.store.update(cx, |s, cx| {
                s.mini_player_open = false;
                cx.notify();
            });
        });
        Self {
            store,
            last_backdrop_rev: rev,
            _sub: sub,
            _release_sub: release_sub,
        }
    }
}

impl Render for MiniPlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (mode, pref, rev) = {
            let s = self.store.read(cx);
            (s.theme_mode, s.backdrop_pref, s.backdrop_revision)
        };
        if rev != self.last_backdrop_rev {
            self.last_backdrop_rev = rev;
            let _ = apply_window_backdrop(mode, pref, window);
        }
        let s = self.store.read(cx);
        let t = s.theme();
        let vi = s.is_vi;
        let has_item = s.current_item.is_some();
        let title = s
            .current_item
            .as_ref()
            .map(|i| i.title.clone())
            .unwrap_or_else(|| {
                if vi {
                    "Chưa có bài đang phát".into()
                } else {
                    "Nothing Playing".into()
                }
            });
        let artist = s
            .current_item
            .as_ref()
            .map(|i| {
                i.artist
                    .clone()
                    .or_else(|| i.album.clone())
                    .unwrap_or_else(|| i.media_type.to_uppercase())
            })
            .unwrap_or_else(|| {
                if vi {
                    "Chọn tệp từ Thư viện để bắt đầu".into()
                } else {
                    "Select a track from Library to start".into()
                }
            });
        let dur = s.current_item.as_ref().map(|i| i.duration_ms).unwrap_or(0);
        let ratio = if dur > 0 {
            (s.position_ms as f32 / dur as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let active_lrc = s
            .active_lyric_index()
            .and_then(|idx| s.lrc_lines.get(idx))
            .map(|l| l.text.clone())
            .unwrap_or_else(|| {
                if !has_item {
                    if vi {
                        "MinPlayer Mini-Deck sẵn sàng".into()
                    } else {
                        "MinPlayer Mini-Deck Ready".into()
                    }
                } else if s.lyrics_source == "loading" {
                    if vi {
                        "Đang tìm lời bài hát...".into()
                    } else {
                        "Looking up lyrics...".into()
                    }
                } else if vi {
                    "Không có lời đồng bộ cho bài này".into()
                } else {
                    "No synced lyrics available".into()
                }
            });
        let is_playing = s.is_playing;
        let muted = s.muted;
        let eff_vol = if muted { 0.0 } else { s.volume };
        let art = s.current_art.clone();
        let ab_active = s.ab_loop_a_ms.is_some() || s.ab_loop_b_ms.is_some();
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
        let st_seek_commit = self.store.clone();
        let st_seek_scrub = self.store.clone();
        let st_mute = self.store.clone();
        let st_vol = self.store.clone();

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
                    .label(if topmost {
                        if vi { "Đã ghim" } else { "Pinned" }
                    } else if vi {
                        "Ghim"
                    } else {
                        "Pin"
                    })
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
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(if let Some(a) = art {
                                        img(a)
                                            .w(px(36.0))
                                            .h(px(36.0))
                                            .rounded(px(7.0))
                                            .object_fit(ObjectFit::Cover)
                                            .flex_shrink_0()
                                            .into_any_element()
                                    } else {
                                        div()
                                            .w(px(36.0))
                                            .h(px(36.0))
                                            .rounded(px(7.0))
                                            .bg(t.inset_bg)
                                            .border_1()
                                            .border_color(t.divider)
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(app_logo(AppId::MinPlayer, 20.0))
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
                                                    .font_family(FONT_DISPLAY)
                                                    .font_bold()
                                                    .text_sm()
                                                    .truncate()
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(t.text_secondary)
                                                    .truncate()
                                                    .child(artist),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(if ab_active {
                                        aether_pill(&t, "A-B", PillTone::Ok).into_any_element()
                                    } else {
                                        div().into_any_element()
                                    })
                                    .child(aether_pill(&t, style_label, PillTone::Accent)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(68.0))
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
                            .truncate()
                            .child(active_lrc),
                    )
                    .child(interactive_seek_bar(
                        201,
                        &t,
                        ratio,
                        5.0,
                        14.0,
                        move |r, cx| {
                            if dur > 0 {
                                let target = (r as f64 * dur as f64).round() as i64;
                                st_seek_commit.update(cx, |s, cx| s.seek_to(target, cx));
                            }
                        },
                        move |r, cx| {
                            if dur > 0 {
                                let target = (r as f64 * dur as f64).round() as i64;
                                st_seek_scrub.update(cx, |s, cx| s.seek_scrub(target, cx));
                            }
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.0))
                                    .text_color(t.text_muted)
                                    .child(pos_str),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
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
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child({
                                        let mut b = Button::new("m-mute")
                                            .xsmall()
                                            .compact()
                                            .label(if muted || eff_vol < 0.01 {
                                                "🔇"
                                            } else {
                                                "🔊"
                                            });
                                        if muted {
                                            b = b.danger();
                                        }
                                        b.on_click(move |_, _, cx| {
                                            st_mute.update(cx, |s, cx| s.toggle_mute(cx));
                                        })
                                    })
                                    .child(div().w(px(54.0)).child(interactive_horizontal_bar(
                                        202,
                                        &t,
                                        (eff_vol / 2.0).clamp(0.0, 1.0),
                                        4.0,
                                        14.0,
                                        move |r, cx| {
                                            st_vol.update(cx, |s, cx| s.set_volume(r * 2.0, cx));
                                        },
                                    ))),
                            ),
                    ),
            )
    }
}
