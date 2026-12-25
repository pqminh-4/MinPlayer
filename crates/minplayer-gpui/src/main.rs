//! MinPlayer v4 — Pure Rust GPUI 0.3 Music Pro & Cinema Pro Suite (`crates/minplayer-gpui`)
//!
//! 100% Pure Rust GPUI 0.3 + `gpui-kit 1.1` · MinDesign v4 **Aether Studio Pro** (Borealis Emerald),
//! Official **MinLogo v2.0**, and 100% feature parity across all 7 pages, 8 Visualizer v2 modes × 6 palettes,
//! 10-Band Hi-Fi EQ, Cinema Pro multi-track SRT/ASS, LRCLIB Karaoke, M3U Streams & floating Mini-Player.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod state;
mod subtitle;
mod views;
mod visualizer;

use crate::state::{
    CompanionTab, PlayerStore, PlayerTab, RepeatMode, SleepTimerMode, format_ms,
};
use crate::views::{
    companion::{render_command_palette_modal, render_companion_panel, render_sleep_timer_modal},
    home_cinema::{render_cinema_view, render_home_view},
    mini_player::MiniPlayerView,
    music_library::{
        render_insights_view, render_music_stage_view, render_playlists_view, render_settings_view,
        render_streams_view,
    },
};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    PillTone, ThemeMode, aether_ambient_backdrop, aether_card, aether_nav_item, aether_pill,
    aether_progress_bar, aether_statusbar, aether_titlebar, aether_window_options,
    apply_gpui_theme, apply_window_backdrop, load_minstudio_fonts, popup_window_options,
    specular_top_rim,
    fonts::{FONT_MONO, FONT_UI},
    gpui_kit::{
        self, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
        ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
        Window, div, px, size,
        component::{
            StyledExt,
            input::InputState,
        },
    },
};
use std::time::Duration;

struct MinPlayerMainView {
    store: Entity<PlayerStore>,
    playlist_input: Entity<InputState>,
    m3u_input: Entity<InputState>,
    cmd_input: Entity<InputState>,
    _sub: Subscription,
}

impl MinPlayerMainView {
    fn new(store: Entity<PlayerStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        load_minstudio_fonts(cx);
        store.update(cx, |s, cx| {
            s.backdrop_status = apply_window_backdrop(s.theme_mode, s.backdrop_pref, window);
            let t = s.theme();
            apply_gpui_theme(&t, Some(window), cx);
        });

        let playlist_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx);
            st.set_value("", window, cx);
            st
        });
        let m3u_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx);
            st.set_value("#EXTINF:-1,MinStudio Lo-Fi Radio\nhttps://stream.example.com/live.m3u8", window, cx);
            st
        });
        let cmd_input = cx.new(|cx| InputState::new(window, cx));

        let sub = cx.observe(&store, |_, _, cx| cx.notify());

        // 60 FPS visualizer & timeline tick
        let store_tick = store.clone();
        cx.spawn_in(window, async move |_this, cx| {
            let mut sec_accum = 0i64;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                sec_accum += 16;
                let fire_sec = if sec_accum >= 1000 {
                    sec_accum -= 1000;
                    true
                } else {
                    false
                };
                let ok = cx.update(|_window, cx| {
                    store_tick.update(cx, |s, cx| {
                        s.tick_frame(16, cx);
                        if fire_sec {
                            s.tick_second(cx);
                        }
                    });
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            store,
            playlist_input,
            m3u_input,
            cmd_input,
            _sub: sub,
        }
    }

    fn open_mini_player(&self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        store.update(cx, |s, cx| {
            s.mini_player_open = true;
            cx.notify();
        });
        let bounds = Bounds::centered(None, size(px(450.0), px(280.0)), cx);
        let options = popup_window_options(Some("MinPlayer Mini-Deck".into()), bounds, false);
        gpui_kit::open_window(options, cx, move |win, cx| {
            cx.new(|cx| MiniPlayerView::new(store, win, cx))
        })
        .detach();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.modifiers.control && ev.keystroke.key == "k" {
            self.store.update(cx, |s, cx| {
                s.command_palette_open = !s.command_palette_open;
                cx.notify();
            });
            return;
        }
        if ev.keystroke.key == "escape" {
            self.store.update(cx, |s, cx| {
                if s.command_palette_open || s.sleep_modal_open || s.viz_picker_open {
                    s.command_palette_open = false;
                    s.sleep_modal_open = false;
                    s.viz_picker_open = false;
                } else if s.full_stage_mode {
                    s.full_stage_mode = false;
                }
                cx.notify();
            });
            return;
        }

        // Single-key visualizer shortcuts (only when no modal/text input page is active)
        let s = self.store.read(cx);
        let text_input_page = matches!(s.active_tab, PlayerTab::Playlists | PlayerTab::Streams);
        let modal_open = s.command_palette_open || s.sleep_modal_open;
        if modal_open || text_input_page || ev.keystroke.modifiers.control || ev.keystroke.modifiers.alt {
            return;
        }

        match ev.keystroke.key.as_str() {
            "v" => {
                let forward = !ev.keystroke.modifiers.shift;
                self.store.update(cx, |s, cx| s.cycle_viz_style(forward, cx));
            }
            "f" => {
                self.store.update(cx, |s, cx| {
                    s.full_stage_mode = !s.full_stage_mode;
                    cx.notify();
                });
            }
            "l" => {
                self.store.update(cx, |s, cx| {
                    if s.full_stage_mode {
                        s.update_viz_config(|c| c.full_stage_lyrics = !c.full_stage_lyrics, cx);
                    }
                });
            }
            _ => {}
        }
    }
}

impl Render for MinPlayerMainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let t = s.theme();
        let vi = s.is_vi;
        let active_tab = s.active_tab;
        let companion_open = s.companion_open && !s.full_stage_mode;
        let sleep_open = s.sleep_modal_open;
        let cmd_open = s.command_palette_open;
        let is_playing = s.is_playing;
        let shuffle = s.shuffle;
        let repeat = s.repeat;
        let vol_pct = (s.volume * 100.0).round() as i32;
        let sleep_label = match s.sleep_mode {
            SleepTimerMode::Off => if vi { "Ngủ".into() } else { "Sleep".into() },
            SleepTimerMode::Minutes(_) => {
                let mins = s.sleep_remaining_secs.div_ceil(60);
                if vi { format!("Ngủ: {mins}p") } else { format!("Sleep: {mins}m") }
            }
            SleepTimerMode::EndOfTrack => if vi { "Ngủ: Hết bài".into() } else { "Sleep: End".into() },
        };
        let dur_ms = s
            .current_item
            .as_ref()
            .map(|i| i.duration_ms)
            .unwrap_or(278_000)
            .max(1);
        let display_pos_ms = if s.current_item.is_none() && s.position_ms == 0 {
            134_000
        } else {
            s.position_ms
        };
        let ratio = (display_pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let pos_str = format_ms(display_pos_ms);
        let dur_str = format_ms(dur_ms);
        let fav = s.current_item.as_ref().is_some_and(|i| i.is_favorite);
        let toast = s.toast.clone();
        let item_count = s.media_items.len();
        let pl_count = s.playlists.len();
        let playlists_sidebar: Vec<_> = s.playlists.iter().take(4).cloned().collect();
        let q_count = s.queue.len();
        let vol = s.volume;
        let full_stage = s.full_stage_mode;
        let current_codec = s
            .current_item
            .as_ref()
            .and_then(|i| i.audio_codec.clone())
            .unwrap_or_else(|| "FLAC".into());
        let insights_badge = s
            .insights
            .as_ref()
            .filter(|d| d.total_duration_ms > 0)
            .map(|d| {
                let hrs = d.total_duration_ms / 3_600_000;
                if hrs > 0 {
                    format!("{hrs}h")
                } else {
                    format!("{}m", (d.total_duration_ms / 60_000).max(1))
                }
            })
            .unwrap_or_else(|| "42h".into());

        let st_tb_music = self.store.clone();
        let st_tb_cinema = self.store.clone();
        let st_cmd = self.store.clone();
        let st_stage = self.store.clone();
        let st_lang = self.store.clone();
        let st_eq = self.store.clone();
        let st_q = self.store.clone();
        let st_slp = self.store.clone();
        let st_fav = self.store.clone();
        let st_shuf = self.store.clone();
        let st_prev = self.store.clone();
        let st_play = self.store.clone();
        let st_next = self.store.clone();
        let st_rep = self.store.clone();
        let st_vm = self.store.clone();
        let st_vp = self.store.clone();
        let st_toast = self.store.clone();

        let center_page = match active_tab {
            PlayerTab::Home => render_home_view(&self.store, cx).into_any_element(),
            PlayerTab::Cinema => render_cinema_view(&self.store, cx).into_any_element(),
            PlayerTab::Music => render_music_stage_view(&self.store, cx).into_any_element(),
            PlayerTab::Playlists => {
                render_playlists_view(&self.store, &self.playlist_input, cx).into_any_element()
            }
            PlayerTab::Streams => {
                render_streams_view(&self.store, &self.m3u_input, cx).into_any_element()
            }
            PlayerTab::Insights => render_insights_view(&self.store, cx).into_any_element(),
            PlayerTab::Settings => render_settings_view(&self.store, cx).into_any_element(),
        };

        let repeat_btn_label = repeat.label(vi);

        div()
            .relative()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::on_key_down))
            // Lush Signature Aurora Ambient Glow Backdrop (FIRST child of .relative() root)
            .child(aether_ambient_backdrop(&t))
            // Top 1.5px Aether Studio Pro specular highlight
            .child(specular_top_rim(&t))
            // Titlebar matching Round 2 Demo (01-minplayer.png)
            .child(aether_titlebar(
                &t,
                "MinPlayer",
                "v4.0 GPUI",
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .pl_1()
                    .child({
                        let mut b = Button::new("tb-mode-music")
                            .small()
                            .label(if vi { "Âm nhạc · Sân khấu" } else { "Music · Stage" });
                        if active_tab == PlayerTab::Music {
                            b = b.primary().outline();
                        }
                        b.on_click(move |_, _, cx| {
                            st_tb_music.update(cx, |s, cx| {
                                s.active_tab = PlayerTab::Music;
                                cx.notify();
                            });
                        })
                    })
                    .child({
                        let mut b = Button::new("tb-mode-cinema").small().label("Cinema Pro");
                        if active_tab == PlayerTab::Cinema {
                            b = b.primary().outline();
                        }
                        b.on_click(move |_, _, cx| {
                            st_tb_cinema.update(cx, |s, cx| {
                                s.active_tab = PlayerTab::Cinema;
                                cx.notify();
                            });
                        })
                    }),
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    // Clickable Search Pill -> Command Palette (Ctrl+K)
                    .child(
                        div()
                            .id("tb-search-pill")
                            .h(px(23.0))
                            .px_2p5()
                            .rounded(px(6.5))
                            .bg(t.inset_bg)
                            .border_1()
                            .border_color(t.divider)
                            .hover(|s| s.border_color(t.accent_border))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .on_click(move |_, _, cx| {
                                st_cmd.update(cx, |s, cx| {
                                    s.command_palette_open = !s.command_palette_open;
                                    cx.notify();
                                });
                            })
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_muted)
                                    .child(if vi {
                                        "Tìm bài hát, phím, lệnh..."
                                    } else {
                                        "Search tracks, commands..."
                                    }),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py(px(0.5))
                                    .rounded(px(4.0))
                                    .bg(t.btn_bg)
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(t.text_secondary)
                                    .child("Ctrl+K"),
                            ),
                    )
                    .child({
                        let mut b = Button::new("tb-stage").small().label("Full Stage");
                        if full_stage {
                            b = b.primary().outline();
                        }
                        b.on_click(move |_, _, cx| {
                            st_stage.update(cx, |s, cx| {
                                s.full_stage_mode = !s.full_stage_mode;
                                cx.notify();
                            });
                        })
                    })
                    .child(
                        Button::new("tb-mini")
                            .small()
                            .label("Mini-Player")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_mini_player(cx);
                            })),
                    )
                    .child(
                        Button::new("tb-lang")
                            .small()
                            .compact()
                            .label(if vi { "VI" } else { "EN" })
                            .on_click(move |_, _, cx| {
                                st_lang.update(cx, |s, cx| {
                                    s.is_vi = !s.is_vi;
                                    cx.notify();
                                });
                            }),
                    ),
            ))
            // Main 3-Pane Body
            .child(
                div()
                    .flex_1()
                    .flex()
                    .overflow_hidden()
                    // Persistent Labeled Sidebar (7 Pages + Library & Playlists + Engine Footer)
                    .child(if full_stage {
                        div().into_any_element()
                    } else {
                        div()
                            .w(px(214.0))
                            .h_full()
                            .flex_shrink_0()
                            .bg(t.rail_bg)
                            .border_r_1()
                            .border_color(t.divider)
                            .p_2p5()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .text_size(px(9.5))
                                    .font_bold()
                                    .text_color(t.text_muted)
                                    .child(if vi { "KHÔNG GIAN CHÍNH (7 TRANG)" } else { "WORKSPACE (7 PAGES)" }),
                            )
                            .children(PlayerTab::ALL.into_iter().enumerate().map(|(i, tab)| {
                                let st = self.store.clone();
                                let badge = match tab {
                                    PlayerTab::Home => Some(SharedString::from(if item_count > 0 {
                                        format!("{item_count}")
                                    } else {
                                        "Home".into()
                                    })),
                                    PlayerTab::Cinema => Some(SharedString::from("4K")),
                                    PlayerTab::Music => Some(SharedString::from(current_codec.clone())),
                                    PlayerTab::Playlists => Some(SharedString::from(format!("{pl_count}"))),
                                    PlayerTab::Streams => Some(SharedString::from("Live")),
                                    PlayerTab::Insights => Some(SharedString::from(insights_badge.clone())),
                                    PlayerTab::Settings => Some(SharedString::from("v4.0")),
                                };
                                aether_nav_item(("nav-tab", i), &t, tab.label(vi), badge, active_tab == tab)
                                    .on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.active_tab = tab;
                                            cx.notify();
                                        });
                                    })
                            }))
                            // Lower Group: THƯ VIỆN & DANH SÁCH (Real SQLite playlists or 3 quick library shortcuts)
                            .child(
                                div()
                                    .px_2()
                                    .pt_3()
                                    .pb_1()
                                    .text_size(px(9.5))
                                    .font_bold()
                                    .text_color(t.text_muted)
                                    .child(if vi { "THƯ VIỆN & DANH SÁCH" } else { "LIBRARY & PLAYLISTS" }),
                            )
                            .child(if !playlists_sidebar.is_empty() {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .children(playlists_sidebar.into_iter().enumerate().map(|(i, pl)| {
                                        let st = self.store.clone();
                                        aether_nav_item(
                                            ("sb-pl", i),
                                            &t,
                                            pl.name,
                                            Some(SharedString::from(format!("{}", pl.item_ids.len()))),
                                            false,
                                        )
                                        .on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.active_tab = PlayerTab::Playlists;
                                                cx.notify();
                                            });
                                        })
                                    }))
                                    .into_any_element()
                            } else {
                                let shortcuts = [
                                    (
                                        "Borealis Acoustic Hi-Res",
                                        "28",
                                        PlayerTab::Music,
                                    ),
                                    (
                                        if vi { "Nhạc làm việc tập trung" } else { "Focus Work Mix" },
                                        "64",
                                        PlayerTab::Playlists,
                                    ),
                                    (
                                        if vi { "Phim 4K MKV" } else { "4K MKV Cinema" },
                                        "19",
                                        PlayerTab::Cinema,
                                    ),
                                ];
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .children(shortcuts.into_iter().enumerate().map(|(i, (lbl, cnt, target))| {
                                        let st = self.store.clone();
                                        aether_nav_item(
                                            ("sb-quick", i),
                                            &t,
                                            lbl,
                                            Some(SharedString::from(cnt)),
                                            false,
                                        )
                                        .on_click(move |_, _, cx| {
                                            st.update(cx, |s, cx| {
                                                s.active_tab = target;
                                                cx.notify();
                                            });
                                        })
                                    }))
                                    .into_any_element()
                            })
                            // Bottom Audio Engine Status Block
                            .child(
                                aether_card(&t)
                                    .mt_auto()
                                    .p_2p5()
                                    .gap_1()
                                    .bg(t.inset_bg)
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .text_size(px(10.5))
                                            .child(
                                                div()
                                                    .text_color(t.text_muted)
                                                    .child(if vi { "Động cơ âm thanh" } else { "Audio Engine" }),
                                            )
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .font_bold()
                                                    .text_color(t.ok)
                                                    .child("WASAPI"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .text_size(px(10.5))
                                            .child(div().text_color(t.text_muted).child("Pre-Fader DSP"))
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .font_bold()
                                                    .text_color(t.accent_text)
                                                    .child("96 kHz"),
                                            ),
                                    ),
                            )
                            .into_any_element()
                    })
                    // Center Stage + Integrated Transport Deck
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .bg(t.stage_bg)
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .overflow_hidden()
                            .child(div().flex_1().min_h_0().overflow_hidden().child(center_page))
                            // Persistent Bottom Transport Deck (matching 01-minplayer.png)
                            .child(
                                aether_card(&t)
                                    .p_2p5()
                                    .gap_2()
                                    .bg(t.titlebar_bg)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_secondary)
                                                    .child(pos_str),
                                            )
                                            .child(div().flex_1().child(aether_progress_bar(&t, ratio, 5.0)))
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_secondary)
                                                    .child(dur_str),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            // Left Transport Controls: EQ 10-Band, Chờ (n), Ngủ, SMTC, Fav
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child({
                                                        let mut b = Button::new("tr-eq")
                                                            .small()
                                                            .label("EQ 10-Band");
                                                        if companion_open && s.companion_tab == CompanionTab::Equalizer {
                                                            b = b.primary().outline();
                                                        }
                                                        b.on_click(move |_, _, cx| {
                                                            st_eq.update(cx, |s, cx| {
                                                                s.companion_open = !(s.companion_open
                                                                    && s.companion_tab == CompanionTab::Equalizer);
                                                                s.companion_tab = CompanionTab::Equalizer;
                                                                cx.notify();
                                                            });
                                                        })
                                                    })
                                                    .child({
                                                        let mut b = Button::new("tr-q")
                                                            .small()
                                                            .label(format!(
                                                                "{} ({q_count})",
                                                                if vi { "Chờ" } else { "Queue" }
                                                            ));
                                                        if companion_open && s.companion_tab == CompanionTab::Queue {
                                                            b = b.primary().outline();
                                                        }
                                                        b.on_click(move |_, _, cx| {
                                                            st_q.update(cx, |s, cx| {
                                                                s.companion_open = !(s.companion_open
                                                                    && s.companion_tab == CompanionTab::Queue);
                                                                s.companion_tab = CompanionTab::Queue;
                                                                cx.notify();
                                                            });
                                                        })
                                                    })
                                                    .child(
                                                        Button::new("tr-slp")
                                                            .small()
                                                            .label(sleep_label)
                                                            .on_click(move |_, _, cx| {
                                                                st_slp.update(cx, |s, cx| {
                                                                    s.sleep_modal_open = true;
                                                                    cx.notify();
                                                                });
                                                            }),
                                                    )
                                                    .child(aether_pill(&t, "SMTC", PillTone::Neutral))
                                                    .child({
                                                        let mut b = Button::new("tr-fav")
                                                            .small()
                                                            .compact()
                                                            .label(if fav { "★" } else { "☆" });
                                                        if fav {
                                                            b = b.primary().outline();
                                                        }
                                                        b.on_click(move |_, _, cx| {
                                                            st_fav.update(cx, |s, cx| s.toggle_favorite_current(cx));
                                                        })
                                                    }),
                                            )
                                            // Center Transport Controls: Trộn, ◀◀, Primary ▶ Phát / ⏸ Tạm dừng, ▶▶, Lặp
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child({
                                                        let mut b = Button::new("tr-shuf")
                                                            .small()
                                                            .label(if vi { "Trộn" } else { "Shuffle" });
                                                        if shuffle {
                                                            b = b.primary().outline();
                                                        }
                                                        b.on_click(move |_, _, cx| {
                                                            st_shuf.update(cx, |s, cx| {
                                                                s.shuffle = !s.shuffle;
                                                                cx.notify();
                                                            });
                                                        })
                                                    })
                                                    .child(Button::new("tr-prev").small().label("◀◀").on_click(
                                                        move |_, _, cx| {
                                                            st_prev.update(cx, |s, cx| s.prev_track(cx));
                                                        },
                                                    ))
                                                    .child(
                                                        Button::new("tr-play")
                                                            .primary()
                                                            .label(if is_playing {
                                                                if vi { "⏸ Tạm dừng" } else { "⏸ Pause" }
                                                            } else if vi {
                                                                "▶ Phát"
                                                            } else {
                                                                "▶ Play"
                                                            })
                                                            .on_click(move |_, _, cx| {
                                                                st_play.update(cx, |s, cx| s.toggle_play_pause(cx));
                                                            }),
                                                    )
                                                    .child(Button::new("tr-next").small().label("▶▶").on_click(
                                                        move |_, _, cx| {
                                                            st_next.update(cx, |s, cx| s.next_track(cx));
                                                        },
                                                    ))
                                                    .child({
                                                        let mut b = Button::new("tr-rep")
                                                            .small()
                                                            .label(repeat_btn_label);
                                                        if repeat != RepeatMode::Off {
                                                            b = b.primary().outline();
                                                        }
                                                        b.on_click(move |_, _, cx| {
                                                            st_rep.update(cx, |s, cx| {
                                                                s.repeat = s.repeat.next();
                                                                cx.notify();
                                                            });
                                                        })
                                                    }),
                                            )
                                            // Right Volume Readout + Slim Signature Gradient Bar
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .id("vol-m")
                                                            .cursor_pointer()
                                                            .font_family(FONT_MONO)
                                                            .text_size(px(11.0))
                                                            .text_color(t.text_muted)
                                                            .hover(|s| s.text_color(t.text_primary))
                                                            .on_click(move |_, _, cx| {
                                                                st_vm.update(cx, |s, cx| s.set_volume(s.volume - 0.1, cx));
                                                            })
                                                            .child("-"),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(FONT_MONO)
                                                            .text_size(px(11.0))
                                                            .text_color(t.text_secondary)
                                                            .child(format!("{vol_pct}%")),
                                                    )
                                                    .child(div().w(px(64.0)).child(aether_progress_bar(&t, vol, 4.5)))
                                                    .child(
                                                        div()
                                                            .id("vol-p")
                                                            .cursor_pointer()
                                                            .font_family(FONT_MONO)
                                                            .text_size(px(11.0))
                                                            .text_color(t.text_muted)
                                                            .hover(|s| s.text_color(t.text_primary))
                                                            .on_click(move |_, _, cx| {
                                                                st_vp.update(cx, |s, cx| s.set_volume(s.volume + 0.1, cx));
                                                            })
                                                            .child("+"),
                                                    ),
                                            ),
                                    ),
                            ),
                    )
                    // Right Companion Panel (EQ 10-Band + Up Next Queue)
                    .child(if companion_open {
                        render_companion_panel(&self.store, cx).into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            )
            // Status Telemetry Bar
            .child(aether_statusbar(
                &t,
                if vi {
                    "GPUI DirectX 11 · 120 FPS · Giải mã FFmpeg 7 Native · WASAPI 24-bit · LRCLIB Karaoke"
                } else {
                    "GPUI DirectX 11 · 120 FPS · FFmpeg 7 Native Decoder · WASAPI 24-bit · LRCLIB Karaoke"
                },
                format!("Ed25519 Updater · v4.0.0 · {}", s.theme_mode.short_label()),
            ))
            // Optional Toast Banner
            .child(if let Some((msg, is_err)) = toast {
                div()
                    .id("toast-banner")
                    .absolute()
                    .bottom(px(44.0))
                    .right(px(18.0))
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .bg(if is_err { t.danger_bg } else { t.ok_bg })
                    .border_1()
                    .border_color(if is_err { t.danger } else { t.ok })
                    .text_xs()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        st_toast.update(cx, |s, cx| {
                            s.toast = None;
                            cx.notify();
                        });
                    })
                    .child(msg)
                    .into_any_element()
            } else {
                div().into_any_element()
            })
            // Sleep Timer Modal
            .child(if sleep_open {
                render_sleep_timer_modal(&self.store, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            // Command Palette Modal (Ctrl+K)
            .child(if cmd_open {
                render_command_palette_modal(&self.store, &self.cmd_input, cx).into_any_element()
            } else {
                div().into_any_element()
            })
    }
}

fn run_smoke_test() {
    use minstudio_gpui::{AetherTheme, AppId, BackdropStatus, MoodId, app_logo_png_bytes};

    for mode in ThemeMode::ALL {
        let t = AetherTheme::resolve(AppId::MinPlayer, mode, None, BackdropStatus::Disabled);
        assert_eq!(t.app_id, AppId::MinPlayer);
        for mood in MoodId::ALL {
            let m = AetherTheme::resolve(AppId::MinPlayer, mode, Some(mood), BackdropStatus::Disabled);
            assert_eq!(m.app_id, AppId::MinPlayer);
        }
    }
    assert!(
        !app_logo_png_bytes(AppId::MinPlayer).is_empty(),
        "Embedded MinLogo v2.0 PNG for MinPlayer must be present"
    );
    assert!(
        minplayer_core::updater::decode_embedded_public_key().is_ok(),
        "Embedded Ed25519 updater public key must decode"
    );
    println!(
        "MinPlayer v{} Pure Rust GPUI smoke-test OK: AppId::MinPlayer (Borealis Emerald) x {} modes x {} moods + MinLogo v2.0 + Ed25519 updater.",
        env!("CARGO_PKG_VERSION"),
        ThemeMode::ALL.len(),
        MoodId::ALL.len(),
    );
}

fn main() {
    if std::env::args().any(|a| a == "--smoke-test") {
        run_smoke_test();
        return;
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let store = cx.new(|_| PlayerStore::new());
            let bounds = Bounds::centered(None, size(px(1320.0), px(840.0)), cx);
            let options = aether_window_options(
                "MinPlayer v4 · Aether Studio Pro",
                bounds,
                Some(size(px(980.0), px(640.0))),
                ThemeMode::VisionGlass,
            );
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MinPlayerMainView::new(store, window, cx))
            })
            .detach();
        });
}
