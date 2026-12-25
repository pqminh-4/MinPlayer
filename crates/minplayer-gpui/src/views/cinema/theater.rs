//! Cinema Pro Theater Stage — Unified Windowed & OS Fullscreen Experience:
//! - Minimalist IINA / Apple TV Floating Glass HUD (shared identically between Windowed & Fullscreen)
//! - Single Unified Timeline with Chapter Ticks, A-B Loop Span & Floating 16-Frame Hover Preview
//! - Direct Canvas Gestures (Click Play/Pause, Double-Click Fullscreen, Scroll Volume / Shift+Scroll Seek)
//! - Translucent Center OSD + Netflix-style Auto-Next Episode Countdown Card
//! - Dual Subtitles (Primary + Secondary) with Authentic Cinema Outline (No Box) or Glass Pill
//! - 4 Clean Floating Popovers (Audio, Subtitles, Picture 0ms Grading, Speed & A-B) + Episode/Chapter Drawer

use crate::engine::video_engine::{
    CinemaAspectRatio, CinemaQuality, PicturePreset, render_video_canvas,
};
use crate::state::{
    CinemaPopover, EqPreset, PlayerStore, SubtitlePosition, SubtitleRenderMode, format_ms,
};
use crate::views::cinema::timeline::render_cinema_timeline;
use crate::views::controls::interactive_horizontal_bar;
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::{
    AetherTheme, PillTone, aether_card, aether_pill, aether_progress_bar,
    fonts::{FONT_DISPLAY, FONT_MONO},
    gpui_kit::{
        App, Entity, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
        ScrollDelta, StatefulInteractiveElement, Styled, StyledImage, div, img, linear_color_stop,
        linear_gradient, px,
        component::{StyledExt, scroll::ScrollableElement},
    },
    theme::hex_hsla,
};

/// Renders crisp Cinema Outline text (4-directional dark edge shadow with ZERO opaque box covering the film)
/// or translucent Glass Pill text based on `SubtitleRenderMode`.
fn render_subtitle_line(
    text: String,
    font_size_px: f32,
    color_hex: u32,
    render_mode: SubtitleRenderMode,
    bg_opacity: f32,
    t: &AetherTheme,
) -> impl IntoElement {
    let fg = hex_hsla(color_hex, 0.99);
    match render_mode {
        SubtitleRenderMode::GlassPill => div()
            .max_w(px(860.0))
            .px_4()
            .py_1p5()
            .rounded(px(9.0))
            .bg(hex_hsla(0x03060E, bg_opacity))
            .border_1()
            .border_color(
                t.accent_border
                    .opacity((bg_opacity * 0.65).clamp(0.0, 0.65)),
            )
            .font_family(FONT_DISPLAY)
            .font_semibold()
            .text_size(px(font_size_px))
            .text_center()
            .text_color(fg)
            .child(text)
            .into_any_element(),
        SubtitleRenderMode::CinemaOutline => {
            let shadow = hex_hsla(0x020409, 0.94);
            let off = (font_size_px * 0.085).clamp(1.2, 2.4);
            div()
                .relative()
                .max_w(px(880.0))
                .px_3()
                .py(px(1.0))
                // 4-direction crisp cinema stroke shadow behind foreground text
                .child(
                    div()
                        .absolute()
                        .top(px(-off))
                        .left(px(-off))
                        .right(px(off))
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_size(px(font_size_px))
                        .text_center()
                        .text_color(shadow)
                        .child(text.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(off))
                        .left(px(off))
                        .right(px(-off))
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_size(px(font_size_px))
                        .text_center()
                        .text_color(shadow)
                        .child(text.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(-off))
                        .left(px(off))
                        .right(px(-off))
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_size(px(font_size_px))
                        .text_center()
                        .text_color(shadow)
                        .child(text.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(off))
                        .left(px(-off))
                        .right(px(off))
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_size(px(font_size_px))
                        .text_center()
                        .text_color(shadow)
                        .child(text.clone()),
                )
                // Main foreground text
                .child(
                    div()
                        .relative()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_size(px(font_size_px))
                        .text_center()
                        .text_color(fg)
                        .child(text),
                )
                .into_any_element()
        }
    }
}

pub fn render_cinema_theater(store_entity: &Entity<PlayerStore>, cx: &App) -> impl IntoElement {
    let store = store_entity.read(cx);
    let t = store.theme();
    let vi = store.is_vi;
    let current = store.current_item.clone();
    let is_video = current.as_ref().is_some_and(|i| i.media_type == "video");
    let is_stream = current.as_ref().is_some_and(|i| i.media_type == "stream");
    let title = current
        .as_ref()
        .map(|i| match (&i.series_name, i.season_number, i.episode_number) {
            (Some(sn), Some(s), Some(e)) => format!("{sn} · S{s:02}E{e:02} · {}", i.title),
            (Some(sn), None, Some(e)) => format!("{sn} · Ep {e:02} · {}", i.title),
            _ => i.title.clone(),
        })
        .unwrap_or_else(|| {
            if vi {
                "Phòng Chiếu Cinema Pro".into()
            } else {
                "Cinema Pro Theater".into()
            }
        });

    let active_chapter = store.active_chapter().cloned();
    let chapters = current
        .as_ref()
        .map(|i| i.chapters.clone())
        .unwrap_or_default();
    let series_eps = current
        .as_ref()
        .and_then(|i| i.series_name.as_deref())
        .map(|sn| store.series_episodes_sorted(sn))
        .unwrap_or_default();
    let has_prev_ep = current
        .as_ref()
        .is_some_and(|i| store.find_prev_episode(i).is_some());
    let has_next_ep = current
        .as_ref()
        .is_some_and(|i| store.find_next_episode(i).is_some());

    let audio_tracks = current
        .as_ref()
        .map(|i| i.audio_tracks.clone())
        .unwrap_or_default();
    let sub_tracks = current
        .as_ref()
        .map(|i| i.subtitle_tracks.clone())
        .unwrap_or_default();
    let cur_id = current.as_ref().map(|i| i.id.clone());
    let is_hdr = current.as_ref().is_some_and(|i| i.is_hdr());

    let duration_ms = current.as_ref().map(|i| i.duration_ms).unwrap_or(0);
    let pos_ms = store.position_ms;
    let ratio = if duration_ms > 0 {
        (pos_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ab_range = match (store.ab_loop_a_ms, store.ab_loop_b_ms) {
        (Some(a), Some(b)) if duration_ms > 0 && b > a => {
            Some((a as f32 / duration_ms as f32, b as f32 / duration_ms as f32))
        }
        _ => None,
    };
    let chapter_ratios: Vec<f32> = if duration_ms > 0 {
        chapters
            .iter()
            .map(|c| (c.start_ms as f32 / duration_ms as f32).clamp(0.0, 1.0))
            .collect()
    } else {
        Vec::new()
    };

    let video_active = store.video_engine.active;
    let video_surface = store.video_engine.surface.clone();
    let active_fps = store.video_engine.active_fps;
    let hdr_tonemap_active = store.video_engine.hdr_tonemap_active;
    let cinema_fs = store.cinema_fullscreen;
    let hud_visible = store.is_cinema_hud_visible();
    let popover = store.cinema_popover;
    let hover_ratio = store.cinema_hover_ratio;
    let sidebar_collapsed = store.cinema_sidebar_collapsed;
    let is_playing = store.is_playing;
    let muted = store.muted;
    let eff_vol = if muted { 0.0 } else { store.volume };
    let vol_pct = (eff_vol * 100.0).round() as i32;
    let show_remaining = store.cinema_show_remaining_time;

    let cinema_quality = store.cinema_quality;
    let cinema_aspect = store.cinema_aspect;
    let hdr_tonemap = store.cinema_hdr_tonemap;
    let picture = store.cinema_picture;
    let speed = store.playback_speed;
    let ab_a = store.ab_loop_a_ms;
    let ab_b = store.ab_loop_b_ms;
    let night_mode = store.night_mode;
    let eq_preset = store.eq_preset;
    let selected_audio = store.selected_audio_track;
    let audio_delay_ms = store.audio_delay_ms;
    let selected_sub = store.selected_subtitle_track;
    let secondary_sub = store.secondary_subtitle_track;
    let ext_sub_name = store.external_subtitle_name.clone();
    let sec_ext_sub_name = store.secondary_external_subtitle_name.clone();
    let burn_in = store.subtitle_burn_in;
    let sub_loading = store.subtitle_loading;
    let sub_offset = store.subtitle_offset_ms;
    let sub_style = store.subtitle_style;
    let primary_sub_text = store.current_subtitle_text();
    let secondary_sub_text = store.current_secondary_subtitle_text();
    let dual_sub_active = secondary_sub.is_some() || sec_ext_sub_name.is_some();

    let osd = store.cinema_osd.clone();
    let auto_next = store.cinema_auto_next.clone();
    let poster = store.cinema_poster.clone();
    let storyboard_thumbs = store.storyboard_thumbs.clone();

    let ink_light = hex_hsla(0xF8FAFC, 0.98);
    let ink_muted = hex_hsla(0xCBD5E1, 0.80);

    // Live tech spec badge
    let tech_badge = if video_active {
        format!(
            "{} · {:.0}fps",
            cinema_quality.short_badge(),
            active_fps.round()
        )
    } else if let Some(ref it) = current {
        it.resolution_badge().unwrap_or("Cinema").to_string()
    } else {
        "Cinema Pro".into()
    };

    // Hover storyboard preview selection
    let hover_preview = hover_ratio.filter(|_| duration_ms > 1_000).map(|hr| {
        let hover_ms = ((hr as f64) * (duration_ms as f64)).round() as i64;
        let thumb = storyboard_thumbs
            .iter()
            .min_by_key(|(ts, _)| (*ts - hover_ms).abs())
            .map(|(_, im)| im.clone());
        let ch_name = store.chapter_at_ms(hover_ms).map(|c| c.title.clone());
        (hr, hover_ms, thumb, ch_name)
    });

    // Time text (click to toggle elapsed vs -remaining)
    let time_display = if show_remaining && duration_ms > 0 {
        let rem = duration_ms.saturating_sub(pos_ms);
        format!("-{} / {}", format_ms(rem), format_ms(duration_ms))
    } else {
        format!("{} / {}", format_ms(pos_ms), format_ms(duration_ms))
    };

    // Subtitle overlay positioning (shifts upward gracefully when dock is visible)
    let sub_bottom_px = if hud_visible { 108.0 } else { 28.0 };
    let subtitle_layer = if primary_sub_text.is_some() || secondary_sub_text.is_some() {
        let mut container = div()
            .absolute()
            .left_0()
            .right_0()
            .px_8()
            .flex()
            .flex_col()
            .items_center()
            .gap_1();
        container = match sub_style.position {
            SubtitlePosition::Top => container.top(px(if hud_visible { 56.0 } else { 20.0 })),
            SubtitlePosition::LowerMid => container.bottom(px(sub_bottom_px + 54.0)),
            SubtitlePosition::Bottom => container.bottom(px(sub_bottom_px)),
        };
        container
            .children(secondary_sub_text.map(|sec| {
                render_subtitle_line(
                    sec,
                    (sub_style.font_size_px * 0.82).clamp(11.0, 24.0),
                    sub_style.secondary_color.hex(),
                    sub_style.render_mode,
                    sub_style.bg_opacity,
                    &t,
                )
            }))
            .children(primary_sub_text.map(|pri| {
                render_subtitle_line(
                    pri,
                    sub_style.font_size_px,
                    sub_style.color.hex(),
                    sub_style.render_mode,
                    sub_style.bg_opacity,
                    &t,
                )
            }))
            .into_any_element()
    } else if sub_loading {
        div()
            .absolute()
            .bottom(px(sub_bottom_px))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(aether_pill(
                &t,
                if vi {
                    "Đang trích xuất phụ đề nhúng..."
                } else {
                    "Extracting embedded subtitle..."
                },
                PillTone::Accent,
            ))
            .into_any_element()
    } else {
        div().into_any_element()
    };

    // Active Popover Panel (anchored cleanly right above the bottom dock)
    let popover_layer = match popover {
        CinemaPopover::None => div().into_any_element(),
        CinemaPopover::Audio => {
            let st_m = store_entity.clone();
            let st_z = store_entity.clone();
            let st_p = store_entity.clone();
            let st_night = store_entity.clone();
            aether_card(&t)
                .id("cin-pop-audio")
                .absolute()
                .bottom(px(98.0))
                .right(px(16.0))
                .w(px(330.0))
                .p_3()
                .gap_2()
                .bg(hex_hsla(0x070C18, 0.94))
                .border_color(t.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_xs()
                        .text_color(ink_light)
                        .child(if vi { "Rãnh Âm thanh & Đồng bộ" } else { "Audio Tracks & Sync" }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(if audio_tracks.is_empty() {
                            vec![
                                div()
                                    .text_xs()
                                    .text_color(ink_muted)
                                    .child(if vi { "Âm thanh mặc định" } else { "Default Audio" })
                                    .into_any_element(),
                            ]
                        } else {
                            audio_tracks
                                .into_iter()
                                .enumerate()
                                .map(|(i, tr)| {
                                    let st = store_entity.clone();
                                    let ch = match tr.channels {
                                        Some(6) => " · 5.1",
                                        Some(8) => " · 7.1",
                                        Some(2) => " · Stereo",
                                        _ => "",
                                    };
                                    let lbl = format!(
                                        "#{} · {} ({}{ch})",
                                        i + 1,
                                        tr.title
                                            .or(tr.language)
                                            .unwrap_or_else(|| "Audio".into()),
                                        tr.codec.to_uppercase()
                                    );
                                    let mut b = Button::new(("pop-aud", i)).xsmall().label(lbl);
                                    if selected_audio == i {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| s.select_audio_track(i, cx));
                                    })
                                    .into_any_element()
                                })
                                .collect()
                        }),
                )
                .child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(t.divider)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(ink_muted)
                                .child(if vi { "Độ trễ A/V (J/K)" } else { "A/V Delay (J/K)" }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("pop-av-m")
                                        .xsmall()
                                        .label("-100")
                                        .on_click(move |_, _, cx| {
                                            st_m.update(cx, |s, cx| s.adjust_audio_delay(-100, cx));
                                        }),
                                )
                                .child(
                                    Button::new("pop-av-0")
                                        .xsmall()
                                        .label(format!("{audio_delay_ms:+}ms"))
                                        .on_click(move |_, _, cx| {
                                            st_z.update(cx, |s, cx| s.reset_audio_delay(cx));
                                        }),
                                )
                                .child(
                                    Button::new("pop-av-p")
                                        .xsmall()
                                        .label("+100")
                                        .on_click(move |_, _, cx| {
                                            st_p.update(cx, |s, cx| s.adjust_audio_delay(100, cx));
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .pt_1()
                        .child({
                            let mut b = Button::new("pop-night").xsmall().label(if vi {
                                "Night Mode (4:1)"
                            } else {
                                "Night Mode"
                            });
                            if night_mode {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_night.update(cx, |s, cx| s.toggle_night_mode(cx));
                            })
                        })
                        .children([EqPreset::Cinema, EqPreset::BorealisHiFi, EqPreset::Flat].into_iter().enumerate().map(|(i, p)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("pop-eq", i)).xsmall().label(p.label());
                            if eq_preset == p {
                                b = b.primary().outline();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| s.set_eq_preset(p, cx));
                            })
                        })),
                )
                .into_any_element()
        }
        CinemaPopover::Subtitles => {
            let st_p_off = store_entity.clone();
            let st_p_ext = store_entity.clone();
            let st_s_off = store_entity.clone();
            let st_s_ext = store_entity.clone();
            let st_burn = store_entity.clone();
            let st_mode = store_entity.clone();
            let st_sz = store_entity.clone();
            let st_col = store_entity.clone();
            let st_scol = store_entity.clone();
            let st_bg = store_entity.clone();
            let st_pos = store_entity.clone();
            let st_dm = store_entity.clone();
            let st_dz = store_entity.clone();
            let st_dp = store_entity.clone();
            let sec_tracks = sub_tracks.clone();

            aether_card(&t)
                .id("cin-pop-subs")
                .absolute()
                .bottom(px(98.0))
                .right(px(16.0))
                .w(px(390.0))
                .max_h(px(460.0))
                .p_3()
                .gap_2()
                .bg(hex_hsla(0x070C18, 0.95))
                .border_color(t.accent_border)
                .overflow_y_scrollbar()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // Primary Subtitles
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
                                .text_color(ink_light)
                                .child(if vi { "Phụ đề Chính" } else { "Primary Subtitle" }),
                        )
                        .child(
                            Button::new("pop-sub-ext1")
                                .xsmall()
                                .label("+ .srt/.ass")
                                .on_click(move |_, _, cx| {
                                    st_p_ext.update(cx, |s, cx| s.pick_external_subtitle(cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child({
                            let mut b = Button::new("pop-sub1-off")
                                .xsmall()
                                .label(if vi { "Tắt" } else { "Off" });
                            if selected_sub.is_none() && ext_sub_name.is_none() {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_p_off.update(cx, |s, cx| s.select_subtitle_track(None, cx));
                            })
                        })
                        .children(sub_tracks.into_iter().enumerate().map(|(i, sub)| {
                            let st = store_entity.clone();
                            let tag = if sub.is_bitmap {
                                " [PGS]"
                            } else if sub.external_path.is_some() {
                                " [Ext]"
                            } else {
                                ""
                            };
                            let lbl = format!(
                                "{}{tag}",
                                sub.title
                                    .or(sub.language)
                                    .unwrap_or_else(|| format!("#{}", i + 1))
                            );
                            let mut b = Button::new(("pop-sub1", i)).xsmall().label(lbl);
                            if selected_sub == Some(i) {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| s.select_subtitle_track(Some(i), cx));
                            })
                        }))
                        .children(ext_sub_name.clone().map(|n| aether_pill(&t, n, PillTone::Ok))),
                )
                // Dual Subtitles (Secondary track)
                .child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(t.divider)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xs()
                                .text_color(ink_light)
                                .child(if vi {
                                    "Phụ đề Phụ (Song ngữ)"
                                } else {
                                    "Secondary Subtitle (Dual)"
                                }),
                        )
                        .child(
                            Button::new("pop-sub-ext2")
                                .xsmall()
                                .label("+ .srt/.ass")
                                .on_click(move |_, _, cx| {
                                    st_s_ext
                                        .update(cx, |s, cx| s.pick_secondary_external_subtitle(cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child({
                            let mut b = Button::new("pop-sub2-off")
                                .xsmall()
                                .label(if vi { "Tắt" } else { "Off" });
                            if secondary_sub.is_none() && sec_ext_sub_name.is_none() {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_s_off
                                    .update(cx, |s, cx| s.select_secondary_subtitle_track(None, cx));
                            })
                        })
                        .children(
                            sec_tracks
                                .into_iter()
                                .enumerate()
                                .filter(|(_, s)| !s.is_bitmap)
                                .map(|(i, sub)| {
                                    let st = store_entity.clone();
                                    let lbl = sub
                                        .title
                                        .or(sub.language)
                                        .unwrap_or_else(|| format!("#{}", i + 1));
                                    let mut b = Button::new(("pop-sub2", i)).xsmall().label(lbl);
                                    if secondary_sub == Some(i) {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| {
                                            s.select_secondary_subtitle_track(Some(i), cx)
                                        });
                                    })
                                }),
                        )
                        .children(sec_ext_sub_name.map(|n| aether_pill(&t, n, PillTone::Accent))),
                )
                // Burn-in & Cinema Typography Controls
                .child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(t.divider)
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child({
                            let mut b = Button::new("pop-sub-burn").xsmall().label("Burn-in PGS/ASS");
                            if burn_in {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_burn.update(cx, |s, cx| s.toggle_subtitle_burn_in(cx));
                            })
                        })
                        .child(
                            Button::new("pop-sub-mode")
                                .xsmall()
                                .primary()
                                .outline()
                                .label(sub_style.render_mode.label(vi))
                                .on_click(move |_, _, cx| {
                                    st_mode.update(cx, |s, cx| {
                                        s.update_subtitle_style(
                                            |c| c.render_mode = c.render_mode.toggle(),
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(
                            Button::new("pop-sub-sz")
                                .xsmall()
                                .label(format!("Aa {}px", sub_style.font_size_px as i32))
                                .on_click(move |_, _, cx| {
                                    st_sz.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.cycle_font_size(), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("pop-sub-col")
                                .xsmall()
                                .label(format!("1: {}", sub_style.color.label(vi)))
                                .on_click(move |_, _, cx| {
                                    st_col.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.color = c.color.next(), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("pop-sub-scol")
                                .xsmall()
                                .label(format!("2: {}", sub_style.secondary_color.label(vi)))
                                .on_click(move |_, _, cx| {
                                    st_scol.update(cx, |s, cx| {
                                        s.update_subtitle_style(
                                            |c| c.secondary_color = c.secondary_color.next(),
                                            cx,
                                        );
                                    });
                                }),
                        )
                        .child(if sub_style.render_mode == SubtitleRenderMode::GlassPill {
                            Button::new("pop-sub-bg")
                                .xsmall()
                                .label(format!(
                                    "{} {}%",
                                    if vi { "Nền" } else { "Bg" },
                                    (sub_style.bg_opacity * 100.0).round() as i32
                                ))
                                .on_click(move |_, _, cx| {
                                    st_bg.update(cx, |s, cx| {
                                        s.update_subtitle_style(|c| c.cycle_bg_opacity(), cx);
                                    });
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(
                            Button::new("pop-sub-pos")
                                .xsmall()
                                .label(sub_style.position.label(vi))
                                .on_click(move |_, _, cx| {
                                    st_pos.update(cx, |s, cx| {
                                        s.update_subtitle_style(
                                            |c| c.position = c.position.next(),
                                            cx,
                                        );
                                    });
                                }),
                        ),
                )
                // Delay G/H
                .child(
                    div()
                        .pt_1()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(ink_muted)
                                .child(if vi { "Độ trễ phụ đề (G/H)" } else { "Subtitle Delay (G/H)" }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("pop-sub-dm")
                                        .xsmall()
                                        .label("-100")
                                        .on_click(move |_, _, cx| {
                                            st_dm.update(cx, |s, cx| {
                                                s.adjust_subtitle_offset(-100, cx)
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("pop-sub-d0")
                                        .xsmall()
                                        .label(format!("{sub_offset:+}ms"))
                                        .on_click(move |_, _, cx| {
                                            st_dz.update(cx, |s, cx| s.reset_subtitle_offset(cx));
                                        }),
                                )
                                .child(
                                    Button::new("pop-sub-dp")
                                        .xsmall()
                                        .label("+100")
                                        .on_click(move |_, _, cx| {
                                            st_dp.update(cx, |s, cx| {
                                                s.adjust_subtitle_offset(100, cx)
                                            });
                                        }),
                                ),
                        ),
                )
                .into_any_element()
        }
        CinemaPopover::Picture => {
            let st_hdr = store_entity.clone();
            let st_rot = store_entity.clone();
            let st_rst = store_entity.clone();
            let st_bri = store_entity.clone();
            let st_con = store_entity.clone();
            let st_sat = store_entity.clone();
            let st_gam = store_entity.clone();
            let st_wrm = store_entity.clone();
            let st_zoom = store_entity.clone();

            aether_card(&t)
                .id("cin-pop-pic")
                .absolute()
                .bottom(px(98.0))
                .right(px(16.0))
                .w(px(360.0))
                .max_h(px(470.0))
                .p_3()
                .gap_2()
                .bg(hex_hsla(0x070C18, 0.95))
                .border_color(t.accent_border)
                .overflow_y_scrollbar()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // Quality & HDR Tone-Mapping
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
                                .text_color(ink_light)
                                .child(if vi { "Chất lượng & HDR" } else { "Quality & HDR" }),
                        )
                        .child({
                            let mut b = Button::new("pop-hdr").xsmall().label(if hdr_tonemap {
                                "HDR→SDR: On"
                            } else {
                                "HDR→SDR: Off"
                            });
                            if hdr_tonemap {
                                b = b.primary().outline();
                            }
                            b.on_click(move |_, _, cx| {
                                st_hdr.update(cx, |s, cx| s.set_cinema_hdr_tonemap(!hdr_tonemap, cx));
                            })
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(CinemaQuality::ALL.into_iter().enumerate().map(|(i, q)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("pop-q", i)).xsmall().label(q.label(vi));
                            if cinema_quality == q {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| s.set_cinema_quality(q, cx));
                            })
                        })),
                )
                // Aspect Ratio + Rotate
                .child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(t.divider)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .children(CinemaAspectRatio::ALL.into_iter().enumerate().map(|(i, a)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("pop-asp", i)).xsmall().label(a.label(vi));
                            if cinema_aspect == a {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| s.set_cinema_aspect(a, cx));
                            })
                        }))
                        .child(
                            Button::new("pop-rot")
                                .xsmall()
                                .label(format!("↻ {}°", picture.rotation_deg))
                                .on_click(move |_, _, cx| {
                                    st_rot.update(cx, |s, cx| {
                                        s.update_picture_settings(|p| p.rotate_cw(), cx);
                                    });
                                }),
                        ),
                )
                // 4 Real-Time 0ms Color Presets
                .child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(t.divider)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xs()
                                .text_color(ink_light)
                                .child(if vi { "Chỉnh ảnh 0ms" } else { "0ms Picture Grading" }),
                        )
                        .child(
                            Button::new("pop-pic-rst")
                                .xsmall()
                                .label(if vi { "↺ Mặc định" } else { "↺ Reset" })
                                .on_click(move |_, _, cx| {
                                    st_rst.update(cx, |s, cx| s.reset_picture_settings(cx));
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(PicturePreset::ALL.into_iter().enumerate().map(|(i, p)| {
                            let st = store_entity.clone();
                            let mut b = Button::new(("pop-pp", i)).xsmall().label(p.label(vi));
                            if picture.preset == p {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| s.apply_picture_preset(p, cx));
                            })
                        })),
                )
                // 0ms Sliders (Brightness, Contrast, Saturation, Gamma, Warmth, Zoom)
                .child(pic_slider_row(
                    210,
                    &t,
                    if vi { "Độ sáng" } else { "Brightness" },
                    format!("{:+.0}%", picture.brightness * 100.0),
                    ((picture.brightness + 0.45) / 0.90).clamp(0.0, 1.0),
                    move |r, cx| {
                        st_bri.update(cx, |s, cx| {
                            s.update_picture_settings(|p| p.brightness = r * 0.90 - 0.45, cx);
                        });
                    },
                ))
                .child(pic_slider_row(
                    211,
                    &t,
                    if vi { "Tương phản" } else { "Contrast" },
                    format!("{:.0}%", picture.contrast * 100.0),
                    ((picture.contrast - 0.5) / 1.3).clamp(0.0, 1.0),
                    move |r, cx| {
                        st_con.update(cx, |s, cx| {
                            s.update_picture_settings(|p| p.contrast = 0.5 + r * 1.3, cx);
                        });
                    },
                ))
                .child(pic_slider_row(
                    212,
                    &t,
                    if vi { "Bão hòa màu" } else { "Saturation" },
                    format!("{:.0}%", picture.saturation * 100.0),
                    (picture.saturation / 2.0).clamp(0.0, 1.0),
                    move |r, cx| {
                        st_sat.update(cx, |s, cx| {
                            s.update_picture_settings(|p| p.saturation = r * 2.0, cx);
                        });
                    },
                ))
                .child(pic_slider_row(
                    213,
                    &t,
                    "Gamma",
                    format!("{:.2}", picture.gamma),
                    ((picture.gamma - 0.6) / 1.2).clamp(0.0, 1.0),
                    move |r, cx| {
                        st_gam.update(cx, |s, cx| {
                            s.update_picture_settings(|p| p.gamma = 0.6 + r * 1.2, cx);
                        });
                    },
                ))
                .child(pic_slider_row(
                    214,
                    &t,
                    if vi { "Độ ấm màu" } else { "Warmth" },
                    format!("{:+.0}%", picture.warmth * 100.0),
                    ((picture.warmth + 0.25) / 0.50).clamp(0.0, 1.0),
                    move |r, cx| {
                        st_wrm.update(cx, |s, cx| {
                            s.update_picture_settings(|p| p.warmth = r * 0.50 - 0.25, cx);
                        });
                    },
                ))
                .child(pic_slider_row(
                    215,
                    &t,
                    "Zoom",
                    format!("{:.0}%", picture.zoom * 100.0),
                    (picture.zoom - 1.0).clamp(0.0, 1.0),
                    move |r, cx| {
                        st_zoom.update(cx, |s, cx| {
                            s.update_picture_settings(|p| p.zoom = 1.0 + r, cx);
                        });
                    },
                ))
                .into_any_element()
        }
        CinemaPopover::SpeedAb => {
            let st_a = store_entity.clone();
            let st_b = store_entity.clone();
            let st_clr = store_entity.clone();
            let st_fb = store_entity.clone();
            let st_ff = store_entity.clone();
            let st_rst = store_entity.clone();
            let st_sv = store_entity.clone();
            aether_card(&t)
                .id("cin-pop-spd")
                .absolute()
                .bottom(px(98.0))
                .right(px(16.0))
                .w(px(320.0))
                .p_3()
                .gap_2()
                .bg(hex_hsla(0x070C18, 0.95))
                .border_color(t.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_xs()
                        .text_color(ink_light)
                        .child(if vi { "Tốc độ phát" } else { "Playback Speed" }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .children(
                            [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0]
                                .into_iter()
                                .enumerate()
                                .map(|(i, sp)| {
                                    let st = store_entity.clone();
                                    let mut b =
                                        Button::new(("pop-spd", i)).xsmall().label(format!("{sp}x"));
                                    if (speed - sp).abs() < 0.05 {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st.update(cx, |s, cx| s.set_speed(sp, cx));
                                    })
                                }),
                        ),
                )
                .child(
                    div()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(t.divider)
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_xs()
                        .text_color(ink_light)
                        .child("A-B Loop & Frame Step"),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child({
                            let lbl = match ab_a {
                                Some(a) => format!("A {}", format_ms(a)),
                                None => if vi { "Đặt A ([)" } else { "Set A ([)" }.into(),
                            };
                            let mut b = Button::new("pop-ab-a").xsmall().label(lbl);
                            if ab_a.is_some() {
                                b = b.primary().outline();
                            }
                            b.on_click(move |_, _, cx| {
                                st_a.update(cx, |s, cx| s.set_ab_loop_a(cx));
                            })
                        })
                        .child({
                            let lbl = match ab_b {
                                Some(b_ms) => format!("B {}", format_ms(b_ms)),
                                None => if vi { "Đặt B (])" } else { "Set B (])" }.into(),
                            };
                            let mut b = Button::new("pop-ab-b").xsmall().label(lbl);
                            if ab_b.is_some() {
                                b = b.primary();
                            }
                            b.on_click(move |_, _, cx| {
                                st_b.update(cx, |s, cx| s.set_ab_loop_b(cx));
                            })
                        })
                        .child(if ab_a.is_some() || ab_b.is_some() {
                            Button::new("pop-ab-clr")
                                .xsmall()
                                .danger()
                                .label("× A-B")
                                .on_click(move |_, _, cx| {
                                    st_clr.update(cx, |s, cx| s.clear_ab_loop(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            Button::new("pop-step-b")
                                .xsmall()
                                .label(if vi { "|◂ Lùi khung (,)" } else { "|◂ Prev Frame (,)" })
                                .on_click(move |_, _, cx| {
                                    st_fb.update(cx, |s, cx| s.step_video_frame(false, cx));
                                }),
                        )
                        .child(
                            Button::new("pop-step-f")
                                .xsmall()
                                .label(if vi { "▸| Tiến khung (.)" } else { "▸| Next Frame (.)" })
                                .on_click(move |_, _, cx| {
                                    st_ff.update(cx, |s, cx| s.step_video_frame(true, cx));
                                }),
                        )
                        .child(
                            Button::new("pop-restart")
                                .xsmall()
                                .label(if vi { "↺ Từ đầu" } else { "↺ Restart" })
                                .on_click(move |_, _, cx| {
                                    st_rst.update(cx, |s, cx| s.seek_to(0, cx));
                                }),
                        )
                        .child(if is_stream {
                            Button::new("pop-stream-v")
                                .xsmall()
                                .label(if video_active {
                                    if vi { "Stream: Hình+Tiếng" } else { "Stream: Video" }
                                } else if vi {
                                    "Stream: Chỉ tiếng"
                                } else {
                                    "Stream: Audio"
                                })
                                .on_click(move |_, _, cx| {
                                    st_sv.update(cx, |s, cx| s.toggle_stream_video_mode(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                )
                .into_any_element()
        }
        CinemaPopover::Drawer => {
            let st_close = store_entity.clone();
            let active_ch_idx = active_chapter.as_ref().map(|c| c.index);
            aether_card(&t)
                .id("cin-drawer")
                .absolute()
                .top(px(54.0))
                .bottom(px(98.0))
                .right(px(14.0))
                .w(px(310.0))
                .p_3()
                .gap_2p5()
                .bg(hex_hsla(0x060A15, 0.95))
                .border_color(t.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                                .text_color(ink_light)
                                .child(if vi { "Tập phim & Chương" } else { "Episodes & Chapters" }),
                        )
                        .child(
                            Button::new("drw-close")
                                .xsmall()
                                .compact()
                                .label("×")
                                .on_click(move |_, _, cx| {
                                    st_close.update(cx, |s, cx| {
                                        s.cinema_popover = CinemaPopover::None;
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .id("cin-drawer-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .overflow_y_scrollbar()
                        // Chapters Section
                        .child(if !chapters.is_empty() {
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_bold()
                                        .text_color(t.accent_text)
                                        .child(if vi {
                                            "PHÂN ĐOẠN (CHAPTERS)"
                                        } else {
                                            "CHAPTERS"
                                        }),
                                )
                                .children(chapters.into_iter().enumerate().map(|(i, ch)| {
                                    let st = store_entity.clone();
                                    let is_cur = active_ch_idx == Some(ch.index);
                                    div()
                                        .id(("drw-ch", i))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(6.0))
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
                                            st.update(cx, |s, cx| s.jump_to_chapter(i, cx));
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .truncate()
                                                .text_color(ink_light)
                                                .child(format!("{}. {}", i + 1, ch.title)),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(9.5))
                                                .text_color(t.accent_text)
                                                .child(format_ms(ch.start_ms)),
                                        )
                                }))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        // Series Episodes Section
                        .child(if !series_eps.is_empty() {
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_bold()
                                        .text_color(t.accent_text)
                                        .child(if vi {
                                            "DANH SÁCH TẬP PHIM"
                                        } else {
                                            "SERIES EPISODES"
                                        }),
                                )
                                .children(series_eps.into_iter().enumerate().map(|(i, ep)| {
                                    let st = store_entity.clone();
                                    let is_cur = cur_id.as_deref() == Some(ep.id.as_str());
                                    let play_ep = ep.clone();
                                    let tag = match (ep.season_number, ep.episode_number) {
                                        (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
                                        (None, Some(e)) => format!("E{e:02}"),
                                        _ => format!("#{}", i + 1),
                                    };
                                    let r = if ep.duration_ms > 0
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
                                        .id(("drw-ep", i))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(6.0))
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
                                            st.update(cx, |s, cx| {
                                                s.play_item(play_ep.clone(), cx)
                                            });
                                        })
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_semibold()
                                                        .truncate()
                                                        .text_color(ink_light)
                                                        .child(format!("{tag} · {}", ep.title)),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(9.5))
                                                        .text_color(if ep.completed {
                                                            t.ok
                                                        } else {
                                                            ink_muted
                                                        })
                                                        .child(if ep.completed {
                                                            "✓".into()
                                                        } else {
                                                            format_ms(ep.duration_ms)
                                                        }),
                                                ),
                                        )
                                        .children(r.map(|val| aether_progress_bar(&t, val, 2.5)))
                                }))
                                .into_any_element()
                        } else {
                            div()
                                .text_xs()
                                .text_color(ink_muted)
                                .child(if vi {
                                    "Phim lẻ này không có danh sách tập hay chương nhúng."
                                } else {
                                    "No chapters or series episodes detected for this title."
                                })
                                .into_any_element()
                        }),
                )
                .into_any_element()
        }
    };

    // Event closures
    let st_wake = store_entity.clone();
    let st_click_canvas = store_entity.clone();
    let st_scroll_canvas = store_entity.clone();
    let st_back = store_entity.clone();
    let st_sb_toggle = store_entity.clone();
    let st_shot = store_entity.clone();
    let st_fs_top = store_entity.clone();
    let st_fs_bot = store_entity.clone();
    let st_prev = store_entity.clone();
    let st_play = store_entity.clone();
    let st_next = store_entity.clone();
    let st_mute = store_entity.clone();
    let st_vol = store_entity.clone();
    let st_time = store_entity.clone();
    let st_seek_commit = store_entity.clone();
    let st_seek_scrub = store_entity.clone();
    let st_seek_hover = store_entity.clone();
    let st_pop_aud = store_entity.clone();
    let st_pop_sub = store_entity.clone();
    let st_pop_pic = store_entity.clone();
    let st_pop_spd = store_entity.clone();
    let st_pop_drw = store_entity.clone();

    div()
        .id("cinema-theater-root")
        .relative()
        .size_full()
        .rounded(px(if cinema_fs { 0.0 } else { 12.0 }))
        .bg(hex_hsla(0x03050B, 1.0))
        .overflow_hidden()
        .on_mouse_move(move |_, _, cx| {
            st_wake.update(cx, |s, cx| {
                let was_hidden = !s.is_cinema_hud_visible();
                s.wake_cinema_hud();
                if was_hidden {
                    cx.notify();
                }
            });
        })
        // Direct Canvas Click (1x = Play/Pause, 2x = OS Fullscreen) + Dismiss open popover
        .on_mouse_down(MouseButton::Left, move |ev, win, cx| {
            st_click_canvas.update(cx, |s, cx| {
                s.wake_cinema_hud();
                if s.cinema_popover != CinemaPopover::None {
                    s.cinema_popover = CinemaPopover::None;
                    cx.notify();
                    return;
                }
                if ev.click_count >= 2 {
                    // Undo the first click's pause toggle and toggle true OS Fullscreen cleanly!
                    s.toggle_play_pause(cx);
                    s.toggle_cinema_fullscreen(win, cx);
                } else {
                    s.toggle_play_pause(cx);
                }
            });
        })
        // Direct Canvas Scroll Wheel (Normal = Volume ±5%, Shift = Seek ±5s)
        .on_scroll(move |ev, _win, cx| {
            let dy = match ev.delta {
                ScrollDelta::Lines(pt) => pt.y,
                ScrollDelta::Pixels(pt) => {
                    let y: f32 = pt.y.into();
                    y / 24.0
                }
            };
            if dy.abs() < 0.05 {
                return;
            }
            let up = dy > 0.0;
            let shift = ev.modifiers.shift;
            st_scroll_canvas.update(cx, |s, cx| {
                if s.cinema_popover != CinemaPopover::None {
                    return;
                }
                s.wake_cinema_hud();
                if shift {
                    s.seek_by_delta(if up { 5_000 } else { -5_000 }, cx);
                } else {
                    let next = s.volume + if up { 0.05 } else { -0.05 };
                    s.set_volume(next, cx);
                }
            });
        })
        // 1. Live Video Canvas Layer (or Poster Standby)
        .child(if video_active {
            render_video_canvas(
                video_surface,
                if cinema_fs { 0.0 } else { 12.0 },
                cinema_aspect,
            )
            .into_any_element()
        } else {
            div()
                .size_full()
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(t.accent_from.opacity(0.16), 0.0),
                    linear_color_stop(hex_hsla(0x03050B, 0.98), 0.78),
                ))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(if let Some(p) = poster {
                    img(p)
                        .max_h(px(260.0))
                        .rounded(px(12.0))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(ink_muted)
                        .child(if is_video {
                            if vi {
                                "Bấm bất kỳ đâu trên màn hình hoặc Space để phát phim"
                            } else {
                                "Click anywhere on screen or press Space to play"
                            }
                        } else if vi {
                            "Chọn phim từ Kho phim để bắt đầu xem"
                        } else {
                            "Pick a title from Cinema Gallery to start watching"
                        }),
                )
                .into_any_element()
        })
        // 2. Cinema Dual Subtitle Layer (always visible even when HUD fades out!)
        .child(subtitle_layer)
        // 3. Center Translucent OSD Feedback
        .child(if let Some(osd_info) = osd {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .px_5()
                        .py_3()
                        .rounded(px(14.0))
                        .bg(hex_hsla(0x040812, 0.84))
                        .border_1()
                        .border_color(t.accent_border)
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            div()
                                .text_lg()
                                .text_color(t.accent_text)
                                .child(osd_info.icon),
                        )
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_base()
                                .text_color(ink_light)
                                .child(osd_info.text),
                        ),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
        // 4. Netflix / Infuse-style Auto-Next Episode Countdown Card
        .child(if let Some(an) = auto_next {
            let st_now = store_entity.clone();
            let st_cancel = store_entity.clone();
            let ep_tag = match (an.next_item.season_number, an.next_item.episode_number) {
                (Some(s), Some(e)) => format!("S{s:02}E{e:02} · "),
                (None, Some(e)) => format!("Ep {e:02} · "),
                _ => String::new(),
            };
            aether_card(&t)
                .id("cin-autonext-card")
                .absolute()
                .bottom(px(108.0))
                .right(px(20.0))
                .w(px(300.0))
                .p_3p5()
                .gap_2()
                .bg(hex_hsla(0x070C18, 0.94))
                .border_color(t.accent_border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .font_bold()
                        .text_color(t.accent_text)
                        .child(if vi {
                            format!("TẬP TIẾP THEO SAU {}s", an.remaining_secs)
                        } else {
                            format!("NEXT EPISODE IN {}s", an.remaining_secs)
                        }),
                )
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_sm()
                        .truncate()
                        .text_color(ink_light)
                        .child(format!("{ep_tag}{}", an.next_item.title)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pt_1()
                        .child(
                            Button::new("an-play-now")
                                .small()
                                .primary()
                                .label(if vi { "▶ Phát ngay" } else { "▶ Play Now" })
                                .on_click(move |_, _, cx| {
                                    st_now.update(cx, |s, cx| s.play_next_episode_now(cx));
                                }),
                        )
                        .child(
                            Button::new("an-cancel")
                                .small()
                                .label(if vi { "Hủy" } else { "Cancel" })
                                .on_click(move |_, _, cx| {
                                    st_cancel.update(cx, |s, cx| s.cancel_auto_next(cx));
                                }),
                        ),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
        // 5. Auto-Hiding Top Floating Header Bar
        .child(if hud_visible {
            div()
                .id("cin-top-hud")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .px_3p5()
                .pt_2p5()
                .pb_5()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(hex_hsla(0x03060E, 0.88), 0.0),
                    linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                ))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            Button::new("th-back-gallery")
                                .xsmall()
                                .label(if vi { "← Kho phim" } else { "← Gallery" })
                                .on_click(move |_, win, cx| {
                                    st_back.update(cx, |s, cx| {
                                        if s.cinema_fullscreen {
                                            s.exit_fullscreen_modes(win, cx);
                                        }
                                        s.open_cinema_gallery(cx);
                                    });
                                }),
                        )
                        .child(if !cinema_fs {
                            Button::new("th-toggle-sb")
                                .xsmall()
                                .compact()
                                .label(if sidebar_collapsed { "⇥" } else { "⇤" })
                                .on_click(move |_, _, cx| {
                                    st_sb_toggle.update(cx, |s, cx| s.toggle_cinema_sidebar(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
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
                                        .text_color(ink_light)
                                        .truncate()
                                        .child(title),
                                )
                                .children(active_chapter.map(|ch| {
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(t.accent_text)
                                        .truncate()
                                        .child(format!("§ {}. {}", ch.index + 1, ch.title))
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(aether_pill(&t, tech_badge, PillTone::Accent))
                        .child(if is_hdr {
                            aether_pill(
                                &t,
                                if hdr_tonemap_active { "HDR→SDR" } else { "HDR" },
                                PillTone::Warn,
                            )
                            .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if burn_in {
                            aether_pill(&t, "Burn-in", PillTone::Ok).into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if video_active {
                            Button::new("th-snap")
                                .xsmall()
                                .label("📷")
                                .on_click(move |_, _, cx| {
                                    st_shot.update(cx, |s, cx| s.capture_cinema_screenshot(cx));
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child({
                            let mut b = Button::new("th-fs-top").xsmall().label(if cinema_fs {
                                "⤡ Esc"
                            } else {
                                "⤢ F"
                            });
                            if cinema_fs {
                                b = b.primary();
                            }
                            b.on_click(move |_, win, cx| {
                                st_fs_top.update(cx, |s, cx| s.toggle_cinema_fullscreen(win, cx));
                            })
                        }),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
        // 6. Floating Popovers & Slide-Over Drawer
        .child(popover_layer)
        // 7. Auto-Hiding Bottom Floating Cinema Dock (Unified Windowed & Fullscreen!)
        .child(if hud_visible {
            div()
                .id("cin-bottom-dock")
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .px_4()
                .pt_6()
                .pb_3()
                .bg(linear_gradient(
                    0.0,
                    linear_color_stop(hex_hsla(0x03060E, 0.94), 0.0),
                    linear_color_stop(hex_hsla(0x03060E, 0.0), 1.0),
                ))
                .flex()
                .flex_col()
                .gap_1p5()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // Floating 16-Frame Storyboard Hover Preview Card
                .child(if let Some((hr, hover_ms, thumb, ch_name)) = hover_preview {
                    // Use proportional flex_grow weights so preview tracks hovered cursor across any width!
                    let left_weight = (hr * 100.0).clamp(1.0, 99.0);
                    let right_weight = (100.0 - left_weight).max(1.0);
                    div()
                        .w_full()
                        .flex()
                        .items_end()
                        .pb_1()
                        .child(div().flex_grow(left_weight).flex_basis(px(0.0)))
                        .child(
                            div()
                                .w(px(196.0))
                                .flex_shrink_0()
                                .rounded(px(9.0))
                                .bg(hex_hsla(0x060A15, 0.96))
                                .border_1()
                                .border_color(t.accent_border)
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .child(if let Some(im) = thumb {
                                    img(im)
                                        .w_full()
                                        .h(px(108.0))
                                        .object_fit(ObjectFit::Cover)
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                })
                                .child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_bold()
                                                .text_size(px(10.5))
                                                .text_color(ink_light)
                                                .child(format_ms(hover_ms)),
                                        )
                                        .children(ch_name.map(|cn| {
                                            div()
                                                .text_size(px(9.5))
                                                .text_color(t.accent_text)
                                                .truncate()
                                                .child(cn)
                                        })),
                                ),
                        )
                        .child(div().flex_grow(right_weight).flex_basis(px(0.0)))
                        .into_any_element()
                } else {
                    div().into_any_element()
                })
                // Unified Timeline with Chapter Ticks + A-B Span + Hover Preview
                .child(render_cinema_timeline(
                    &t,
                    ratio,
                    hover_ratio,
                    ab_range,
                    chapter_ratios,
                    move |r, cx| {
                        if duration_ms > 0 {
                            let target = (r as f64 * duration_ms as f64).round() as i64;
                            st_seek_commit.update(cx, |s, cx| s.seek_to(target, cx));
                        }
                    },
                    move |r, cx| {
                        if duration_ms > 0 {
                            let target = (r as f64 * duration_ms as f64).round() as i64;
                            st_seek_scrub.update(cx, |s, cx| s.seek_scrub(target, cx));
                        }
                    },
                    move |hr, cx| {
                        st_seek_hover.update(cx, |s, cx| {
                            if s.cinema_hover_ratio != hr {
                                s.cinema_hover_ratio = hr;
                                if hr.is_some() {
                                    s.wake_cinema_hud();
                                }
                                cx.notify();
                            }
                        });
                    },
                ))
                // Clean Single-Row Theater Transport Controls + 4 Popovers + Drawer
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        // Left: Prev / Play / Next + Volume Boost + Time Toggle
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("th-prev")
                                        .small()
                                        .compact()
                                        .label(if has_prev_ep { "⏮" } else { "⏪" })
                                        .on_click(move |_, _, cx| {
                                            st_prev.update(cx, |s, cx| {
                                                if has_prev_ep {
                                                    s.play_prev_episode_now(cx);
                                                } else {
                                                    s.seek_by_delta(-10_000, cx);
                                                }
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("th-play")
                                        .small()
                                        .primary()
                                        .label(if is_playing { "⏸" } else { "▶" })
                                        .on_click(move |_, _, cx| {
                                            st_play.update(cx, |s, cx| s.toggle_play_pause(cx));
                                        }),
                                )
                                .child(
                                    Button::new("th-next")
                                        .small()
                                        .compact()
                                        .label(if has_next_ep { "⏭" } else { "⏩" })
                                        .on_click(move |_, _, cx| {
                                            st_next.update(cx, |s, cx| {
                                                if has_next_ep {
                                                    s.play_next_episode_now(cx);
                                                } else {
                                                    s.seek_by_delta(10_000, cx);
                                                }
                                            });
                                        }),
                                )
                                .child({
                                    let mut b = Button::new("th-mute")
                                        .xsmall()
                                        .compact()
                                        .label(if muted || eff_vol < 0.01 { "🔇" } else { "🔊" });
                                    if muted {
                                        b = b.danger();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_mute.update(cx, |s, cx| s.toggle_mute(cx));
                                    })
                                })
                                .child(div().w(px(74.0)).child(interactive_horizontal_bar(
                                    205,
                                    &t,
                                    (eff_vol / 2.0).clamp(0.0, 1.0),
                                    4.0,
                                    14.0,
                                    move |r, cx| {
                                        st_vol.update(cx, |s, cx| s.set_volume(r * 2.0, cx));
                                    },
                                )))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(if vol_pct > 100 { t.warn } else { ink_muted })
                                        .child(format!("{vol_pct}%")),
                                )
                                .child(
                                    div()
                                        .id("th-time-toggle")
                                        .pl_2()
                                        .cursor_pointer()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.5))
                                        .text_color(ink_light)
                                        .on_click(move |_, _, cx| {
                                            st_time.update(cx, |s, cx| {
                                                s.cinema_show_remaining_time =
                                                    !s.cinema_show_remaining_time;
                                                s.persist_preferences();
                                                cx.notify();
                                            });
                                        })
                                        .child(time_display),
                                ),
                        )
                        // Right: 4 Clean Popover Triggers + Drawer + Fullscreen
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child({
                                    let mut b = Button::new("dock-aud")
                                        .xsmall()
                                        .label(if vi { "🎧 Âm thanh" } else { "🎧 Audio" });
                                    if popover == CinemaPopover::Audio {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_pop_aud.update(cx, |s, cx| {
                                            s.toggle_cinema_popover(CinemaPopover::Audio, cx)
                                        });
                                    })
                                })
                                .child({
                                    let lbl = if dual_sub_active {
                                        if vi { "💬 Phụ đề ×2" } else { "💬 Dual Sub" }
                                    } else if vi {
                                        "💬 Phụ đề"
                                    } else {
                                        "💬 Subtitles"
                                    };
                                    let mut b = Button::new("dock-sub").xsmall().label(lbl);
                                    if popover == CinemaPopover::Subtitles {
                                        b = b.primary();
                                    } else if selected_sub.is_some()
                                        || ext_sub_name.is_some()
                                        || dual_sub_active
                                    {
                                        b = b.primary().outline();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_pop_sub.update(cx, |s, cx| {
                                            s.toggle_cinema_popover(CinemaPopover::Subtitles, cx)
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("dock-pic")
                                        .xsmall()
                                        .label(if vi { "🎨 Hình ảnh" } else { "🎨 Picture" });
                                    if popover == CinemaPopover::Picture {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_pop_pic.update(cx, |s, cx| {
                                            s.toggle_cinema_popover(CinemaPopover::Picture, cx)
                                        });
                                    })
                                })
                                .child({
                                    let ab_tag = if ab_a.is_some() || ab_b.is_some() {
                                        " · A-B"
                                    } else {
                                        ""
                                    };
                                    let mut b = Button::new("dock-spd")
                                        .xsmall()
                                        .label(format!("{speed:.2}x{ab_tag}"));
                                    if popover == CinemaPopover::SpeedAb {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_pop_spd.update(cx, |s, cx| {
                                            s.toggle_cinema_popover(CinemaPopover::SpeedAb, cx)
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("dock-drw").xsmall().label(if vi {
                                        "☰ Tập / Chương"
                                    } else {
                                        "☰ Ep / Ch"
                                    });
                                    if popover == CinemaPopover::Drawer {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, _, cx| {
                                        st_pop_drw.update(cx, |s, cx| {
                                            s.toggle_cinema_popover(CinemaPopover::Drawer, cx)
                                        });
                                    })
                                })
                                .child({
                                    let mut b = Button::new("dock-fs")
                                        .xsmall()
                                        .compact()
                                        .label(if cinema_fs { "⤡" } else { "⤢" });
                                    if cinema_fs {
                                        b = b.primary();
                                    }
                                    b.on_click(move |_, win, cx| {
                                        st_fs_bot.update(cx, |s, cx| {
                                            s.toggle_cinema_fullscreen(win, cx)
                                        });
                                    })
                                }),
                        ),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        })
}

fn pic_slider_row(
    drag_id: u64,
    t: &AetherTheme,
    label: &'static str,
    val_text: String,
    ratio: f32,
    on_change: impl Fn(f32, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(78.0))
                .text_size(px(10.5))
                .text_color(hex_hsla(0xCBD5E1, 0.85))
                .child(label),
        )
        .child(div().flex_1().child(interactive_horizontal_bar(
            drag_id, t, ratio, 4.5, 14.0, on_change,
        )))
        .child(
            div()
                .w(px(44.0))
                .text_right()
                .font_family(FONT_MONO)
                .text_size(px(10.0))
                .text_color(t.accent_text)
                .child(val_text),
        )
}
