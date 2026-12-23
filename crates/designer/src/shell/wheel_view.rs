//! The quick wheel: tools and panels around the pointer while the right button
//! is held, and the window where its parts are chosen.

use super::pieces::{belongs, switch};
use super::pieces_body::panel_icon;
use super::*;
use crate::motion;
use designer_engine::preferences::{Wheel, WheelItem};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Outer and inner radius of the wheel over the canvas.
const RADII: (f32, f32) = (108.0, 44.0);
/// The same in the window where it is edited.
const EDITED: (f32, f32) = (142.0, 56.0);
/// Space between two parts.
const SPLIT: f32 = 3.0;
/// How far the pointer goes before something is pointed or the wheel opens.
const AWAY: f32 = 18.0;
const SLOP: f32 = 5.0;
/// How long the button is held before the wheel opens on its own.
const HOLD: Duration = Duration::from_millis(170);
/// How long the parts take to make room for others.
const GROW: Duration = Duration::from_millis(220);

/// The figures and tools a part can have.
const TOOLS: [WheelItem; 6] = [
    WheelItem::Frame,
    WheelItem::Rectangle,
    WheelItem::Ellipse,
    WheelItem::Text,
    WheelItem::Pen,
    WheelItem::Image,
];

/// The right button pressed on the canvas.
#[derive(Clone, Copy)]
struct Turn {
    start: Point<Pixels>,
    at: Point<Pixels>,
    since: Instant,
    /// When it became the wheel instead of a click.
    opened: Option<Instant>,
}

/// Something carried in the window where the wheel is edited.
#[derive(Clone, Copy)]
struct Carried {
    item: WheelItem,
    /// The part it comes from.
    from: Option<usize>,
    start: Point<Pixels>,
    at: Point<Pixels>,
    moved: bool,
}

/// The quick wheel of a window.
pub(super) struct WheelState {
    pub wheel: Wheel,
    turn: Option<Turn>,
    carried: Option<Carried>,
    /// The part that takes the next thing chosen.
    chosen: Option<usize>,
    /// What was in the parts that were taken away, if they come back.
    spare: Vec<Option<WheelItem>>,
    /// How many parts there were before, and when that changed.
    resized: Option<(usize, Instant)>,
    /// The center of the edited wheel.
    center: Rc<std::cell::Cell<Option<Point<Pixels>>>>,
}

impl WheelState {
    pub fn new(wheel: Wheel) -> Self {
        Self {
            wheel,
            turn: None,
            carried: None,
            chosen: None,
            spare: Vec::new(),
            resized: None,
            center: Rc::default(),
        }
    }
}

/// The part that is this far from the center, if it is not the center itself.
fn part_at(offset: (f32, f32), parts: usize, inner: f32) -> Option<usize> {
    if offset.0.hypot(offset.1) < inner || parts == 0 {
        return None;
    }
    let each = TAU / parts as f32;
    // From the top, clockwise; every part is centered on its direction.
    let turn = (offset.1.atan2(offset.0) + FRAC_PI_2 + each / 2.0).rem_euclid(TAU);
    Some((turn / each) as usize % parts)
}

fn away(from: Point<Pixels>, to: Point<Pixels>) -> (f32, f32) {
    (f32::from(to.x - from.x), f32::from(to.y - from.y))
}

pub(super) fn item_icon(item: WheelItem) -> Icon {
    match item {
        WheelItem::Frame => Icon::Frame,
        WheelItem::Rectangle => Icon::Rectangle,
        WheelItem::Ellipse => Icon::Ellipse,
        WheelItem::Text => Icon::Text,
        WheelItem::Pen => Icon::Pen,
        WheelItem::Image => Icon::InsertImage,
        WheelItem::Panel(kind) => panel_icon(kind),
    }
}

/// Whether something can be used in a mode.
fn usable(item: WheelItem, screen: Screen) -> bool {
    match item {
        WheelItem::Panel(kind) => belongs(kind, screen),
        _ => screen.edits(),
    }
}

/// Paint a part of a ring, in its direction. `each` is the angle of a part.
fn paint_part(
    window: &mut Window,
    color: u32,
    center: Point<Pixels>,
    (outer, inner): (f32, f32),
    direction: f32,
    each: f32,
) {
    let at = |radius: f32, angle: f32| {
        center + designer_ui::point(px(radius * angle.cos()), px(radius * angle.sin()))
    };
    // The same space between parts all the way.
    let half = |radius: f32| (each / 2.0 - (SPLIT / 2.0 / radius).asin()).max(0.0);
    const STEPS: usize = 20;
    let mut path = designer_ui::PathBuilder::fill();
    for step in 0..=STEPS {
        let turn = half(outer) * (2.0 * step as f32 / STEPS as f32 - 1.0);
        let point = at(outer, direction + turn);
        if step == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    for step in (0..=STEPS).rev() {
        let turn = half(inner) * (2.0 * step as f32 / STEPS as f32 - 1.0);
        path.line_to(at(inner, direction + turn));
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(color));
    }
}

/// How the parts of a wheel look.
struct Look {
    radii: (f32, f32),
    /// The angle of a part, while they make room for others.
    each: f32,
    lit: Option<usize>,
    /// Outlined: what is chosen or about to be left in.
    marked: Option<usize>,
}

/// A wheel with its center in the middle of a square of its size.
fn wheel(
    parts: &[Option<WheelItem>],
    screen: Option<Screen>,
    look: &Look,
    palette: &Palette,
) -> Div {
    let (outer, inner) = look.radii;
    let side = 2.0 * outer + 4.0;
    let icon = metrics::ICON.min((outer - inner) * 0.4);
    let direction = |index: usize| look.each * index as f32 - FRAC_PI_2;
    let fills: Vec<_> = (0..parts.len())
        .map(|index| {
            let color = if look.lit == Some(index) {
                palette.selected
            } else if look.marked == Some(index) {
                palette.selected_soft
            } else {
                palette.raised
            };
            (direction(index), color)
        })
        .collect();
    let (each, radii) = (look.each, look.radii);
    let (panel, border) = (palette.panel, palette.border);
    let backdrop = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            for (direction, color) in fills {
                paint_part(window, color, bounds.center(), radii, direction, each);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    let icons = parts.iter().enumerate().map(|(index, item)| {
        let middle = (outer + inner) / 2.0;
        let angle = direction(index);
        let (x, y) = (
            side / 2.0 + middle * angle.cos(),
            side / 2.0 + middle * angle.sin(),
        );
        let off = item.is_some_and(|item| screen.is_some_and(|screen| !usable(item, screen)));
        let color = if look.lit == Some(index) {
            palette.selected_text
        } else {
            palette.text
        };
        let panel = matches!(item, Some(WheelItem::Panel(_)));
        let edge = outer - (outer - inner) * 0.12;
        div()
            .child(
                div()
                    .absolute()
                    .left(px(x - icon / 2.0))
                    .top(px(y - icon / 2.0))
                    .size(px(icon))
                    .when(off, |this| this.opacity(0.3))
                    .map(|this| match item {
                        Some(item) => {
                            this.child(icon_image(item_icon(*item), color).size(px(icon)))
                        }
                        // Only where it is edited, for what can go there.
                        None if screen.is_none() => {
                            this.child(icon_image(Icon::Plus, palette.text_muted))
                        }
                        None => this,
                    }),
            )
            .when(panel && !off, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(side / 2.0 + edge * angle.cos() - 2.0))
                        .top(px(side / 2.0 + edge * angle.sin() - 2.0))
                        .size(px(4.0))
                        .rounded_full()
                        .bg(rgb(color)),
                )
            })
    });
    div()
        .relative()
        .flex_none()
        .size(px(side))
        .rounded_full()
        .bg(rgb(panel))
        .border_1()
        .border_color(rgb(border))
        .child(backdrop)
        .children(icons)
}

impl Shell {
    // Over the canvas.

    /// The right button goes down: a click opens the menu and holding it, the
    /// wheel.
    pub(super) fn turn_press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let busy = self.covered()
            || self.editing_text()
            || self.path_edit.is_some()
            || self.drag.is_some()
            || self.selection_box.is_some();
        if busy || !self.wheel.wheel.on || self.wheel.wheel.parts.iter().all(Option::is_none) {
            self.canvas_menu(event.position, window, cx);
            return;
        }
        window.focus(&self.focus);
        self.pieces.menu = false;
        self.wheel.turn = Some(Turn {
            start: event.position,
            at: event.position,
            since: Instant::now(),
            opened: None,
        });
        cx.notify();
    }

    pub(super) fn turn_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(turn) = &mut self.wheel.turn else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Right) {
            // Released outside the window.
            self.wheel.turn = None;
            cx.notify();
            return;
        }
        turn.at = event.position;
        let (x, y) = away(turn.start, turn.at);
        if turn.opened.is_none() && x.hypot(y) > SLOP {
            turn.opened = Some(Instant::now());
        }
        cx.notify();
    }

    pub(super) fn turn_release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(turn) = self.wheel.turn.take() else {
            return;
        };
        cx.notify();
        if turn.opened.is_none() {
            self.canvas_menu(turn.start, window, cx);
            return;
        }
        let Some(item) = self.pointed(&turn).map(|(_, item)| item) else {
            return;
        };
        let tool = match item {
            WheelItem::Frame => Tool::Frame,
            WheelItem::Rectangle => Tool::Rectangle,
            WheelItem::Ellipse => Tool::Ellipse,
            WheelItem::Text => Tool::Text,
            WheelItem::Pen => Tool::Pen,
            WheelItem::Image => return self.insert_image_dialog(window, cx),
            WheelItem::Panel(kind) => {
                // Its heading under the pointer, ready to be moved.
                let at = self.pieces.canvas.get().map(|(origin, _)| {
                    (
                        f32::from(turn.at.x) - origin.0 - 40.0,
                        f32::from(turn.at.y) - origin.1 - 16.0,
                    )
                });
                return self.open_piece(kind, at, cx);
            }
        };
        self.select_tool(tool, cx);
    }

    /// The part the pointer is on, if it can be used now.
    fn pointed(&self, turn: &Turn) -> Option<(usize, WheelItem)> {
        let parts = &self.wheel.wheel.parts;
        let index = part_at(away(turn.start, turn.at), parts.len(), AWAY)?;
        let item = parts[index].filter(|item| usable(*item, self.screen))?;
        Some((index, item))
    }

    /// Give up the wheel. Returns whether there was one.
    pub(super) fn cancel_turn(&mut self) -> bool {
        let carried = self.wheel.carried.take().is_some();
        self.wheel.turn.take().is_some() || carried
    }

    /// Whether the wheel needs another frame.
    pub(super) fn wheel_moving(&mut self) -> bool {
        self.wheel.resized =
            (self.wheel.resized).filter(|(_, at)| motion::enabled() && at.elapsed() < GROW);
        let growing = self.wheel.resized.is_some();
        let Some(turn) = &mut self.wheel.turn else {
            return growing;
        };
        if turn.opened.is_none() && turn.since.elapsed() >= HOLD {
            turn.opened = Some(Instant::now());
        }
        growing
            || turn
                .opened
                .is_none_or(|opened| motion::enabled() && opened.elapsed() < motion::OPEN)
    }

    /// The wheel around the pointer.
    pub(super) fn turn_view(&self, window: &Window, palette: &Palette) -> Option<AnyElement> {
        let turn = self.wheel.turn?;
        let entered = if motion::enabled() {
            let passed = turn.opened?.elapsed().as_secs_f32();
            motion::brake((passed / motion::OPEN.as_secs_f32()).min(1.0))
        } else {
            turn.opened.map(|_| 1.0)?
        };
        let parts = &self.wheel.wheel.parts;
        let pointed = self.pointed(&turn);
        let size = 0.72 + 0.28 * entered;
        let radii = (RADII.0 * size, RADII.1 * size);
        let look = Look {
            radii,
            each: TAU / parts.len() as f32,
            lit: pointed.map(|(index, _)| index),
            marked: None,
        };
        let side = 2.0 * radii.0 + 4.0;
        // All of it in sight, although what counts is where it was pressed.
        let viewport = window.viewport_size();
        let place = |at: Pixels, length: Pixels| {
            let (at, length) = (f32::from(at), f32::from(length));
            (at - side / 2.0).clamp(4.0, (length - side - 4.0).max(4.0))
        };
        let center = match pointed {
            Some((_, item)) => div()
                .text_size(px(metrics::TEXT_S))
                .child(strings::wheel_item(item))
                .into_any_element(),
            None => icon_image(Icon::Move, palette.text_muted).into_any_element(),
        };
        Some(
            div()
                .absolute()
                .left(px(place(turn.start.x, viewport.width)))
                .top(px(place(turn.start.y, viewport.height)))
                .opacity(entered)
                .child(
                    wheel(parts, Some(self.screen), &look, palette)
                        .shadow(vec![raised_shadow(palette, 2.5)])
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(center),
                        ),
                )
                .into_any_element(),
        )
    }

    // Choosing its parts.

    fn change_wheel(&mut self, change: impl FnOnce(&mut Wheel), cx: &mut Context<Self>) {
        let mut wheel = self.wheel.wheel.clone();
        change(&mut wheel);
        if wheel == self.wheel.wheel {
            return cx.notify();
        }
        self.wheel.wheel = wheel.clone();
        self.change_preferences(|preferences| preferences.wheel = wheel, cx);
    }

    fn resize_wheel(&mut self, parts: usize, cx: &mut Context<Self>) {
        let old = self.wheel.wheel.parts.clone();
        if old.len() == parts {
            return;
        }
        self.wheel.resized = Some((old.len(), Instant::now()));
        self.wheel.chosen = None;
        // What had no place comes back with it.
        if parts < old.len() {
            let mut spare = old[parts..].to_vec();
            spare.append(&mut self.wheel.spare);
            self.wheel.spare = spare;
        }
        let back = if parts > old.len() {
            let count = (parts - old.len()).min(self.wheel.spare.len());
            self.wheel.spare.drain(..count).collect()
        } else {
            Vec::new()
        };
        self.change_wheel(
            |wheel| {
                wheel.resize(parts);
                for (index, item) in back.into_iter().enumerate() {
                    if let Some(item) = item.filter(|item| !wheel.parts.contains(&Some(*item))) {
                        wheel.put(old.len() + index, item);
                    }
                }
            },
            cx,
        );
    }

    /// Put something in the chosen part or in the first empty one, or take it
    /// away if it is already in the wheel.
    fn wheel_toggle(&mut self, item: WheelItem, cx: &mut Context<Self>) {
        let chosen = self.wheel.chosen.take();
        self.change_wheel(
            |wheel| {
                let place = wheel.parts.iter().position(|part| *part == Some(item));
                match (place, chosen) {
                    (place, Some(part)) if place != Some(part) => wheel.put(part, item),
                    (Some(place), _) => wheel.parts[place] = None,
                    (None, _) => {
                        if let Some(empty) = wheel.parts.iter().position(Option::is_none) {
                            wheel.put(empty, item);
                        }
                    }
                }
            },
            cx,
        );
    }

    /// The part of the edited wheel under the pointer.
    fn edited_part(&self, at: Point<Pixels>) -> Option<usize> {
        let offset = away(self.wheel.center.get()?, at);
        if offset.0.hypot(offset.1) > EDITED.0 + 10.0 {
            return None;
        }
        part_at(offset, self.wheel.wheel.parts.len(), EDITED.1)
    }

    pub(super) fn wheel_carry(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(carried) = &mut self.wheel.carried else {
            return;
        };
        if event.dragging() {
            carried.at = event.position;
            let (x, y) = away(carried.start, carried.at);
            carried.moved |= x.hypot(y) > SLOP;
        } else {
            self.wheel.carried = None;
        }
        cx.notify();
    }

    pub(super) fn wheel_drop(&mut self, cx: &mut Context<Self>) {
        let Some(carried) = self.wheel.carried.take().filter(|carried| carried.moved) else {
            return;
        };
        self.wheel.chosen = None;
        let part = self.edited_part(carried.at);
        self.change_wheel(
            |wheel| match (part, carried.from) {
                // Two parts change places.
                (Some(part), Some(from)) => wheel.parts.swap(part, from),
                (Some(part), None) => wheel.put(part, carried.item),
                (None, Some(from)) => wheel.parts[from] = None,
                (None, None) => {}
            },
            cx,
        );
        cx.notify();
    }

    /// What is carried in that window, over a layer that follows the pointer
    /// wherever it goes.
    pub(super) fn wheel_carried(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let carried = self.wheel.carried.filter(|carried| carried.moved)?;
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_move(
                    cx.listener(|this, event: &MouseMoveEvent, _, cx| this.wheel_carry(event, cx)),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.wheel_drop(cx)),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.wheel_drop(cx)),
                )
                .child(
                    div()
                        .absolute()
                        .left(carried.at.x - px(44.0))
                        .top(carried.at.y - px(30.0))
                        .child(
                            tile_look(carried.item, false, palette)
                                .border_color(rgb(palette.accent))
                                .shadow(vec![raised_shadow(palette, 2.5)]),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The window where the wheel is edited, under its heading.
    pub(super) fn wheel_editor(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let parts = &self.wheel.wheel.parts;
        let sizes = Wheel::SIZES.map(|size| {
            segment(("wheel-size", size), palette, parts.len() == size)
                .w(px(56.0))
                .child(size.to_string())
                .on_click(cx.listener(move |this, _, _, cx| this.resize_wheel(size, cx)))
        });
        let each = TAU / parts.len() as f32;
        let each = match self.wheel.resized {
            Some((before, at)) => {
                let part =
                    motion::brake((at.elapsed().as_secs_f32() / GROW.as_secs_f32()).min(1.0));
                let old = TAU / before as f32;
                old + (each - old) * part
            }
            None => each,
        };
        let carried = self.wheel.carried.filter(|carried| carried.moved);
        let look = Look {
            radii: EDITED,
            each,
            lit: carried.and_then(|carried| self.edited_part(carried.at)),
            marked: self.wheel.chosen,
        };
        let mut shown = parts.clone();
        if let Some(from) = carried.and_then(|carried| carried.from)
            && let Some(part) = shown.get_mut(from)
        {
            *part = None;
        }
        let center = self.wheel.center.clone();
        let edited = wheel(&shown, None, &look, palette)
            .id("wheel-edited")
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, _, _| center.set(Some(bounds.center())),
                    |_, (), _, _| (),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_image(Icon::Move, palette.text_muted)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let Some(part) = this.edited_part(event.position) else {
                        return;
                    };
                    let chosen = this.wheel.chosen == Some(part);
                    this.wheel.chosen = (!chosen).then_some(part);
                    if let Some(Some(item)) = this.wheel.wheel.parts.get(part) {
                        this.wheel.carried = Some(Carried {
                            item: *item,
                            from: Some(part),
                            start: event.position,
                            at: event.position,
                            moved: false,
                        });
                    }
                    cx.notify();
                }),
            );
        let group = |title: &'static str, items: Vec<WheelItem>, cx: &mut Context<Self>| {
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_S))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div().flex().flex_wrap().gap(px(10.0)).children(
                        items
                            .into_iter()
                            .map(|item| self.wheel_tile(item, palette, cx)),
                    ),
                )
        };
        let panels = PanelKind::TOOLS.map(WheelItem::Panel).to_vec();
        div()
            // The window covers what listens under it.
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.wheel_carry(event, cx)),
            )
            .flex()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .p(px(20.0))
                    .border_r_1()
                    .border_color(rgb(palette.border))
                    .child(
                        div()
                            .flex()
                            .p(px(2.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette.well))
                            .children(sizes),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(edited),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .child(command(
                                "wheel-reset",
                                Icon::Reset,
                                strings::wheel_reset(),
                                parts != &Wheel::default().parts,
                                palette,
                                cx.listener(|this, _, _, cx| {
                                    this.wheel.chosen = None;
                                    this.wheel.spare.clear();
                                    let parts = Wheel::default().parts;
                                    let before = this.wheel.wheel.parts.len();
                                    if before != parts.len() {
                                        this.wheel.resized = Some((before, Instant::now()));
                                    }
                                    this.change_wheel(|wheel| wheel.parts = parts, cx);
                                }),
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(metrics::SPACE_S))
                                    .child(
                                        div().size(px(4.0)).rounded_full().bg(rgb(palette.accent)),
                                    )
                                    .child(
                                        muted(strings::wheel_dot(), palette)
                                            .text_size(px(metrics::TEXT_S)),
                                    ),
                            )
                            // As wide as the button, to stay in the middle.
                            .child(div().w(px(28.0))),
                    ),
            )
            .child(
                div()
                    .id("wheel-items")
                    .flex_none()
                    .w(px(480.0))
                    .h_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .p(px(28.0))
                    .child(group(strings::wheel_tools(), TOOLS.to_vec(), cx))
                    .child(group(strings::panels_floating(), panels, cx)),
            )
    }

    fn wheel_tile(&self, item: WheelItem, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let used = self.wheel.wheel.parts.contains(&Some(item));
        let carried = (self.wheel.carried)
            .is_some_and(|carried| carried.moved && carried.from.is_none() && carried.item == item);
        let label = if used {
            strings::wheel_take()
        } else {
            strings::wheel_place()
        };
        tile_look(item, used, palette)
            .id(strings::wheel_item(item))
            .tab_index(0)
            .cursor_pointer()
            .when(carried, |this| this.opacity(0.4))
            .hover(|style| style.border_color(rgb(palette.accent)))
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .tooltip(tooltip(label, palette))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.wheel.carried = Some(Carried {
                        item,
                        from: None,
                        start: event.position,
                        at: event.position,
                        moved: false,
                    });
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.wheel_toggle(item, cx)))
            .into_any_element()
    }

    /// The row of the settings that turns the wheel on and edits it.
    pub(super) fn wheel_row(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let on = self.wheel.wheel.on;
        let look = Look {
            radii: (48.0, 19.0),
            each: TAU / self.wheel.wheel.parts.len() as f32,
            lit: None,
            marked: None,
        };
        div()
            .flex()
            .items_center()
            .gap(px(metrics::SPACE_M))
            .child(
                wheel(
                    &self.wheel.wheel.parts,
                    Some(Screen::Design),
                    &look,
                    palette,
                )
                .mr(px(metrics::SPACE_S))
                .when(!on, |this| this.opacity(0.4)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .child(strings::wheel()),
                    )
                    .child(muted(strings::wheel_hint(), palette).text_size(px(metrics::TEXT_S))),
            )
            .child(command(
                "wheel-edit",
                Icon::Pencil,
                strings::wheel_edit(),
                on,
                palette,
                cx.listener(|this, _, _, cx| {
                    this.settings_tab = SettingsTab::Wheel;
                    cx.notify();
                }),
            ))
            .child(
                control("wheel-on", palette, false)
                    .tooltip(tooltip(
                        if on {
                            strings::wheel_off()
                        } else {
                            strings::wheel_on()
                        },
                        palette,
                    ))
                    .child(switch(on, palette))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_wheel(|wheel| wheel.on = !wheel.on, cx);
                    })),
            )
    }
}

/// The card of something that can be in the wheel.
fn tile_look(item: WheelItem, used: bool, palette: &Palette) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .w(px(96.0))
        .h(px(68.0))
        .rounded(px(metrics::RADIUS))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.raised))
        .child(icon_image(
            item_icon(item),
            if used { palette.accent } else { palette.text },
        ))
        .child(
            div()
                .text_size(px(metrics::TEXT_S))
                .child(strings::wheel_item(item)),
        )
        .when(used, |this| {
            this.child(
                div()
                    .absolute()
                    .top(px(5.0))
                    .right(px(5.0))
                    .size(px(12.0))
                    .child(icon_image(Icon::Check, palette.accent).size(px(12.0))),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_part_is_up_and_the_others_follow_clockwise() {
        assert_eq!(part_at((0.0, -50.0), 4, 10.0), Some(0));
        assert_eq!(part_at((50.0, 0.0), 4, 10.0), Some(1));
        assert_eq!(part_at((0.0, 50.0), 4, 10.0), Some(2));
        assert_eq!(part_at((-50.0, 0.0), 4, 10.0), Some(3));
        // A little to the left of the top is still the first one.
        assert_eq!(part_at((-10.0, -50.0), 8, 10.0), Some(0));
        assert_eq!(part_at((-50.0, -50.0), 8, 10.0), Some(7));
    }

    #[test]
    fn nothing_is_pointed_from_the_center() {
        assert_eq!(part_at((3.0, 4.0), 6, 10.0), None);
    }

    #[test]
    fn a_prototype_offers_only_its_own_panels() {
        assert!(!usable(WheelItem::Frame, Screen::Preview));
        assert!(!usable(
            WheelItem::Panel(PanelKind::Colors),
            Screen::Preview
        ));
        assert!(usable(WheelItem::Panel(PanelKind::Live), Screen::Preview));
        assert!(usable(WheelItem::Panel(PanelKind::Map), Screen::Design));
    }
}
