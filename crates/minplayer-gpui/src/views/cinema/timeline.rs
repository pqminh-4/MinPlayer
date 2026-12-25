//! Unified Cinema Pro Interactive Timeline with MKV/MP4 Chapter Tick Markers,
//! A-B Loop Highlight Span, Pointer-Captured Scrubbing, and Live Hover Ratio Reporting
//! for the Floating 16-Frame Storyboard Preview Tooltip.

use minstudio_gpui::{
    AetherTheme,
    gpui_kit::{
        App, Bounds, Corners, DispatchPhase, IntoElement, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, Styled, canvas, fill, linear_color_stop, linear_gradient,
        point, px, size,
    },
    theme::hex_hsla,
};
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    static ACTIVE_CINEMA_TIMELINE_DRAG: Cell<bool> = const { Cell::new(false) };
}

#[allow(clippy::too_many_arguments)]
pub fn render_cinema_timeline(
    t: &AetherTheme,
    ratio: f32,
    hover_ratio: Option<f32>,
    ab_range: Option<(f32, f32)>,
    chapter_ratios: Vec<f32>,
    on_commit: impl Fn(f32, &mut App) + 'static,
    on_scrub: impl Fn(f32, &mut App) + 'static,
    on_hover: impl Fn(Option<f32>, &mut App) + 'static,
) -> impl IntoElement {
    let ratio = ratio.clamp(0.0, 1.0);
    let track_bg = hex_hsla(0xFFFFFF, 0.22);
    let fill_from = t.accent_from;
    let fill_to = t.accent_to;
    let ab_col = hex_hsla(0xFDE047, 0.42);
    let tick_col = hex_hsla(0x03060E, 0.85);
    let hover_bar_col = hex_hsla(0xFFFFFF, 0.34);
    let thumb_col = hex_hsla(0xFFFFFF, 0.98);
    let thumb_border = t.accent_from;

    let cb_commit = Rc::new(on_commit);
    let cb_scrub = Rc::new(on_scrub);
    let cb_hover = Rc::new(on_hover);
    let bar_height = if hover_ratio.is_some() { 7.5f32 } else { 5.5f32 };
    let hit_height = 22.0f32;

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 8.0 || h < 4.0 {
                return;
            }
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let track_y = oy + (h - bar_height) * 0.5;
            let rad = Corners::all(px(bar_height * 0.5));

            // 1. Base translucent rail
            window.paint_quad(
                fill(
                    Bounds::new(point(px(ox), px(track_y)), size(px(w), px(bar_height))),
                    track_bg,
                )
                .corner_radii(rad),
            );

            // 2. Hover preview fill (subtle light wash up to hovered cursor)
            if let Some(hr) = hover_ratio {
                let hw = (w * hr.clamp(0.0, 1.0)).clamp(0.0, w);
                if hw > 1.0 {
                    window.paint_quad(
                        fill(
                            Bounds::new(point(px(ox), px(track_y)), size(px(hw), px(bar_height))),
                            hover_bar_col,
                        )
                        .corner_radii(rad),
                    );
                }
            }

            // 3. Active playback progress gradient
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

            // 4. A-B Loop highlighted span
            if let Some((ra, rb)) = ab_range {
                let x0 = ox + w * ra.clamp(0.0, 1.0);
                let x1 = ox + w * rb.clamp(0.0, 1.0);
                if x1 > x0 + 2.0 {
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(px(x0), px(track_y - 1.0)),
                                size(px(x1 - x0), px(bar_height + 2.0)),
                            ),
                            ab_col,
                        )
                        .corner_radii(Corners::all(px(3.0))),
                    );
                }
            }

            // 5. MKV/MP4 Chapter tick dividers
            for cr in &chapter_ratios {
                let r = cr.clamp(0.0, 1.0);
                if r <= 0.005 || r >= 0.995 {
                    continue;
                }
                let cx_pos = ox + w * r;
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(cx_pos - 1.0), px(track_y - 1.0)),
                        size(px(2.2), px(bar_height + 2.0)),
                    ),
                    tick_col,
                ));
            }

            // 6. Scrubber handle
            let thumb_d = if hover_ratio.is_some() { 14.5f32 } else { 11.5f32 };
            let tx = (ox + fill_w - thumb_d * 0.5).clamp(ox, ox + w - thumb_d);
            let ty = oy + (h - thumb_d) * 0.5;
            window.paint_quad(
                fill(
                    Bounds::new(point(px(tx), px(ty)), size(px(thumb_d), px(thumb_d))),
                    thumb_col,
                )
                .corner_radii(Corners::all(px(thumb_d * 0.5)))
                .border_widths(px(2.0))
                .border_color(thumb_border),
            );

            // Mouse events: pointer-captured drag scrub + commit + hover preview ratio
            let cb_down = cb_scrub.clone();
            let cb_down_hover = cb_hover.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && bounds.contains(&ev.position)
                {
                    ACTIVE_CINEMA_TIMELINE_DRAG.with(|cell| cell.set(true));
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_down_hover(Some(next), cx);
                    cb_down(next, cx);
                    cx.stop_propagation();
                }
            });

            let cb_move = cb_scrub.clone();
            let cb_move_hover = cb_hover.clone();
            let was_hovering = hover_ratio.is_some();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _win, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let dragging = ACTIVE_CINEMA_TIMELINE_DRAG.with(|c| c.get());
                if dragging && ev.pressed_button == Some(MouseButton::Left) {
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_move_hover(Some(next), cx);
                    cb_move(next, cx);
                    cx.stop_propagation();
                } else if bounds.contains(&ev.position) {
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_move_hover(Some(next), cx);
                } else if was_hovering && !dragging {
                    cb_move_hover(None, cx);
                }
            });

            let cb_up = cb_commit.clone();
            let cb_up_hover = cb_hover.clone();
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, _win, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && ACTIVE_CINEMA_TIMELINE_DRAG.with(|cell| cell.get())
                {
                    ACTIVE_CINEMA_TIMELINE_DRAG.with(|cell| cell.set(false));
                    let rel_x: f32 = (ev.position.x - bounds.origin.x).into();
                    let next = (rel_x / w).clamp(0.0, 1.0);
                    cb_up(next, cx);
                    if !bounds.contains(&ev.position) {
                        cb_up_hover(None, cx);
                    }
                    cx.stop_propagation();
                }
            });
        },
    )
    .w_full()
    .h(px(hit_height))
    .cursor_pointer()
}
