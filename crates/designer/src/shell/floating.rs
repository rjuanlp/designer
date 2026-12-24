//! What floats over the canvas: the tool bar, which can be dragged anywhere,
//! and the zoom.

use super::pieces::{Area, GAP, settle, step_aside};
use super::*;
use crate::motion;
use designer_engine::preferences::{Dock, ToolbarPlace};

/// Buttons in the bar: the canvas tools, inserting an image and the panels.
const TOOLS: usize = Tool::ALL.len() + 2;
/// Room of the line before the last one.
const RULE: f32 = 9.0;
/// Length of the bar.
const LENGTH: f32 =
    metrics::TOOLBAR_HANDLE + metrics::TOOL_PITCH * TOOLS as f32 + RULE + metrics::SPACE_S;
/// Size of the zoom controls, and what the button to try the prototype adds.
const ZOOM: (f32, f32) = (180.0, 32.0);
const TRY: f32 = 32.0;
/// Width of the handle of the zoom.
const ZOOM_HANDLE: f32 = 16.0;
/// How close to an edge the pointer must be to rest the bar there.
const SNAP: f32 = 72.0;
/// How close to the middle of an edge the bar is centered on it.
const CENTER_SNAP: f32 = 28.0;

/// Where the bar is drawn, in canvas coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    x: f32,
    y: f32,
    vertical: bool,
}

impl Spot {
    fn size(self) -> (f32, f32) {
        if self.vertical {
            (metrics::TOOLBAR, LENGTH)
        } else {
            (LENGTH, metrics::TOOLBAR)
        }
    }

    fn overlaps(self, (x, y): (f32, f32), size: (f32, f32)) -> bool {
        let own = self.size();
        let gap = metrics::SPACE_S;
        self.x < x + size.0 + gap
            && x < self.x + own.0 + gap
            && self.y < y + size.1 + gap
            && y < self.y + own.1 + gap
    }

    fn toward(self, to: Self, at: f32) -> Self {
        Self {
            x: self.x + (to.x - self.x) * at,
            y: self.y + (to.y - self.y) * at,
            vertical: to.vertical,
        }
    }
}

/// The bar while the pointer carries it by its handle.
#[derive(Clone, Copy)]
pub(super) struct BarDrag {
    /// Top left corner of the canvas in the window.
    origin: (f32, f32),
    canvas: (f32, f32),
    /// Pointer in canvas coordinates.
    pointer: (f32, f32),
}

/// The bar on its way to where it was dropped.
#[derive(Clone, Copy)]
pub(super) struct BarDrop {
    from: Spot,
    since: Instant,
}

/// Keep `at` inside the canvas with the usual margin; centered if the canvas
/// is too small for it.
fn fit(at: f32, length: f32, available: f32) -> f32 {
    let most = available - length - metrics::FLOAT_MARGIN;
    if most < metrics::FLOAT_MARGIN {
        (available - length) / 2.0
    } else {
        at.clamp(metrics::FLOAT_MARGIN, most)
    }
}

/// Whether an upright bar fits.
fn fits_upright(canvas: (f32, f32)) -> bool {
    canvas.1 >= LENGTH + 2.0 * metrics::FLOAT_MARGIN
}

/// Where the bar rests.
fn rest(place: ToolbarPlace, canvas: (f32, f32)) -> Spot {
    let vertical = matches!(place.dock, Dock::Left | Dock::Right) && fits_upright(canvas);
    let size = Spot {
        x: 0.0,
        y: 0.0,
        vertical,
    }
    .size();
    let fraction = |value: f32| {
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let along = (
        fraction(place.x) * canvas.0 - size.0 / 2.0,
        fraction(place.y) * canvas.1 - size.1 / 2.0,
    );
    let (x, y) = match place.dock {
        Dock::Bottom => (along.0, f32::MAX),
        Dock::Top => (along.0, f32::MIN),
        Dock::Left => (f32::MIN, along.1),
        Dock::Right => (f32::MAX, along.1),
        Dock::Free => along,
    };
    Spot {
        x: fit(x, size.0, canvas.0),
        y: fit(y, size.1, canvas.1),
        vertical,
    }
}

/// The edge the bar would rest on if dropped with the pointer there.
fn nearest_edge(pointer: (f32, f32), canvas: (f32, f32)) -> Dock {
    [
        (pointer.0, Dock::Left),
        (canvas.0 - pointer.0, Dock::Right),
        (pointer.1, Dock::Top),
        (canvas.1 - pointer.1, Dock::Bottom),
    ]
    .into_iter()
    .filter(|(distance, _)| *distance < SNAP)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map_or(Dock::Free, |(_, dock)| dock)
}

impl BarDrag {
    /// The bar under the pointer, held by its handle.
    fn spot(self) -> Spot {
        let vertical = matches!(self.dock(), Dock::Left | Dock::Right) && fits_upright(self.canvas);
        let (along, across) = (metrics::TOOLBAR_HANDLE / 2.0, metrics::TOOLBAR / 2.0);
        let (dx, dy) = if vertical {
            (across, along)
        } else {
            (along, across)
        };
        let spot = Spot {
            x: self.pointer.0 - dx,
            y: self.pointer.1 - dy,
            vertical,
        };
        let size = spot.size();
        // It never leaves the canvas, but may touch its edges.
        let keep = |at: f32, length: f32, available: f32| at.min(available - length).max(0.0);
        Spot {
            x: keep(spot.x, size.0, self.canvas.0),
            y: keep(spot.y, size.1, self.canvas.1),
            ..spot
        }
    }

    fn dock(self) -> Dock {
        nearest_edge(self.pointer, self.canvas)
    }

    /// The place that keeps the bar where it was dropped.
    fn place(self) -> ToolbarPlace {
        let (spot, dock) = (self.spot(), self.dock());
        let size = spot.size();
        let fraction = |start: f32, length: f32, available: f32, center: bool| {
            let middle = start + length / 2.0;
            if center && (middle - available / 2.0).abs() < CENTER_SNAP {
                0.5
            } else {
                (middle / available.max(1.0)).clamp(0.0, 1.0)
            }
        };
        let docked = dock != Dock::Free;
        ToolbarPlace {
            dock,
            x: fraction(spot.x, size.0, self.canvas.0, docked),
            y: fraction(spot.y, size.1, self.canvas.1, docked),
        }
    }
}

/// Where the zoom goes: the bottom left corner, or another one if the bar is
/// there.
fn zoom_place(bar: Spot, canvas: (f32, f32), size: (f32, f32)) -> (f32, f32) {
    let margin = metrics::FLOAT_MARGIN;
    let (right, bottom) = (canvas.0 - size.0 - margin, canvas.1 - size.1 - margin);
    let corners = [
        (margin, bottom),
        (margin, margin),
        (right, bottom),
        (right, margin),
    ];
    corners
        .into_iter()
        .find(|corner| !bar.overlaps(*corner, size))
        .unwrap_or(corners[1])
}

/// The zoom while the pointer carries it.
#[derive(Clone, Copy)]
pub(super) struct ZoomDrag {
    /// Where the pointer holds it.
    grab: (f32, f32),
    /// Pointer in the window.
    pointer: (f32, f32),
    moved: bool,
}

impl Shell {
    fn zoom_size(&self) -> (f32, f32) {
        let more = if self.screen == Screen::Preview {
            TRY
        } else {
            0.0
        };
        (ZOOM.0 + more, ZOOM.1)
    }

    /// Where the zoom is, from the corner of what the panels leave.
    fn zoom_spot(&self, bar: Spot, stage: (f32, f32)) -> (f32, f32) {
        let size = self.zoom_size();
        let (Some((yard, room)), Some((corner, _))) =
            (self.pieces.canvas.get(), self.pieces.stage.get())
        else {
            return zoom_place(bar, stage, size);
        };
        let away = (corner.0 - yard.0, corner.1 - yard.1);
        let inside = |(x, y): (f32, f32)| {
            let keep = |at: f32, length: f32, room: f32| at.min(room - length).max(0.0);
            (
                keep(x, size.0, room.0) - away.0,
                keep(y, size.1, room.1) - away.1,
            )
        };
        if let Some(drag) = self.zoom_drag.filter(|drag| drag.moved) {
            return inside((
                drag.pointer.0 - drag.grab.0 - yard.0,
                drag.pointer.1 - drag.grab.1 - yard.1,
            ));
        }
        if let Some(left) = self.left_zoom() {
            return (left.x - away.0, left.y - away.1);
        }
        let usual = zoom_place(bar, stage, size);
        if self.interface == Interface::Focus {
            return usual;
        }
        // Under a short panel there is room too, and none may cover it.
        let margin = metrics::FLOAT_MARGIN;
        let below = room.1 - size.1 - margin;
        let (left, right) = (margin, stage.0 - size.0 - margin);
        let bottom = stage.1 - size.1 - margin;
        [
            (margin - away.0, below - away.1),
            (room.0 - size.0 - margin - away.0, below - away.1),
            (left, bottom),
            (right, bottom),
            (left, margin),
            (right, margin),
        ]
        .into_iter()
        .find(|(x, y)| {
            !bar.overlaps((*x, *y), size) && self.is_free(Area::new((x + away.0, y + away.1), size))
        })
        .unwrap_or(usual)
    }

    /// Follow a drag of the zoom.
    pub(super) fn zoom_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = &mut self.zoom_drag else {
            return;
        };
        if !event.dragging() {
            return self.zoom_release(window, cx);
        }
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        drag.moved |= (at.0 - drag.pointer.0).hypot(at.1 - drag.pointer.1) >= 3.0;
        if drag.moved {
            drag.pointer = at;
            cx.notify();
        }
    }

    /// Leave the zoom where it is.
    pub(super) fn zoom_release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.zoom_drag.is_some_and(|drag| drag.moved) {
            self.zoom_drag = None;
            return;
        }
        if let (Some((yard, room)), Some((corner, stage))) =
            (self.pieces.canvas.get(), self.pieces.stage.get())
        {
            let size = self.zoom_size();
            let before = self.bar_rest(stage);
            let away = (corner.0 - yard.0, corner.1 - yard.1);
            let (x, y) = self.zoom_spot(before, stage);
            // Lined up with what is near, as a panel is.
            let others: Vec<Area> = (self.laid_areas().into_iter())
                .chain([Area::new((before.x, before.y), before.size()).moved(away)])
                .collect();
            let at = settle((x + away.0, y + away.1), size, &others, room);
            self.zoom_drag = None;
            self.keep_zoom(at, size, room);
            self.settle_zoom();
            let after = self.bar_rest(stage);
            if after != before {
                self.bar_drop = Some(BarDrop {
                    from: before,
                    since: Instant::now(),
                });
            }
        }
        self.zoom_drag = None;
        self.save_preferences(window);
        cx.notify();
    }

    fn keep_zoom(&mut self, at: (f32, f32), size: (f32, f32), room: (f32, f32)) {
        self.zoom_at = Some((
            (at.0 + size.0 / 2.0) / room.0.max(1.0),
            (at.1 + size.1 / 2.0) / room.1.max(1.0),
        ));
    }

    /// The zoom where it was left by hand, among the panels. Not while it is
    /// carried.
    fn left_zoom(&self) -> Option<Area> {
        let (_, room) = self.pieces.canvas.get()?;
        let size = self.zoom_size();
        let (x, y) = (self.zoom_at).filter(|at| at.0.is_finite() && at.1.is_finite())?;
        let keep = |at: f32, length: f32, room: f32| at.min(room - length).max(0.0);
        let at = (
            keep(x * room.0 - size.0 / 2.0, size.0, room.0),
            keep(y * room.1 - size.1 / 2.0, size.1, room.1),
        );
        // A panel that keeps its place, or that grew, does not cover it.
        let panels = self.laid_areas();
        let near = |area: Area| panels.iter().find(|panel| panel.near(area, GAP - 0.5));
        let mut free = Area::new(at, size);
        // Out of one it may come over another.
        for _ in 0..panels.len() {
            let Some(under) = near(free) else {
                break;
            };
            free = step_aside(free, *under, &panels, room)?;
        }
        near(free).is_none().then_some(free)
    }

    /// Make room between the zoom left by hand and the panels, that step
    /// aside if they can.
    pub(super) fn settle_zoom(&mut self) {
        let Some(((x, y), (_, room))) = self.zoom_at.zip(self.pieces.canvas.get()) else {
            return;
        };
        let size = self.zoom_size();
        let at = (x * room.0 - size.0 / 2.0, y * room.1 - size.1 / 2.0);
        self.give_room(Area::new(at, size));
        match self.left_zoom() {
            Some(free) => self.keep_zoom((free.x, free.y), size, room),
            // Nowhere near: back to its corner.
            None => self.zoom_at = None,
        }
    }

    /// Where the bar rests, beside the zoom if that was left there.
    fn bar_rest(&self, stage: (f32, f32)) -> Spot {
        let spot = rest(self.toolbar, stage);
        let (Some(zoom), Some((yard, _)), Some((corner, _))) = (
            self.left_zoom(),
            self.pieces.canvas.get(),
            self.pieces.stage.get(),
        ) else {
            return spot;
        };
        let zoom = zoom.moved((yard.0 - corner.0, yard.1 - corner.1));
        let own = Area::new((spot.x, spot.y), spot.size());
        step_aside(own, zoom, &[zoom], stage).map_or(spot, |area| Spot {
            x: area.x,
            y: area.y,
            ..spot
        })
    }

    /// Whether the bar is still moving to its place.
    pub(super) fn bar_moving(&mut self) -> bool {
        let total = motion::DROP + motion::LAG[1];
        self.bar_drop = self
            .bar_drop
            .filter(|drop| motion::enabled() && drop.since.elapsed() < total);
        self.bar_drop.is_some()
    }

    /// Follow a drag of the bar.
    pub(super) fn bar_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = &mut self.bar_drag else {
            return;
        };
        if !event.dragging() {
            // The button was released outside the window.
            self.bar_release(window, cx);
            return;
        }
        drag.pointer = (
            f32::from(event.position.x) - drag.origin.0,
            f32::from(event.position.y) - drag.origin.1,
        );
        cx.notify();
    }

    /// Leave the bar at the nearest edge, or where it is if none is near.
    pub(super) fn bar_release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.bar_drag.take() else {
            return;
        };
        self.toolbar = drag.place();
        self.bar_drop = Some(BarDrop {
            from: drag.spot(),
            since: Instant::now(),
        });
        self.save_preferences(window);
        cx.notify();
    }

    /// Where the bar and the zoom are over a canvas of this size.
    pub(super) fn fixed_over_canvas(&self, canvas: (f32, f32)) -> Vec<Area> {
        let bar = self.bar_rest(canvas);
        vec![
            Area::new((bar.x, bar.y), bar.size()),
            Area::new(self.zoom_spot(bar, canvas), self.zoom_size()),
        ]
    }

    /// The bar and the zoom over a canvas with this place in the window.
    pub(super) fn floating(
        &self,
        origin: (f32, f32),
        size: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let resting = self.bar_rest(size);
        let zoom = self.zoom_spot(resting, size);
        let mut views = vec![self.zoom_view(zoom, origin, palette, cx)];
        if let Some(drag) = self.bar_drag {
            let target = drag.dock();
            for dock in [Dock::Top, Dock::Bottom, Dock::Left, Dock::Right] {
                let zone = rest(
                    ToolbarPlace {
                        dock,
                        ..ToolbarPlace::default()
                    },
                    size,
                );
                let (width, height) = zone.size();
                views.push(
                    div()
                        .absolute()
                        .left(px(zone.x))
                        .top(px(zone.y))
                        .w(px(width))
                        .h(px(height))
                        .rounded(px(metrics::RADIUS_L))
                        .border_2()
                        .border_dashed()
                        .border_color(rgb(if dock == target {
                            palette.accent
                        } else {
                            palette.text_muted
                        }))
                        .when(dock == target, |this| {
                            this.bg(rgb(palette.selected_soft)).opacity(0.85)
                        })
                        .when(dock != target, |this| this.opacity(0.45))
                        .into_any_element(),
                );
            }
        }
        let spot = match (self.bar_drag, self.bar_drop) {
            (Some(drag), _) => drag.spot(),
            (None, Some(drop)) => {
                let total = motion::DROP + motion::LAG[1];
                let elapsed = drop.since.elapsed().as_secs_f32() / total.as_secs_f32();
                let at = |lag| {
                    let part = motion::part(elapsed, total, lag, motion::DROP);
                    drop.from.toward(resting, motion::brake(part))
                };
                let colors = crate::brand::logo_colors(self.accent);
                for (lag, color) in [
                    (motion::LAG[1], colors.outer),
                    (motion::LAG[0], colors.middle),
                ] {
                    let spot = at(lag);
                    let (width, height) = spot.size();
                    views.push(
                        div()
                            .absolute()
                            .left(px(spot.x))
                            .top(px(spot.y))
                            .w(px(width))
                            .h(px(height))
                            .rounded(px(metrics::RADIUS_L))
                            .bg(rgb(color))
                            .into_any_element(),
                    );
                }
                at(Duration::ZERO)
            }
            (None, None) => resting,
        };
        views.push(self.tool_bar(spot, origin, size, palette, cx));
        let bar = Area::new((resting.x, resting.y), resting.size());
        views.extend(self.piece_menu(bar, size, palette, cx));
        views
    }

    fn tool_bar(
        &self,
        spot: Spot,
        origin: (f32, f32),
        canvas: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vertical = spot.vertical;
        let (width, height) = spot.size();
        let lifted = self.bar_drag.is_some();
        let dots = div()
            .flex()
            .flex_wrap()
            .gap(px(3.0))
            .when(vertical, |this| this.w(px(15.0)))
            .when(!vertical, |this| this.w(px(9.0)))
            .children((0..6).map(|_| {
                div()
                    .size(px(3.0))
                    .rounded_full()
                    .bg(rgb(palette.text_muted))
            }));
        let handle = div()
            .id("tool-bar-handle")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .when(vertical, |this| {
                this.w_full().h(px(metrics::TOOLBAR_HANDLE))
            })
            .when(!vertical, |this| {
                this.h_full().w(px(metrics::TOOLBAR_HANDLE))
            })
            .cursor(if lifted {
                designer_ui::CursorStyle::ClosedHand
            } else {
                designer_ui::CursorStyle::OpenHand
            })
            .when(!lifted, |this| {
                this.tooltip(tooltip(strings::toolbar_handle(), palette))
            })
            .child(dots)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count >= 2 {
                        this.bar_drag = None;
                        this.bar_drop = Some(BarDrop {
                            from: spot,
                            since: Instant::now(),
                        });
                        this.toolbar = ToolbarPlace::default();
                        this.save_preferences(window);
                    } else {
                        this.bar_drop = None;
                        this.bar_drag = Some(BarDrag {
                            origin,
                            canvas,
                            pointer: (
                                f32::from(event.position.x) - origin.0,
                                f32::from(event.position.y) - origin.1,
                            ),
                        });
                    }
                    cx.notify();
                }),
            );
        let tools = Tool::ALL.into_iter().enumerate().map(|(index, tool)| {
            icon_button(
                ("tool", index),
                tool_icon(tool),
                tool.label(),
                palette,
                self.tool == tool,
            )
            .size(px(metrics::TOOL))
            .on_click(cx.listener(move |this, _, _, cx| {
                if tool != Tool::Move && !this.screen.edits() {
                    // Drawing changes the design, not a prototype state.
                    this.select_screen(Screen::Design, cx);
                }
                this.select_tool(tool, cx);
            }))
        });
        div()
            .id("tool-bar")
            .absolute()
            .left(px(spot.x))
            .top(px(spot.y))
            .w(px(width))
            .h(px(height))
            .occlude()
            .flex()
            .items_center()
            .when(vertical, |this| this.flex_col())
            .gap(px(metrics::TOOL_PITCH - metrics::TOOL))
            .rounded(px(metrics::RADIUS_L))
            .bg(rgb(palette.raised))
            .shadow(vec![raised_shadow(palette, if lifted { 2.5 } else { 1.5 })])
            .when(self.dark, |this| {
                this.border_1().border_color(rgb(palette.border))
            })
            .child(handle)
            .children(tools)
            .child(
                icon_button(
                    "insert-image",
                    Icon::InsertImage,
                    strings::insert_image(),
                    palette,
                    false,
                )
                .size(px(metrics::TOOL))
                .on_click(cx.listener(|this, _, window, cx| {
                    if !this.screen.edits() {
                        this.select_screen(Screen::Design, cx);
                    }
                    this.insert_image_dialog(window, cx);
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    // The gap of the bar goes at both sides of it.
                    .when(vertical, |this| this.w(px(metrics::TOOL)).h(px(RULE - 4.0)))
                    .when(!vertical, |this| {
                        this.h(px(metrics::TOOL)).w(px(RULE - 4.0))
                    })
                    .child(
                        div()
                            .bg(rgb(palette.border))
                            .when(vertical, |this| this.w(px(20.0)).h(px(1.0)))
                            .when(!vertical, |this| this.h(px(20.0)).w(px(1.0))),
                    ),
            )
            .child(
                icon_button(
                    "panels",
                    Icon::Panels,
                    strings::panels(),
                    palette,
                    self.pieces.menu,
                )
                .size(px(metrics::TOOL))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pieces.menu = !this.pieces.menu;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn zoom_view(
        &self,
        (x, y): (f32, f32),
        origin: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let corner = (origin.0 + x, origin.1 + y);
        let size = self.zoom_size();
        let handle = div()
            .id("zoom-handle")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h_full()
            .w(px(ZOOM_HANDLE))
            .cursor(if self.zoom_drag.is_some() {
                designer_ui::CursorStyle::ClosedHand
            } else {
                designer_ui::CursorStyle::OpenHand
            })
            .when(self.zoom_drag.is_none(), |this| {
                this.tooltip(tooltip(strings::zoom_handle(), palette))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(3.0))
                    .w(px(9.0))
                    .children((0..6).map(|_| {
                        div()
                            .size(px(3.0))
                            .rounded_full()
                            .bg(rgb(palette.text_muted))
                    })),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count >= 2 {
                        this.zoom_drag = None;
                        this.zoom_at = None;
                        this.save_preferences(window);
                    } else {
                        let at = (f32::from(event.position.x), f32::from(event.position.y));
                        this.zoom_drag = Some(ZoomDrag {
                            grab: (at.0 - corner.0, at.1 - corner.1),
                            pointer: at,
                            moved: false,
                        });
                    }
                    cx.notify();
                }),
            );
        let testing = self.testing;
        let try_it = (self.screen == Screen::Preview).then(|| {
            icon_button(
                "try-prototype",
                if testing { Icon::Stop } else { Icon::Play },
                if testing {
                    strings::stop_trying()
                } else {
                    strings::try_prototype()
                },
                palette,
                testing,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_testing(!testing, cx)))
        });
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(size.0))
            .h(px(size.1))
            .occlude()
            .flex()
            .items_center()
            .justify_between()
            .px(px(2.0))
            .rounded(px(7.0))
            .bg(rgb(palette.raised))
            .shadow(vec![raised_shadow(palette, 0.75)])
            .child(handle)
            .children(try_it)
            .child(command(
                "zoom-out",
                Icon::ZoomOut,
                strings::zoom_out(),
                true,
                palette,
                cx.listener(|this, _, window, cx| this.zoom_out(&ZoomOut, window, cx)),
            ))
            .child(
                button(
                    "zoom-reset",
                    strings::zoom_percent(self.canvas.borrow().zoom()),
                    palette,
                    false,
                )
                .justify_center()
                .px(px(0.0))
                .w(px(metrics::ZOOM_LABEL_WIDTH))
                .tooltip(tooltip(strings::zoom_reset(), palette))
                .on_click(
                    cx.listener(|this, _, window, cx| this.zoom_reset(&ZoomReset, window, cx)),
                ),
            )
            .child(command(
                "zoom-in",
                Icon::ZoomIn,
                strings::zoom_in(),
                true,
                palette,
                cx.listener(|this, _, window, cx| this.zoom_in(&ZoomIn, window, cx)),
            ))
            .child(command(
                "zoom-fit",
                Icon::ZoomFit,
                strings::zoom_fit(),
                true,
                palette,
                cx.listener(|this, _, window, cx| this.zoom_fit(&ZoomFit, window, cx)),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: (f32, f32) = (920.0, 852.0);

    fn at(dock: Dock) -> ToolbarPlace {
        ToolbarPlace {
            dock,
            ..ToolbarPlace::default()
        }
    }

    fn drag(x: f32, y: f32) -> BarDrag {
        BarDrag {
            origin: (0.0, 0.0),
            canvas: CANVAS,
            pointer: (x, y),
        }
    }

    #[test]
    fn the_bar_rests_centered_on_each_edge_and_stands_at_the_sides() {
        assert_eq!(LENGTH, 329.0);
        assert_eq!(
            rest(at(Dock::Bottom), CANVAS),
            Spot {
                x: 295.5,
                y: 792.0,
                vertical: false
            }
        );
        assert_eq!(rest(at(Dock::Top), CANVAS).y, 16.0);
        assert_eq!(
            rest(at(Dock::Left), CANVAS),
            Spot {
                x: 16.0,
                y: 261.5,
                vertical: true
            }
        );
        assert_eq!(rest(at(Dock::Right), CANVAS).x, 860.0);
    }

    #[test]
    fn the_bar_always_fits_in_the_canvas() {
        for dock in [Dock::Bottom, Dock::Top, Dock::Left, Dock::Right, Dock::Free] {
            for canvas in [CANVAS, (390.0, 250.0), (340.0, 420.0)] {
                for (x, y) in [(0.0, 1.0), (1.0, 0.0), (f32::NAN, f32::INFINITY)] {
                    let spot = rest(ToolbarPlace { dock, x, y }, canvas);
                    let size = spot.size();
                    assert!(spot.x >= 0.0 && spot.x + size.0 <= canvas.0, "{dock:?}");
                    assert!(spot.y >= 0.0 && spot.y + size.1 <= canvas.1, "{dock:?}");
                }
            }
        }
    }

    #[test]
    fn dropping_near_an_edge_rests_there_and_elsewhere_stays() {
        assert_eq!(drag(10.0, 400.0).place().dock, Dock::Left);
        assert_eq!(drag(910.0, 400.0).place().dock, Dock::Right);
        assert_eq!(drag(300.0, 20.0).place().dock, Dock::Top);
        // The middle of an edge is easy to hit.
        let middle = drag(318.0, 840.0).place();
        assert_eq!((middle.dock, middle.x), (Dock::Bottom, 0.5));
        let free = drag(300.0, 300.0);
        assert_eq!(free.place().dock, Dock::Free);
        let (dropped, rests) = (free.spot(), rest(free.place(), CANVAS));
        assert!((dropped.x - rests.x).abs() < 0.01 && (dropped.y - rests.y).abs() < 0.01);
    }

    #[test]
    fn the_zoom_never_hides_under_the_bar() {
        for dock in [Dock::Bottom, Dock::Top, Dock::Left, Dock::Right] {
            for x in [0.0, 0.5, 1.0] {
                for canvas in [CANVAS, (390.0, 400.0)] {
                    let bar = rest(ToolbarPlace { dock, x, y: x }, canvas);
                    assert!(
                        !bar.overlaps(zoom_place(bar, canvas, ZOOM), ZOOM),
                        "{dock:?} {x}"
                    );
                }
            }
        }
        let bar = rest(at(Dock::Bottom), CANVAS);
        assert_eq!(zoom_place(bar, CANVAS, ZOOM), (16.0, 804.0));
    }
}
