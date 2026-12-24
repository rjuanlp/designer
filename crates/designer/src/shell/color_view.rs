//! The color palette: a floating panel that edits a fill, a stroke, the
//! canvas or a saved color, and the gradient of a fill.
//!
//! While something in it is dragged the document shows the result, worked
//! out once per frame; letting go commits one transaction.
use super::*;
use crate::color_space::Hsv;
use crate::inspector::{self, Field};
use crate::shell::inspector_view::Target;
use crate::text_field::view::FieldView;
use designer_core::{Gradient, GradientKind, GradientStop, MAX_GRADIENT_STOPS, StyleId, StyleSlot};
use designer_ui::{FocusHandle, linear_color_stop, linear_gradient, relative};

/// Width of the palette.
const WIDTH: f32 = 252.0;
/// Height of the square with the shades of a hue.
const SQUARE: f32 = 140.0;
/// Height of the hue, opacity and gradient bars.
const BAR: f32 = 14.0;
/// Side of the round marks that are dragged.
const KNOB: f32 = 14.0;
/// Side of the angle dial.
const DIAL: f32 = 28.0;
/// Side of the cells gradients and see-through colors are painted with.
const CELL: f32 = 4.0;
/// Most colors of the document offered.
const DOCUMENT_COLORS: usize = 18;

/// Colors to start from.
const BASE: [u32; 18] = [
    0x000000, 0x44474F, 0x8A8F98, 0xD5D8DE, 0xF5F5F5, 0xFFFFFF, 0xE5484D, 0xF76B15, 0xFFB224,
    0xF5D90A, 0x46A758, 0x12A594, 0x05A2C2, 0x0091FF, 0x3E63DD, 0x6E56CF, 0xAB4ABA, 0xE93D82,
];

/// What the palette changes.
#[derive(Clone, PartialEq)]
pub(super) enum PickTarget {
    Fill(Target),
    Stroke(Target),
    /// The shadow at this place in the effects of some layers.
    Effect(Target, usize),
    /// The new text being typed, which is not in the document yet.
    Draft,
    Canvas(PageId),
    Style(StyleId),
}

/// The value of a target.
#[derive(Clone, PartialEq)]
enum Paint {
    Solid(Color),
    Gradient(Gradient),
}

impl Paint {
    fn gradient(&self) -> Option<Gradient> {
        match self {
            Self::Solid(_) => None,
            Self::Gradient(gradient) => Some(gradient.clone()),
        }
    }

    /// The color being edited: the only one, or that of a stop.
    fn color(&self, stop: usize) -> Color {
        match self {
            Self::Solid(color) => *color,
            Self::Gradient(gradient) => gradient
                .stops
                .get(stop)
                .map_or(gradient.first_color(), |stop| stop.color),
        }
    }

    fn with_color(mut self, stop: usize, new: Color) -> Self {
        match &mut self {
            Self::Solid(color) => *color = new,
            Self::Gradient(gradient) => {
                if let Some(stop) = gradient.stops.get_mut(stop) {
                    stop.color = new;
                }
            }
        }
        self
    }
}

/// A part of the palette that is dragged over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Part {
    Square,
    Hue,
    Alpha,
    /// The bar with the stops of a gradient.
    Stops,
    /// The small picture of a free gradient, or the layer itself.
    Places,
    Angle,
}

/// A drag in progress.
#[derive(Clone, Copy)]
struct PickDrag {
    part: Part,
    /// Where the part is in the window.
    area: Bounds<Pixels>,
    /// The latest pointer, with Shift, until a frame shows it.
    pointer: Option<(Point<Pixels>, bool)>,
}

/// The open palette.
pub(super) struct Picker {
    target: PickTarget,
    /// The panel, to know whether the keyboard is in it.
    focus: FocusHandle,
    /// Where it was asked for.
    at: Point<Pixels>,
    hsv: Hsv,
    /// The gradient stop being edited.
    stop: usize,
    drag: Option<PickDrag>,
    /// The value being dragged, not in the document yet.
    draft: Option<Paint>,
    /// Where each part was painted last.
    areas: Rc<RefCell<HashMap<Part, Bounds<Pixels>>>>,
    hex: designer_ui::Entity<FieldView>,
    opacity: designer_ui::Entity<FieldView>,
    angle: designer_ui::Entity<FieldView>,
    /// Colors the page already uses.
    used: Vec<Color>,
}

impl Picker {
    /// Its fields, which may hold a value not accepted yet.
    pub(super) fn fields(&self) -> [&designer_ui::Entity<FieldView>; 3] {
        [&self.hex, &self.opacity, &self.angle]
    }
}

/// The colors a page uses, most frequent first.
pub(super) fn page_colors(page: &Page) -> Vec<Color> {
    /// How often each color appears, and when it was first seen.
    type Found = HashMap<[u8; 4], (usize, usize)>;
    fn walk(nodes: &[SharedNode], found: &mut Found) {
        for node in nodes {
            let stops = node.gradient.iter().flat_map(|gradient| &gradient.stops);
            let plain = node.fill.filter(|_| node.gradient.is_none());
            let stroke = node.stroke.map(|stroke| stroke.color);
            for color in plain
                .into_iter()
                .chain(stroke)
                .chain(stops.map(|stop| stop.color))
            {
                let order = found.len();
                let key = [color.r, color.g, color.b, color.a];
                found.entry(key).or_insert((0, order)).0 += 1;
            }
            walk(&node.children, found);
        }
    }
    let mut found = Found::new();
    walk(&page.nodes, &mut found);
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by_key(|(_, (times, order))| (std::cmp::Reverse(*times), *order));
    found.truncate(DOCUMENT_COLORS);
    let color = |([r, g, b, a], _): ([u8; 4], _)| Color { r, g, b, a };
    found.into_iter().map(color).collect()
}

/// Put a stop at another position, keeping them in order. Returns its new
/// index.
fn move_stop(gradient: &mut Gradient, index: usize, position: f64) -> usize {
    if index >= gradient.stops.len() {
        return index;
    }
    let mut stop = gradient.stops.remove(index);
    stop.position = position.clamp(0.0, 1.0);
    // Among equal positions it stays on the side it came from.
    let to = gradient
        .stops
        .iter()
        .enumerate()
        .filter(|(other, known)| {
            known.position < stop.position || (known.position == stop.position && *other < index)
        })
        .count();
    gradient.stops.insert(to, stop);
    to
}

/// Add a stop with the color already seen there. Returns its index.
fn add_stop(gradient: &mut Gradient, position: f64) -> usize {
    let stop = GradientStop::new(position, gradient.color_at(position));
    let to = gradient
        .stops
        .iter()
        .filter(|known| known.position <= position)
        .count();
    gradient.stops.insert(to, stop);
    to
}

/// The middle of the widest gap between stops.
fn widest_gap(gradient: &Gradient) -> f64 {
    let mut places: Vec<f64> = gradient.stops.iter().map(|stop| stop.position).collect();
    places.insert(0, 0.0);
    places.push(1.0);
    places
        .windows(2)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        .map_or(0.5, |pair| (pair[0] + pair[1]) / 2.0)
}

/// The gradient a plain color turns into.
fn gradient_from(kind: GradientKind, color: Color) -> Gradient {
    let next = Hsv::of(color, Hsv::default()).companion();
    if kind != GradientKind::Free {
        return Gradient::between(kind, 90.0, color, next.color(color.a));
    }
    let place = |x, y, position, color| GradientStop {
        x,
        y,
        ..GradientStop::new(position, color)
    };
    Gradient {
        kind,
        angle: 0.0,
        stops: vec![
            place(0.12, 0.15, 0.0, color),
            place(0.88, 0.3, 0.5, next.color(color.a)),
            place(0.45, 0.9, 1.0, next.companion().color(color.a)),
        ],
    }
}

/// A sample of a color or gradient, over a checkerboard if it is see-through.
pub(super) fn paint_sample(
    color: Color,
    gradient: Option<Gradient>,
    cell: f32,
    palette: &Palette,
) -> impl IntoElement + use<> {
    let checks = [rgb(palette.panel), rgb(palette.border)];
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let clear = match &gradient {
                Some(gradient) => gradient.stops.iter().any(|stop| stop.color.a < 255),
                None => color.a < 255,
            };
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let cells = |size: f32| {
                let (columns, rows) = ((width / size).ceil(), (height / size).ceil());
                (0..rows as usize).flat_map(move |y| {
                    (0..columns as usize).map(move |x| (x as f32 * size, y as f32 * size, x + y))
                })
            };
            let quad = |x: f32, y: f32, size: f32| {
                Bounds::new(
                    bounds.origin + designer_ui::point(px(x), px(y)),
                    designer_ui::size(px(size.min(width - x)), px(size.min(height - y))),
                )
            };
            if clear {
                for (x, y, n) in cells(CELL) {
                    window.paint_quad(designer_ui::fill(quad(x, y, CELL), checks[n % 2]));
                }
            }
            let Some(gradient) = &gradient else {
                window.paint_quad(designer_ui::fill(bounds, thumbnails::hsla(color)));
                return;
            };
            let (w, h) = (f64::from(width.max(1.0)), f64::from(height.max(1.0)));
            for (x, y, _) in cells(cell) {
                let at = |x: f32| {
                    let (x, y) = (f64::from(x) / w, f64::from(y + cell / 2.0) / h);
                    thumbnails::hsla(gradient.color_in(x, y, w, h))
                };
                // Each cell blends across, so only the rows are visible steps.
                let blend = linear_gradient(
                    90.0,
                    linear_color_stop(at(x), 0.0),
                    linear_color_stop(at(x + cell), 1.0),
                );
                window.paint_quad(designer_ui::fill(quad(x, y, cell), blend));
            }
        },
    )
    .size_full()
}

impl Shell {
    /// Open the palette next to a point, or close it if it already edits
    /// the same thing.
    pub(super) fn open_picker(
        &mut self,
        target: PickTarget,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(paint) = self.pick_paint(&target) else {
            return;
        };
        let palette = self.palette();
        let shell = cx.weak_entity();
        let mut field = |inset: f32, set: fn(&mut Self, &str, &mut Context<Self>)| {
            let shell = shell.clone();
            cx.new(|cx| {
                FieldView::new(String::new(), palette, window, cx, move |text, _, cx| {
                    // The next frame puts the value that results in the field.
                    let _ = shell.update(cx, |this, cx| set(this, &text, cx));
                    String::new()
                })
                .with_inset(inset)
            })
        };
        let (hex, opacity, angle) = (
            field(metrics::SPACE_S, Self::type_hex),
            field(metrics::SPACE_S, Self::type_opacity),
            field(metrics::SPACE_S, Self::type_angle),
        );
        self.picker = Some(Picker {
            target,
            focus: cx.focus_handle(),
            at,
            hsv: Hsv::of(paint.color(0), Hsv::default()),
            stop: 0,
            drag: None,
            draft: None,
            areas: Rc::default(),
            hex,
            opacity,
            angle,
            used: self.current_page().map(page_colors).unwrap_or_default(),
        });
        cx.notify();
    }

    /// The target of the palette for a paint field of a layer.
    pub(super) fn paint_target(&self, id: NodeId, field: Field) -> PickTarget {
        if self.typing_new_text() {
            return PickTarget::Draft;
        }
        let target = self.target_with(id);
        if field == Field::Fill {
            PickTarget::Fill(target)
        } else {
            PickTarget::Stroke(target)
        }
    }

    /// What a target is painted with in the document, if it still exists.
    fn pick_paint(&self, target: &PickTarget) -> Option<Paint> {
        let first = |target: &Target| {
            let node = target.nodes.first()?;
            (target.page == self.page && target.state == self.edit_state())
                .then(|| {
                    let page = self.staged()?;
                    page.node(*node).cloned()
                })
                .flatten()
        };
        match target {
            PickTarget::Fill(target) => {
                let node = first(target)?;
                match node.gradient {
                    Some(gradient) => Some(Paint::Gradient(gradient)),
                    None => node.fill.map(Paint::Solid),
                }
            }
            PickTarget::Stroke(target) => first(target)?
                .stroke
                .map(|stroke| Paint::Solid(stroke.color)),
            PickTarget::Effect(target, index) => {
                self.effect_color(target, *index).map(Paint::Solid)
            }
            PickTarget::Draft => {
                let edit = self.text_edit.as_ref()?;
                Some(Paint::Solid(edit.fill))
            }
            PickTarget::Canvas(id) => {
                let page = self
                    .session
                    .document()
                    .page(*id)
                    .filter(|_| *id == self.page)?;
                Some(Paint::Solid(page.background))
            }
            PickTarget::Style(id) => {
                let style = self.session.document().styles.colors.get(id)?;
                Some(match &style.gradient {
                    Some(gradient) => Paint::Gradient(gradient.clone()),
                    None => Paint::Solid(style.color),
                })
            }
        }
    }

    /// The value to show: the one being dragged, or the document's.
    fn shown_paint(&self) -> Option<Paint> {
        let picker = self.picker.as_ref()?;
        let kept = self.pick_paint(&picker.target)?;
        Some(picker.draft.clone().unwrap_or(kept))
    }

    /// The operations that give the target a value.
    fn pick_operations(&self, target: &PickTarget, paint: &Paint) -> Option<Vec<Operation>> {
        let (layers, field) = match target {
            PickTarget::Fill(layers) => (layers, Field::Fill),
            PickTarget::Stroke(layers) => (layers, Field::StrokeColor),
            _ => {
                let color = paint.color(0);
                return match target {
                    PickTarget::Canvas(page) => Some(vec![Operation::SetPageBackground {
                        page: *page,
                        // It is what is behind everything, so it is opaque.
                        background: Color { a: 255, ..color },
                    }]),
                    PickTarget::Style(style) => {
                        let known = self.session.document().styles.colors.get(style)?;
                        Some(vec![Operation::UpdateColorStyle {
                            style: *style,
                            name: known.name.clone(),
                            color,
                            gradient: paint.gradient(),
                        }])
                    }
                    PickTarget::Effect(layers, index) => {
                        let page = self.staged().filter(|page| page.id == layers.page)?;
                        let kind = page.node(*layers.nodes.first()?)?.effects.get(*index)?.kind;
                        let change = effects_view::at(*index, kind, |effect| effect.color = color);
                        Some(self.kept(effects_view::operations(&page, &layers.nodes, change)))
                    }
                    _ => None,
                };
            }
        };
        let page = self.session.document().page(layers.page)?;
        let nodes = layers.nodes.iter().copied().filter(|id| {
            page.node(*id).is_some_and(|node| {
                field.available(node)
                    && field.editable_on(node)
                    && !matches!(node.kind, NodeKind::Group)
            })
        });
        match paint {
            Paint::Gradient(gradient) => {
                let given = nodes.map(|node| Operation::SetGradient {
                    page: layers.page,
                    node,
                    gradient: gradient.clone(),
                });
                Some(self.kept(given.collect()))
            }
            Paint::Solid(color) => {
                let values: Vec<_> = nodes
                    .map(|node| (node, inspector::color_text(*color)))
                    .collect();
                self.values_operations((layers.page, layers.state), field, &values, false)
                    .ok()
            }
        }
    }

    /// Give the target a value for good.
    fn commit_paint(&mut self, paint: Paint, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        picker.draft = None;
        picker.drag = None;
        let target = picker.target.clone();
        if target == PickTarget::Draft {
            if let Some(edit) = &mut self.text_edit {
                edit.fill = paint.color(0);
            }
            self.refresh_text(cx);
            return;
        }
        self.preview = None;
        if self.pick_paint(&target).as_ref() != Some(&paint)
            && let Some(operations) = self.pick_operations(&target, &paint)
        {
            self.apply_edit(&operations, cx);
        } else {
            self.redraw(cx);
        }
    }

    /// Show the result of the drag for the latest pointer, once per frame.
    pub(super) fn preview_pick(&mut self) {
        let Some((point, shift)) = self
            .picker
            .as_mut()
            .and_then(|picker| picker.drag.as_mut()?.pointer.take())
        else {
            return;
        };
        self.drag_pick(point, shift);
        let Some(picker) = &self.picker else {
            return;
        };
        let (target, Some(paint)) = (picker.target.clone(), picker.draft.clone()) else {
            return;
        };
        if target == PickTarget::Draft {
            return;
        }
        self.preview = self
            .pick_operations(&target, &paint)
            .and_then(|operations| self.session.document().transact(&operations).ok())
            .map(|(document, _)| document);
        self.touch();
    }

    /// Work out the value for a pointer over the part being dragged.
    fn drag_pick(&mut self, point: Point<Pixels>, shift: bool) {
        let Some(mut paint) = self.shown_paint() else {
            return;
        };
        let Some(picker) = &mut self.picker else {
            return;
        };
        let Some(PickDrag { part, area, .. }) = picker.drag else {
            return;
        };
        let along = |at: Pixels, start: Pixels, size: Pixels| {
            (f64::from(at - start) / f64::from(size).max(1.0)).clamp(0.0, 1.0)
        };
        let x = along(point.x, area.origin.x, area.size.width);
        let y = along(point.y, area.origin.y, area.size.height);
        let alpha = paint.color(picker.stop).a;
        match part {
            Part::Square | Part::Hue => {
                if part == Part::Hue {
                    picker.hsv.hue = x;
                } else {
                    picker.hsv.saturation = x;
                    picker.hsv.value = 1.0 - y;
                }
                paint = paint.with_color(picker.stop, picker.hsv.color(alpha));
            }
            Part::Alpha => {
                let color = paint.color(picker.stop);
                let a = (x * 255.0).round() as u8;
                paint = paint.with_color(picker.stop, Color { a, ..color });
            }
            Part::Stops | Part::Places | Part::Angle => {
                let Paint::Gradient(gradient) = &mut paint else {
                    return;
                };
                match part {
                    Part::Stops => picker.stop = move_stop(gradient, picker.stop, x),
                    Part::Places => {
                        if let Some(stop) = gradient.stops.get_mut(picker.stop) {
                            (stop.x, stop.y) = (x, y);
                        }
                    }
                    _ => {
                        let center = area.center();
                        let (dx, dy) = (point.x - center.x, point.y - center.y);
                        let angle = f64::from(dy).atan2(f64::from(dx)).to_degrees();
                        let step = if shift { 15.0 } else { 1.0 };
                        gradient.angle = ((angle / step).round() * step).rem_euclid(360.0);
                    }
                }
            }
        }
        picker.draft = Some(paint);
    }

    /// Start dragging a part, from a press on it.
    fn start_pick(
        &mut self,
        part: Part,
        area: Option<Bounds<Pixels>>,
        event: &MouseDownEvent,
        jump: bool,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let Some(picker) = &mut self.picker else {
            return;
        };
        let Some(area) = area.or_else(|| picker.areas.borrow().get(&part).copied()) else {
            return;
        };
        picker.drag = Some(PickDrag {
            part,
            area,
            pointer: jump.then_some((event.position, event.modifiers.shift)),
        });
        cx.notify();
    }

    fn pick_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let Some(drag) = &mut picker.drag else {
            return;
        };
        if event.pressed_button.is_none() {
            // The button was let go outside the window.
            self.end_pick(cx);
            return;
        }
        drag.pointer = Some((event.position, event.modifiers.shift));
        cx.notify();
    }

    fn end_pick(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.picker.as_mut().and_then(|picker| picker.drag.as_mut()) else {
            return;
        };
        if let Some((point, shift)) = drag.pointer.take() {
            self.drag_pick(point, shift);
        }
        let draft = self.picker.as_mut().and_then(|picker| {
            picker.drag = None;
            picker.draft.take()
        });
        match draft {
            Some(paint) => self.commit_paint(paint, cx),
            None => cx.notify(),
        }
    }

    /// Escape gives up the drag, or closes the palette. Returns whether
    /// there was one.
    pub(super) fn cancel_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };
        if picker.drag.take().is_some() {
            picker.draft = None;
            self.preview = None;
        } else {
            // What had the keyboard in the palette goes away with it.
            window.focus(&self.focus);
            self.picker = None;
        }
        self.redraw(cx);
        true
    }

    /// Give the edited color a new value for good.
    fn choose_color(&mut self, color: Color, cx: &mut Context<Self>) {
        let (Some(paint), Some(picker)) = (self.shown_paint(), &self.picker) else {
            return;
        };
        self.commit_paint(paint.with_color(picker.stop, color), cx);
    }

    fn type_hex(&mut self, text: &str, cx: &mut Context<Self>) {
        let (Some(paint), Some(picker)) = (self.shown_paint(), &self.picker) else {
            return;
        };
        let typed = text.trim().trim_start_matches('#').len();
        match inspector::parse_color(text) {
            Some(color) => {
                // Six digits say nothing about the opacity.
                let a = if typed == 8 {
                    color.a
                } else {
                    paint.color(picker.stop).a
                };
                self.choose_color(Color { a, ..color }, cx);
            }
            None => self.refuse_value(cx),
        }
    }

    fn type_opacity(&mut self, text: &str, cx: &mut Context<Self>) {
        let (Some(paint), Some(picker)) = (self.shown_paint(), &self.picker) else {
            return;
        };
        let color = paint.color(picker.stop);
        match number(text, '%') {
            Some(percent) => {
                let a = (percent.clamp(0.0, 100.0) * 2.55).round() as u8;
                self.choose_color(Color { a, ..color }, cx);
            }
            None => self.refuse_value(cx),
        }
    }

    fn type_angle(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(Paint::Gradient(mut gradient)) = self.shown_paint() else {
            return;
        };
        match number(text, '°') {
            Some(angle) => {
                gradient.angle = angle.rem_euclid(360.0);
                self.commit_paint(Paint::Gradient(gradient), cx);
            }
            None => self.refuse_value(cx),
        }
    }

    fn refuse_value(&mut self, cx: &mut Context<Self>) {
        self.status = Some(strings::invalid_property().into());
        cx.notify();
    }

    /// Change to a plain color or to a kind of gradient.
    fn choose_kind(&mut self, kind: Option<GradientKind>, cx: &mut Context<Self>) {
        let (Some(paint), Some(picker)) = (self.shown_paint(), &mut self.picker) else {
            return;
        };
        let next = match (paint, kind) {
            (paint, None) => Paint::Solid(paint.color(picker.stop)),
            (Paint::Solid(color), Some(kind)) => Paint::Gradient(gradient_from(kind, color)),
            (Paint::Gradient(gradient), Some(kind)) => {
                Paint::Gradient(Gradient { kind, ..gradient })
            }
        };
        if kind.is_none() || matches!(&next, Paint::Gradient(g) if picker.stop >= g.stops.len()) {
            picker.stop = 0;
        }
        self.commit_paint(next, cx);
    }

    /// Add a color to the gradient where there is most room.
    fn add_gradient_color(&mut self, cx: &mut Context<Self>) {
        let Some(Paint::Gradient(mut gradient)) = self.shown_paint() else {
            return;
        };
        if gradient.stops.len() >= MAX_GRADIENT_STOPS {
            return;
        }
        let position = widest_gap(&gradient);
        let middle = gradient.free_color(0.5, 0.5);
        let index = add_stop(&mut gradient, position);
        if gradient.kind == GradientKind::Free {
            let stop = &mut gradient.stops[index];
            (stop.x, stop.y, stop.color) = (0.5, 0.5, middle);
        }
        if let Some(picker) = &mut self.picker {
            picker.stop = index;
        }
        self.commit_paint(Paint::Gradient(gradient), cx);
    }

    fn remove_gradient_color(&mut self, cx: &mut Context<Self>) {
        let (Some(Paint::Gradient(mut gradient)), Some(picker)) =
            (self.shown_paint(), &mut self.picker)
        else {
            return;
        };
        if gradient.stops.len() <= 2 || picker.stop >= gradient.stops.len() {
            return;
        }
        gradient.stops.remove(picker.stop);
        picker.stop = picker.stop.min(gradient.stops.len() - 1);
        self.commit_paint(Paint::Gradient(gradient), cx);
    }

    /// A press on the empty part of the gradient bar or picture adds a color
    /// there and starts dragging it.
    fn press_gradient(&mut self, part: Part, event: &MouseDownEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let (Some(Paint::Gradient(mut gradient)), Some(picker)) =
            (self.shown_paint(), &mut self.picker)
        else {
            return;
        };
        let area = picker.areas.borrow().get(&part).copied();
        let Some(area) = area.filter(|_| gradient.stops.len() < MAX_GRADIENT_STOPS) else {
            return;
        };
        let place = |at: Pixels, start: Pixels, size: Pixels| {
            (f64::from(at - start) / f64::from(size).max(1.0)).clamp(0.0, 1.0)
        };
        let x = place(event.position.x, area.origin.x, area.size.width);
        let y = place(event.position.y, area.origin.y, area.size.height);
        picker.stop = if part == Part::Places {
            let color = gradient.free_color(x, y);
            let position = widest_gap(&gradient);
            let index = add_stop(&mut gradient, position);
            let stop = &mut gradient.stops[index];
            (stop.x, stop.y, stop.color) = (x, y, color);
            index
        } else {
            add_stop(&mut gradient, x)
        };
        picker.draft = Some(Paint::Gradient(gradient));
        self.start_pick(part, Some(area), event, true, cx);
    }

    /// Keep the palette in step with the document, and close it when what it
    /// edits is gone.
    pub(super) fn sync_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let still = |this: &Self, picker: &Picker| match &picker.target {
            PickTarget::Fill(target)
            | PickTarget::Stroke(target)
            | PickTarget::Effect(target, _) => this
                .selection
                .is_some_and(|_| target.nodes == this.selected_nodes()),
            PickTarget::Draft => this.typing_new_text(),
            PickTarget::Canvas(_) => this.selection.is_none(),
            PickTarget::Style(_) => this.screen.edits(),
        };
        let open = !self.covered() && (self.picker.as_ref()).is_some_and(|p| still(self, p));
        let paint = self.shown_paint().filter(|_| open);
        let palette = self.palette();
        let Some(picker) = &mut self.picker else {
            return;
        };
        let Some(paint) = paint else {
            if picker.draft.is_some() {
                self.preview = None;
            }
            if picker.focus.contains_focused(window, cx) {
                window.focus(&self.focus);
            }
            self.picker = None;
            return;
        };
        if let Paint::Gradient(gradient) = &paint {
            // Undoing may have taken the edited color away.
            picker.stop = picker.stop.min(gradient.stops.len() - 1);
            let angle = format!("{}°", inspector::number(gradient.angle));
            picker.angle.update(cx, |view, _| view.sync(angle, palette));
        }
        let color = paint.color(picker.stop);
        if picker.hsv.color(color.a) != color {
            picker.hsv = Hsv::of(color, picker.hsv);
        }
        let opacity = format!("{} %", (f64::from(color.a) / 2.55).round());
        picker
            .hex
            .update(cx, |view, _| view.sync(color.hex(), palette));
        picker
            .opacity
            .update(cx, |view, _| view.sync(opacity, palette));
    }

    /// The layers and the slot to link to a saved color. Not where the paint
    /// has keys: there the color goes to the key.
    fn link_slot<'a>(&self, target: &'a PickTarget) -> Option<(&'a Target, StyleSlot)> {
        let (target, slot) = saved_slot(target)?;
        let part = match slot {
            StyleSlot::Stroke => designer_core::PaintPart::Stroke,
            _ => designer_core::PaintPart::Fill,
        };
        let channel = crate::timeline::Channel::Paint(part);
        let keyed = self.showing_moment()
            && (target.nodes.iter()).any(|node| self.is_animated(*node, channel));
        (!keyed).then_some((target, slot))
    }

    /// Use a saved color: layers follow it from then on.
    fn use_saved_color(&mut self, style: StyleId, color: Color, cx: &mut Context<Self>) {
        let links = self.picker.as_ref().and_then(|picker| {
            let (target, slot) = self.link_slot(&picker.target)?;
            Some(link_operations(target, slot, style))
        });
        match links {
            Some(links) => self.apply_edit(&links, cx),
            None => {
                let styles = &self.session.document().styles.colors;
                match styles.get(&style).and_then(|own| own.gradient.clone()) {
                    Some(gradient) => self.commit_paint(Paint::Gradient(gradient), cx),
                    None => self.choose_color(color, cx),
                }
            }
        }
    }

    /// Keep the current color with the document, and link the layers to it.
    fn save_color(&mut self, cx: &mut Context<Self>) {
        let (Some(paint), Some(picker)) = (self.shown_paint(), &self.picker) else {
            return;
        };
        let styles = &self.session.document().styles;
        let mut operations = vec![Operation::AddColorStyle {
            name: strings::new_style_name("Color", styles.colors.len() + 1),
            color: paint.color(0),
            gradient: paint.gradient(),
        }];
        if let Some((target, slot)) = self.link_slot(&picker.target) {
            operations.extend(link_operations(target, slot, styles.next_id()));
        }
        self.apply_edit(&operations, cx);
    }

    /// The palette with everything behind it, if it is open.
    pub(super) fn picker_view(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let picker = self.picker.as_ref()?;
        let paint = self.shown_paint()?;
        let close =
            |this: &mut Self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                // Typing left in a field counts, as anywhere else.
                window.focus(&this.focus);
                cx.stop_propagation();
                let shell = cx.entity();
                window.defer(cx, move |_, cx| {
                    shell.update(cx, |this, cx| {
                        this.picker = None;
                        cx.notify();
                    });
                });
            };
        let panel = div()
            .id("color-palette")
            .track_focus(&picker.focus)
            .occlude()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_S))
            .p(px(metrics::SPACE_M))
            .rounded(px(metrics::RADIUS_L))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.raised))
            .shadow(vec![raised_shadow(palette, 1.5)])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .children(self.kind_row(picker, &paint, palette, cx))
            .children(self.gradient_editor(picker, &paint, palette, cx))
            .children(self.color_editor(picker, &paint, palette, cx))
            .children(self.swatch_groups(picker, palette, cx));
        // The panels are at the right, so it opens to the left of them.
        let corner = designer_ui::point(picker.at.x - px(metrics::SPACE_L), picker.at.y);
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(close))
                .on_mouse_down(MouseButton::Right, cx.listener(close))
                .child(Self::follow_pointer(cx))
                .children(self.layer_places(picker, &paint, palette, cx))
                .child(
                    designer_ui::anchored()
                        .anchor(designer_ui::Corner::TopRight)
                        .position(corner)
                        .snap_to_window_with_margin(px(metrics::SPACE_S))
                        .child(panel),
                )
                .into_any_element(),
        )
    }

    /// Plain color or a kind of gradient, for the fills that can have one.
    fn kind_row(
        &self,
        picker: &Picker,
        paint: &Paint,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !matches!(picker.target, PickTarget::Fill(_) | PickTarget::Style(_)) {
            return None;
        }
        let current = match paint {
            Paint::Solid(_) => None,
            Paint::Gradient(gradient) => Some(gradient.kind),
        };
        let kinds = [
            (None, Icon::FillSolid, strings::fill_solid()),
            (
                Some(GradientKind::Linear),
                Icon::GradientLinear,
                strings::gradient_name(GradientKind::Linear),
            ),
            (
                Some(GradientKind::Radial),
                Icon::GradientRadial,
                strings::gradient_name(GradientKind::Radial),
            ),
            (
                Some(GradientKind::Angular),
                Icon::GradientAngular,
                strings::gradient_name(GradientKind::Angular),
            ),
            (
                Some(GradientKind::Free),
                Icon::GradientFree,
                strings::gradient_name(GradientKind::Free),
            ),
        ];
        let options = kinds.map(|(kind, icon, label)| {
            segment(label, palette, current == kind)
                .flex_1()
                .px(px(metrics::SPACE_XS))
                .min_h(px(metrics::ROW_HEIGHT - 4.0))
                .child(icon_image(icon, palette.text))
                .tooltip(tooltip(label, palette))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_kind(kind, cx)))
        });
        Some(
            div()
                .flex()
                .p(px(2.0))
                .rounded(px(metrics::RADIUS))
                .bg(rgb(palette.well))
                .children(options)
                .into_any_element(),
        )
    }

    /// Follow the pointer wherever it goes, over the palette or outside it.
    fn follow_pointer(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shell = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moved = shell.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == designer_ui::DispatchPhase::Capture {
                        let _ = moved.update(cx, |this, cx| this.pick_moved(event, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == designer_ui::DispatchPhase::Capture
                        && event.button == MouseButton::Left
                    {
                        let _ = shell.update(cx, |this, cx| this.end_pick(cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// Record where a part is painted, for the drags over it.
    fn part_area(picker: &Picker, part: Part) -> impl IntoElement + use<> {
        let areas = picker.areas.clone();
        canvas(
            move |bounds, _, _| {
                areas.borrow_mut().insert(part, bounds);
            },
            |_, (), _, _| (),
        )
        .absolute()
        .size_full()
    }

    /// The marks of a gradient's colors at their places.
    fn stop_marks(
        &self,
        picker: &Picker,
        gradient: &Gradient,
        (part, area): (Part, Option<Bounds<Pixels>>),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        gradient
            .stops
            .iter()
            .enumerate()
            .map(|(index, stop)| {
                let (x, y) = if part == Part::Places {
                    (stop.x, stop.y)
                } else {
                    (stop.position, 0.5)
                };
                let name = match (part, area) {
                    (Part::Stops, _) => "gradient-stop",
                    (_, None) => "gradient-place",
                    (_, Some(_)) => "layer-place",
                };
                knob(stop.color, index == picker.stop, palette)
                    .id((name, index))
                    .map(|mark| match area {
                        Some(area) => mark
                            .left(area.origin.x + area.size.width * x as f32)
                            .top(area.origin.y + area.size.height * y as f32),
                        None => mark.left(relative(x as f32)).top(relative(y as f32)),
                    })
                    .occlude()
                    .cursor(designer_ui::CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            if let Some(picker) = &mut this.picker {
                                picker.stop = index;
                            }
                            this.start_pick(part, area, event, false, cx);
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// The colors of a free gradient on the layer itself.
    fn layer_places(
        &self,
        picker: &Picker,
        paint: &Paint,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let area = || {
            let PickTarget::Fill(target) = &picker.target else {
                return None;
            };
            let page = self.current_page()?;
            let bounds = designer_render::document::absolute_bounds(page, *target.nodes.first()?)?;
            let canvas = self.canvas.borrow();
            let (left, top) = canvas.window_point(bounds.x, bounds.y)?;
            let (right, bottom) =
                canvas.window_point(bounds.x + bounds.width, bounds.y + bounds.height)?;
            Some(Bounds::from_corners(
                designer_ui::point(px(left), px(top)),
                designer_ui::point(px(right), px(bottom)),
            ))
        };
        match paint {
            Paint::Gradient(gradient) if gradient.kind == GradientKind::Free => area()
                .map(|area| {
                    self.stop_marks(picker, gradient, (Part::Places, Some(area)), palette, cx)
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The colors of the gradient: where they are, and adding or removing.
    fn gradient_editor(
        &self,
        picker: &Picker,
        paint: &Paint,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Paint::Gradient(gradient) = paint else {
            return None;
        };
        let free = gradient.kind == GradientKind::Free;
        let (part, height) = if free {
            (Part::Places, SQUARE)
        } else {
            (Part::Stops, BAR)
        };
        // The bar goes from the first color to the last whatever the kind.
        let sample = Gradient {
            kind: if free {
                GradientKind::Free
            } else {
                GradientKind::Linear
            },
            angle: 0.0,
            ..gradient.clone()
        };
        let marks = self.stop_marks(picker, gradient, (part, None), palette, cx);
        let bar = div()
            .id("gradient-colors")
            .relative()
            .h(px(height))
            .cursor(designer_ui::CursorStyle::Crosshair)
            .tooltip(tooltip(strings::gradient_add_here(), palette))
            .child(framed(palette).child(paint_sample(
                gradient.first_color(),
                Some(sample),
                CELL,
                palette,
            )))
            .child(Self::part_area(picker, part))
            .children(marks)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.press_gradient(part, event, cx);
                }),
            );
        let count = gradient.stops.len();
        let turns = matches!(gradient.kind, GradientKind::Linear | GradientKind::Angular);
        let tools = div()
            .flex()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .child(
                muted(strings::gradient_color(picker.stop + 1, count), palette)
                    .flex_1()
                    .min_w_0()
                    .text_size(px(metrics::TEXT_S)),
            )
            .when(turns, |this| {
                this.child(self.angle_dial(picker, gradient.angle, palette, cx))
                    .child(div().w(px(52.0)).child(picker.angle.clone()))
            })
            .child(command(
                "gradient-add",
                Icon::Plus,
                strings::gradient_add(),
                count < MAX_GRADIENT_STOPS,
                palette,
                cx.listener(|this, _, _, cx| this.add_gradient_color(cx)),
            ))
            .child(command(
                "gradient-remove",
                Icon::Trash,
                strings::gradient_remove(),
                count > 2,
                palette,
                cx.listener(|this, _, _, cx| this.remove_gradient_color(cx)),
            ));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_S))
                .child(bar)
                .child(tools)
                .into_any_element(),
        )
    }

    /// A small circle turned to set the angle.
    fn angle_dial(
        &self,
        picker: &Picker,
        angle: f64,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (sin, cos) = angle.to_radians().sin_cos();
        let mark = 6.0;
        let at = |part: f64| px(DIAL / 2.0 + part as f32 * (DIAL / 2.0 - 6.0) - mark / 2.0 - 1.0);
        div()
            .id("gradient-angle")
            .relative()
            .flex_none()
            .size(px(DIAL))
            .rounded_full()
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.well))
            .cursor_pointer()
            .tooltip(tooltip(strings::gradient_angle(), palette))
            .child(Self::part_area(picker, Part::Angle))
            .child(
                div()
                    .absolute()
                    .left(at(cos))
                    .top(at(sin))
                    .size(px(mark))
                    .rounded_full()
                    .bg(rgb(palette.accent)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.start_pick(Part::Angle, None, event, true, cx);
                }),
            )
    }

    /// What a press on a part of the color editor does.
    fn press_part(
        part: Part,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static + use<> {
        let shell = cx.weak_entity();
        move |event, _, cx| {
            let _ = shell.update(cx, |this, cx| this.start_pick(part, None, event, true, cx));
        }
    }

    /// Shades, hue, opacity and the values as text.
    fn color_editor(
        &self,
        picker: &Picker,
        paint: &Paint,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let hsv = picker.hsv;
        let color = paint.color(picker.stop);
        let blend = |angle: f32, from: Color, to: Color| {
            linear_gradient(
                angle,
                linear_color_stop(thumbnails::hsla(from), 0.0),
                linear_color_stop(thumbnails::hsla(to), 1.0),
            )
        };
        let layer = || div().absolute().size_full();
        let pure = |hue: f64| {
            Hsv {
                hue,
                saturation: 1.0,
                value: 1.0,
            }
            .color(255)
        };
        let clear = |color: Color| Color { a: 0, ..color };
        let (white, black) = (Color::rgb(255, 255, 255), Color::rgb(0, 0, 0));
        let opaque = Color { a: 255, ..color };
        let mark = |x: f64, y: f64, color: Color| {
            knob(color, true, palette)
                .left(relative(x as f32))
                .top(relative(y as f32))
        };
        let square = div()
            .id("color-square")
            .relative()
            .h(px(SQUARE))
            .cursor(designer_ui::CursorStyle::Crosshair)
            .child(
                framed(palette)
                    .child(layer().bg(blend(90.0, white, pure(hsv.hue))))
                    .child(layer().bg(blend(180.0, clear(black), black))),
            )
            .child(Self::part_area(picker, Part::Square))
            .child(mark(hsv.saturation, 1.0 - hsv.value, opaque))
            .on_mouse_down(MouseButton::Left, Self::press_part(Part::Square, cx));
        let hues = (0..6).map(|sixth| {
            let from = f64::from(sixth) / 6.0;
            div()
                .flex_1()
                .h_full()
                .bg(blend(90.0, pure(from), pure(from + 1.0 / 6.0)))
        });
        let hue = div()
            .id("color-hue")
            .relative()
            .h(px(BAR))
            .cursor(designer_ui::CursorStyle::Crosshair)
            .child(framed(palette).flex().children(hues))
            .child(Self::part_area(picker, Part::Hue))
            .child(mark(hsv.hue, 0.5, pure(hsv.hue)))
            .on_mouse_down(MouseButton::Left, Self::press_part(Part::Hue, cx));
        let mut rows = vec![square.into_any_element(), hue.into_any_element()];
        let see_through = !matches!(picker.target, PickTarget::Canvas(_));
        if see_through {
            let fade = Gradient::between(GradientKind::Linear, 0.0, clear(color), opaque);
            rows.push(
                div()
                    .id("color-opacity")
                    .relative()
                    .h(px(BAR))
                    .cursor(designer_ui::CursorStyle::Crosshair)
                    .tooltip(tooltip(strings::color_opacity(), palette))
                    .child(framed(palette).child(paint_sample(color, Some(fade), CELL, palette)))
                    .child(Self::part_area(picker, Part::Alpha))
                    .child(mark(f64::from(color.a) / 255.0, 0.5, opaque))
                    .on_mouse_down(MouseButton::Left, Self::press_part(Part::Alpha, cx))
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .flex()
                .gap(px(metrics::SPACE_S))
                .child(div().flex_1().min_w_0().child(picker.hex.clone()))
                .when(see_through, |this| {
                    this.child(div().w(px(72.0)).child(picker.opacity.clone()))
                })
                .into_any_element(),
        );
        rows
    }

    /// Colors to choose from: common ones, those in use and the saved ones.
    fn swatch_groups(
        &self,
        picker: &Picker,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let swatch = |name: (&'static str, usize),
                      color: Color,
                      gradient: Option<Gradient>,
                      label: SharedString| {
            div()
                .id(name)
                .flex_none()
                .size(px(metrics::SWATCH + metrics::SPACE_XS))
                .rounded(px(metrics::SPACE_XS))
                .border_1()
                .border_color(rgb(palette.border))
                .overflow_hidden()
                .cursor_pointer()
                .hover(|style| style.border_color(rgb(palette.accent)))
                .tooltip(tooltip(label, palette))
                .child(paint_sample(color, gradient, CELL, palette))
        };
        let group =
            |title: Option<&'static str>, action: Option<AnyElement>, items: Vec<AnyElement>| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .children(title.map(|title| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(muted(title, palette).text_size(px(metrics::TEXT_S)))
                            .children(action)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(metrics::SPACE_XS + 0.5))
                            .children(items),
                    )
                    .into_any_element()
            };
        let plain = |name: &'static str, colors: Vec<Color>, cx: &mut Context<Self>| {
            let items = colors.into_iter().enumerate().map(|(index, color)| {
                swatch(
                    (name, index),
                    color,
                    None,
                    inspector::color_text(color).into(),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.choose_color(color, cx)))
                .into_any_element()
            });
            items.collect::<Vec<_>>()
        };
        let base = BASE.map(|value| {
            let [_, r, g, b] = value.to_be_bytes();
            Color::rgb(r, g, b)
        });
        let mut groups = vec![group(None, None, plain("base-color", base.to_vec(), cx))];
        if !picker.used.is_empty() {
            let items = plain("used-color", picker.used.clone(), cx);
            groups.push(group(Some(strings::page_colors()), None, items));
        }
        if !matches!(picker.target, PickTarget::Style(_)) {
            let saved = self.session.document().styles.colors.iter();
            let items = saved
                .map(|(id, style)| {
                    let (id, color) = (*id, style.color);
                    swatch(
                        ("saved-color", id.0 as usize),
                        color,
                        style.gradient.clone(),
                        style.name.clone().into(),
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.use_saved_color(id, color, cx)),
                    )
                    .into_any_element()
                })
                .collect();
            let save = command(
                "save-color",
                Icon::Plus,
                strings::save_color(),
                true,
                palette,
                cx.listener(|this, _, _, cx| this.save_color(cx)),
            );
            groups.push(group(Some(strings::saved_colors()), Some(save), items));
        }
        groups
    }
}

/// The layers and the slot a saved color would be linked to.
fn saved_slot(target: &PickTarget) -> Option<(&Target, StyleSlot)> {
    let (target, slot) = match target {
        PickTarget::Fill(target) => (target, StyleSlot::Fill),
        PickTarget::Stroke(target) => (target, StyleSlot::Stroke),
        _ => return None,
    };
    target.state.is_none().then_some((target, slot))
}

fn link_operations(target: &Target, slot: StyleSlot, style: StyleId) -> Vec<Operation> {
    target
        .nodes
        .iter()
        .map(|node| Operation::LinkStyle {
            page: target.page,
            node: *node,
            slot,
            style: Some(style),
        })
        .collect()
}

/// A number that may carry its unit.
fn number(text: &str, unit: char) -> Option<f64> {
    let text = text.trim().trim_end_matches(unit).trim().replace(',', ".");
    text.parse().ok().filter(|value: &f64| value.is_finite())
}

/// The rounded frame around a bar or picture.
fn framed(palette: &Palette) -> Div {
    div()
        .absolute()
        .size_full()
        .rounded(px(metrics::SPACE_XS))
        .border_1()
        .border_color(rgb(palette.border))
        .overflow_hidden()
}

/// A round mark centered on its place.
fn knob(color: Color, chosen: bool, palette: &Palette) -> Div {
    let size = if chosen { KNOB + 2.0 } else { KNOB };
    div()
        .absolute()
        .size(px(size))
        .ml(px(-size / 2.0))
        .mt(px(-size / 2.0))
        .rounded_full()
        .border_2()
        .border_color(rgb(if chosen { palette.accent } else { 0xFFFFFF }))
        .bg(thumbnails::hsla(Color { a: 255, ..color }))
        .shadow(vec![raised_shadow(palette, 0.35)])
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::rgb(200, 0, 0);
    const BLUE: Color = Color::rgb(0, 0, 200);

    #[test]
    fn a_stop_can_pass_the_others_and_stays_the_edited_one() {
        let mut gradient = Gradient::between(GradientKind::Linear, 0.0, RED, BLUE);
        let green = add_stop(&mut gradient, 0.5);
        gradient.stops[green].color = Color::rgb(0, 200, 0);
        assert_eq!(green, 1);
        let red = move_stop(&mut gradient, 0, 0.7);
        assert_eq!(red, 1);
        assert_eq!(gradient.stops[1].color, RED);
        assert!(gradient.is_valid());
        // On the same place as another one it does not jump over it.
        let red = move_stop(&mut gradient, red, 1.0);
        assert_eq!((red, gradient.stops[2].color), (1, BLUE));
        assert!(gradient.is_valid());
    }

    #[test]
    fn a_new_color_goes_where_there_is_room_without_changing_the_look() {
        let mut gradient = Gradient::between(GradientKind::Linear, 0.0, RED, BLUE);
        let before = gradient.color_at(0.25);
        let position = widest_gap(&gradient);
        assert_eq!(position, 0.5);
        add_stop(&mut gradient, position);
        assert_eq!(gradient.color_at(0.25), before);
        assert_eq!(gradient.stops.len(), 3);
    }

    #[test]
    fn every_kind_starts_as_a_valid_gradient_from_the_color() {
        for kind in [
            GradientKind::Linear,
            GradientKind::Radial,
            GradientKind::Angular,
            GradientKind::Free,
        ] {
            for color in [RED, Color::rgb(0, 0, 0), Color::rgb(255, 255, 255)] {
                let gradient = gradient_from(kind, color);
                assert!(gradient.is_valid());
                assert_eq!(gradient.first_color(), color);
                assert_ne!(gradient.stops[1].color, color);
            }
        }
    }

    #[test]
    fn page_colors_are_counted_and_include_gradients() {
        let mut page = sample_document().pages[0].clone();
        page = {
            let mut own = (*page).clone();
            own.nodes.truncate(1);
            own.nodes[0].children.clear();
            own.nodes[0].stroke = None;
            own.nodes[0].fill = Some(RED);
            own.nodes[0].gradient = Some(Gradient::between(GradientKind::Free, 0.0, RED, BLUE));
            own.into()
        };
        assert_eq!(page_colors(&page), [RED, BLUE]);
    }

    #[test]
    fn numbers_may_carry_their_unit() {
        assert_eq!(number(" 45 ° ", '°'), Some(45.0));
        assert_eq!(number("12,5%", '%'), Some(12.5));
        assert_eq!(number("abc", '%'), None);
    }
}
