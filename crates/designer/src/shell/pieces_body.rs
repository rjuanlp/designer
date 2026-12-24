//! What the floating panels have inside, and what is carried from them to the
//! canvas.

use super::pieces::{Area, CARRY, GAP};
use super::thumbnails::{Pictures, Thumbnail, framed};
use super::*;
use crate::text_field::view::FieldView;
use designer_core::styles::{MAX_STYLES, preset_users};
use designer_core::{AssetId, ColorStyle, Gradient, Look, Placement, Preset, StyleId, StyleSlot};
use designer_engine::preferences::{Mine, PanelKind, SavedCurve};
use std::sync::Arc;

/// Side of a swatch of the colors panel: four fit side by side.
const SWATCH: f32 = 32.0;
/// Size of the sample of a preset, a component or a curve: two fit side by
/// side.
const TILE_WIDTH: f32 = 88.0;
const TILE: f32 = 58.0;
/// Longest side of the pictures in the panels.
const PICTURE_SIDE: u32 = 224;
/// Pictures decoded at a time.
const PICTURES_AT_ONCE: usize = 12;
/// Rows of the history shown, the newest ones.
const STEPS: usize = 80;

/// Something saved, in the document or for all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Saved {
    /// A color, a text style or a preset of the document.
    Own(StyleId),
    MyColor(usize),
    MyPreset(usize),
    MyCurve(usize),
}

/// What can be carried to the canvas.
#[derive(Clone, PartialEq)]
pub(super) enum Item {
    Saved(Saved),
    Component(NodeId),
    Image(AssetId),
}

/// Where a miniature is painted, and the part of the page it shows.
type View = (Bounds<Pixels>, Rect);

/// Something carried from a panel.
#[derive(Clone)]
pub(super) struct Carry {
    item: Item,
    start: Point<Pixels>,
    at: Point<Pixels>,
    moved: bool,
    /// Whether the canvas has to show it at its new place.
    fresh: bool,
}

/// What a kept sample was made from.
#[derive(Clone, PartialEq)]
enum Source {
    Look(Box<Look>),
    Node(SharedNode),
    Page(SharedPage),
}

impl Source {
    /// Whether it is certainly the same, without going through a whole tree.
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Look(a), Self::Look(b)) => a == b,
            (Self::Node(a), Self::Node(b)) => a.is_same(b),
            (Self::Page(a), Self::Page(b)) => a.is_same(b),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SampleOf {
    Saved(u8, u64),
    Component(NodeId),
    /// Of this size.
    Map(u16, u16),
    Page(PageId),
    State(PageId, designer_core::PrototypeStateId),
    Piece(NodeId),
}

struct Kept {
    source: Source,
    background: u32,
    pictures: u64,
    thumbnail: Arc<Thumbnail>,
}

/// The animation or the prototype, working in its panel.
pub(super) struct Live {
    /// When it began to play; stopped without it.
    since: Option<Instant>,
    /// Where it was then, in milliseconds.
    from: u32,
    prototype: Option<(PageId, PrototypePreview)>,
    /// Where it is painted, and the part of the page it shows.
    place: Rc<std::cell::Cell<Option<View>>>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            since: Some(Instant::now()),
            from: 0,
            prototype: None,
            place: Rc::default(),
        }
    }
}

impl Live {
    fn time(&self, duration: u32) -> u32 {
        let passed = self.since.map_or(0, |since| since.elapsed().as_millis());
        ((u128::from(self.from) + passed) % u128::from(duration.max(1))) as u32
    }

    /// The point of the page under the pointer.
    fn point(&self, at: Point<Pixels>) -> Option<(f64, f64)> {
        let (bounds, region) = self.place.get()?;
        page_point(at, bounds, region)
    }
}

/// The point of a page under the pointer over a miniature of a part of it
/// with its same proportions.
fn page_point(at: Point<Pixels>, bounds: Bounds<Pixels>, region: Rect) -> Option<(f64, f64)> {
    let part = |at: Pixels, start: Pixels, length: Pixels| {
        f64::from(f32::from(at - start) / f32::from(length).max(1.0))
    };
    let x = part(at.x, bounds.left(), bounds.size.width);
    let y = part(at.y, bounds.top(), bounds.size.height);
    Some((region.x + x * region.width, region.y + y * region.height))
}

/// The state of what the panels have inside.
#[derive(Default)]
pub(super) struct Inside {
    /// What shows its details under the others.
    chosen: Option<Saved>,
    /// A preset with a new look that other layers have the old one of.
    asking: Option<(StyleId, Box<Look>)>,
    carry: Option<Carry>,
    /// The field with the name of the chosen one.
    pub name: Option<(Saved, designer_ui::Entity<FieldView>)>,
    pub mine: Mine,
    samples: RefCell<HashMap<SampleOf, Kept>>,
    pictures: Pictures,
    asked: std::collections::HashSet<AssetId>,
    pictures_epoch: u64,
    decoding: bool,
    live: Live,
    /// Where the map is painted while its view is dragged.
    map: Option<View>,
    map_place: Rc<std::cell::Cell<Option<View>>>,
}

pub(super) fn panel_icon(kind: PanelKind) -> Icon {
    use PanelKind as P;
    match kind {
        P::Colors => Icon::Palette,
        P::Styles => Icon::FontCatalog,
        P::Presets => Icon::Roller,
        P::Components => Icon::Component,
        P::Images | P::Picture => Icon::InsertImage,
        P::Align => Icon::LayersLeft,
        P::Curves => Icon::Curve,
        P::Live => Icon::Play,
        P::Map => Icon::Map,
        P::History => Icon::History,
        P::Place => Icon::Move,
        P::Text => Icon::Text,
        P::Layout => Icon::AutoLayout,
        P::Fill => Icon::FillSolid,
        P::Stroke => Icon::Rectangle,
        P::Effects => Icon::DropShadow,
        P::Resizing => Icon::FixedSize,
        P::Shared => Icon::Instance,
        P::Pages => Icon::Page,
        P::Layers => Icon::Frame,
        P::Properties | P::Interactions => Icon::Settings,
        P::Timeline => Icon::Timeline,
        P::States => Icon::Play,
    }
}

/// The curves that are always there.
pub(super) fn known_curves() -> [(&'static str, Easing); 6] {
    let bezier = |x1, y1, x2, y2| Easing::CubicBezier { x1, y1, x2, y2 };
    [
        (strings::curve_linear(), Easing::Linear),
        (strings::curve_soft(), Easing::EaseInOut),
        (strings::curve_arrive(), Easing::EaseOut),
        (strings::curve_leave(), Easing::EaseIn),
        (strings::curve_bounce(), bezier(0.34, 1.56, 0.64, 1.0)),
        (strings::curve_pull(), bezier(0.36, 0.0, 0.66, -0.56)),
    ]
}

/// A small drawing of a curve, filling its parent.
pub(super) fn small_curve(easing: Easing, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            // Room for those that go past their ends.
            let at = |t: f64| {
                let value = easing.progress(t).clamp(-0.4, 1.4) as f32;
                bounds.origin
                    + designer_ui::point(px(t as f32 * width), px((1.4 - value) / 1.8 * height))
            };
            let mut path = designer_ui::PathBuilder::stroke(px(2.0));
            path.move_to(at(0.0));
            for step in 1..=32 {
                path.line_to(at(f64::from(step) / 32.0));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size_full()
}

/// The operations that link a saved color or text to the layers that can have
/// it, or give them a preset.
fn give(
    document: &Document,
    page: PageId,
    style: StyleId,
    kind: Given,
    targets: &[NodeId],
) -> Vec<Operation> {
    let Some(shown) = document.page(page) else {
        return Vec::new();
    };
    let link = |node: NodeId, slot| Operation::LinkStyle {
        page,
        node,
        slot,
        style: Some(style),
    };
    targets
        .iter()
        .filter_map(|id| {
            let node = shown.node(*id).filter(|node| !node.locked)?;
            match kind {
                Given::Color if matches!(node.kind, NodeKind::Group | NodeKind::Image { .. }) => {
                    None
                }
                Given::Color => Some(link(*id, StyleSlot::Fill)),
                Given::Text => {
                    matches!(node.kind, NodeKind::Text { .. }).then(|| link(*id, StyleSlot::Text))
                }
                Given::Preset => Some(Operation::ApplyPreset {
                    page,
                    node: *id,
                    preset: style,
                }),
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Given {
    Color,
    Text,
    Preset,
}

/// What using something saved does to some layers. What is only in «Mine»
/// goes to the document first, unless it already has it.
fn saved_operations(
    document: &Document,
    mine: &Mine,
    page: PageId,
    saved: Saved,
    targets: &[NodeId],
) -> Vec<Operation> {
    let styles = &document.styles;
    let (add, id, kind) = match saved {
        Saved::Own(id) => {
            let kind = if styles.colors.contains_key(&id) {
                Given::Color
            } else if styles.texts.contains_key(&id) {
                Given::Text
            } else {
                Given::Preset
            };
            (None, id, kind)
        }
        Saved::MyColor(index) => {
            let Some(style) = mine.colors.get(index) else {
                return Vec::new();
            };
            let known = styles.colors.iter().find(|(_, own)| *own == style);
            let add = Operation::AddColorStyle {
                name: style.name.clone(),
                color: style.color,
                gradient: style.gradient.clone(),
            };
            match known {
                Some((id, _)) => (None, *id, Given::Color),
                None => (Some(add), styles.next_id(), Given::Color),
            }
        }
        Saved::MyPreset(index) => {
            let Some(preset) = mine.presets.get(index) else {
                return Vec::new();
            };
            let known = styles.presets.iter().find(|(_, own)| *own == preset);
            let add = Operation::AddPreset {
                name: preset.name.clone(),
                look: preset.look.clone(),
            };
            match known {
                Some((id, _)) => (None, *id, Given::Preset),
                None => (Some(add), styles.next_id(), Given::Preset),
            }
        }
        Saved::MyCurve(_) => return Vec::new(),
    };
    let mut operations: Vec<_> = add.into_iter().collect();
    operations.extend(give(document, page, id, kind, targets));
    operations
}

/// The layers that change when something is dropped on one: all the selected
/// ones if it is one of them or, with several, if it is inside one of them.
fn dropped_on(nodes: &[SharedNode], selected: &[NodeId], hit: NodeId) -> Vec<NodeId> {
    let holders = || crate::layers::ancestors(nodes, hit);
    let theirs = selected.contains(&hit)
        || (selected.len() > 1 && holders().iter().any(|id| selected.contains(id)));
    if theirs { selected.to_vec() } else { vec![hit] }
}

/// A page with one layer that looks this way, to draw it.
fn sample_page(look: &Look) -> Option<Page> {
    let mut document = Document::empty("");
    let page = document.pages.first()?.id;
    let (kind, bounds) = match &look.text {
        Some(style) => {
            let size = style.size.max(1.0);
            let kind = NodeKind::Text {
                content: "Aa".into(),
                style: style.clone(),
            };
            (kind, Rect::new(0.0, 0.0, size * 1.5, size * 1.3))
        }
        None => {
            let corner_radius = look.corner_radius.unwrap_or(0.0);
            let bounds = Rect::new(0.0, 0.0, 150.0, 84.0);
            (NodeKind::Rectangle { corner_radius }, bounds)
        }
    };
    let operations = [
        Operation::AddPreset {
            name: "x".into(),
            look: look.clone(),
        },
        Operation::AddNode {
            page,
            parent: None,
            name: "x".into(),
            kind,
            bounds,
            fill: None,
        },
        Operation::ApplyPreset {
            page,
            node: NodeId(document.next_node_id),
            preset: document.styles.next_id(),
        },
    ];
    document = document.transact(&operations).ok()?.0;
    document.page(page).cloned()
}

fn opaque(color: u32) -> Color {
    let [_, r, g, b] = color.to_be_bytes();
    Color::rgb(r, g, b)
}

fn small(text: impl Into<SharedString>, palette: &Palette) -> Div {
    muted(text, palette).text_size(px(metrics::TEXT_S))
}

/// A title between groups of a panel.
fn heading(text: &'static str, palette: &Palette) -> AnyElement {
    small(text, palette)
        .pt(px(GAP))
        .font_weight(designer_ui::FontWeight::SEMIBOLD)
        .into_any_element()
}

fn grid(items: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(GAP))
        .children(items)
        .into_any_element()
}

impl Shell {
    // Using what is in the panels.

    /// Whether the panels may change the design now.
    fn pieces_edit(&self) -> bool {
        self.screen.edits() && !self.covered()
    }

    fn use_saved(&mut self, saved: Saved, cx: &mut Context<Self>) {
        self.pieces.inside.chosen = Some(saved);
        self.pieces.inside.asking = None;
        let targets = self.selected_nodes();
        if self.pieces_edit() && !targets.is_empty() {
            let mine = &self.pieces.inside.mine;
            let document = self.session.document();
            let operations = saved_operations(document, mine, self.page, saved, &targets);
            if !operations.is_empty() {
                self.apply_edit(&operations, cx);
            }
        }
        cx.notify();
    }

    fn use_item(&mut self, item: &Item, cx: &mut Context<Self>) {
        match item {
            Item::Saved(saved) => self.use_saved(*saved, cx),
            Item::Component(main) => {
                if self.pieces_edit() {
                    self.insert_instance(*main, cx);
                }
            }
            Item::Image(asset) => {
                let view = self.canvas.borrow().visible_page_rect();
                let Some(view) = view.filter(|_| self.pieces_edit()) else {
                    return;
                };
                let at = (view.x + view.width / 2.0, view.y + view.height / 2.0);
                let operations = self.image_at(asset, at);
                self.insert_with(&operations, cx);
            }
        }
    }

    fn insert_with(&mut self, operations: &[Operation], cx: &mut Context<Self>) {
        if operations.is_empty() {
            return;
        }
        let new = NodeId(self.session.document().next_node_id);
        self.apply_edit(operations, cx);
        if self
            .current_page()
            .is_some_and(|page| page.node(new).is_some())
        {
            self.discard_paths();
            self.set_selected(vec![new]);
            self.reveal_layer(new);
        }
    }

    /// The operation that puts an image of the document around a point, in
    /// the frame that is there.
    fn image_at(&self, asset: &AssetId, at: (f64, f64)) -> Vec<Operation> {
        let document = self.session.document();
        let (Some(image), Some(page)) = (document.assets.get(asset), document.page(self.page))
        else {
            return Vec::new();
        };
        let view = self.canvas.borrow().visible_page_rect();
        let view = view.unwrap_or(Rect::new(0.0, 0.0, 1000.0, 800.0));
        let bounds = crate::image_insert::image_bounds(image.width, image.height, view, at);
        let parent = crate::text_edit::frame_at(page, at);
        let place = parent.map_or(Placement::PAGE, |(_, place, _)| place);
        let (bounds, _) = place.relative(Placement {
            area: bounds,
            angle: 0.0,
        });
        vec![Operation::AddNode {
            page: self.page,
            parent: parent.map(|(id, ..)| id),
            name: strings::image_layer_name(document.next_node_id),
            kind: NodeKind::Image {
                asset: asset.clone(),
                scale_mode: designer_core::ImageScaleMode::Fill,
                corner_radius: 0.0,
            },
            bounds,
            fill: None,
        }]
    }

    // Carrying to the canvas.

    fn carry_start(&mut self, item: Item, event: &MouseDownEvent) {
        self.pieces.inside.carry = Some(Carry {
            item,
            start: event.position,
            at: event.position,
            moved: false,
            fresh: false,
        });
    }

    pub(super) fn carrying(&self) -> bool {
        self.pieces.inside.carry.is_some()
    }

    /// Give up what is being carried. Returns whether there was something.
    pub(super) fn cancel_carry(&mut self) -> bool {
        let carried = self.pieces.inside.carry.take().is_some();
        if carried {
            self.preview = None;
            self.touch();
        }
        carried
    }

    pub(super) fn carry_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(carry) = &mut self.pieces.inside.carry else {
            return;
        };
        if !event.dragging() {
            // The button was released outside the window.
            self.cancel_carry();
            cx.notify();
            return;
        }
        carry.at = event.position;
        let far = event.position - carry.start;
        carry.moved |= f32::from(far.x).hypot(f32::from(far.y)) >= CARRY;
        if carry.moved {
            carry.fresh = true;
            cx.notify();
        }
    }

    pub(super) fn carry_release(&mut self, cx: &mut Context<Self>) {
        let Some(carry) = self.pieces.inside.carry.take() else {
            return;
        };
        if !carry.moved {
            return;
        }
        self.preview = None;
        let operations = self.carry_operations(&carry);
        self.touch();
        cx.notify();
        match carry.item {
            Item::Saved(_) if operations.is_empty() => {}
            Item::Saved(_) => self.apply_edit(&operations, cx),
            _ => self.insert_with(&operations, cx),
        }
    }

    /// Whether the pointer is over the canvas and nothing that floats there.
    pub(super) fn over_canvas(&self, at: Point<Pixels>) -> bool {
        let Some((origin, canvas)) = self.pieces.canvas.get() else {
            return false;
        };
        let at = (f32::from(at.x), f32::from(at.y));
        let areas = self.floating_areas();
        let fixed = (self.pieces.stage.get()).map_or_else(Vec::new, |(stage, size)| {
            let fixed = self.fixed_over_canvas(size).into_iter();
            fixed.map(|area| area.moved(stage)).collect()
        });
        let timeline = (self.pieces.timeline.get())
            .filter(|_| self.screen == Screen::Animate && self.interface == Interface::Focus)
            .map(Area::from);
        Area::new(origin, canvas).holds(at)
            && !timeline.is_some_and(|area| area.holds(at))
            && !(areas.iter().chain(&fixed)).any(|area| area.holds(at))
    }

    /// The layers a saved thing would change if it were dropped here.
    fn carry_targets(&self, carry: &Carry) -> Vec<NodeId> {
        let page = self.session.document().page(self.page);
        let hit = self
            .pointer(carry.at)
            .filter(|_| self.over_canvas(carry.at))
            .and_then(|point| self.hit(&*self.staged()?, point));
        match (page, hit) {
            (Some(page), Some(id)) => dropped_on(&page.nodes, &self.selected_nodes(), id),
            _ => Vec::new(),
        }
    }

    fn carry_operations(&self, carry: &Carry) -> Vec<Operation> {
        if !self.pieces_edit() || !self.over_canvas(carry.at) {
            return Vec::new();
        }
        let Some(point) = self.pointer(carry.at) else {
            return Vec::new();
        };
        let document = self.session.document();
        match &carry.item {
            Item::Saved(saved) => {
                let targets = self.carry_targets(carry);
                if targets.is_empty() {
                    return Vec::new();
                }
                let mine = &self.pieces.inside.mine;
                saved_operations(document, mine, self.page, *saved, &targets)
            }
            Item::Component(main) => {
                let mut pages = document.pages.iter();
                let Some(size) = pages.find_map(|page| Some(page.node(*main)?.bounds)) else {
                    return Vec::new();
                };
                let page = document.page(self.page);
                let parent = page.and_then(|page| crate::text_edit::frame_at(page, point));
                let place = parent.map_or(Placement::PAGE, |(_, place, _)| place);
                let add = |parent, place: Placement| {
                    let at = place.turn().undo().apply(point);
                    Operation::AddInstance {
                        page: self.page,
                        parent,
                        main: *main,
                        x: (at.0 - size.width / 2.0 - place.area.x).round(),
                        y: (at.1 - size.height / 2.0 - place.area.y).round(),
                    }
                };
                let inside = vec![add(parent.map(|(id, ..)| id), place)];
                // A component cannot go inside itself or inside an instance:
                // it goes over them then.
                if parent.is_none() || document.transact(&inside).is_ok() {
                    inside
                } else {
                    vec![add(None, Placement::PAGE)]
                }
            }
            Item::Image(asset) => self.image_at(asset, point),
        }
    }

    /// Show what is carried as it would stay.
    pub(super) fn preview_carry(&mut self) {
        let Some(carry) = &mut self.pieces.inside.carry else {
            return;
        };
        if !std::mem::take(&mut carry.fresh) {
            return;
        }
        let carry = carry.clone();
        let operations = self.carry_operations(&carry);
        self.preview =
            (self.session.document().transact(&operations).ok()).map(|(document, _)| document);
        self.touch();
    }

    /// What goes with the pointer while something is carried.
    pub(super) fn carried_label(&self, palette: &Palette) -> Option<AnyElement> {
        let carry = (self.pieces.inside.carry.as_ref()).filter(|carry| carry.moved)?;
        let styles = &self.session.document().styles;
        let mine = &self.pieces.inside.mine;
        let mut sample = None;
        let mut paint = |style: &ColorStyle| {
            let swatch = inspector_view::paint_swatch(style.color, style.gradient.clone(), palette);
            sample = Some(swatch.into_any_element());
            style.name.clone()
        };
        let name = match &carry.item {
            Item::Saved(Saved::Own(id)) => {
                if let Some(style) = styles.colors.get(id) {
                    paint(style)
                } else if let Some(style) = styles.texts.get(id) {
                    style.name.clone()
                } else {
                    styles.presets.get(id)?.name.clone()
                }
            }
            Item::Saved(Saved::MyColor(index)) => paint(mine.colors.get(*index)?),
            Item::Saved(Saved::MyPreset(index)) => mine.presets.get(*index)?.name.clone(),
            Item::Saved(Saved::MyCurve(_)) => return None,
            Item::Component(main) => {
                let mut pages = self.session.document().pages.iter();
                pages.find_map(|page| Some(page.node(*main)?.name.clone()))?
            }
            Item::Image(_) => strings::panel_name(PanelKind::Images).to_owned(),
        };
        let preset = match &carry.item {
            Item::Saved(Saved::Own(id)) => styles.presets.contains_key(id),
            Item::Saved(Saved::MyPreset(_)) => true,
            _ => false,
        };
        let same_place = preset && self.preview.is_some();
        let many = match &carry.item {
            Item::Saved(_) if self.preview.is_some() => self.carry_targets(carry).len(),
            _ => 0,
        };
        Some(
            div()
                .absolute()
                .left(carry.at.x + px(metrics::SPACE_M))
                .top(carry.at.y + px(metrics::SPACE_S))
                .flex()
                .items_center()
                .gap(px(metrics::RADIUS))
                .px(px(metrics::SPACE_S))
                .py(px(metrics::SPACE_XS))
                .rounded(px(metrics::RADIUS))
                .border_1()
                .border_color(rgb(if self.preview.is_some() {
                    palette.accent
                } else {
                    palette.border
                }))
                .bg(rgb(palette.raised))
                .text_size(px(metrics::TEXT_S))
                .shadow(vec![raised_shadow(palette, 1.0)])
                .children(sample)
                .child(if same_place {
                    strings::same_place_and_size().to_owned()
                } else {
                    name
                })
                .when(many > 1, |this| {
                    this.child(
                        div()
                            .px(px(6.0))
                            .rounded(px(metrics::RADIUS_FIELD))
                            .bg(rgb(palette.selected))
                            .text_color(rgb(palette.selected_text))
                            .child(strings::layers_count(many)),
                    )
                })
                .into_any_element(),
        )
    }

    // What is kept for every document.

    /// Change what is kept for every document, on top of what other windows
    /// have kept meanwhile.
    pub(super) fn change_mine(&mut self, change: impl FnOnce(&mut Mine), cx: &mut Context<Self>) {
        self.change_preferences(|preferences| change(&mut preferences.mine), cx);
    }

    /// Change what this and the other windows keep, on top of what they have
    /// kept meanwhile.
    pub(super) fn change_preferences(
        &mut self,
        change: impl FnOnce(&mut designer_engine::preferences::Preferences),
        cx: &mut Context<Self>,
    ) {
        let data_dir = designer_engine::identity::data_dir();
        let mut preferences =
            designer_engine::preferences::Preferences::load(&data_dir).preferences;
        change(&mut preferences);
        if let Err(error) = preferences.save(&data_dir) {
            self.status = Some(Notice::lasting(strings::preferences_save_failed(&error)));
        } else {
            self.pieces.inside.mine = preferences.mine;
            self.shelf.kept = preferences.kept_arrangements.0;
            self.desktop.look_changed();
        }
        cx.notify();
    }

    fn copy_to_mine(&mut self, id: StyleId, cx: &mut Context<Self>) {
        let styles = &self.session.document().styles;
        let color = styles.colors.get(&id).cloned();
        let preset = styles.presets.get(&id).cloned();
        self.change_mine(
            |mine| {
                if let Some(color) = color
                    && !mine.colors.contains(&color)
                    && mine.colors.len() < MAX_STYLES
                {
                    mine.colors.push(color);
                }
                if let Some(preset) = preset
                    && !mine.presets.contains(&preset)
                    && mine.presets.len() < MAX_STYLES
                {
                    mine.presets.push(preset);
                }
            },
            cx,
        );
    }

    fn delete_saved(&mut self, saved: Saved, cx: &mut Context<Self>) {
        self.pieces.inside.chosen = None;
        self.pieces.inside.name = None;
        self.pieces.inside.asking = None;
        match saved {
            Saved::Own(style) => self.apply_edit(&[Operation::DeleteStyle { style }], cx),
            _ => self.change_mine(
                |mine| {
                    let drop = |index: usize, length: usize| index < length;
                    match saved {
                        Saved::MyColor(at) if drop(at, mine.colors.len()) => {
                            mine.colors.remove(at);
                        }
                        Saved::MyPreset(at) if drop(at, mine.presets.len()) => {
                            mine.presets.remove(at);
                        }
                        Saved::MyCurve(at) if drop(at, mine.curves.len()) => {
                            mine.curves.remove(at);
                        }
                        _ => {}
                    }
                },
                cx,
            ),
        }
    }

    fn saved_name(&self, saved: Saved) -> Option<String> {
        let styles = &self.session.document().styles;
        let mine = &self.pieces.inside.mine;
        match saved {
            Saved::Own(id) => (styles.colors.get(&id).map(|style| &style.name))
                .or_else(|| styles.texts.get(&id).map(|style| &style.name))
                .or_else(|| styles.presets.get(&id).map(|style| &style.name)),
            Saved::MyColor(index) => mine.colors.get(index).map(|style| &style.name),
            Saved::MyPreset(index) => mine.presets.get(index).map(|style| &style.name),
            Saved::MyCurve(index) => mine.curves.get(index).map(|curve| &curve.name),
        }
        .cloned()
    }

    /// Give another name to something saved. Returns the one it has then.
    fn rename_saved(&mut self, saved: Saved, text: &str, cx: &mut Context<Self>) -> String {
        let name = text.trim().to_owned();
        let old = self.saved_name(saved).unwrap_or_default();
        if name == old {
            return old;
        }
        if name.is_empty() {
            self.status = Some(strings::invalid_property().into());
            cx.notify();
            return old;
        }
        if let Saved::Own(style) = saved {
            let styles = &self.session.document().styles;
            let operation = if let Some(own) = styles.colors.get(&style).cloned() {
                Operation::UpdateColorStyle {
                    style,
                    name,
                    color: own.color,
                    gradient: own.gradient,
                }
            } else if let Some(own) = styles.texts.get(&style).cloned() {
                Operation::UpdateTextStyle {
                    style,
                    name,
                    text: own.style,
                }
            } else if let Some(own) = styles.presets.get(&style).cloned() {
                Operation::UpdatePreset {
                    preset: style,
                    name,
                    look: own.look,
                }
            } else {
                return old;
            };
            self.apply_edit(&[operation], cx);
        } else {
            let name: String = (name.chars())
                .take(designer_core::styles::MAX_STYLE_NAME_CHARS)
                .collect();
            self.change_mine(
                |mine| {
                    let place = match saved {
                        Saved::MyColor(at) => mine.colors.get_mut(at).map(|own| &mut own.name),
                        Saved::MyPreset(at) => mine.presets.get_mut(at).map(|own| &mut own.name),
                        Saved::MyCurve(at) => mine.curves.get_mut(at).map(|own| &mut own.name),
                        Saved::Own(_) => None,
                    };
                    if let Some(place) = place {
                        *place = name;
                    }
                },
                cx,
            );
        }
        self.saved_name(saved).unwrap_or(old)
    }

    // Kept up to date before each frame.

    pub(super) fn sync_pieces(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inside = &self.pieces.inside;
        let (chosen, asking) = (inside.chosen, inside.asking.as_ref().map(|(id, _)| *id));
        // What was chosen may be gone, or belong to another project.
        let name = chosen.and_then(|saved| Some((saved, self.saved_name(saved)?)));
        if name.is_none() {
            self.pieces.inside.chosen = None;
        }
        if asking.is_some_and(|id| self.saved_name(Saved::Own(id)).is_none()) {
            self.pieces.inside.asking = None;
        }
        self.sync_saved_name(name, window, cx);
        self.sync_pictures(cx);
        if std::mem::take(&mut self.pieces.unsaved) {
            self.save_preferences(window);
        }
    }

    fn sync_saved_name(
        &mut self,
        name: Option<(Saved, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wanted = name.as_ref().map(|(saved, _)| *saved);
        if let Some((saved, view)) = &self.pieces.inside.name
            && Some(*saved) != wanted
        {
            // Typing left behind still counts.
            let (saved, view) = (*saved, view.clone());
            self.pieces.inside.name = None;
            if let Some(text) = view.update(cx, |view, _| view.take_pending()) {
                self.rename_saved(saved, &text, cx);
            }
        }
        let Some((saved, value)) = name else {
            return;
        };
        let palette = self.palette();
        if let Some((_, view)) = &self.pieces.inside.name {
            view.update(cx, |view, _| view.sync(value, palette));
            return;
        }
        let shell = cx.weak_entity();
        let view = cx.new(|cx| {
            FieldView::new(value, palette, window, cx, move |text, _, cx| {
                shell
                    .update(cx, |this, cx| this.rename_saved(saved, &text, cx))
                    .unwrap_or(text)
            })
            .with_inset(metrics::SPACE_S)
        });
        self.pieces.inside.name = Some((saved, view));
    }

    /// Decode the pictures the panels show, a few at a time, and let them go
    /// when no panel shows them.
    fn sync_pictures(&mut self, cx: &mut Context<Self>) {
        use PanelKind as P;
        let shown = !self.home
            && [P::Images, P::Components, P::Map, P::Live]
                .into_iter()
                .any(|kind| self.piece_seen(kind))
            || !self.home && self.shows_miniatures();
        let inside = &mut self.pieces.inside;
        if !shown {
            if !inside.asked.is_empty() && !inside.decoding {
                inside.asked.clear();
                inside.samples.borrow_mut().clear();
                inside.pictures_epoch += 1;
                thumbnails::release(std::mem::take(&mut inside.pictures).into_values(), cx);
            }
            return;
        }
        if inside.decoding {
            return;
        }
        let wanted: Vec<_> = (self.session.document().assets.iter())
            .filter(|(id, _)| !inside.asked.contains(*id))
            .take(PICTURES_AT_ONCE)
            .map(|(id, asset)| (id.clone(), asset.clone()))
            .collect();
        if wanted.is_empty() {
            return;
        }
        inside.asked.extend(wanted.iter().map(|(id, _)| id.clone()));
        inside.decoding = true;
        cx.spawn(async move |this, cx| {
            let decoding =
                cx.background_spawn(async move { thumbnails::decode_to(PICTURE_SIDE, wanted) });
            let pictures = decoding.await;
            this.update(cx, |this, cx| {
                let inside = &mut this.pieces.inside;
                inside.decoding = false;
                inside.pictures.extend(pictures);
                inside.pictures_epoch += 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // What each panel shows.

    /// A sample that is only drawn again when what it shows changes.
    fn sample(
        &self,
        of: SampleOf,
        source: Source,
        background: u32,
        make: impl FnOnce(&Source) -> Option<Thumbnail>,
    ) -> Option<Arc<Thumbnail>> {
        let inside = &self.pieces.inside;
        let mut samples = inside.samples.borrow_mut();
        if let Some(kept) = samples.get(&of)
            && kept.background == background
            && kept.pictures == inside.pictures_epoch
            && kept.source.same(&source)
        {
            return Some(kept.thumbnail.clone());
        }
        let thumbnail = Arc::new(make(&source)?.with_pictures(&inside.pictures));
        if let SampleOf::Map(..) = of {
            // Only the size it has now is worth keeping.
            samples.retain(|of, _| !matches!(of, SampleOf::Map(..)));
        }
        let kept = Kept {
            source,
            background,
            pictures: inside.pictures_epoch,
            thumbnail: thumbnail.clone(),
        };
        samples.insert(of, kept);
        Some(thumbnail)
    }

    fn look_sample(&self, of: SampleOf, look: &Look, back: u32) -> Option<Arc<Thumbnail>> {
        let source = Source::Look(Box::new(look.clone()));
        self.sample(of, source, back, |source| {
            let Source::Look(look) = source else {
                return None;
            };
            let page = sample_page(look)?;
            let region = framed(
                page.nodes.first()?.bounds,
                f64::from(TILE_WIDTH / TILE),
                0.14,
            );
            Some(Thumbnail::of(Some(&page), region, opaque(back)))
        })
    }

    /// The miniature of a page or, with one, of a state of it.
    pub(super) fn page_sample(
        &self,
        page: &SharedPage,
        state: Option<designer_core::PrototypeStateId>,
        aspect: f64,
    ) -> Option<Arc<Thumbnail>> {
        let of = match state {
            Some(state) => SampleOf::State(page.id, state),
            None => SampleOf::Page(page.id),
        };
        self.sample(of, Source::Page(page.clone()), 0, |_| {
            let shown = state.and_then(|state| page.in_prototype_state(state));
            let shown = shown.as_ref().unwrap_or(page);
            let region = thumbnails::region(shown).unwrap_or(Rect::new(0.0, 0.0, 1440.0, 900.0));
            Some(Thumbnail::of(
                Some(shown),
                framed(region, aspect, 0.0),
                shown.background,
            ))
        })
    }

    /// The miniature of a node by itself, and the part of its space it shows.
    pub(super) fn node_sample(
        &self,
        node: &SharedNode,
        aspect: f64,
        background: Color,
    ) -> (Option<Arc<Thumbnail>>, Rect) {
        let region = framed(node.bounds, aspect, 0.06);
        let back = u32::from_be_bytes([0, background.r, background.g, background.b]);
        let sample = self.sample(
            SampleOf::Piece(node.id),
            Source::Node(node.clone()),
            back ^ (((aspect * 100.0) as u32) << 24),
            |_| {
                let page = Page {
                    id: PageId(1),
                    name: String::new(),
                    background,
                    nodes: vec![node.clone()],
                    animation: Default::default(),
                    prototype: Default::default(),
                };
                Some(Thumbnail::of(Some(&page), region, background))
            },
        );
        (sample, region)
    }

    /// The sample of a main component.
    pub(super) fn component_sample(
        &self,
        page: &Page,
        main: &SharedNode,
        back: u32,
    ) -> Option<Arc<Thumbnail>> {
        let source = Source::Node(main.clone());
        self.sample(SampleOf::Component(main.id), source, back, |_| {
            let mut alone = page.clone();
            alone.nodes = vec![main.clone()];
            let region = framed(main.bounds, f64::from(TILE_WIDTH / TILE), 0.08);
            Some(Thumbnail::of(Some(&alone), region, opaque(back)))
        })
    }

    /// What is inside a panel, and what goes in its header.
    pub(super) fn piece_inside(
        &self,
        kind: PanelKind,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, AnyElement) {
        use PanelKind as P;
        let mut action = None;
        let rows = match kind {
            P::Colors => self.colors_inside(palette, cx),
            P::Styles => self.styles_inside(palette, cx),
            P::Presets => self.presets_inside(palette, cx),
            P::Components => self.components_inside(palette, cx),
            P::Images => self.images_inside(palette, cx),
            P::Align => self.align_inside(palette, cx),
            P::Curves => {
                // Beside the curve where there is room, or under it.
                let own =
                    (self.current_page()).map(|page| self.curve_parts(None, page, palette, cx));
                // Chosen here: a row that wraps measures its height as if it
                // did not.
                let least = crate::easing_editor::OUTER.0 as f32 + metrics::SPACE_M + 240.0;
                let beside = (self.room_inside(kind)).is_some_and(|(width, _)| width >= least);
                let saved = div().flex().flex_col().gap(px(GAP));
                let saved = saved.children(self.curves_inside(palette, cx));
                let both = div()
                    .flex()
                    .gap(px(metrics::SPACE_M))
                    .when(!beside, |this| this.flex_col());
                let saved = saved.when(beside, |this| this.flex_1().min_w_0());
                vec![both.children(own).child(saved).into_any_element()]
            }
            P::Live => self.live_inside(palette, cx),
            P::Map => self.map_inside(palette, cx),
            P::History => self.history_inside(palette, cx),
            section => {
                let node = self.selection.and_then(|id| self.effective_node(id));
                let part = node.and_then(|node| {
                    let parts = self.property_sections(&node, palette, cx);
                    parts.into_iter().find(|part| part.kind == section)
                });
                match part {
                    Some(part) => {
                        action = part.action;
                        part.rows
                    }
                    None => vec![small(strings::panel_no_section(), palette).into_any_element()],
                }
            }
        };
        let inside = div().flex().flex_col().gap(px(GAP)).children(rows);
        (action, inside.into_any_element())
    }

    /// Something of a panel that is clicked to use it and can be carried.
    pub(super) fn item_view(
        &self,
        id: impl Into<ElementId>,
        item: Item,
        chosen: bool,
        label: impl Into<SharedString>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let used = item.clone();
        let accent = palette.accent;
        let resting = if chosen { accent } else { palette.border };
        div()
            .id(id)
            .tab_index(0)
            .relative()
            .flex_none()
            .overflow_hidden()
            .rounded(px(metrics::RADIUS))
            .border_1()
            .border_color(rgb(resting))
            .when(chosen, |this| this.border_2())
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(accent)))
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .tooltip(tooltip(label, palette))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.carry_start(item.clone(), event);
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.use_item(&used, cx)))
    }

    fn color_items(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
        colors: Vec<(Saved, ColorStyle, String)>,
    ) -> Vec<AnyElement> {
        colors
            .into_iter()
            .map(|(saved, style, label)| {
                let chosen = self.pieces.inside.chosen == Some(saved);
                let id = match saved {
                    Saved::Own(id) => ("own-color", id.0),
                    Saved::MyColor(at) | Saved::MyPreset(at) | Saved::MyCurve(at) => {
                        ("my-color", at as u64)
                    }
                };
                self.item_view(id, Item::Saved(saved), chosen, label, palette, cx)
                    .size(px(SWATCH))
                    .child(color_view::paint_sample(
                        style.color,
                        style.gradient,
                        4.0,
                        palette,
                    ))
                    .into_any_element()
            })
            .collect()
    }

    fn colors_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let styles = &self.session.document().styles;
        let usage = self.style_uses();
        let own = styles.colors.iter().map(|(id, style)| {
            let uses = strings::style_usage(usage.get(id).copied().unwrap_or(0));
            let label = format!("{} · {uses}", style.name);
            (Saved::Own(*id), style.clone(), label)
        });
        let mut items = self.color_items(palette, cx, own.collect());
        items.push(
            self.add_tile("add-color", strings::panel_add_color(), true, palette)
                .size(px(SWATCH))
                .on_click(
                    cx.listener(|this, event: &designer_ui::ClickEvent, window, cx| {
                        this.add_color(event.position(), window, cx);
                    }),
                )
                .into_any_element(),
        );
        let mut rows = Vec::new();
        if styles.colors.is_empty() {
            rows.push(small(strings::library_no_colors(), palette).into_any_element());
        }
        rows.push(grid(items));
        let mine = self.pieces.inside.mine.colors.clone();
        if !mine.is_empty() {
            rows.push(heading(strings::panel_mine(), palette));
            let mine = mine.into_iter().enumerate();
            let mine = mine.map(|(at, style)| {
                let label = style.name.clone();
                (Saved::MyColor(at), style, label)
            });
            rows.push(grid(self.color_items(palette, cx, mine.collect())));
        }
        if let Some(chosen) = self.pieces.inside.chosen {
            match chosen {
                Saved::Own(id) if styles.colors.contains_key(&id) => {
                    let edit = command(
                        "saved-edit",
                        Icon::Palette,
                        strings::open_palette(),
                        true,
                        palette,
                        cx.listener(move |this, event: &designer_ui::ClickEvent, window, cx| {
                            let target = color_view::PickTarget::Style(id);
                            this.open_picker(target, event.position(), window, cx);
                        }),
                    );
                    rows.extend(self.saved_details(chosen, vec![edit], true, palette, cx));
                }
                Saved::MyColor(_) => {
                    rows.extend(self.saved_details(chosen, Vec::new(), false, palette, cx));
                }
                _ => {}
            }
        }
        rows
    }

    /// How many layers use each saved color and text.
    fn style_uses(&self) -> std::collections::BTreeMap<StyleId, usize> {
        let mut usage = std::collections::BTreeMap::new();
        for page in &self.session.document().pages {
            designer_core::styles::usage(&page.nodes, &mut usage);
        }
        usage
    }

    /// The place that saves another one.
    fn add_tile(
        &self,
        id: &'static str,
        label: &'static str,
        available: bool,
        palette: &Palette,
    ) -> Stateful<Div> {
        let accent = palette.accent;
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(metrics::RADIUS))
            .border_1()
            .border_dashed()
            .border_color(rgb(palette.text_muted))
            .tooltip(tooltip(label, palette))
            .child(icon_image(Icon::Plus, palette.text))
            .map(|this| {
                if available {
                    this.tab_index(0)
                        .cursor_pointer()
                        .hover(|style| style.border_color(rgb(accent)))
                        .focus(|style| style.border_color(rgb(palette.focus_ring)))
                } else {
                    this.opacity(0.45)
                }
            })
    }

    /// Save the fill of the selection, or a gray to change, and open the
    /// palette on it.
    fn add_color(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pieces_edit() {
            return;
        }
        let styles = &self.session.document().styles;
        let id = styles.next_id();
        let node = self.selection.and_then(|id| self.current_page()?.node(id));
        let fill = node.and_then(|node| Some((node.id, node.fill?, node.gradient.clone())));
        let (color, gradient): (Color, Option<Gradient>) = match &fill {
            Some((_, color, gradient)) => (*color, gradient.clone()),
            None => (SHAPE_FILL, None),
        };
        let mut operations = vec![Operation::AddColorStyle {
            name: strings::new_style_name("Color", styles.colors.len() + 1),
            color,
            gradient,
        }];
        if let Some((node, ..)) = fill {
            let targets = [node];
            operations.extend(give(
                self.session.document(),
                self.page,
                id,
                Given::Color,
                &targets,
            ));
        }
        self.apply_edit(&operations, cx);
        self.pieces.inside.chosen = Some(Saved::Own(id));
        self.open_picker(color_view::PickTarget::Style(id), at, window, cx);
    }

    /// The name of the chosen one, with what can be done to it.
    fn saved_details(
        &self,
        saved: Saved,
        actions: Vec<AnyElement>,
        keep: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let field = (self.pieces.inside.name.as_ref())
            .filter(|(of, _)| *of == saved)
            .map(|(_, view)| view.clone());
        let copy = match saved {
            Saved::Own(id) if keep => Some(command(
                "saved-keep",
                Icon::KeepMine,
                strings::panel_keep_mine(),
                !self.is_mine(id),
                palette,
                cx.listener(move |this, _, _, cx| this.copy_to_mine(id, cx)),
            )),
            _ => None,
        };
        let delete = command(
            "saved-delete",
            Icon::Trash,
            strings::panel_forget(),
            true,
            palette,
            cx.listener(move |this, _, window, cx| {
                // The focus may be on what is about to go.
                window.focus(&this.focus);
                this.delete_saved(saved, cx);
            }),
        );
        vec![
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_XS))
                .pt(px(GAP))
                .border_t_1()
                .border_color(rgb(palette.border))
                .children(field.map(|view| div().w_full().child(view)))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(2.0))
                        .children(actions)
                        .children(copy)
                        .child(delete),
                )
                .into_any_element(),
        ]
    }

    /// Whether what is kept for every document already has this one.
    fn is_mine(&self, id: StyleId) -> bool {
        let styles = &self.session.document().styles;
        let mine = &self.pieces.inside.mine;
        (styles.colors.get(&id)).is_some_and(|own| mine.colors.contains(own))
            || (styles.presets.get(&id)).is_some_and(|own| mine.presets.contains(own))
    }

    fn styles_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let styles = &self.session.document().styles;
        let usage = self.style_uses();
        let mut rows = Vec::new();
        if styles.texts.is_empty() {
            rows.push(small(strings::library_no_texts(), palette).into_any_element());
        }
        let text = self.selection.and_then(|id| {
            match &self.session.document().page(self.page)?.node(id)?.kind {
                NodeKind::Text { style, .. } => Some((id, style.clone())),
                _ => None,
            }
        });
        for (id, own) in &styles.texts {
            let saved = Saved::Own(*id);
            let chosen = self.pieces.inside.chosen == Some(saved);
            let style = &own.style;
            let label = format!(
                "{} · {} · {} · {}",
                style.family,
                crate::inspector::number(style.size),
                crate::inspector::weight_label(style.weight),
                strings::style_usage(usage.get(id).copied().unwrap_or(0)),
            );
            let font = |this: Div| {
                this.font_family(SharedString::from(style.family.clone()))
                    .font_weight(designer_ui::FontWeight(f32::from(style.weight)))
            };
            let item = Item::Saved(saved);
            rows.push(
                self.item_view(("own-text", id.0), item, chosen, label, palette, cx)
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .h(px(36.0))
                    .px(px(GAP))
                    .bg(rgb(palette.well))
                    .child(
                        font(div().flex_none().w(px(30.0)))
                            .text_size(px(19.0))
                            .child("Aa"),
                    )
                    .child(
                        font(div().flex_1().min_w_0().truncate())
                            .text_size(px(metrics::TEXT_M))
                            .child(own.name.clone()),
                    )
                    .into_any_element(),
            );
        }
        let source = text.as_ref().map(|(id, _)| *id);
        let label = if source.is_some() {
            strings::panel_add_text()
        } else {
            strings::panel_needs_text()
        };
        rows.push(
            self.add_tile("add-text", label, source.is_some(), palette)
                .w_full()
                .h(px(metrics::ROW_HEIGHT))
                .when_some(source, |this, id| {
                    this.on_click(cx.listener(move |this, _, _, cx| {
                        this.create_style(id, StyleSlot::Text, cx);
                    }))
                })
                .into_any_element(),
        );
        if let Some(chosen @ Saved::Own(id)) = self.pieces.inside.chosen
            && let Some(own) = styles.texts.get(&id)
        {
            let name = own.name.clone();
            let update = command(
                "saved-update",
                Icon::Pencil,
                strings::update_text_style(),
                text.is_some(),
                palette,
                cx.listener(move |this, _, _, cx| {
                    let Some((_, text)) = text.clone() else {
                        return;
                    };
                    let name = name.clone();
                    let style = id;
                    this.apply_edit(&[Operation::UpdateTextStyle { style, name, text }], cx);
                }),
            );
            rows.extend(self.saved_details(chosen, vec![update], false, palette, cx));
        }
        rows
    }

    fn preset_items(
        &self,
        presets: Vec<(Saved, Preset)>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        presets
            .into_iter()
            .map(|(saved, preset)| {
                let chosen = self.pieces.inside.chosen == Some(saved);
                let (id, of) = match saved {
                    Saved::Own(id) => (("own-preset", id.0), SampleOf::Saved(0, id.0)),
                    Saved::MyColor(at) | Saved::MyPreset(at) | Saved::MyCurve(at) => {
                        (("my-preset", at as u64), SampleOf::Saved(1, at as u64))
                    }
                };
                let sample = self.look_sample(of, &preset.look, palette.well);
                let name = preset.name.clone();
                self.tile(id, Item::Saved(saved), chosen, name, sample, palette, cx)
            })
            .collect()
    }

    /// A sample with its name under it. Two fit side by side.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tile(
        &self,
        id: impl Into<ElementId>,
        item: Item,
        chosen: bool,
        name: String,
        sample: Option<Arc<Thumbnail>>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(TILE_WIDTH))
            .gap(px(2.0))
            .child(
                self.item_view(id, item, chosen, name.clone(), palette, cx)
                    .w_full()
                    .h(px(TILE))
                    .bg(rgb(palette.well))
                    .children(sample.map(thumbnails::view)),
            )
            .child(
                small(name, palette)
                    .when(chosen, |this| this.text_color(rgb(palette.text)))
                    .truncate(),
            )
            .into_any_element()
    }

    fn presets_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let styles = &self.session.document().styles;
        let node = self.selection.and_then(|id| self.current_page()?.node(id));
        let look = node.map(Look::of);
        let own = (styles.presets.iter()).map(|(id, preset)| (Saved::Own(*id), preset.clone()));
        let mut items = self.preset_items(own.collect(), palette, cx);
        let label = if look.is_some() {
            strings::panel_add_preset()
        } else {
            strings::panel_needs_layer()
        };
        items.push(
            self.add_tile("add-preset", label, look.is_some(), palette)
                .w(px(TILE_WIDTH))
                .h(px(TILE))
                .when(look.is_some(), |this| {
                    this.on_click(cx.listener(|this, _, _, cx| this.add_preset(cx)))
                })
                .into_any_element(),
        );
        let mut rows = Vec::new();
        if styles.presets.is_empty() {
            rows.push(small(strings::panel_no_presets(), palette).into_any_element());
        }
        rows.push(grid(items));
        let mine = self.pieces.inside.mine.presets.iter().cloned().enumerate();
        let mine: Vec<_> = mine
            .map(|(at, preset)| (Saved::MyPreset(at), preset))
            .collect();
        if !mine.is_empty() {
            rows.push(heading(strings::panel_mine(), palette));
            rows.push(grid(self.preset_items(mine, palette, cx)));
        }
        let chosen = self.pieces.inside.chosen;
        let mine = &self.pieces.inside.mine;
        let (preset, own) = match chosen {
            Some(Saved::Own(id)) => (styles.presets.get(&id), Some(id)),
            Some(Saved::MyPreset(at)) => (mine.presets.get(at), None),
            _ => (None, None),
        };
        let (Some(chosen), Some(preset)) = (chosen, preset) else {
            return rows;
        };
        // The question takes the place of the rest until it is answered.
        if let Some(question) = self.preset_question(own, palette, cx) {
            rows.push(question);
            return rows;
        }
        let mut actions = Vec::new();
        if let Some(id) = own {
            let changed = look.clone().filter(|look| *look != preset.look);
            actions.push(command(
                "saved-update",
                Icon::Pencil,
                strings::panel_update_preset(),
                changed.is_some(),
                palette,
                cx.listener(move |this, _, _, cx| {
                    if let Some(look) = changed.clone() {
                        this.update_preset(id, look, cx);
                    }
                }),
            ));
        }
        rows.extend(self.saved_details(chosen, actions, own.is_some(), palette, cx));
        rows.push(Self::look_parts(&preset.look, palette));
        rows
    }

    /// What a look has, told with icons.
    fn look_parts(look: &Look, palette: &Palette) -> AnyElement {
        let parts = [
            (Icon::FillSolid, strings::fill(), look.fill.is_some()),
            (
                Icon::Rectangle,
                strings::stroke_color(),
                look.stroke.is_some(),
            ),
            (
                Icon::Corner,
                strings::corners(),
                look.corner_radius.is_some_and(|radius| radius > 0.0),
            ),
            (
                Icon::DropShadow,
                strings::effects(),
                !look.effects.is_empty(),
            ),
            (
                Icon::Text,
                strings::panel_name(PanelKind::Text),
                look.text.is_some(),
            ),
        ];
        div()
            .flex()
            .justify_between()
            .px(px(metrics::SPACE_XS))
            .children(parts.map(|(icon, label, has)| {
                let color = if has {
                    palette.accent
                } else {
                    palette.text_muted
                };
                let yes = if has { strings::yes() } else { strings::no() };
                div()
                    .id(label)
                    .when(!has, |this| this.opacity(0.4))
                    .child(icon_image(icon, color))
                    .tooltip(tooltip(format!("{label}: {yes}"), palette))
            }))
            .into_any_element()
    }

    fn add_preset(&mut self, cx: &mut Context<Self>) {
        let node = self.selection.and_then(|id| self.current_page()?.node(id));
        let Some(node) = node.filter(|_| self.pieces_edit()) else {
            return;
        };
        let styles = &self.session.document().styles;
        let id = styles.next_id();
        let operation = Operation::AddPreset {
            name: strings::new_style_name(strings::preset(), styles.presets.len() + 1),
            look: Look::of(node),
        };
        self.apply_edit(&[operation], cx);
        self.pieces.inside.chosen = Some(Saved::Own(id));
    }

    /// Give a preset another look, asking first if some layers have it.
    fn update_preset(&mut self, preset: StyleId, look: Look, cx: &mut Context<Self>) {
        if preset_users(self.session.document(), preset).is_empty() {
            self.finish_update(preset, look, false, cx);
        } else {
            self.pieces.inside.asking = Some((preset, Box::new(look)));
            cx.notify();
        }
    }

    fn finish_update(
        &mut self,
        preset: StyleId,
        look: Look,
        everywhere: bool,
        cx: &mut Context<Self>,
    ) {
        self.pieces.inside.asking = None;
        let document = self.session.document();
        let Some(own) = document.styles.presets.get(&preset) else {
            return;
        };
        let mut operations = vec![Operation::UpdatePreset {
            preset,
            name: own.name.clone(),
            look,
        }];
        if everywhere {
            let users = preset_users(document, preset).into_iter();
            operations.extend(users.map(|(page, node)| Operation::ApplyPreset {
                page,
                node,
                preset,
            }));
        }
        self.apply_edit(&operations, cx);
    }

    /// Whether the layers that have the preset change too.
    fn preset_question(
        &self,
        shown: Option<StyleId>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (preset, look) = self.pieces.inside.asking.as_ref()?;
        let preset = *preset;
        if shown != Some(preset) {
            return None;
        }
        let users = preset_users(self.session.document(), preset).len();
        let answer = |id, icon, label, everywhere: bool, cx: &mut Context<Self>| {
            let look = look.clone();
            command(
                id,
                icon,
                label,
                true,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.finish_update(preset, (*look).clone(), everywhere, cx);
                }),
            )
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_XS))
                .p(px(GAP))
                .rounded(px(metrics::RADIUS))
                .bg(rgb(palette.selected_soft))
                .child(
                    div()
                        .text_size(px(metrics::TEXT_S))
                        .child(strings::preset_question(users)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(2.0))
                        .child(answer(
                            "preset-everywhere",
                            Icon::Check,
                            strings::preset_change_all(),
                            true,
                            cx,
                        ))
                        .child(answer(
                            "preset-only",
                            Icon::Save,
                            strings::preset_only_save(),
                            false,
                            cx,
                        ))
                        .child(command(
                            "preset-leave",
                            Icon::Close,
                            strings::cancel(),
                            true,
                            palette,
                            cx.listener(|this, _, _, cx| {
                                this.pieces.inside.asking = None;
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        )
    }

    fn images_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let assets = &self.session.document().assets;
        if assets.is_empty() {
            return vec![small(strings::panel_no_images(), palette).into_any_element()];
        }
        let items = assets.iter().enumerate().map(|(index, (id, asset))| {
            let picture = self.pieces.inside.pictures.get(id).cloned();
            let label = format!("{} × {}", asset.width, asset.height);
            let item = Item::Image(id.clone());
            self.item_view(("image-tile", index), item, false, label, palette, cx)
                .size(px(56.0))
                .bg(rgb(palette.well))
                .children(picture.map(whole_picture))
                .into_any_element()
        });
        vec![grid(items.collect())]
    }

    fn align_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.arrange_panel(palette, cx)
    }

    fn curves_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let current = self.current_easing();
        let mine = &self.pieces.inside.mine.curves;
        let curve = |id: (&'static str, usize),
                     name: String,
                     easing: Easing,
                     saved: Option<Saved>,
                     cx: &mut Context<Self>| {
            let active = current == easing;
            let (accent, focus) = (palette.accent, palette.focus_ring);
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(TILE_WIDTH))
                .gap(px(2.0))
                .child(
                    div()
                        .id(id)
                        .tab_index(0)
                        .w_full()
                        .h(px(50.0))
                        .px(px(14.0))
                        .rounded(px(metrics::RADIUS))
                        .border_1()
                        .border_color(rgb(if active { accent } else { palette.border }))
                        .bg(rgb(if active {
                            palette.selected_soft
                        } else {
                            palette.well
                        }))
                        .cursor_pointer()
                        .hover(|style| style.border_color(rgb(accent)))
                        .focus(|style| style.border_color(rgb(focus)))
                        .tooltip(tooltip(name.clone(), palette))
                        .child(small_curve(
                            easing,
                            if active { accent } else { palette.text },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.pieces.inside.chosen = saved;
                            this.use_curve(easing, cx);
                        })),
                )
                .child(small(name, palette).truncate())
                .into_any_element()
        };
        let known = known_curves();
        let mut items: Vec<_> = (known.iter().enumerate())
            .map(|(at, (name, easing))| {
                curve(("known-curve", at), (*name).to_owned(), *easing, None, cx)
            })
            .collect();
        let new = !known.iter().any(|(_, easing)| *easing == current)
            && !mine.iter().any(|saved| saved.easing == current);
        let mut rows = vec![grid(std::mem::take(&mut items))];
        rows.push(heading(strings::panel_mine(), palette));
        items.extend(mine.iter().enumerate().map(|(at, saved)| {
            let (name, chosen) = (saved.name.clone(), Some(Saved::MyCurve(at)));
            curve(("my-curve", at), name, saved.easing, chosen, cx)
        }));
        items.push(
            self.add_tile("add-curve", strings::panel_add_curve(), new, palette)
                .w(px(TILE_WIDTH))
                .h(px(50.0))
                .when(new, |this| {
                    this.on_click(cx.listener(|this, _, _, cx| this.keep_curve(cx)))
                })
                .into_any_element(),
        );
        rows.push(grid(items));
        if let Some(chosen @ Saved::MyCurve(_)) = self.pieces.inside.chosen {
            rows.extend(self.saved_details(chosen, Vec::new(), false, palette, cx));
        }
        rows
    }

    /// The curves kept by the person, with their names.
    pub(super) fn my_curves(&self) -> Vec<(String, Easing)> {
        (self.pieces.inside.mine.curves.iter())
            .map(|saved| (saved.name.clone(), saved.easing))
            .collect()
    }

    fn keep_curve(&mut self, cx: &mut Context<Self>) {
        let easing = self.current_easing();
        self.change_mine(
            |mine| {
                if mine.curves.len() < MAX_STYLES {
                    let name = strings::new_style_name(strings::curve(), mine.curves.len() + 1);
                    mine.curves.push(SavedCurve { name, easing });
                }
            },
            cx,
        );
        let last = self.pieces.inside.mine.curves.len().checked_sub(1);
        self.pieces.inside.chosen = last.map(Saved::MyCurve);
    }

    /// Give a curve to the key under the playhead, or to the next ones.
    pub(super) fn use_curve(&mut self, easing: Easing, cx: &mut Context<Self>) {
        self.animation.easing = easing;
        self.commit_easing(easing, cx);
        cx.notify();
    }

    // Live.

    /// Whether the live panel needs another frame.
    pub(super) fn live_moving(&mut self) -> bool {
        if !self.piece_seen(PanelKind::Live) || self.covered() {
            return false;
        }
        if self.screen == Screen::Animate {
            let page = self.session.document().page(self.page);
            return self.pieces.inside.live.since.is_some()
                && page.is_some_and(|page| timeline_view::has_tracks(&page.animation));
        }
        let now = Instant::now();
        let Some((_, preview)) = &mut self.pieces.inside.live.prototype else {
            return false;
        };
        let moving = preview.is_animating(now);
        if !moving {
            preview.finish_transition(now);
        }
        moving
    }

    fn live_page(&self) -> Option<Page> {
        let page = self.session.document().page(self.page)?;
        let live = &self.pieces.inside.live;
        if self.screen == Screen::Animate {
            return Some(page.at_time(live.time(page.animation.duration_ms)));
        }
        let shown = (live.prototype.as_ref())
            .filter(|(of, _)| *of == page.id)
            .and_then(|(_, preview)| preview.page_at(page, Instant::now()));
        shown.or_else(|| page.in_prototype_state(page.prototype.initial))
    }

    fn live_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(page) = self.live_page() else {
            return Vec::new();
        };
        let live = &self.pieces.inside.live;
        let region = (self.session.document().page(self.page))
            .and_then(thumbnails::region)
            .unwrap_or(Rect::new(0.0, 0.0, 400.0, 300.0));
        let (width, most) = (250.0_f64, 320.0_f64);
        let height = (width * region.height / region.width.max(1.0)).clamp(60.0, most);
        let width = (height * region.width / region.height.max(1.0)).min(width);
        let region = framed(region, width / height, 0.0);
        let thumbnail = Thumbnail::of(Some(&page), region, page.background)
            .with_pictures(&self.pieces.inside.pictures);
        let place = live.place.clone();
        let animating = self.screen == Screen::Animate;
        let screen = div()
            .id("live")
            .relative()
            .flex_none()
            .w(px(width as f32))
            .h(px(height as f32))
            .overflow_hidden()
            .rounded(px(metrics::RADIUS))
            .border_1()
            .border_color(rgb(palette.border))
            .child(
                canvas(
                    move |bounds, _, _| place.set(Some((bounds, region))),
                    |_, (), _, _| (),
                )
                .absolute()
                .size_full(),
            )
            .child(thumbnails::view(Arc::new(thumbnail)))
            .when(!animating, |this| {
                this.cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.live_event(event.position, LiveEvent::Down, cx);
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseUpEvent, _, cx| {
                            this.live_event(event.position, LiveEvent::Up, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.live_event(event.position, LiveEvent::Move, cx);
                    }))
            });
        let playing = live.since.is_some();
        let again = command(
            "live-again",
            Icon::Reset,
            strings::live_again(),
            true,
            palette,
            cx.listener(|this, _, _, cx| {
                this.pieces.inside.live = Live {
                    place: this.pieces.inside.live.place.clone(),
                    ..Live::default()
                };
                cx.notify();
            }),
        );
        let hint = if animating {
            strings::live_animation()
        } else {
            strings::live_prototype()
        };
        let controls = div()
            .flex()
            .items_center()
            .child(small(hint, palette).flex_1().min_w_0())
            .when(animating, |this| {
                this.child(command(
                    "live-play",
                    if playing { Icon::Pause } else { Icon::Play },
                    if playing {
                        strings::pause()
                    } else {
                        strings::play()
                    },
                    true,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        let page = this.session.document().page(this.page);
                        let duration = page.map_or(1, |page| page.animation.duration_ms);
                        let live = &mut this.pieces.inside.live;
                        live.from = live.time(duration);
                        live.since = live.since.is_none().then(Instant::now);
                        cx.notify();
                    }),
                ))
            })
            .child(again);
        vec![
            div()
                .flex()
                .justify_center()
                .child(screen)
                .into_any_element(),
            controls.into_any_element(),
        ]
    }

    fn live_event(&mut self, at: Point<Pixels>, event: LiveEvent, cx: &mut Context<Self>) {
        let Some(point) = self.pieces.inside.live.point(at) else {
            return;
        };
        let Some(base) = self.session.document().page(self.page) else {
            return;
        };
        let Some(shown) = self.live_page() else {
            return;
        };
        let hit = hit_test(&shown, point.0, point.1);
        let now = Instant::now();
        let live = &mut self.pieces.inside.live;
        let id = base.id;
        if live.prototype.as_ref().is_none_or(|(of, preview)| {
            *of != id || base.prototype.state(preview.state()).is_none()
        }) {
            live.prototype = Some((id, PrototypePreview::new(base)));
        }
        let Some((_, preview)) = &mut live.prototype else {
            return;
        };
        let changed = match event {
            LiveEvent::Down => {
                preview.pointer_down(base, hit);
                false
            }
            LiveEvent::Up => preview.pointer_up(base, hit, now),
            LiveEvent::Move => preview.pointer_moved(base, hit, now),
        };
        if changed {
            cx.notify();
        }
    }

    // The map.

    fn map_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut pages = self.document().pages.iter();
        let Some(page) = pages.find(|page| page.id == self.page) else {
            return Vec::new();
        };
        let view = self.canvas.borrow().visible_page_rect();
        let content = designer_render::document::content_bounds(page)
            .or(view)
            .unwrap_or(Rect::new(0.0, 0.0, 400.0, 300.0));
        let (wide, tall) = (self.room_inside(PanelKind::Map)).unwrap_or((186.0, None));
        let width = f64::from(wide.max(60.0));
        // As tall as what it shows, or as the panel was made.
        let height = match tall {
            Some(tall) => f64::from(tall.max(40.0)),
            None => (width * content.height / content.width.max(1.0)).clamp(70.0, 220.0),
        };
        let region = framed(content, width / height, 0.04);
        let source = Source::Page(page.clone());
        let back = {
            let color = page.background;
            u32::from_be_bytes([0, color.r, color.g, color.b])
        };
        let thumbnail = self.sample(
            SampleOf::Map(width as u16, height as u16),
            source,
            back,
            |_| Some(Thumbnail::of(Some(page), region, page.background)),
        );
        let place = self.pieces.inside.map_place.clone();
        let scale = width / region.width;
        let marker = view.map(|view| {
            // The visible part, kept inside so it can always be seen.
            let left = ((view.x - region.x) * scale).clamp(-2.0, width - 6.0);
            let top = ((view.y - region.y) * scale).clamp(-2.0, height - 6.0);
            let right = ((view.x + view.width - region.x) * scale).clamp(6.0, width + 2.0);
            let bottom = ((view.y + view.height - region.y) * scale).clamp(6.0, height + 2.0);
            div()
                .absolute()
                .left(px(left as f32))
                .top(px(top as f32))
                .w(px((right - left).max(6.0) as f32))
                .h(px((bottom - top).max(6.0) as f32))
                .rounded(px(3.0))
                .border_2()
                .border_color(rgb(palette.accent))
        });
        vec![
            div()
                .id("map")
                .relative()
                .flex_none()
                .w(px(width as f32))
                .h(px(height as f32))
                .overflow_hidden()
                .rounded(px(metrics::RADIUS))
                .cursor_pointer()
                .child(
                    canvas(
                        move |bounds, _, _| place.set(Some((bounds, region))),
                        |_, (), _, _| (),
                    )
                    .absolute()
                    .size_full(),
                )
                .children(thumbnail.map(thumbnails::view))
                .children(marker)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.pieces.inside.map = this.pieces.inside.map_place.get();
                        this.map_go(event.position, cx);
                    }),
                )
                .into_any_element(),
        ]
    }

    fn map_go(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((bounds, region)) = self.pieces.inside.map else {
            return;
        };
        let Some(point) = page_point(at, bounds, region) else {
            return;
        };
        let mut canvas = self.canvas.borrow_mut();
        let (Some(view), Some(zoom)) = (canvas.visible_page_rect(), canvas.zoom()) else {
            return;
        };
        let away = |center: f64, wanted: f64| ((center - wanted) * zoom) as f32;
        canvas.pan(
            away(view.x + view.width / 2.0, point.0),
            away(view.y + view.height / 2.0, point.1),
        );
        cx.notify();
    }

    pub(super) fn map_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.pieces.inside.map.is_none() {
            return;
        }
        if event.dragging() {
            self.map_go(event.position, cx);
        } else {
            self.pieces.inside.map = None;
        }
    }

    pub(super) fn map_release(&mut self) {
        self.pieces.inside.map = None;
    }

    // The history.

    fn history_inside(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (steps, current) = self.session.steps();
        let first = steps.len().saturating_sub(STEPS);
        let first = first.min(current);
        // The newest one first.
        let shown = steps.iter().enumerate().skip(first).take(STEPS).rev();
        let rows = shown.map(|(at, step)| {
            let here = at == current;
            let label = strings::step_name(step.operation);
            let layer = step.layer.clone().unwrap_or_default();
            control(("history", at), palette, false)
                .gap(px(metrics::RADIUS))
                .w_full()
                .when(here, |this| this.bg(rgb(palette.selected_soft)))
                .when(at > current, |this| this.opacity(0.5))
                .child(
                    div()
                        .flex_none()
                        .size(px(7.0))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(if here {
                            palette.accent
                        } else {
                            palette.text_muted
                        }))
                        .when(here, |this| this.bg(rgb(palette.accent))),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(metrics::TEXT_S))
                        .child(label),
                )
                .child(small(layer, palette).flex_1().min_w_0().truncate())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go_to_step(at, window, cx);
                }))
                .into_any_element()
        });
        vec![
            div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .children(rows)
                .into_any_element(),
        ]
    }

    fn go_to_step(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered() {
            return;
        }
        self.finish_text_edit(Some(window), cx);
        if self.session.go_to_step(step) {
            self.fonts_follow();
            self.status = None;
            self.refresh_path_edit();
            self.settle(cx);
        }
    }
}

#[derive(Clone, Copy)]
enum LiveEvent {
    Down,
    Up,
    Move,
}

/// A picture filling its parent, whole.
fn whole_picture(picture: Arc<designer_ui::RenderImage>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let pixels = picture.size(0);
            let (w, h) = (pixels.width.0 as f32, pixels.height.0 as f32);
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let scale = (width / w.max(1.0)).min(height / h.max(1.0));
            let size = designer_ui::size(px(w * scale), px(h * scale));
            let corner = bounds.origin
                + designer_ui::point((bounds.size.width - size.width) / 2.0, {
                    (bounds.size.height - size.height) / 2.0
                });
            let place = Bounds::new(corner, size);
            let _ = window.paint_image(place, Default::default(), picture, 0, false);
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> (Document, PageId) {
        let document = Document::empty("x");
        let page = document.pages[0].id;
        let node = |name: &str, kind| Operation::AddNode {
            page,
            parent: None,
            name: name.into(),
            kind,
            bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
            fill: None,
        };
        let text = NodeKind::Text {
            content: "a".into(),
            style: Default::default(),
        };
        let operations = [
            node("box", NodeKind::Rectangle { corner_radius: 0.0 }),
            node("text", text),
            Operation::AddColorStyle {
                name: "Red".into(),
                color: Color::rgb(255, 0, 0),
                gradient: None,
            },
            Operation::AddTextStyle {
                name: "Title".into(),
                style: Default::default(),
            },
        ];
        (document.transact(&operations).expect("valid").0, page)
    }

    #[test]
    fn a_saved_text_goes_only_to_texts_and_a_color_to_both() {
        let (document, page) = document();
        let nodes: Vec<_> = document.pages[0].nodes.iter().map(|node| node.id).collect();
        let ids = (
            *document.styles.colors.keys().next().unwrap(),
            *document.styles.texts.keys().next().unwrap(),
        );
        let mine = Mine::default();
        let use_it = |id| saved_operations(&document, &mine, page, Saved::Own(id), &nodes);
        assert_eq!(use_it(ids.0).len(), 2);
        assert_eq!(use_it(ids.1).len(), 1);
        document.transact(&use_it(ids.0)).expect("valid");
        document.transact(&use_it(ids.1)).expect("valid");
    }

    #[test]
    fn what_is_mine_is_copied_once_to_the_document_that_uses_it() {
        let (document, page) = document();
        let node = document.pages[0].nodes[0].id;
        let blue = ColorStyle {
            name: "Blue".into(),
            color: Color::rgb(0, 0, 255),
            gradient: None,
        };
        let mine = Mine {
            colors: vec![blue],
            ..Mine::default()
        };
        let use_it = |document: &Document| {
            saved_operations(document, &mine, page, Saved::MyColor(0), &[node])
        };
        let operations = use_it(&document);
        assert_eq!(operations.len(), 2);
        let document = document.transact(&operations).expect("valid").0;
        let filled = document.pages[0].node(node).unwrap().fill;
        assert_eq!(filled, Some(Color::rgb(0, 0, 255)));
        assert_eq!(document.styles.colors.len(), 2);
        // The second time it is already there.
        assert_eq!(use_it(&document).len(), 1);
    }

    #[test]
    fn a_look_can_be_drawn_on_its_own() {
        let (document, _) = document();
        for node in &document.pages[0].nodes {
            let page = sample_page(&Look::of(node)).expect("a sample");
            assert_eq!(page.nodes.len(), 1);
        }
    }

    #[test]
    fn a_frame_around_something_has_its_proportions_and_holds_it() {
        let rect = Rect::new(10.0, 20.0, 100.0, 50.0);
        for aspect in [0.5, 2.0, 4.0] {
            let frame = framed(rect, aspect, 0.1);
            assert!((frame.width / frame.height - aspect).abs() < 1e-9);
            assert!(frame.x < rect.x && frame.y < rect.y);
            assert!(frame.x + frame.width > 110.0 && frame.y + frame.height > 70.0);
        }
    }

    #[test]
    fn dropping_inside_the_selection_changes_all_of_it() {
        let document = designer_core::sample_document();
        let nodes = &document.pages[0].nodes;
        let holder = (nodes.iter()).find(|node| node.children.len() > 1);
        let holder = holder.expect("a frame with layers");
        let (inside, other) = (holder.children[0].id, holder.children[1].id);
        let far = (nodes.iter())
            .find(|node| node.id != holder.id)
            .expect("another")
            .id;
        let both = [holder.id, far];
        assert_eq!(dropped_on(nodes, &both, far), both);
        assert_eq!(dropped_on(nodes, &both, inside), both);
        // Out of the selection, or inside the only one, just that layer.
        assert_eq!(dropped_on(nodes, &[inside, far], other), [other]);
        assert_eq!(dropped_on(nodes, &[holder.id], inside), [inside]);
    }
}
