//! Interactive GPUI controls (click & drag Seek Bar, Volume Bar, and Vertical EQ Sliders).

use minstudio_gpui::{
    AetherTheme,
    gpui_kit::{
        App, Bounds, Corners, DispatchPhase, IntoElement, MouseButton, MouseDownEvent,
        MouseMoveEvent, Styled, canvas, fill, linear_color_stop, linear_gradient, point, px, size,
    },
};
use std::rc::Rc;

/// Interactive horizontal seek bar separating instant click commits (`on_commit`) from
/// debounced drag scrubbing (`on_scrub`) to prevent decoder churn during rapid mouse drags.
pub fn interactive_seek_bar(
    t: &AetherTheme,
    ratio: f32,
    bar_height: f32,
    hit_height: f32,
    on_commit: impl Fn(f32, &mut App) + 'static,
    on_scrub: impl Fn(f32, &mut App) + 'static,
) -> impl IntoElement {
    let ratio = ratio.clamp(0.0, 1.0);
    let track_bg = t.border_hairline;
    let fill_from = t.accent_from;
    let fill_to = t.accent_to;
    let thumb_col = t.text_primary;
    let thumb_border = t.accent_from;
    let cb_commit = Rc::new(on_commit);
    let cb_scrub = Rc::new(on_scrub);

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 4.0 || h < 2.0 {
                return;
            }
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let track_y = oy + (h - bar_height) * 0.5;
            let rad = Corners::all(px(bar_height * 0.5));

            window.paint_quad(
                fill(
                    Bounds::new(point(px(ox), px(track_y)), size(px(w), px(bar_height))),
                    track_bg,
                )
                .corner_radii(rad),
            );

            let fill_w = (w * ratio).clamp(0.0, w);
            if fill_w > 0.5 {
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(ox), px(track_y)), size(px(fill_w), px(bar_height))),
                        linear_gradient(
                            90.0,
                            linear_color_stop(fill_from, 0.0),
                            linear_color_stop(fill_to, 1.0),
                        ),
                    )
                    .corner_radii(rad),
                );
            }

            let thumb_d = (bar_height + 5.0).min(hit_height - 1.0).max(8.0);
            let tx = (ox + fill_w - thumb_d * 0.5).clamp(ox, ox + w - thumb_d);
            let ty = oy + (h - thumb_d) * 0.5;
            window.paint_quad(
                fill(
                    Bounds::new(point(px(tx), px(ty)), size(px(thumb_d), px(thumb_d))),
                    thumb_col,
                )
                .corner_radii(Corners::all(px(thumb_d * 0.5)))
                .border_widths(px(1.5))
                .border_color(thumb_border),
            );

            let cb_down = cb_commit.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && bounds.contains(&ev.position)
                {
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_down(next, cx);
                    cx.stop_propagation();
                }
            });

            let cb_move = cb_scrub.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.pressed_button == Some(MouseButton::Left)
                    && bounds.contains(&ev.position)
                {
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_move(next, cx);
                    cx.stop_propagation();
                }
            });
        },
    )
    .w_full()
    .h(px(hit_height))
    .cursor_pointer()
}

/// Interactive horizontal progress/seek/volume bar with click and left-drag support.
pub fn interactive_horizontal_bar(
    t: &AetherTheme,
    ratio: f32,
    bar_height: f32,
    hit_height: f32,
    on_change: impl Fn(f32, &mut App) + 'static,
) -> impl IntoElement {
    let ratio = ratio.clamp(0.0, 1.0);
    let track_bg = t.border_hairline;
    let fill_from = t.accent_from;
    let fill_to = t.accent_to;
    let thumb_col = t.text_primary;
    let thumb_border = t.accent_from;
    let cb = Rc::new(on_change);

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 4.0 || h < 2.0 {
                return;
            }
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let track_y = oy + (h - bar_height) * 0.5;
            let rad = Corners::all(px(bar_height * 0.5));

            // Track background
            window.paint_quad(
                fill(
                    Bounds::new(point(px(ox), px(track_y)), size(px(w), px(bar_height))),
                    track_bg,
                )
                .corner_radii(rad),
            );

            // Filled gradient portion
            let fill_w = (w * ratio).clamp(0.0, w);
            if fill_w > 0.5 {
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(ox), px(track_y)), size(px(fill_w), px(bar_height))),
                        linear_gradient(
                            90.0,
                            linear_color_stop(fill_from, 0.0),
                            linear_color_stop(fill_to, 1.0),
                        ),
                    )
                    .corner_radii(rad),
                );
            }

            // Crisp thumb indicator
            let thumb_d = (bar_height + 5.0).min(hit_height - 1.0).max(8.0);
            let tx = (ox + fill_w - thumb_d * 0.5).clamp(ox, ox + w - thumb_d);
            let ty = oy + (h - thumb_d) * 0.5;
            window.paint_quad(
                fill(
                    Bounds::new(point(px(tx), px(ty)), size(px(thumb_d), px(thumb_d))),
                    thumb_col,
                )
                .corner_radii(Corners::all(px(thumb_d * 0.5)))
                .border_widths(px(1.5))
                .border_color(thumb_border),
            );

            // Click & drag mouse handlers
            let cb_down = cb.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && bounds.contains(&ev.position)
                {
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_down(next, cx);
                    cx.stop_propagation();
                }
            });

            let cb_move = cb.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.pressed_button == Some(MouseButton::Left)
                    && bounds.contains(&ev.position)
                {
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_move(next, cx);
                    cx.stop_propagation();
                }
            });
        },
    )
    .w_full()
    .h(px(hit_height))
    .cursor_pointer()
}

/// Interactive vertical slider for 10-band EQ (`ratio` 0.0 = -12 dB bottom, 1.0 = +12 dB top).
pub fn interactive_vertical_slider(
    t: &AetherTheme,
    ratio: f32,
    enabled: bool,
    on_change: impl Fn(f32, &mut App) + 'static,
) -> impl IntoElement {
    let ratio = ratio.clamp(0.0, 1.0);
    let track_bg = t.border_hairline.opacity(0.65);
    let fill_from = if enabled {
        t.accent_from
    } else {
        t.text_muted.opacity(0.45)
    };
    let fill_to = if enabled {
        t.accent_lobe3
    } else {
        t.text_muted.opacity(0.45)
    };
    let thumb_bg = t.text_primary;
    let thumb_border = if enabled { t.accent_from } else { t.text_muted };
    let zero_line = t.text_muted.opacity(0.32);
    let cb = Rc::new(on_change);

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 4.0 || h < 12.0 {
                return;
            }
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let pad_y = 6.0;
            let usable_h = (h - pad_y * 2.0).max(4.0);
            let track_w = 4.5;
            let track_x = ox + (w - track_w) * 0.5;

            // Vertical rail
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(track_x), px(oy + pad_y)),
                        size(px(track_w), px(usable_h)),
                    ),
                    track_bg,
                )
                .corner_radii(Corners::all(px(track_w * 0.5))),
            );

            // 0 dB center reference tick
            let mid_y = oy + pad_y + usable_h * 0.5;
            window.paint_quad(fill(
                Bounds::new(point(px(ox + 2.0), px(mid_y - 0.5)), size(px(w - 4.0), px(1.0))),
                zero_line,
            ));

            // Active filled bar from bottom up to thumb
            let thumb_y = oy + pad_y + (1.0 - ratio) * usable_h;
            let bar_h = (oy + pad_y + usable_h - thumb_y).max(2.0);
            window.paint_quad(
                fill(
                    Bounds::new(point(px(track_x), px(thumb_y)), size(px(track_w), px(bar_h))),
                    linear_gradient(
                        0.0,
                        linear_color_stop(fill_from, 0.0),
                        linear_color_stop(fill_to, 1.0),
                    ),
                )
                .corner_radii(Corners::all(px(track_w * 0.5))),
            );

            // Circular thumb
            let thumb_d = 9.5;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(ox + (w - thumb_d) * 0.5), px(thumb_y - thumb_d * 0.5)),
                        size(px(thumb_d), px(thumb_d)),
                    ),
                    thumb_bg,
                )
                .corner_radii(Corners::all(px(thumb_d * 0.5)))
                .border_widths(px(1.75))
                .border_color(thumb_border),
            );

            let cb_down = cb.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && bounds.contains(&ev.position)
                {
                    let rel_y: f32 = (ev.position.y - bounds.origin.y).into();
                    let next = (1.0 - ((rel_y - pad_y) / usable_h)).clamp(0.0, 1.0);
                    cb_down(next, cx);
                    cx.stop_propagation();
                }
            });

            let cb_move = cb.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.pressed_button == Some(MouseButton::Left)
                    && bounds.contains(&ev.position)
                {
                    let rel_y: f32 = (ev.position.y - bounds.origin.y).into();
                    let next = (1.0 - ((rel_y - pad_y) / usable_h)).clamp(0.0, 1.0);
                    cb_move(next, cx);
                    cx.stop_propagation();
                }
            });
        },
    )
    .size_full()
    .cursor_pointer()
}
