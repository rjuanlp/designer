//! The bar beside the selection: what is changed most often in a layer, next
//! to it. It keeps out of the way of the layer, the tools and the panels.

use super::clear_view::card;
use super::pieces::Area;
use super::pieces_body::{known_curves, small_curve};
use super::prototype_view::{InteractionKey, key, state_name};
use super::*;
use crate::inspector::{Choice, Field, color_text};
use crate::motion;
use crate::timeline::Channel;
use designer_core::{MorphTrack, Property, PrototypeTrigger, Track};
use designer_engine::preferences::Interface;
use designer_render::document::absolute_bounds;
use std::cell::RefCell;

/// Height of the bar.
const HEIGHT: f32 = 44.0;
/// Room left around the layer, for its handles.
const GAP: f32 = 14.0;
/// Room at both ends of the bar, and between two of its parts.
const PAD: f32 = 8.0;
const APART: f32 = 13.0;
const BUTTON: f32 = metrics::ROW_HEIGHT;
/// Page colors offered beside that of the layer.
const COLORS: usize = 4;
/// The weights along the slider.
const WEIGHTS: [u16; 9] = [100, 200, 300, 400, 500, 600, 700, 800, 900];
const WEIGHT_CELL: f32 = 10.0;
/// How much a duration changes at a time, and the shortest one.
const TIME_STEP: u32 = 50;

/// A list the bar has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum List {
    Fonts,
    Curves,
    Triggers,
    States,
}

/// The state of the bar.
#[derive(Default)]
pub(super) struct Beside {
    /// The layer it is for, and since when.
    shown: Option<(NodeId, Instant)>,
    list: Option<List>,
    /// The weight while its slider is dragged.
    weight: Option<u16>,
    /// The colors of the page they were counted in.
    colors: RefCell<Option<(SharedPage, Vec<Color>)>>,
}

/// What a button of the bar does.
type Change = Box<dyn Fn(&mut Shell, &mut Context<Shell>)>;

/// A part of the bar and its width.
type Part = (f32, AnyElement);

/// Where a bar goes: over the layer, under it or around, wherever it covers
/// least of what is there.
fn place(piece: Area, size: (f32, f32), canvas: (f32, f32), taken: &[Area]) -> (f32, f32) {
    let margin = metrics::FLOAT_MARGIN;
    let inside = |(x, y): (f32, f32)| {
        (
            x.min(canvas.0 - size.0 - margin).max(margin),
            y.min(canvas.1 - size.1 - margin).max(margin),
        )
    };
    let shared = |a: Area, b: Area| {
        let across = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
        let down = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
        across.max(0.0) * down.max(0.0)
    };
    let (above, below) = (piece.y - GAP - size.1, piece.y + piece.h + GAP);
    let end = piece.x + piece.w - size.0;
    let middle = piece.y + (piece.h - size.1) / 2.0;
    let places = [
        (piece.x, above),
        (piece.x, below),
        (end, above),
        (end, below),
        (piece.x + piece.w + GAP, middle),
        (piece.x - GAP - size.0, middle),
        ((canvas.0 - size.0) / 2.0, margin),
        ((canvas.0 - size.0) / 2.0, canvas.1),
    ];
    let cost = |at: (f32, f32)| {
        let own = Area::new(at, size);
        // To cover a panel is worse than to cover the layer.
        let others: f32 = taken.iter().map(|other| shared(own, *other)).sum();
        shared(own, piece) + 4.0 * others
    };
    let mut best = inside(places[0]);
    for at in places.into_iter().skip(1).map(inside) {
        if cost(at) + 0.5 < cost(best) {
            best = at;
        }
    }
    best
}

/// The first and the last moment of what a layer does.
fn span(
    animation: &designer_core::Animation,
    sequence: Option<designer_core::SequenceId>,
    node: NodeId,
) -> Option<(u32, u32)> {
    let times: Vec<u32> = Channel::all()
        .filter_map(|channel| channel.keys(animation, sequence, node))
        .flatten()
        .map(|(time, _)| time)
        .collect();
    Some((*times.iter().min()?, *times.iter().max()?))
}

/// The moment of each key when a layer takes another time from its first key.
/// Nothing if two of them would meet.
fn retimed(times: &[u32], (from, to): (u32, u32), wanted: u32) -> Option<Vec<u32>> {
    let length = f64::from(to.checked_sub(from).filter(|length| *length > 0)?);
    let moved: Vec<u32> = times
        .iter()
        .map(|time| {
            let part = f64::from(time.saturating_sub(from)) / length;
            from + (part * f64::from(wanted)).round() as u32
        })
        .collect();
    moved.is_sorted_by(|a, b| a < b).then_some(moved)
}

/// How a trigger is drawn.
fn trigger_icon(trigger: PrototypeTrigger) -> Icon {
    match trigger {
        PrototypeTrigger::Click => Icon::PointerClick,
        PrototypeTrigger::Hover | PrototypeTrigger::HoverLeave => Icon::PointerHover,
    }
}

fn curve_name(easing: designer_core::Easing) -> &'static str {
    let known = known_curves().into_iter().find(|(_, one)| *one == easing);
    known.map_or_else(|| strings::easing_label(easing), |(name, _)| name)
}

impl Shell {
    /// Whether the fonts are listed by the bar and not in the properties.
    pub(super) fn fonts_beside(&self) -> bool {
        self.beside.list == Some(List::Fonts)
    }

    /// Whether the bar is there, over a window laid out like this.
    fn has_beside(&self, mode: LayoutMode) -> bool {
        mode == LayoutMode::Wide
            && !self.covered()
            && self.interface != Interface::Focus
            && self.drag.is_none()
            && (self.preview.is_none() || self.beside.weight.is_some())
            && self.selection_box.is_none()
            && self.path_edit.is_none()
            && self.pen.anchors.is_empty()
            && !self.editing_text()
            && !self.many_selected()
            && !self.animation.is_playing()
    }

    /// Follow the selection. Returns whether the bar is appearing.
    pub(super) fn beside_moving(&mut self, window: &Window) -> bool {
        let mode = layout_mode(self.free_area(window).2);
        let node = self.selection.filter(|_| self.has_beside(mode));
        if node != self.beside.shown.map(|(node, _)| node) {
            self.beside.shown = node.map(|node| (node, Instant::now()));
            self.close_beside();
        }
        let since = self.beside.shown.map(|(_, since)| since);
        motion::enabled() && since.is_some_and(|since| since.elapsed() < motion::OPEN)
    }

    /// Close the list of the bar. Returns whether there was one.
    pub(super) fn close_beside(&mut self) -> bool {
        let list = self.beside.list.take();
        if list == Some(List::Fonts) {
            self.font_picker = None;
        }
        list.is_some()
    }

    /// Give up the weight being chosen. Returns whether there was one.
    pub(super) fn cancel_weight(&mut self) -> bool {
        let dragged = self.beside.weight.take().is_some();
        if dragged {
            self.preview = None;
            self.touch();
        }
        dragged
    }

    fn toggle_beside(&mut self, list: List, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.beside.list == Some(list);
        self.close_beside();
        if !open {
            if list == List::Fonts {
                self.font_picker = None;
                self.toggle_font_picker(window, cx);
            }
            self.beside.list = Some(list);
        }
        cx.notify();
    }

    fn colors_beside(&self) -> Vec<Color> {
        let mut pages = self.session.document().pages.iter();
        let Some(page) = pages.find(|page| page.id == self.page) else {
            return Vec::new();
        };
        let mut known = self.beside.colors.borrow_mut();
        match &*known {
            Some((of, colors)) if of.is_same(page) => colors.clone(),
            _ => {
                let colors = color_view::page_colors(page);
                *known = Some((page.clone(), colors.clone()));
                colors
            }
        }
    }

    /// The bar and the list it has open, over a canvas at this place of the
    /// window.
    pub(super) fn beside_views(
        &self,
        origin: (f32, f32),
        canvas: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> [Option<AnyElement>; 2] {
        self.beside_bar(origin, canvas, palette, cx)
            .map_or([None, None], |(bar, list)| [Some(bar), list])
    }

    fn beside_bar(
        &self,
        origin: (f32, f32),
        canvas: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Option<AnyElement>)> {
        let (id, since) = self.beside.shown?;
        // It would jump while the route changes under the pointer.
        if self.route_drag.is_some() {
            return None;
        }
        let page = self.page_on_canvas()?;
        let node = self.effective_node(id)?;
        let bounds = absolute_bounds(&page, id)?;
        if node.locked || !node.visible {
            return None;
        }
        let piece = {
            let host = self.canvas.borrow();
            let from = host.window_point(bounds.x, bounds.y)?;
            let to = host.window_point(bounds.x + bounds.width, bounds.y + bounds.height)?;
            Area::new(
                (from.0 - origin.0, from.1 - origin.1),
                (to.0 - from.0, to.1 - from.1),
            )
        };
        if !piece.near(Area::new((0.0, 0.0), canvas), 0.0) {
            return None;
        }
        let groups = match self.screen {
            Screen::Design => self.design_parts(&node, palette, cx),
            Screen::Animate => self.animate_parts(&node, palette, cx),
            Screen::Preview => self.prototype_parts(&node, palette, cx),
        };
        let width = groups.iter().flatten().map(|(width, _)| width).sum::<f32>()
            + groups.len().saturating_sub(1) as f32 * APART
            + 2.0 * PAD
            + 2.0;
        if groups.is_empty() || width > canvas.0 - 2.0 * metrics::FLOAT_MARGIN {
            return None;
        }
        let mut taken = self.fixed_over_canvas(canvas);
        taken.extend(
            (self.floating_areas().into_iter()).map(|area| area.moved((-origin.0, -origin.1))),
        );
        taken.extend(self.route_marks(origin));
        let at = place(piece, (width, HEIGHT), canvas, &taken);
        let seen = if motion::enabled() {
            motion::brake(since.elapsed().as_secs_f32() / motion::OPEN.as_secs_f32())
        } else {
            1.0
        };
        // It comes from the layer.
        let away = if at.1 < piece.y { 6.0 } else { -6.0 } * (1.0 - seen);
        let mut children = Vec::new();
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                children.push(
                    div()
                        .flex_none()
                        .w(px(1.0))
                        .h(px(20.0))
                        .mx(px((APART - 1.0) / 2.0))
                        .bg(rgb(palette.border))
                        .into_any_element(),
                );
            }
            children.extend(group.into_iter().map(|(width, part)| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(width))
                    .child(part)
                    .into_any_element()
            }));
        }
        let bar = card(palette)
            .left(px(at.0))
            .top(px(at.1 + away))
            .w(px(width))
            .h(px(HEIGHT))
            .opacity(seen)
            .bg(rgb(palette.raised))
            .flex()
            .items_center()
            .px(px(PAD))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(children)
            .into_any_element();
        let list = (self.beside.list)
            .and_then(|list| self.beside_list(list, id, at, width, canvas, palette, cx));
        Some((bar, list))
    }

    /// A number that goes up and down.
    fn beside_stepper(
        &self,
        (name, label): (&'static str, &'static str),
        value: String,
        width: f32,
        [less, more]: [Option<Change>; 2],
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Part> {
        let step = |index: usize, icon, label, change: Option<Change>, cx: &mut Context<Self>| {
            let available = change.is_some();
            command(
                (name, index),
                icon,
                label,
                available,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.close_beside();
                    if let Some(change) = &change {
                        change(this, cx);
                    }
                }),
            )
        };
        let less = step(0, Icon::Minus, strings::less(), less, cx);
        let more = step(1, Icon::Plus, strings::more(), more, cx);
        vec![
            (BUTTON, less),
            (
                width,
                div()
                    .id((name, 2_usize))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .tooltip(tooltip(label, palette))
                    .child(value)
                    .into_any_element(),
            ),
            (BUTTON, more),
        ]
    }

    /// Something that opens a list.
    fn beside_opener(
        &self,
        list: List,
        label: &'static str,
        content: AnyElement,
        width: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Part {
        let open = self.beside.list == Some(list);
        let button = control(("beside-list", list as usize), palette, false)
            .w_full()
            .gap(px(6.0))
            .when(open, |this| this.bg(rgb(palette.selected_soft)))
            .tooltip(tooltip(label, palette))
            .child(content)
            .child(
                icon_image(Icon::ChevronDown, palette.text_muted)
                    .flex_none()
                    .size(px(metrics::ICON_SMALL)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_beside(list, window, cx);
            }));
        (width, button.into_any_element())
    }

    /// The number of a field, a step at a time.
    fn field_stepper(
        &self,
        node: &Node,
        field: Field,
        by: f64,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Part> {
        let value = field.value(node);
        let id = node.id;
        let change = |by: f64| {
            let next = crate::inspector::stepped(node, field, by)?;
            (next != value && field.editable_on(node)).then(|| {
                Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
                    this.commit_field(id, field, &next, false, cx);
                }) as Change
            })
        };
        let changes = [change(-by), change(by)];
        let name = match field {
            Field::FontSize => "beside-size",
            Field::Radius => "beside-radius",
            _ => "beside-opacity",
        };
        let width = if field == Field::Opacity { 44.0 } else { 34.0 };
        let shown = if field == Field::Opacity {
            format!("{value} %")
        } else {
            value.clone()
        };
        self.beside_stepper(
            (name, field.label_for(node)),
            shown,
            width,
            changes,
            palette,
            cx,
        )
    }

    fn design_parts(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Vec<Part>> {
        let id = node.id;
        let mut groups = Vec::new();
        let text = match &node.kind {
            NodeKind::Text { style, .. } if Field::FontFamily.editable_on(node) => Some(style),
            _ => None,
        };
        if let Some(style) = text {
            let name = div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .child(style.family.clone())
                .into_any_element();
            groups.push(vec![self.beside_opener(
                List::Fonts,
                strings::font_catalog(),
                name,
                150.0,
                palette,
                cx,
            )]);
            groups.push(self.field_stepper(node, Field::FontSize, 1.0, palette, cx));
            groups.push(vec![self.weight_slider(id, style.weight, palette, cx)]);
        }
        if Field::Fill.available(node) && Field::Fill.editable_on(node) {
            groups.push(self.color_parts(node, palette, cx));
        }
        if text.is_some() {
            groups.push(
                (Choice::ALIGNS.iter().enumerate())
                    .map(|(index, choice)| {
                        let choice = *choice;
                        let button = segment(("beside-align", index), palette, false)
                            .size(px(BUTTON))
                            .px(px(0.0))
                            .child(icon_image(
                                choice.icon().unwrap_or(Icon::AlignLeft),
                                if choice.active(node) {
                                    palette.accent
                                } else {
                                    palette.text
                                },
                            ))
                            .tooltip(tooltip(strings::choice_label(choice), palette))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_beside();
                                this.apply_choice(id, choice, cx);
                            }));
                        (BUTTON, button.into_any_element())
                    })
                    .collect(),
            );
        } else {
            if Field::Radius.available(node) {
                groups.push(self.field_stepper(node, Field::Radius, 2.0, palette, cx));
            }
            groups.push(self.field_stepper(node, Field::Opacity, 10.0, palette, cx));
        }
        let more = icon_button(
            "beside-more",
            Icon::Settings,
            strings::layer_actions(),
            palette,
            false,
        )
        .on_click(cx.listener(|this, event: &designer_ui::ClickEvent, _, cx| {
            this.close_beside();
            this.layer_menu = Some(event.position());
            cx.notify();
        }));
        groups.push(vec![(BUTTON, more.into_any_element())]);
        groups
    }

    /// The color of a layer, which opens the palette, and others of the page.
    fn color_parts(&self, node: &Node, palette: &Palette, cx: &mut Context<Self>) -> Vec<Part> {
        let id = node.id;
        let dot =
            |name: (&'static str, usize), color, gradient, chosen: bool, label: SharedString| {
                let accent = palette.accent;
                div()
                    .id(name)
                    .tab_index(0)
                    .size(px(22.0))
                    .p(px(2.0))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(if chosen { accent } else { palette.raised }))
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(accent)))
                    .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    .tooltip(tooltip(label, palette))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .overflow_hidden()
                            .child(color_view::paint_sample(color, gradient, 3.0, palette)),
                    )
            };
        let mut parts = Vec::new();
        if let Some(color) = node.fill {
            let own = dot(
                ("beside-fill", 0),
                color,
                node.gradient.clone(),
                true,
                strings::fill().into(),
            )
            .on_click(cx.listener(
                move |this, event: &designer_ui::ClickEvent, window, cx| {
                    this.close_beside();
                    let target = this.paint_target(id, Field::Fill);
                    this.open_picker(target, event.position(), window, cx);
                },
            ));
            parts.push((26.0, own.into_any_element()));
        }
        let plain = node.fill.filter(|_| node.gradient.is_none());
        let others = (self.colors_beside().into_iter()).filter(|color| Some(*color) != plain);
        for (index, color) in others.take(COLORS).enumerate() {
            let value = color_text(color);
            let other = dot(
                ("beside-color", index),
                color,
                None,
                false,
                value.clone().into(),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.close_beside();
                this.commit_field(id, Field::Fill, &value, false, cx);
            }));
            parts.push((26.0, other.into_any_element()));
        }
        parts
    }

    /// From the lightest letters to the heaviest ones.
    fn weight_slider(
        &self,
        id: NodeId,
        weight: u16,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Part {
        let weight = self.beside.weight.unwrap_or(weight);
        let track = WEIGHT_CELL * WEIGHTS.len() as f32;
        let along = (f32::from(weight.clamp(100, 900)) - 100.0) / 800.0;
        let knob = WEIGHT_CELL / 2.0 + along * (track - WEIGHT_CELL);
        let letter = |heavy: bool| {
            div()
                .w(px(16.0))
                .text_center()
                .font_weight(if heavy {
                    designer_ui::FontWeight(900.0)
                } else {
                    designer_ui::FontWeight(300.0)
                })
                .when(!heavy, |this| this.text_color(rgb(palette.text_muted)))
                .child("a")
        };
        let cells = WEIGHTS.into_iter().enumerate().map(|(index, wanted)| {
            div()
                .id(("beside-weight", index))
                .w(px(WEIGHT_CELL))
                .h_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.show_weight(id, wanted, cx);
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let dragged = event.dragging() && this.beside.weight.is_some();
                    if dragged && this.beside.weight != Some(wanted) {
                        this.show_weight(id, wanted, cx);
                    }
                }))
        });
        let slider = div()
            .id("beside-weights")
            .relative()
            .flex()
            .w(px(track))
            .h(px(BUTTON))
            .cursor_pointer()
            .tooltip(tooltip(
                format!(
                    "{}: {}",
                    strings::font_weight(),
                    crate::inspector::weight_label(weight)
                ),
                palette,
            ))
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(BUTTON / 2.0 - 2.0))
                    .w(px(track))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(rgb(palette.border)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(BUTTON / 2.0 - 2.0))
                    .w(px(knob))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(rgb(palette.accent)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(knob - 7.0))
                    .top(px(BUTTON / 2.0 - 7.0))
                    .size(px(14.0))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(palette.text))
                    .bg(rgb(palette.accent)),
            )
            .children(cells)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.keep_weight(id, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.keep_weight(id, cx)),
            );
        let whole = div()
            .flex()
            .items_center()
            .child(letter(false))
            .child(slider)
            .child(letter(true));
        (track + 32.0, whole.into_any_element())
    }

    /// Show a weight without giving it yet.
    fn show_weight(&mut self, id: NodeId, weight: u16, cx: &mut Context<Self>) {
        self.close_beside();
        let values = [(id, weight.to_string())];
        let place = (self.page, self.edit_state());
        self.preview = self
            .values_operations(place, Field::FontWeight, &values, false)
            .ok()
            .and_then(|operations| self.session.document().transact(&operations).ok())
            .map(|(document, _)| document);
        self.beside.weight = Some(weight);
        self.redraw(cx);
    }

    fn keep_weight(&mut self, id: NodeId, cx: &mut Context<Self>) {
        if let Some(weight) = self.beside.weight.take() {
            self.preview = None;
            self.commit_field(id, Field::FontWeight, &weight.to_string(), false, cx);
        }
    }

    fn curve_opener(
        &self,
        easing: designer_core::Easing,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Part {
        let content = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_none()
                    .w(px(24.0))
                    .h(px(20.0))
                    .child(small_curve(easing, palette.accent)),
            )
            .child(div().min_w_0().truncate().child(curve_name(easing)))
            .into_any_element();
        self.beside_opener(List::Curves, strings::curve(), content, 124.0, palette, cx)
    }

    fn animate_parts(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Vec<Part>> {
        let id = node.id;
        let keys = [
            (
                strings::position(),
                &[
                    Channel::Property(Property::X),
                    Channel::Property(Property::Y),
                ][..],
                94.0_f32,
            ),
            (
                strings::font_size(),
                &[
                    Channel::Property(Property::Width),
                    Channel::Property(Property::Height),
                ][..],
                86.0,
            ),
            (
                strings::rotation(),
                &[Channel::Property(Property::Rotation)][..],
                62.0,
            ),
            (
                strings::opacity(),
                &[Channel::Property(Property::Opacity)][..],
                96.0,
            ),
            (
                strings::fill(),
                &[Channel::Paint(designer_core::PaintPart::Fill)][..],
                84.0,
            ),
        ];
        let keys = (keys.into_iter().enumerate())
            .filter(|(_, (_, channels, _))| {
                !channels.contains(&Channel::Paint(designer_core::PaintPart::Fill))
                    || crate::inspector::Field::Fill.available(node)
            })
            .map(|(index, (label, properties, width))| {
                let states: Vec<_> = (properties.iter())
                    .map(|property| self.key_state(id, *property))
                    .collect();
                let moves = states.iter().any(|(keys, _)| *keys);
                let here = states.iter().all(|(_, here)| *here);
                let icon = if here { Icon::KeyFull } else { Icon::KeyEmpty };
                let color = if moves {
                    palette.accent
                } else {
                    palette.text_muted
                };
                let button = control(("beside-key", index), palette, false)
                    .gap(px(6.0))
                    .child(icon_image(icon, color).size(px(metrics::ICON_SMALL)))
                    .child(
                        div()
                            .when(moves, |this| {
                                this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                            })
                            .when(!moves, |this| this.text_color(rgb(palette.text_muted)))
                            .child(label),
                    )
                    .tooltip(tooltip(strings::toggle_key(), palette))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_beside();
                        this.toggle_keys(id, properties, cx);
                    }));
                (width, button.into_any_element())
            })
            .collect();
        let mut groups = vec![
            keys,
            vec![self.curve_opener(self.current_easing(), palette, cx)],
        ];
        if let Some((from, to, end)) = self.move_span(id).filter(|(from, to, _)| from < to) {
            let length = to - from;
            let change = |wanted: u32| {
                (wanted != length).then(|| {
                    Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
                        this.retime(id, wanted, cx);
                    }) as Change
                })
            };
            let less = length.saturating_sub(TIME_STEP).max(TIME_STEP).min(length);
            let changes = [
                change(less),
                change(
                    (length + TIME_STEP)
                        .min(end.saturating_sub(from))
                        .max(length),
                ),
            ];
            groups.push(self.beside_stepper(
                ("beside-time", strings::duration()),
                strings::milliseconds(length),
                66.0,
                changes,
                palette,
                cx,
            ));
        }
        groups
    }

    /// Give several properties a key at the playhead, or take away those
    /// there if every one has it.
    fn toggle_keys(&mut self, id: NodeId, properties: &'static [Channel], cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let (sequence, time_ms) = self.playhead(page);
        let evaluated = page.at_time(self.animation.time_ms);
        let Some(node) = evaluated.node(id) else {
            return;
        };
        let all = (properties.iter()).all(|property| self.key_state(id, *property).1);
        let operations: Vec<Operation> = (properties.iter())
            .filter_map(|channel| match *channel {
                Channel::Property(property) if all => {
                    let place = (self.page, sequence, id);
                    Some(timeline_view::removed_key(place, property, time_ms))
                }
                Channel::Property(property) => {
                    let value = self.moment_value(page, node, property);
                    self.key_operation(id, property, value)
                }
                Channel::Paint(part) if all => Some(Operation::RemovePaintKeyframe {
                    page: self.page,
                    sequence,
                    node: id,
                    part,
                    time_ms,
                }),
                Channel::Paint(part) => {
                    let value = designer_core::PaintValue::of(node, part);
                    Some(self.paint_key_at((sequence, time_ms), id, value))
                }
                Channel::Shape => None,
            })
            .collect();
        if let Some(property) = properties.first() {
            self.animation.channel = *property;
        }
        self.animation_commands(&operations, cx);
    }

    /// The tracks being edited: those of the active sequence or of the page.
    fn active_tracks(&self) -> Option<(&[Track], &[MorphTrack], u32)> {
        let animation = &self.session.document().page(self.page)?.animation;
        let sequence = (self.animation.active_sequence).and_then(|id| animation.sequence(id));
        Some(match sequence {
            Some(one) => (&one.tracks[..], &one.morph_tracks[..], one.duration_ms),
            None => (
                &animation.tracks[..],
                &animation.morph_tracks[..],
                animation.duration_ms,
            ),
        })
    }

    /// When a layer begins and ends to move, and when all of it ends.
    fn move_span(&self, id: NodeId) -> Option<(u32, u32, u32)> {
        let animation = &self.session.document().page(self.page)?.animation;
        let sequence = self.animation.active_sequence;
        let own = sequence.and_then(|id| animation.sequence(id));
        let end = own.map_or(animation.duration_ms, |own| own.duration_ms);
        let (from, to) = span(animation, own.map(|own| own.id), id)?;
        Some((from, to, end))
    }

    /// Make what a layer does last another time.
    fn retime(&mut self, id: NodeId, wanted: u32, cx: &mut Context<Self>) {
        let Some((tracks, shapes, _)) = self.active_tracks() else {
            return;
        };
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let sequence = self.playhead(page).0;
        let Some(whole) = span(&page.animation, sequence, id) else {
            return;
        };
        let place = (self.page, sequence, id);
        let (mut gone, mut kept) = (Vec::new(), Vec::new());
        for track in tracks.iter().filter(|track| track.node == id) {
            let times: Vec<u32> = track.keys.iter().map(|key| key.time_ms).collect();
            let Some(moved) = retimed(&times, whole, wanted) else {
                return;
            };
            for (key, time_ms) in track.keys.iter().zip(moved) {
                gone.push(timeline_view::removed_key(
                    place,
                    track.property,
                    key.time_ms,
                ));
                kept.push(timeline_view::placed_key(
                    place,
                    track.property,
                    designer_core::Keyframe { time_ms, ..*key },
                ));
            }
        }
        for track in shapes.iter().filter(|track| track.node == id) {
            let times: Vec<u32> = track.keys.iter().map(|key| key.time_ms).collect();
            let Some(moved) = retimed(&times, whole, wanted) else {
                return;
            };
            for (key, time_ms) in track.keys.iter().zip(moved) {
                gone.push(timeline_view::removed_shape(place, key.time_ms));
                kept.push(timeline_view::morph_operation(
                    self.page,
                    id,
                    sequence,
                    time_ms,
                    key.path.clone(),
                    key.easing,
                ));
            }
        }
        for track in (page.animation.paints(sequence).iter()).filter(|track| track.node == id) {
            let times: Vec<u32> = track.keys.iter().map(|key| key.time_ms).collect();
            let Some(moved) = retimed(&times, whole, wanted) else {
                return;
            };
            for (key, time_ms) in track.keys.iter().zip(moved) {
                gone.push(Operation::RemovePaintKeyframe {
                    page: self.page,
                    sequence,
                    node: id,
                    part: track.part,
                    time_ms: key.time_ms,
                });
                let value = key.value.clone();
                kept.push(timeline_view::paint_operation(
                    place, time_ms, value, key.easing,
                ));
            }
        }
        if let Some(route) = page.animation.route(sequence, id) {
            let times: Vec<u32> = route.bends.iter().map(|bend| bend.time_ms).collect();
            let moved = retimed(&times, whole, wanted).unwrap_or_default();
            let bends = (route.bends.iter().zip(moved))
                .map(|(bend, time_ms)| designer_core::Bend { time_ms, ..*bend });
            kept.push(Operation::SetRoute {
                page: self.page,
                sequence,
                node: id,
                bends: bends.collect(),
                faces: route.faces,
            });
        }
        gone.extend(kept);
        self.animation_commands(&gone, cx);
    }

    /// The interaction of a layer the bar is about.
    fn beside_interaction(&self, id: NodeId) -> Option<designer_core::PrototypeTransition> {
        let page = self.session.document().page(self.page)?;
        let own = || {
            let all = page.prototype.transitions.iter();
            all.filter(|change| change.node == id)
        };
        own()
            .find(|change| Some(key(change)) == self.interaction)
            .or_else(|| own().next())
            .cloned()
    }

    fn prototype_parts(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Vec<Part>> {
        let Some(change) = self.beside_interaction(node.id) else {
            let new = [
                (PrototypeTrigger::Click, strings::create_click_state()),
                (PrototypeTrigger::Hover, strings::create_hover_state()),
            ];
            let new = (new.into_iter().enumerate())
                .map(|(index, (trigger, label))| {
                    let button = control(("beside-new", index), palette, false)
                        .gap(px(6.0))
                        .child(icon_image(trigger_icon(trigger), palette.accent))
                        .child(strings::trigger_label(trigger))
                        .tooltip(tooltip(label, palette))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.create_prototype_state(trigger, cx);
                        }));
                    (124.0, button.into_any_element())
                })
                .collect();
            return vec![new];
        };
        let mut pages = self.session.document().pages.iter();
        let Some(page) = pages.find(|page| page.id == self.page) else {
            return Vec::new();
        };
        let which = key(&change);
        let label = |icon: Option<Icon>, sample, name: SharedString| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(6.0))
                .children(icon.map(|icon| icon_image(icon, palette.accent).flex_none()))
                .children(Option::map(sample, |sample| {
                    div()
                        .relative()
                        .flex_none()
                        .w(px(34.0))
                        .h(px(22.0))
                        .rounded(px(3.0))
                        .overflow_hidden()
                        .child(thumbnails::view(sample))
                }))
                .child(div().min_w_0().truncate().child(name))
                .into_any_element()
        };
        let trigger = label(
            Some(trigger_icon(change.trigger)),
            None,
            strings::trigger_label(change.trigger).into(),
        );
        let state = label(
            None,
            self.page_sample(page, Some(change.to), 34.0 / 22.0),
            state_name(&page.prototype, change.to).into(),
        );
        let goes = vec![
            self.beside_opener(
                List::Triggers,
                strings::trigger(),
                trigger,
                130.0,
                palette,
                cx,
            ),
            (
                20.0,
                icon_image(Icon::ChevronRight, palette.accent).into_any_element(),
            ),
            self.beside_opener(List::States, strings::goes_to(), state, 150.0, palette, cx),
        ];
        let length = change.duration_ms;
        let set = |wanted: u32| {
            (wanted != length).then(|| {
                Box::new(move |this: &mut Self, cx: &mut Context<Self>| {
                    this.edit_interaction(which, |found| found.duration_ms = wanted, cx);
                }) as Change
            })
        };
        let changes = [
            set(length.saturating_sub(TIME_STEP).max(TIME_STEP).min(length)),
            set((length + TIME_STEP).min(designer_core::MAX_DURATION_MS)),
        ];
        let play = icon_button(
            "beside-play",
            Icon::Play,
            strings::try_interaction(),
            palette,
            false,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.try_interaction(which, cx)));
        vec![
            goes,
            vec![self.curve_opener(change.easing, palette, cx)],
            self.beside_stepper(
                ("beside-time", strings::duration()),
                strings::milliseconds(length),
                66.0,
                changes,
                palette,
                cx,
            ),
            vec![(BUTTON, play.into_any_element())],
        ]
    }

    /// The list that is open, on the side of the bar with more room.
    #[allow(clippy::too_many_arguments)]
    fn beside_list(
        &self,
        list: List,
        id: NodeId,
        at: (f32, f32),
        bar: f32,
        canvas: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let interaction = self.beside_interaction(id);
        // Where in the bar what opens it is, and the width of the list.
        let (from, width) = match list {
            List::Fonts => (PAD, 290.0),
            List::Triggers => (PAD, 170.0),
            List::States => (PAD + 150.0, 200.0),
            List::Curves if self.screen == Screen::Animate => (PAD + 276.0 + APART, 216.0),
            List::Curves => (PAD + 300.0 + APART, 216.0),
        };
        let margin = metrics::FLOAT_MARGIN;
        let under = canvas.1 - at.1 - HEIGHT - 6.0 - margin;
        let over = at.1 - 6.0 - margin;
        let below = under >= 260.0 || under >= over;
        let room = if below { under } else { over }.min(380.0);
        let x = (at.0 + from.min(bar - 40.0))
            .min(canvas.0 - width - margin)
            .max(margin);
        let row = |index: usize, icon: Icon, name: String, chosen: bool| {
            control(("beside-option", index), palette, false)
                .w_full()
                .gap(px(metrics::SPACE_S))
                .child(icon_image(icon, palette.text).flex_none())
                .child(div().flex_1().min_w_0().truncate().child(name))
                .when(chosen, |this| {
                    this.child(icon_image(Icon::Check, palette.accent).flex_none())
                })
        };
        let content: AnyElement = match list {
            List::Fonts => div()
                .id("beside-fonts")
                .max_h(px(room))
                .overflow_y_scroll()
                .children(self.font_picker_panel(id, palette, cx))
                .into_any_element(),
            List::Triggers => {
                let change = interaction?;
                let which = key(&change);
                let all = [
                    PrototypeTrigger::Click,
                    PrototypeTrigger::Hover,
                    PrototypeTrigger::HoverLeave,
                ];
                div()
                    .p(px(metrics::SPACE_XS))
                    .children(all.into_iter().enumerate().map(|(index, trigger)| {
                        let name = strings::trigger_label(trigger).to_owned();
                        row(
                            index,
                            trigger_icon(trigger),
                            name,
                            trigger == change.trigger,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.beside.list = None;
                            this.set_trigger(which, trigger, cx);
                        }))
                    }))
                    .into_any_element()
            }
            List::States => {
                let change = interaction?;
                let which = key(&change);
                let page = self.session.document().page(self.page)?;
                div()
                    .id("beside-states")
                    .max_h(px(room))
                    .overflow_y_scroll()
                    .p(px(metrics::SPACE_XS))
                    .children(
                        (page.prototype.states.iter().enumerate()).map(|(index, state)| {
                            let to = state.id;
                            let name = state_name(&page.prototype, to);
                            row(index, Icon::Page, name, to == change.to).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.beside.list = None;
                                    this.edit_interaction(which, |found| found.to = to, cx);
                                },
                            ))
                        }),
                    )
                    .into_any_element()
            }
            List::Curves => {
                let which = interaction.as_ref().map(key);
                let current = match (&interaction, self.screen) {
                    (Some(change), Screen::Preview) => change.easing,
                    _ => self.current_easing(),
                };
                let mine = self.my_curves();
                let known = known_curves().map(|(name, easing)| (name.to_owned(), easing));
                let tiles = known.into_iter().chain(mine).enumerate();
                div()
                    .id("beside-curves")
                    .flex()
                    .flex_wrap()
                    .max_h(px(room))
                    .overflow_y_scroll()
                    .gap(px(metrics::SPACE_XS))
                    .p(px(metrics::SPACE_S))
                    .children(tiles.map(|(index, (name, easing))| {
                        let chosen = easing == current;
                        let accent = palette.accent;
                        div()
                            .id(("beside-curve", index))
                            .tab_index(0)
                            .flex()
                            .flex_none()
                            .flex_col()
                            .items_center()
                            .gap(px(2.0))
                            .w(px(62.0))
                            .py(px(metrics::SPACE_XS))
                            .rounded(px(metrics::RADIUS))
                            .border_1()
                            .border_color(rgb(if chosen { accent } else { palette.border }))
                            .when(chosen, |this| this.bg(rgb(palette.selected_soft)))
                            .cursor_pointer()
                            .hover(|style| style.border_color(rgb(accent)))
                            .focus(|style| style.border_color(rgb(palette.focus_ring)))
                            .child(div().w(px(34.0)).h(px(30.0)).child(small_curve(
                                easing,
                                if chosen { accent } else { palette.text },
                            )))
                            .child(
                                div()
                                    .w_full()
                                    .text_center()
                                    .truncate()
                                    .text_size(px(metrics::TEXT_S))
                                    .child(name),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.beside.list = None;
                                match which.filter(|_| this.screen == Screen::Preview) {
                                    Some(which) => this.edit_interaction(
                                        which,
                                        |found| found.easing = easing,
                                        cx,
                                    ),
                                    None => this.use_curve(easing, cx),
                                }
                            }))
                    }))
                    .into_any_element()
            }
        };
        Some(
            card(palette)
                .left(px(x))
                .map(|this| {
                    if below {
                        this.top(px(at.1 + HEIGHT + 6.0))
                    } else {
                        this.bottom(px(canvas.1 - at.1 + 6.0))
                    }
                })
                .w(px(width))
                .bg(rgb(palette.raised))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(content)
                .into_any_element(),
        )
    }

    /// Make an interaction begin in another way, and stay on it.
    fn set_trigger(
        &mut self,
        which: InteractionKey,
        trigger: PrototypeTrigger,
        cx: &mut Context<Self>,
    ) {
        self.edit_interaction(which, |found| found.trigger = trigger, cx);
        self.interaction = Some((which.0, which.1, trigger));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: (f32, f32) = (1000.0, 700.0);
    const BAR: (f32, f32) = (400.0, HEIGHT);

    #[test]
    fn the_bar_goes_over_the_layer_and_under_it_without_room() {
        let piece = Area::new((200.0, 300.0), (150.0, 100.0));
        assert_eq!(
            place(piece, BAR, CANVAS, &[]),
            (200.0, 300.0 - GAP - HEIGHT)
        );
        let high = Area::new((200.0, 20.0), (150.0, 100.0));
        assert_eq!(place(high, BAR, CANVAS, &[]), (200.0, 120.0 + GAP));
    }

    #[test]
    fn the_bar_keeps_out_of_the_way_of_panels_and_inside_the_canvas() {
        let piece = Area::new((200.0, 300.0), (150.0, 100.0));
        let panel = Area::new((150.0, 200.0), (300.0, 90.0));
        let at = place(piece, BAR, CANVAS, &[panel]);
        assert!(!Area::new(at, BAR).near(panel, 0.0));
        assert!(!Area::new(at, BAR).near(piece, 0.0));
        let aside = Area::new((900.0, 300.0), (90.0, 90.0));
        let (x, _) = place(aside, BAR, CANVAS, &[]);
        assert!(x + BAR.0 <= CANVAS.0);
        // A layer as large as the canvas leaves no other place than over it.
        let whole = Area::new((-50.0, -50.0), (1200.0, 900.0));
        let (x, y) = place(whole, BAR, CANVAS, &[]);
        assert!(x >= 0.0 && y >= 0.0 && y + BAR.1 <= CANVAS.1);
    }

    #[test]
    fn another_duration_keeps_the_first_key_and_the_order() {
        assert_eq!(
            retimed(&[100, 200, 300], (100, 300), 400),
            Some(vec![100, 300, 500])
        );
        // Those of another track of the layer may begin later.
        assert_eq!(retimed(&[200], (100, 300), 100), Some(vec![150]));
        assert_eq!(retimed(&[100, 101, 300], (100, 300), 50), None);
        assert_eq!(retimed(&[100], (100, 100), 50), None);
    }
}
