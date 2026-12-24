//! Inspector presentation and session integration.
use super::pieces::Section;
use super::*;
use crate::inspector::{self, Field};
use crate::text_field::view::FieldView;
use crate::timeline::Channel;
use designer_core::{PaintPart, Property};
use designer_engine::preferences::PanelKind;

/// Where a field's label starts, inside the field.
const LABEL_LEFT: f32 = 9.0;

/// Height of the inspector's heading, with the layer's name.
const INSPECTOR_HEADER: f32 = 52.0;
/// Side of the button at the end of a field.
const MARK: f32 = 20.0;

/// A group of properties under a title, with an optional command beside it.
pub(super) fn section(
    title: impl Into<SharedString>,
    action: Option<AnyElement>,
    rows: Vec<AnyElement>,
    palette: &Palette,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::RADIUS))
        .px(px(metrics::SPACE_M + metrics::SPACE_XS))
        .py(px(metrics::SPACE_S))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .min_h(px(metrics::ROW_HEIGHT))
                .child(
                    muted(title, palette)
                        .min_w_0()
                        .truncate()
                        .text_size(px(metrics::TEXT_S))
                        .font_weight(designer_ui::FontWeight::SEMIBOLD),
                )
                .children(action),
        )
        .children(rows)
        .into_any_element()
}

fn part(
    kind: PanelKind,
    title: impl Into<SharedString>,
    action: Option<AnyElement>,
    rows: Vec<AnyElement>,
) -> Section {
    Section {
        kind,
        title: title.into(),
        action,
        rows,
    }
}

/// A small sample of a color or gradient.
pub(super) fn paint_swatch(
    color: Color,
    gradient: Option<designer_core::Gradient>,
    palette: &Palette,
) -> Div {
    div()
        .flex_none()
        .size(px(metrics::SWATCH))
        .rounded(px(metrics::SPACE_XS))
        .border_1()
        .border_color(rgb(palette.border))
        .overflow_hidden()
        .child(color_view::paint_sample(color, gradient, 2.0, palette))
}

/// Room a field keeps for the label inside it.
fn label_inset(field: Field, label: &str) -> f32 {
    if matches!(field, Field::Fill | Field::StrokeColor) {
        // The swatch says what the value is.
        return LABEL_LEFT + metrics::SWATCH + metrics::SPACE_XS;
    }
    LABEL_LEFT + label.chars().count() as f32 * 6.6 + metrics::SPACE_S
}

/// What a field animates.
fn animated(field: Field) -> Option<Channel> {
    let property = match field {
        Field::X => Property::X,
        Field::Y => Property::Y,
        Field::Width => Property::Width,
        Field::Height => Property::Height,
        Field::Opacity => Property::Opacity,
        Field::Rotation => Property::Rotation,
        Field::Radius => Property::Radius,
        Field::Fill => return Some(Channel::Paint(PaintPart::Fill)),
        Field::StrokeColor | Field::StrokeWidth => {
            return Some(Channel::Paint(PaintPart::Stroke));
        }
        _ => return None,
    };
    Some(Channel::Property(property))
}

impl Field {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::StrokeColor => strings::stroke_color(),
            Self::StrokeWidth => strings::stroke_width(),
            Self::Name => strings::name(),
            Self::X => strings::POSITION_X,
            Self::Y => strings::POSITION_Y,
            Self::Width => strings::width(),
            Self::Height => strings::height(),
            Self::Radius => strings::radius(),
            Self::Opacity => strings::opacity(),
            Self::Rotation => strings::rotation(),
            Self::Fill => strings::fill(),
            Self::Visible => strings::visible(),
            Self::Locked => strings::locked(),
            Self::Clips => strings::clips_content(),
            Self::FontFamily => strings::font_family(),
            Self::FontSize => strings::font_size(),
            Self::FontWeight => strings::font_weight(),
            Self::Italic => strings::italic(),
            Self::LineHeight => strings::line_height(),
            Self::LetterSpacing => strings::letter_spacing(),
            Self::Gap => strings::gap(),
            Self::Padding => strings::padding(),
            Self::Variants => strings::variants(),
        }
    }

    /// The label shown next to the field for this node.
    pub(crate) fn label_for(self, node: &Node) -> &'static str {
        if self == Self::Fill && matches!(node.kind, NodeKind::Text { .. }) {
            strings::text_color()
        } else {
            self.label()
        }
    }
}

/// A press on a numeric field's label that becomes a drag adjustment once
/// the pointer travels [`inspector::SCRUB_THRESHOLD`].
#[derive(Clone)]
pub(super) struct Scrub {
    what: Scrubbed,
    page: PageId,
    state: Option<PrototypeStateId>,
    origin_x: f32,
    /// Each layer with its value when the drag started, and whether that is
    /// a percentage.
    starts: Vec<(NodeId, f64, bool)>,
    active: bool,
    /// The pointer since the last frame, with Shift and Alt.
    pointer: Option<(f32, bool, bool)>,
}

/// The number a drag changes.
#[derive(Clone, Copy)]
enum Scrubbed {
    Field(Field),
    /// One of an effect of the first layer, by its place in the list.
    Effect(usize, effects_view::Part),
}

/// The layers the fields edit, the main one first, in one prototype state.
#[derive(Clone, PartialEq)]
pub(super) struct Target {
    pub(super) page: PageId,
    pub(super) nodes: Vec<NodeId>,
    pub(super) state: Option<PrototypeStateId>,
}

impl inspector::Choice {
    /// The icon of a choice shown as an icon button; layout values are
    /// shown as text instead.
    pub(crate) fn icon(self) -> Option<Icon> {
        use designer_core::{ImageScaleMode, TextAlign, TextSizing};
        Some(match self {
            Self::Align(TextAlign::Left) => Icon::AlignLeft,
            Self::Align(TextAlign::Center) => Icon::AlignCenter,
            Self::Align(TextAlign::Right) => Icon::AlignRight,
            Self::Align(TextAlign::Justify) => Icon::AlignJustify,
            Self::Sizing(TextSizing::AutoWidth) => Icon::AutoWidth,
            Self::Sizing(TextSizing::AutoHeight) => Icon::AutoHeight,
            Self::Sizing(TextSizing::Fixed) => Icon::FixedSize,
            Self::Scale(ImageScaleMode::Fill) => Icon::ImageFill,
            Self::Scale(ImageScaleMode::Fit) => Icon::ImageFit,
            Self::Scale(ImageScaleMode::Stretch) => Icon::ImageStretch,
            _ => return None,
        })
    }
}

impl Shell {
    pub(super) fn inspector_accessibility(
        &mut self,
        request: &ActionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let target = request.target_node.0;
        if (A11Y_EDIT_BASE..A11Y_EDIT_BASE + Field::ALL.len() as u64).contains(&target) {
            let field = Field::ALL[(target - A11Y_EDIT_BASE) as usize];
            if request.action == A11yAction::Focus {
                if let Some((_, view)) = self.fields.iter().find(|(f, _)| *f == field) {
                    window.focus(&view.read(cx).focus);
                }
            } else if let Some(id) = self.selection {
                if let Some(accesskit::ActionData::Value(value)) = &request.data {
                    self.commit_field(id, field, value, false, cx);
                } else if request.action == A11yAction::Click
                    && let Some(n) = self.effective_node(id)
                {
                    self.commit_field(
                        id,
                        field,
                        if field.value(&n) == "true" {
                            "false"
                        } else {
                            "true"
                        },
                        false,
                        cx,
                    );
                }
            }
            return true;
        }
        if (A11Y_RESET_BASE..A11Y_RESET_BASE + Field::ALL.len() as u64).contains(&target)
            && request.action == A11yAction::Click
        {
            let field = Field::ALL[(target - A11Y_RESET_BASE) as usize];
            if let Some(n) = self.selection.and_then(|id| self.effective_node(id)) {
                self.commit_field(n.id, field, &field.value(&n), true, cx);
            }
            return true;
        }
        if target == A11Y_STROKE && request.action == A11yAction::Click {
            if let Some(n) = self.selection.and_then(|id| self.effective_node(id)) {
                self.commit_field(
                    n.id,
                    Field::StrokeColor,
                    if n.stroke.is_some() {
                        ""
                    } else {
                        inspector::DEFAULT_STROKE_HEX
                    },
                    false,
                    cx,
                );
            }
            return true;
        }
        let choices = inspector::Choice::all();
        if (A11Y_CHOICE_BASE..A11Y_CHOICE_BASE + choices.len() as u64).contains(&target)
            && request.action == A11yAction::Click
        {
            let choice = choices[(target - A11Y_CHOICE_BASE) as usize];
            if let Some(id) = self.selection {
                self.apply_choice(id, choice, cx);
            }
            return true;
        }
        if target == A11Y_PROPORTIONAL && request.action == A11yAction::Click {
            self.toggle_proportional(cx);
            return true;
        }
        if target == A11Y_AUTO_LAYOUT && request.action == A11yAction::Click {
            if let Some(id) = self.selection {
                self.toggle_auto_layout(id, cx);
            }
            return true;
        }
        if target == A11Y_ORIGINAL_SIZE && request.action == A11yAction::Click {
            if let Some(id) = self.selection {
                self.restore_original_size(id, cx);
            }
            return true;
        }
        if target == A11Y_NO_FILL && request.action == A11yAction::Click {
            if let Some(n) = self.selection.and_then(|id| self.effective_node(id)) {
                self.commit_field(
                    n.id,
                    Field::Fill,
                    if n.fill.is_some() {
                        ""
                    } else {
                        inspector::DEFAULT_FILL
                    },
                    false,
                    cx,
                );
            }
            return true;
        }
        if (A11Y_LAYER_CONTROL_BASE..A11Y_STATE_BASE).contains(&target)
            && request.action == A11yAction::Click
        {
            let offset = target - A11Y_LAYER_CONTROL_BASE;
            let id = NodeId(offset / 4);
            if let Some(n) = self.current_page().and_then(|p| p.node(id)).cloned() {
                match offset % 4 {
                    0 => {
                        self.commit_field(id, Field::Visible, &(!n.visible).to_string(), false, cx)
                    }
                    1 => self.commit_field(id, Field::Locked, &(!n.locked).to_string(), false, cx),
                    index => {
                        if !n.locked
                            && let Some(index) = self
                                .current_page()
                                .and_then(|p| inspector::reorder(&p.nodes, id, index == 2))
                        {
                            let _ = self.session.apply(&[Operation::ReorderNode {
                                page: self.page,
                                node: id,
                                index,
                            }]);
                            self.redraw(cx);
                        }
                    }
                }
            }
            return true;
        }
        false
    }
    fn scrub_start(&mut self, field: Field, x: f32) {
        let Some(id) = self.selection else {
            return;
        };
        let Some(node) = self.effective_node(id) else {
            return;
        };
        if node.locked {
            return;
        }
        if inspector::numeric_value(field, &node).is_some() {
            self.scrub = Some(Scrub {
                what: Scrubbed::Field(field),
                page: self.page,
                state: self.edit_state(),
                origin_x: x,
                starts: self.numeric_values(field, &self.edited_with(id)),
                active: false,
                pointer: None,
            });
        }
    }

    /// Press the number of a field that is not being typed in: dragging it
    /// changes it, and letting go at once starts typing.
    pub(super) fn scrub_value(
        &mut self,
        view: &designer_ui::Entity<FieldView>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Self, f32),
    ) {
        if event.button != MouseButton::Left || view.read(cx).focus.is_focused(window) {
            return;
        }
        // What was being typed in another field is kept.
        self.settle_text(window, cx);
        start(self, f32::from(event.position.x));
        if self.scrub.is_some() {
            window.prevent_default();
            cx.stop_propagation();
        }
    }

    /// Start dragging a number of an effect.
    pub(super) fn scrub_effect(
        &mut self,
        id: NodeId,
        index: usize,
        part: effects_view::Part,
        x: f32,
    ) {
        let nodes = self.edited_with(id);
        self.scrub = Some(Scrub {
            what: Scrubbed::Effect(index, part),
            page: self.page,
            state: None,
            origin_x: x,
            starts: self.effect_values(id, &nodes, index, part),
            active: false,
            pointer: None,
        });
    }

    /// The operations the scrub stands for with the pointer at `x`.
    fn scrub_operations(
        &self,
        scrub: &Scrub,
        x: f32,
        shift: bool,
        alt: bool,
    ) -> Option<Vec<Operation>> {
        let delta = f64::from(x - scrub.origin_x).round();
        let field = match scrub.what {
            Scrubbed::Field(field) => field,
            Scrubbed::Effect(index, part) => {
                let page = self.staged().filter(|page| page.id == scrub.page)?;
                let step = inspector::scrub_step(shift, alt);
                let place = (index, part);
                let moved = effects_view::scrubbed(&page, &scrub.starts, place, delta * step);
                return Some(self.kept(moved));
            }
        };
        let values = inspector::adjusted_texts(field, &scrub.starts, delta, shift, alt);
        self.values_operations((scrub.page, scrub.state), field, &values, false)
            .ok()
    }

    /// The numbers of a field in the layers that have it.
    fn numeric_values(&self, field: Field, nodes: &[NodeId]) -> Vec<(NodeId, f64, bool)> {
        nodes
            .iter()
            .filter_map(|id| {
                let node = self.effective_node(*id)?;
                let (value, percent) = inspector::numeric_value(field, &node)?;
                field.editable_on(&node).then_some((*id, value, percent))
            })
            .collect()
    }

    /// Follow the pointer during a scrub. Returns whether one is in progress.
    pub(super) fn scrub_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(mut scrub) = self.scrub.take() else {
            return false;
        };
        if !event.dragging() {
            return false;
        }
        let x = f32::from(event.position.x);
        if !scrub.active && (x - scrub.origin_x).abs() < inspector::SCRUB_THRESHOLD {
            self.scrub = Some(scrub);
            return true;
        }
        scrub.active = true;
        scrub.pointer = Some((x, event.modifiers.shift, event.modifiers.alt));
        self.scrub = Some(scrub);
        cx.notify();
        true
    }

    /// Show the result of the scrub for the latest pointer, once per frame.
    pub(super) fn preview_scrub(&mut self) {
        let Some(mut scrub) = self.scrub.take() else {
            return;
        };
        if let Some((x, shift, alt)) = scrub.pointer.take() {
            // An invalid intermediate value is simply not shown.
            self.preview = self
                .scrub_operations(&scrub, x, shift, alt)
                .and_then(|ops| self.session.document().transact(&ops).ok())
                .map(|(document, _)| document);
            self.touch();
        }
        self.scrub = Some(scrub);
    }

    /// Commit a scrub as one transaction, or focus the field after a click
    /// that did not move. Returns whether a scrub was in progress.
    pub(super) fn scrub_end(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(scrub) = self.scrub.take() else {
            return false;
        };
        self.preview = None;
        if scrub.active {
            let ops = self.scrub_operations(
                &scrub,
                f32::from(event.position.x),
                event.modifiers.shift,
                event.modifiers.alt,
            );
            if let Some(ops) = ops
                && let Err(error) = self.session.apply(&ops)
            {
                self.status = Some(Notice::lasting(strings::change_failed(&error)));
            }
        } else {
            let view = match scrub.what {
                Scrubbed::Field(field) => self.field_view(field),
                Scrubbed::Effect(index, part) => self.effect_view(index, part),
            };
            if let Some(view) = view {
                window.focus(&view.read(cx).focus);
                view.update(cx, |view, cx| view.select_all(cx));
            }
        }
        self.redraw(cx);
        true
    }

    /// Escape during a scrub restores the value. Returns whether it did.
    pub(super) fn scrub_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.scrub.take().is_none() {
            return false;
        }
        self.preview = None;
        self.redraw(cx);
        true
    }

    /// Apply an alignment, text box or image scale choice as one transaction.
    pub(super) fn apply_choice(
        &mut self,
        id: NodeId,
        choice: inspector::Choice,
        cx: &mut Context<Self>,
    ) {
        if let Some(result) = self.edit_draft(|page, id| choice.operation(page, id), cx) {
            self.status = result.err().map(|()| strings::invalid_property().into());
            cx.notify();
            return;
        }
        let nodes = self.edited_with(id);
        let result = self
            .staged()
            .ok_or(())
            .and_then(|page| {
                // Of several layers, those without the choice stay the same.
                let operations: Vec<_> = nodes
                    .iter()
                    .filter_map(|id| choice.operation(&page, *id).ok())
                    .collect();
                (!operations.is_empty()).then_some(operations).ok_or(())
            })
            .map(|ops| self.kept(ops))
            .and_then(|ops| self.session.apply(&ops).map(|_| ()).map_err(|_| ()));
        self.status = result.err().map(|()| strings::invalid_property().into());
        self.redraw(cx);
    }

    /// Tie the width and height of layers together, or let them go.
    pub(super) fn toggle_proportional(&mut self, cx: &mut Context<Self>) {
        use designer_engine::preferences::Preferences;
        self.proportional = !self.proportional;
        let data_dir = designer_engine::identity::data_dir();
        let mut preferences = Preferences::load(&data_dir).preferences;
        preferences.proportional = self.proportional;
        if let Err(error) = preferences.save(&data_dir) {
            self.status = Some(Notice::lasting(strings::preferences_save_failed(&error)));
        }
        cx.notify();
    }

    /// The place and size of a layer as the field shows them.
    fn shown_bounds(
        &self,
        page: &Page,
        id: NodeId,
        state: Option<PrototypeStateId>,
    ) -> Option<designer_core::Rect> {
        if self.showing_moment() {
            return Some(page.at_time(self.animation.time_ms).node(id)?.bounds);
        }
        Some(inspector::effective_node(page, id, state)?.bounds)
    }

    /// Add or remove a frame's auto layout as one transaction.
    pub(super) fn toggle_auto_layout(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let result = self
            .current_page()
            .ok_or(())
            .and_then(|page| inspector::auto_layout_toggle(page, id))
            .and_then(|op| self.session.apply(&[op]).map(|_| ()).map_err(|_| ()));
        self.status = result.err().map(|()| strings::invalid_property().into());
        self.redraw(cx);
    }

    /// Resize an image to its pixel size as one transaction.
    pub(super) fn restore_original_size(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let document = self.session.document();
        let result = document
            .page(self.page)
            .ok_or(())
            .and_then(|page| inspector::original_size_operation(document, page, id))
            .and_then(|op| self.session.apply(&[op]).map(|_| ()).map_err(|_| ()));
        self.status = result.err().map(|()| strings::invalid_property().into());
        self.redraw(cx);
    }

    /// Whether a family is installed. Unknown until the list is loaded, in
    /// which case it counts as installed so no false warning is shown.
    fn font_installed(&self, family: &str) -> bool {
        let family = family.trim();
        self.session
            .document()
            .fonts
            .values()
            .any(|f| f.family.eq_ignore_ascii_case(family))
            || self
                .font_families
                .get()
                .is_none_or(|families| families.iter().any(|f| f.eq_ignore_ascii_case(family)))
    }

    /// The state that an edit changes. The first one is the design itself,
    /// so that the others start from it, unless the file has changes there.
    pub(super) fn edit_state(&self) -> Option<PrototypeStateId> {
        let state = self.prototype_preview.state();
        let own = state != INITIAL_STATE
            || self.current_page().is_some_and(|page| {
                (page.prototype.state(state)).is_some_and(|state| !state.overrides.is_empty())
            });
        (self.screen == Screen::Preview && own).then_some(state)
    }
    /// The layer with the values shown: those of the prototype state, or of
    /// the moment the animation is stopped at.
    pub(super) fn effective_node(&self, id: NodeId) -> Option<Node> {
        if self.showing_moment() {
            let page = self.document().page(self.page)?;
            return page.at_time(self.animation.time_ms).node(id).cloned();
        }
        inspector::effective_node(self.document().page(self.page)?, id, self.edit_state())
    }
    /// Whether the canvas shows a moment of the animation.
    pub(super) fn showing_moment(&self) -> bool {
        self.screen == Screen::Animate
    }

    /// The operations of an edit. While a moment is shown, an animated
    /// property gets a key there, since its base value would not be seen.
    fn field_operations(
        &self,
        page: &Page,
        (page_id, id, state): (PageId, NodeId, Option<PrototypeStateId>),
        field: Field,
        value: &str,
        reset: bool,
    ) -> Result<Vec<Operation>, ()> {
        let seen = self.showing_moment() && page_id == self.page;
        // It is written as it is seen, with what its route turns it.
        let turned = seen
            && field == Field::Rotation
            && crate::stage::facing(page, self.animation.time_ms, id) != 0.0;
        let channel = animated(field).filter(|channel| seen && self.is_animated(id, *channel));
        if turned || matches!(channel, Some(Channel::Paint(_))) {
            // An outline is given in parts, and the others are those seen.
            let shown = page.at_time(self.animation.time_ms);
            return Ok(self.kept(vec![inspector::operation(&shown, id, field, value)?]));
        }
        let operations = inspector::edit_operation(page, id, state, field, value, reset)?;
        let Some(Channel::Property(property)) = channel else {
            return Ok(operations);
        };
        let value = operations
            .iter()
            .find_map(|operation| match operation {
                Operation::SetBounds { bounds, .. } => Some(match property {
                    Property::X => bounds.x,
                    Property::Y => bounds.y,
                    Property::Width => bounds.width,
                    _ => bounds.height,
                }),
                Operation::SetOpacity { opacity, .. } => Some(*opacity),
                Operation::SetRotation { rotation, .. } => Some(*rotation),
                Operation::SetCornerRadius { corner_radius, .. } => Some(*corner_radius),
                _ => None,
            })
            .ok_or(())?;
        let mut keys = vec![self.moment_key(id, property, value).ok_or(())?];
        // A route goes through places, that have both coordinates.
        let other = match property {
            Property::X => Property::Y,
            Property::Y => Property::X,
            _ => return Ok(keys),
        };
        if self.is_animated(id, Channel::Property(other)) {
            let shown = page.at_time(self.animation.time_ms);
            let value = crate::timeline::value(shown.node(id).ok_or(())?, other);
            keys.extend(self.moment_key(id, other, value));
        }
        Ok(crate::route::splitting(page, keys))
    }

    /// The operations that give each layer its value.
    pub(super) fn values_operations(
        &self,
        (page_id, state): (PageId, Option<PrototypeStateId>),
        field: Field,
        values: &[(NodeId, String)],
        reset: bool,
    ) -> Result<Vec<Operation>, ()> {
        let document = self.session.document();
        let mut operations = Vec::new();
        let tied = self.proportional && !reset && matches!(field, Field::Width | Field::Height);
        // Changes to a prototype state replace all of it, and the second side
        // of a size keeps the first, so each one must start from the previous.
        let mut changed: Option<Document> = None;
        for (id, value) in values {
            let page = changed
                .as_ref()
                .unwrap_or(document)
                .page(page_id)
                .ok_or(())?;
            let next = self.field_operations(page, (page_id, *id, state), field, value, reset)?;
            let other = if tied {
                let base = changed.as_ref().unwrap_or(document);
                let after = base.transact(&next).map_err(|_| ())?.0;
                let bounds = |of: &Document| self.shown_bounds(of.page(page_id)?, *id, state);
                let sides = bounds(base).zip(bounds(&after));
                changed = Some(after);
                sides.and_then(|(before, now)| crate::transform::other_side(field, before, now))
            } else {
                None
            };
            if !tied && state.is_some() && values.len() > 1 {
                let base = changed.as_ref().unwrap_or(document);
                changed = Some(base.transact(&next).map_err(|_| ())?.0);
            }
            operations.extend(next);
            if let Some((side, value)) = other {
                let base = changed.as_ref().unwrap_or(document);
                let page = base.page(page_id).ok_or(())?;
                let target = (page_id, *id, state);
                let next = self.field_operations(page, target, side, &value.to_string(), false)?;
                changed = Some(base.transact(&next).map_err(|_| ())?.0);
                operations.extend(next);
            }
        }
        Ok(operations)
    }

    /// Change a field of a layer, and of the others selected with it.
    pub(super) fn commit_field(
        &mut self,
        id: NodeId,
        field: Field,
        value: &str,
        reset: bool,
        cx: &mut Context<Self>,
    ) {
        let target = self.target_with(id);
        self.commit_target(&target, field, value, reset, cx);
    }
    /// The layers edited along with one, on this page and in this state.
    pub(super) fn target_with(&self, id: NodeId) -> Target {
        Target {
            page: self.page,
            nodes: self.edited_with(id),
            state: self.edit_state(),
        }
    }
    /// Apply some operations as one step, reporting a failure.
    pub(super) fn apply_edit(&mut self, operations: &[Operation], cx: &mut Context<Self>) {
        self.status = if operations.is_empty() {
            None
        } else {
            let result = self.session.apply(operations);
            result
                .err()
                .map(|error| Notice::lasting(strings::change_failed(&error)))
        };
        self.redraw(cx);
    }
    fn commit_target(
        &mut self,
        target: &Target,
        field: Field,
        value: &str,
        reset: bool,
        cx: &mut Context<Self>,
    ) {
        let mut nodes = target.nodes.clone();
        if field == Field::Name {
            nodes.truncate(1);
        }
        if nodes.len() > 1
            && let Some(page) = self.session.document().page(target.page)
        {
            // Layers that lack the property or are locked stay the same.
            nodes.retain(|id| {
                page.node(*id)
                    .is_some_and(|node| field.available(node) && field.editable_on(node))
            });
        }
        let values: Vec<_> = nodes.into_iter().map(|id| (id, value.to_owned())).collect();
        self.commit_values(target, field, &values, reset, cx);
    }
    fn commit_values(
        &mut self,
        target: &Target,
        field: Field,
        values: &[(NodeId, String)],
        reset: bool,
        cx: &mut Context<Self>,
    ) {
        let (page_id, state) = (target.page, target.state);
        if let [(id, value)] = values
            && let Some(result) =
                self.edit_draft(|page, _| inspector::operation(page, *id, field, value), cx)
        {
            self.status = result.err().map(|()| strings::invalid_property().into());
            cx.notify();
            return;
        }
        let result = (|| {
            let ops = self.values_operations((page_id, state), field, values, reset)?;
            self.session.apply(&ops).map_err(|_| ())?;
            if self.page == page_id
                && self.edit_state() == state
                && let Some(state) = state
            {
                let page = self.session.document().page(page_id).ok_or(())?;
                self.prototype_preview = PrototypePreview::new(page);
                self.prototype_preview.select_state(page, state);
            }
            Ok::<_, ()>(())
        })();
        self.status = result.err().map(|()| strings::invalid_property().into());
        self.redraw(cx);
    }
    /// What a field shows: its value, unless the selected layers differ.
    fn shown_value(&self, field: Field, nodes: &[SharedNode]) -> String {
        let mut values = nodes
            .iter()
            .filter(|node| field.available(node))
            .map(|node| field.value(node));
        let first = values.next().unwrap_or_default();
        if field != Field::Name && values.any(|value| value != first) {
            strings::mixed().into()
        } else {
            first
        }
    }
    /// The layers of a target with the values shown.
    fn effective_nodes(&self, target: &Target) -> Vec<SharedNode> {
        target
            .nodes
            .iter()
            .filter_map(|id| self.effective_node(*id).map(SharedNode::from))
            .collect()
    }
    pub(super) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.selection.map(|_| Target {
            page: self.page,
            nodes: self.selected_nodes(),
            state: self.edit_state(),
        });
        if target != self.field_target {
            if let Some(previous) = self.field_target.take() {
                let pending: Vec<_> = self
                    .fields
                    .iter()
                    .filter_map(|(field, view)| {
                        view.update(cx, |v, _| v.take_pending())
                            .map(|value| (*field, value))
                    })
                    .collect();
                for (field, value) in pending {
                    self.commit_target(&previous, field, &value, false, cx);
                }
            }
            self.fields.clear();
            self.field_target = target.clone();
        }
        let Some(id) = self.selection else {
            return;
        };
        let Some(node) = self.effective_node(id) else {
            return;
        };
        let Some(target) = target else {
            return;
        };
        let nodes = self.effective_nodes(&target);
        let palette = self.palette();
        for field in Field::ALL.into_iter().filter(|f| f.available(&node)) {
            if let Some((_, view)) = self.fields.iter().find(|(f, _)| *f == field) {
                view.update(cx, |v, _| v.sync(self.shown_value(field, &nodes), palette));
            } else {
                let shell = cx.weak_entity();
                let nudge_shell = shell.clone();
                let (target, nudged) = (target.clone(), target.clone());
                let value = self.shown_value(field, &nodes);
                let view = cx.new(|cx| {
                    let view = FieldView::new(value, palette, window, cx, move |value, _, cx| {
                        shell
                            .update(cx, |this, cx| {
                                this.commit_target(&target, field, &value, false, cx);
                                let nodes = this.effective_nodes(&target);
                                if nodes.is_empty() {
                                    value.clone()
                                } else {
                                    this.shown_value(field, &nodes)
                                }
                            })
                            .unwrap_or(value)
                    });
                    let view = if field == Field::Name {
                        view.plain()
                    } else {
                        view.with_inset(label_inset(field, field.label_for(&node)))
                    };
                    if !field.is_numeric() {
                        return view;
                    }
                    view.with_nudge(move |delta, shift, _, cx| {
                        nudge_shell
                            .update(cx, |this, cx| {
                                let starts = this.numeric_values(field, &nudged.nodes);
                                if starts.is_empty() {
                                    return None;
                                }
                                let values =
                                    inspector::adjusted_texts(field, &starts, delta, shift, false);
                                this.commit_values(&nudged, field, &values, false, cx);
                                Some(this.shown_value(field, &this.effective_nodes(&nudged)))
                            })
                            .ok()
                            .flatten()
                    })
                });
                self.fields.push((field, view));
            }
        }
    }
    /// The sections of the selection, with what is docked among them.
    pub(super) fn selected_sections(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let node = self.selection.and_then(|id| self.effective_node(id));
        let mut sections = Vec::new();
        if self.screen == Screen::Preview {
            sections.extend(self.prototype_sections(node.as_ref(), palette, cx));
        }
        let parts = match &node {
            Some(node) => self.property_sections(node, palette, cx),
            None => Vec::new(),
        };
        sections.extend(self.arrange_parts(parts, palette, cx));
        sections
    }

    /// The properties, filling their column or, floating, as tall as what they
    /// have up to `most`.
    pub(super) fn inspector(
        &self,
        most: Option<f32>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let prototype = self.screen == Screen::Preview;
        let many = self.many_selected();
        let node = self.selection.and_then(|id| self.effective_node(id));
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_S))
            .h(px(INSPECTOR_HEADER))
            .px(px(metrics::SPACE_M))
            .border_b_1()
            .border_color(rgb(palette.border));
        let panel = div().flex().flex_col().bg(rgb(palette.panel));
        let panel = match most {
            Some(most) => panel.w_full().max_h(px(most)),
            None => panel.size_full(),
        };
        let mut sections = Vec::new();
        let header = match &node {
            Some(node) => {
                let name = self
                    .field_view(Field::Name)
                    .filter(|_| !prototype && !many && Field::Name.editable_on(node));
                header
                    .child(
                        div()
                            .id("layer-kind")
                            .flex_none()
                            .when(!many, |this| {
                                this.tooltip(tooltip(strings::kind_label(&node.kind), palette))
                            })
                            .child(icon_image(
                                if many { Icon::Shapes } else { layer_icon(node) },
                                palette.accent,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .map(|this| match name {
                                Some(view) => this.child(view),
                                None if many => this
                                    .child(strings::layers_selected(self.selected_nodes().len())),
                                None => this.child(node.name.clone()),
                            }),
                    )
                    .child(self.layer_toggle(node, Field::Visible, true, palette, cx))
                    .when(!prototype, |this| {
                        this.child(self.layer_toggle(node, Field::Locked, true, palette, cx))
                    })
            }
            None if prototype => header.child(
                muted(strings::select_for_interaction(), palette)
                    .flex_1()
                    .min_w_0(),
            ),
            None => {
                sections.extend(self.canvas_section(palette, cx));
                header
                    .child(icon_image(Icon::Page, palette.accent).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .child(strings::canvas()),
                    )
            }
        };
        sections.extend(self.selected_sections(palette, cx));
        panel.child(header).child(
            div()
                .id("inspector-scroll")
                .when(most.is_none(), |this| this.flex_1())
                .min_h_0()
                .overflow_y_scroll()
                .relative()
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_none()
                        .flex_col()
                        .children(sections)
                        .when(most.is_some(), |this| {
                            let kind = PanelKind::properties(self.screen.mode());
                            this.child(self.natural_height(kind, INSPECTOR_HEADER + 2.0))
                        }),
                ),
        )
    }

    /// Keep the canvas color field on the page shown while no layer is
    /// selected.
    pub(super) fn sync_canvas_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self
            .current_page()
            .filter(|_| self.selection.is_none() && self.screen.edits())
            .map(|page| (page.id, page.background.hex()));
        if let Some((page, view)) = &self.canvas_field
            && shown.as_ref().is_none_or(|(id, _)| id != page)
        {
            // Typing left behind still counts.
            let (page, view) = (*page, view.clone());
            self.canvas_field = None;
            if let Some(text) = view.update(cx, |view, _| view.take_pending()) {
                self.commit_canvas_color(page, &text, cx);
            }
        }
        let Some((page, value)) = shown else {
            return;
        };
        let palette = self.palette();
        if let Some((_, view)) = &self.canvas_field {
            view.update(cx, |view, _| view.sync(value, palette));
            return;
        }
        let (shell, leaving) = (cx.weak_entity(), cx.weak_entity());
        let view = cx.new(|cx| {
            FieldView::new(value, palette, window, cx, move |text, _, cx| {
                shell
                    .update(cx, |this, cx| this.commit_canvas_color(page, &text, cx))
                    .unwrap_or(text)
            })
            .with_leave(move |window, cx| {
                leaving
                    .update(cx, |this, cx| {
                        window.focus(&this.focus);
                        this.page_card = false;
                        cx.notify();
                    })
                    .ok();
            })
            .with_inset(LABEL_LEFT + metrics::SWATCH + metrics::SPACE_XS)
        });
        self.canvas_field = Some((page, view));
    }

    /// Change the canvas color of a page. Returns the text for its field.
    fn commit_canvas_color(&mut self, page: PageId, text: &str, cx: &mut Context<Self>) -> String {
        match inspector::parse_color(text) {
            // The canvas is what is behind everything, so it is opaque.
            Some(color) => self.set_canvas_color(page, Color { a: 255, ..color }, cx),
            None => {
                self.status = Some(strings::invalid_property().into());
                cx.notify();
            }
        }
        self.session
            .document()
            .page(page)
            .map_or_else(|| text.to_owned(), |page| page.background.hex())
    }

    fn set_canvas_color(&mut self, page: PageId, background: Color, cx: &mut Context<Self>) {
        let document = self.session.document();
        if document
            .page(page)
            .is_none_or(|page| page.background == background)
        {
            return;
        }
        self.status = self
            .session
            .apply(&[Operation::SetPageBackground { page, background }])
            .err()
            .map(|error| Notice::lasting(strings::change_failed(&error)));
        self.redraw(cx);
    }

    /// The properties of the page itself.
    fn canvas_section(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = self.current_page()?;
        let (id, current) = (page.id, page.background);
        let (_, view) = self.canvas_field.as_ref().filter(|(page, _)| *page == id)?;
        let paint = |color: Color| rgb(u32::from_be_bytes([0, color.r, color.g, color.b]));
        let field = div().relative().child(view.clone()).child(
            div()
                .absolute()
                .left(px(LABEL_LEFT))
                .top_0()
                .h_full()
                .flex()
                .items_center()
                .child(
                    paint_swatch(current, None, palette)
                        .id("canvas-swatch")
                        .occlude()
                        .cursor_pointer()
                        .hover(|style| style.border_color(rgb(palette.accent)))
                        .tooltip(tooltip(strings::open_palette(), palette))
                        .on_click(cx.listener(
                            move |this, event: &designer_ui::ClickEvent, window, cx| {
                                let target = color_view::PickTarget::Canvas(id);
                                this.open_picker(target, event.position(), window, cx);
                            },
                        )),
                ),
        );
        let choices = strings::canvas_colors().map(|(name, [r, g, b])| {
            let color = Color::rgb(r, g, b);
            let chosen = color == current;
            div()
                .id(name)
                .flex_none()
                .size(px(metrics::ROW_HEIGHT))
                .rounded(px(metrics::RADIUS_FIELD))
                .border_2()
                .border_color(rgb(if chosen {
                    palette.accent
                } else {
                    palette.border
                }))
                .bg(paint(color))
                .cursor_pointer()
                .hover(|style| style.border_color(rgb(palette.accent)))
                .tooltip(tooltip(name, palette))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_canvas_color(id, color, cx);
                }))
        });
        let choices = div().flex().gap(px(metrics::RADIUS)).children(choices);
        Some(section(
            strings::canvas_color(),
            None,
            vec![field.into_any_element(), choices.into_any_element()],
            palette,
        ))
    }

    fn field_view(&self, field: Field) -> Option<designer_ui::Entity<FieldView>> {
        self.fields
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, view)| view.clone())
    }

    /// A field with its label inside. Dragging the label of a number right
    /// increases it, left decreases it.
    fn field_cell(
        &self,
        node: &Node,
        field: Field,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let label = field.label_for(node);
        let enabled = field.editable_on(node);
        let swatch = match field {
            Field::Fill => node.fill,
            Field::StrokeColor => node.stroke.map(|stroke| stroke.color),
            _ => None,
        };
        let mark = match swatch {
            Some(color) => {
                let gradient = node.gradient.clone().filter(|_| field == Field::Fill);
                paint_swatch(color, gradient, palette)
                    .id(("swatch", field as u64))
                    .occlude()
                    .when(enabled, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.border_color(rgb(palette.accent)))
                            .tooltip(tooltip(strings::open_palette(), palette))
                            .on_click(cx.listener(
                                move |this, event: &designer_ui::ClickEvent, window, cx| {
                                    // The sample keeps the press from the
                                    // column, which does this elsewhere.
                                    this.settle_text(window, cx);
                                    let target = this.paint_target(id, field);
                                    this.open_picker(target, event.position(), window, cx);
                                },
                            ))
                    })
                    .into_any_element()
            }
            None => div().child(label).into_any_element(),
        };
        let mark = div()
            .id(("scrub", field as u64))
            .absolute()
            .left(px(LABEL_LEFT))
            // Shares its baseline with the larger text of the value.
            .top(px(1.0))
            .h_full()
            .flex()
            .items_center()
            .text_size(px(metrics::TEXT_S))
            .text_color(rgb(palette.text_muted))
            .child(mark)
            .when(field.is_numeric() && enabled, |this| {
                this.occlude()
                    .cursor(designer_ui::CursorStyle::ResizeLeftRight)
                    .hover(|style| style.text_color(rgb(palette.text)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.scrub_start(field, f32::from(event.position.x));
                        }),
                    )
            });
        let value = match self.field_view(field).filter(|_| enabled) {
            Some(view) if field.is_numeric() => {
                let own = view.clone();
                div()
                    .child(view)
                    .capture_any_mouse_down(cx.listener(
                        move |this, event: &MouseDownEvent, window, cx| {
                            this.scrub_value(&own, event, window, cx, |this, x| {
                                this.scrub_start(field, x);
                            });
                        },
                    ))
                    .into_any_element()
            }
            Some(view) => view.into_any_element(),
            None => div()
                .flex()
                .items_center()
                .h(px(metrics::ROW_HEIGHT))
                .pl(px(label_inset(field, label)))
                .rounded(px(metrics::RADIUS_FIELD))
                .bg(rgb(palette.well))
                .text_color(rgb(palette.text_muted))
                .child(div().min_w_0().truncate().child(field.value(node)))
                .into_any_element(),
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(value)
            .child(mark)
            .children(self.field_mark(id, field, enabled, node, palette, cx))
            .into_any_element()
    }

    /// The button at the end of a field: its key while animating, or undoing
    /// what a prototype state changes.
    fn field_mark(
        &self,
        id: NodeId,
        field: Field,
        enabled: bool,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let place = |mark: Stateful<Div>| {
            mark.absolute()
                .right(px(metrics::SPACE_XS))
                .top(px(metrics::SPACE_XS))
                .size(px(MARK))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics::SPACE_XS))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
        };
        if self.screen == Screen::Animate && enabled {
            // The width of an outline goes with its color.
            let channel = animated(field).filter(|_| field != Field::StrokeWidth)?;
            let (animated, here) = self.key_state(id, channel);
            let icon = if here { Icon::KeyFull } else { Icon::KeyEmpty };
            let color = if animated {
                palette.accent
            } else {
                palette.text_muted
            };
            return Some(
                place(div().id(("toggle-key", field as u64)))
                    .tooltip(tooltip(strings::toggle_key(), palette))
                    .child(
                        icon_image(icon, color)
                            .size(px(metrics::ICON_SMALL))
                            .when(!animated, |this| this.opacity(0.6)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_key(id, channel, cx);
                    }))
                    .into_any_element(),
            );
        }
        if field != Field::StrokeWidth
            && self.edit_state().is_some()
            && enabled
            && self.overridden(id, field)
        {
            let shown = field.value(node);
            return Some(
                place(div().id(("reset-property", field as u64)))
                    .tooltip(tooltip(strings::reset_override(), palette))
                    .child(icon_image(Icon::Reset, palette.accent).size(px(metrics::ICON_SMALL)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.commit_field(id, field, &shown, true, cx);
                    }))
                    .into_any_element(),
            );
        }
        None
    }

    /// What the prototype state shown changes of a layer.
    pub(super) fn state_change(&self, id: NodeId) -> Option<&designer_core::NodeOverride> {
        let state = self.edit_state()?;
        let changes = &self.current_page()?.prototype.state(state)?.overrides;
        changes.iter().find(|change| change.node == id)
    }

    /// Whether the prototype state shown changes this property.
    fn overridden(&self, id: NodeId, field: Field) -> bool {
        self.state_change(id).is_some_and(|change| match field {
            Field::X | Field::Y | Field::Width | Field::Height => change.bounds.is_some(),
            Field::Fill => change.fill.is_some(),
            Field::Opacity => change.opacity.is_some(),
            Field::Rotation => change.rotation.is_some(),
            Field::Visible => change.visible.is_some(),
            Field::StrokeColor | Field::StrokeWidth => change.stroke.is_some(),
            Field::Radius => change.corner_radius.is_some(),
            _ => false,
        })
    }

    fn proportional_button(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let icon = if self.proportional {
            Icon::Link
        } else {
            Icon::Unlink
        };
        icon_button(
            "proportional",
            icon,
            strings::keep_proportions(),
            palette,
            self.proportional,
        )
        .on_click(cx.listener(|this, _, _, cx| this.toggle_proportional(cx)))
        .into_any_element()
    }

    /// Fields two by two, skipping those the layer does not have.
    fn field_pairs(
        &self,
        node: &Node,
        fields: &[Field],
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let shown: Vec<Field> = fields
            .iter()
            .copied()
            .filter(|field| field.available(node))
            .collect();
        shown
            .chunks(2)
            .map(|pair| {
                let mut cells: Vec<AnyElement> = pair
                    .iter()
                    .map(|field| self.field_cell(node, *field, palette, cx))
                    .collect();
                // What ties width and height sits between them, and the pair
                // over it lines up with both.
                let tie = match pair {
                    [Field::Width, Field::Height] => Some(self.proportional_button(palette, cx)),
                    [Field::X, Field::Y] => Some(
                        div()
                            .flex_none()
                            .w(px(metrics::ROW_HEIGHT))
                            .into_any_element(),
                    ),
                    _ => None,
                };
                let gap = if tie.is_some() { 2.0 } else { metrics::SPACE_S };
                if let Some(tie) = tie {
                    cells.insert(1, tie);
                }
                div()
                    .flex()
                    .gap(px(gap))
                    .children(cells)
                    .when(pair.len() == 1 && fields.len() > 1, |this| {
                        this.child(div().flex_1())
                    })
                    .into_any_element()
            })
            .collect()
    }

    /// The angle of a layer, and two buttons that turn it on its side.
    fn turn_row(&self, node: &Node, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let id = node.id;
        let turn = |by: f64| {
            let (name, icon, label) = if by < 0.0 {
                ("turn-left", Icon::TurnLeft, strings::turn_left())
            } else {
                ("turn-right", Icon::TurnRight, strings::turn_right())
            };
            let enabled = Field::Rotation.editable_on(node);
            command(
                name,
                icon,
                label,
                enabled,
                palette,
                cx.listener(move |this, _, _, cx| this.quarter_turn(id, by, cx)),
            )
        };
        let (left, right) = (turn(-90.0), turn(90.0));
        div()
            .flex()
            .gap(px(2.0))
            .child(self.field_cell(node, Field::Rotation, palette, cx))
            .child(div().flex_none().w(px(metrics::ROW_HEIGHT)))
            .child(div().flex().flex_1().child(left).child(right))
            .into_any_element()
    }

    /// Turn a layer on its side, with the others selected.
    fn quarter_turn(&mut self, id: NodeId, by: f64, cx: &mut Context<Self>) {
        let target = self.target_with(id);
        let values: Vec<(NodeId, String)> = (target.nodes.iter())
            .filter_map(|id| {
                let node = self.effective_node(*id)?;
                // A key can go around more than once; what is still, not.
                let angle = node.rotation + by;
                let angle = if self.showing_moment() {
                    angle
                } else {
                    designer_core::turn::upright(angle)
                };
                Some((*id, inspector::numeric_text(Field::Rotation, angle, false)))
            })
            .collect();
        let place = (target.page, target.state);
        match self.values_operations(place, Field::Rotation, &values, false) {
            Ok(operations) => self.apply_edit(&operations, cx),
            Err(()) => self.status = Some(strings::invalid_property().into()),
        }
    }

    /// A yes or no property.
    fn field_toggle(
        &self,
        node: &Node,
        field: Field,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let on = field.value(node) == "true";
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(metrics::ROW_HEIGHT))
            .child(muted(field.label_for(node), palette).text_size(px(metrics::TEXT_S)))
            .child(command(
                ("property", field as u64),
                if on { Icon::ToggleOn } else { Icon::ToggleOff },
                if on { strings::yes() } else { strings::no() },
                field.editable_on(node),
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.commit_field(id, field, if on { "false" } else { "true" }, false, cx);
                }),
            ))
            .into_any_element()
    }

    /// Adds or removes the fill or the stroke.
    fn paint_toggle(
        &self,
        node: &Node,
        field: Field,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let (on, remove, add, initial) = if field == Field::Fill {
            (
                node.fill.is_some(),
                strings::no_fill(),
                strings::add_fill(),
                inspector::DEFAULT_FILL,
            )
        } else {
            (
                node.stroke.is_some(),
                strings::remove_stroke(),
                strings::add_stroke(),
                inspector::DEFAULT_STROKE_HEX,
            )
        };
        command(
            ("paint-toggle", field as u64),
            if on { Icon::Trash } else { Icon::Plus },
            if on { remove } else { add },
            field.editable_on(node),
            palette,
            cx.listener(move |this, _, _, cx| {
                this.commit_field(id, field, if on { "" } else { initial }, false, cx);
            }),
        )
    }

    /// The options of a property side by side; nothing if there is no choice.
    fn choice_row(
        &self,
        node: &Node,
        parent: Option<&Node>,
        label: &'static str,
        group: &[inspector::Choice],
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = node.id;
        let shown: Vec<_> = group
            .iter()
            .copied()
            .filter(|choice| choice.available_in(node, parent))
            .collect();
        if shown.len() < 2 {
            return None;
        }
        let options = shown.into_iter().enumerate().map(|(index, choice)| {
            let active = choice.active(node);
            let name = strings::choice_label(choice);
            let option = segment((label, index as u64), palette, active)
                .flex_1()
                .px(px(metrics::SPACE_XS))
                .min_h(px(metrics::ROW_HEIGHT - 4.0))
                .text_size(px(metrics::TEXT_S))
                .map(|this| match choice.icon() {
                    Some(icon) => this
                        .child(icon_image(icon, palette.text))
                        .tooltip(tooltip(name, palette)),
                    None => this.child(name),
                });
            if node.locked {
                option.opacity(0.4).into_any_element()
            } else {
                option
                    .on_click(cx.listener(move |this, _, _, cx| this.apply_choice(id, choice, cx)))
                    .into_any_element()
            }
        });
        Some(component_view::inspector_row(
            label.into(),
            div()
                .flex()
                .flex_wrap()
                .p(px(2.0))
                .rounded(px(metrics::RADIUS))
                .bg(rgb(palette.well))
                .children(options)
                .into_any_element(),
            palette,
        ))
    }

    /// The sections of a layer, in their order.
    pub(super) fn property_sections(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        use inspector::Choice;
        let id = node.id;
        let all = self.screen.edits();
        // What only makes sense for one layer.
        let one = !self.many_selected();
        let place = [Field::X, Field::Y, Field::Width, Field::Height];
        let look = [Field::Radius, Field::Opacity];
        let place: Vec<Field> = place
            .into_iter()
            .filter(|field| all || field.overridable())
            .collect();
        let mut sections = Vec::new();
        sections.extend(self.arrange_section(palette, cx));

        let look: Vec<Field> = (look.into_iter())
            .filter(|field| all || field.overridable())
            .collect();
        let mut rows = self.field_pairs(node, &place, palette, cx);
        rows.push(self.turn_row(node, palette, cx));
        rows.extend(self.field_pairs(node, &look, palette, cx));
        rows.extend(self.route_row(node, palette, cx).into_iter().flatten());
        if all && Field::Clips.available(node) {
            rows.push(self.field_toggle(node, Field::Clips, palette, cx));
        }
        let shape = matches!(node.kind, NodeKind::Rectangle { .. } | NodeKind::Ellipse);
        let convert = (all && shape && one).then(|| {
            command(
                "convert-path",
                Icon::Pen,
                strings::convert_path(),
                !node.locked && !inspector::is_copy(node),
                palette,
                cx.listener(move |this, _, _, cx| {
                    if let Err(error) = this.session.apply(&[Operation::ConvertToPath {
                        page: this.page,
                        node: id,
                    }]) {
                        this.status = Some(Notice::lasting(strings::change_failed(&error)));
                    }
                    this.redraw(cx);
                }),
            )
        });
        sections.push(part(
            PanelKind::Place,
            strings::position_size(),
            convert,
            rows,
        ));

        let paint = |field: Field, rows: Vec<AnyElement>, cx: &mut Context<Self>| {
            let action = self.paint_toggle(node, field, palette, cx);
            let kind = if field == Field::Fill {
                PanelKind::Fill
            } else {
                PanelKind::Stroke
            };
            part(kind, field.label_for(node), Some(action), rows)
        };
        let fill = |cx: &mut Context<Self>| {
            Field::Fill.available(node).then(|| {
                let rows = if node.fill.is_some() {
                    self.field_pairs(node, &[Field::Fill], palette, cx)
                } else {
                    Vec::new()
                };
                paint(Field::Fill, rows, cx)
            })
        };
        let stroke = |cx: &mut Context<Self>| {
            Field::StrokeColor.available(node).then(|| {
                let rows = if node.stroke.is_some() {
                    let fields = [Field::StrokeColor, Field::StrokeWidth];
                    self.field_pairs(node, &fields, palette, cx)
                } else {
                    Vec::new()
                };
                paint(Field::StrokeColor, rows, cx)
            })
        };
        if !all {
            sections.extend(fill(cx));
            sections.extend(stroke(cx));
            sections.extend(self.effects_section(node, palette, cx));
            return sections;
        }

        let parent = self
            .current_page()
            .and_then(|page| inspector::parent_of(page, id))
            .cloned();
        let parent = parent.as_ref();
        if let NodeKind::Text { content, style } = &node.kind {
            let mut rows = Vec::new();
            let enabled = Field::FontFamily.editable_on(node);
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::SPACE_XS))
                    .child(self.field_cell(node, Field::FontFamily, palette, cx))
                    .when(enabled, |this| {
                        this.child(
                            icon_button(
                                "font-catalog",
                                Icon::FontCatalog,
                                strings::font_catalog(),
                                palette,
                                self.font_picker.is_some() && !self.fonts_beside(),
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    // The list may be open beside the layer.
                                    this.close_beside();
                                    this.toggle_font_picker(window, cx);
                                },
                            )),
                        )
                    })
                    .into_any_element(),
            );
            if !self.font_installed(&style.family) {
                rows.push(muted(strings::font_not_installed(), palette).into_any_element());
            }
            if enabled && !self.fonts_beside() {
                rows.extend(self.font_picker_panel(id, palette, cx));
            }
            let fields = [Field::FontSize, Field::FontWeight];
            rows.extend(self.field_pairs(node, &fields, palette, cx));
            for field in [Field::LineHeight, Field::LetterSpacing] {
                rows.extend(self.field_pairs(node, &[field], palette, cx));
            }
            rows.push(self.field_toggle(node, Field::Italic, palette, cx));
            for (label, group) in [
                (strings::text_align(), &Choice::ALIGNS[..]),
                (strings::text_box(), &Choice::SIZINGS[..]),
            ] {
                rows.extend(self.choice_row(node, parent, label, group, palette, cx));
            }
            if one {
                rows.push(component_view::inspector_row(
                    strings::content().into(),
                    div().truncate().child(content.clone()).into_any_element(),
                    palette,
                ));
            }
            sections.push(part(
                PanelKind::Text,
                strings::kind_label(&node.kind),
                None,
                rows,
            ));
        }
        if one && matches!(node.kind, NodeKind::Frame { .. }) && !inspector::is_copy(node) {
            let on = node.layout.auto.is_some();
            let action = command(
                "auto-layout",
                if on { Icon::Trash } else { Icon::Plus },
                if on {
                    strings::remove_auto_layout()
                } else {
                    strings::add_auto_layout()
                },
                !node.locked,
                palette,
                cx.listener(move |this, _, _, cx| this.toggle_auto_layout(id, cx)),
            );
            let mut rows = Vec::new();
            if on {
                for (label, group) in [
                    (strings::layout_direction(), &Choice::DIRECTIONS[..]),
                    (strings::layout_align(), &Choice::CROSS_ALIGNS[..]),
                    (strings::layout_justify(), &Choice::JUSTIFIES[..]),
                ] {
                    rows.extend(self.choice_row(node, parent, label, group, palette, cx));
                }
                for field in [Field::Gap, Field::Padding] {
                    rows.extend(self.field_pairs(node, &[field], palette, cx));
                }
            }
            sections.push(part(
                PanelKind::Layout,
                strings::auto_layout(),
                Some(action),
                rows,
            ));
        }
        if let Some(scale) = self.choice_row(
            node,
            parent,
            strings::image_scale(),
            &Choice::SCALES,
            palette,
            cx,
        ) {
            let action = command(
                "original-size",
                Icon::OriginalSize,
                strings::original_size(),
                !node.locked,
                palette,
                cx.listener(move |this, _, _, cx| this.restore_original_size(id, cx)),
            );
            sections.push(part(
                PanelKind::Picture,
                strings::kind_label(&node.kind),
                one.then_some(action),
                vec![scale],
            ));
        }
        sections.extend(fill(cx));
        sections.extend(stroke(cx));
        sections.extend(self.effects_section(node, palette, cx));
        let resizing: Vec<AnyElement> = [
            (strings::layout_width(), &Choice::WIDTHS[..]),
            (strings::layout_height(), &Choice::HEIGHTS[..]),
            (strings::layout_position(), &Choice::POSITIONS[..]),
            (strings::constraint_h(), &Choice::HORIZONTALS[..]),
            (strings::constraint_v(), &Choice::VERTICALS[..]),
        ]
        .into_iter()
        .filter_map(|(label, group)| self.choice_row(node, parent, label, group, palette, cx))
        .collect();
        let mut resizing = resizing;
        let layout = &node.layout;
        if Choice::Horizontal(layout.horizontal).available_in(node, parent) {
            let told = strings::resizing_told(layout.horizontal, layout.vertical);
            resizing.push(
                muted(told, palette)
                    .text_size(px(metrics::TEXT_S))
                    .into_any_element(),
            );
        }
        if !resizing.is_empty() {
            sections.push(part(
                PanelKind::Resizing,
                strings::resizing(),
                None,
                resizing,
            ));
        }
        let mut shared = Vec::new();
        if one {
            shared.extend(self.style_rows(node, palette, cx));
            shared.extend(self.component_rows(node, parent, palette, cx));
            shared.extend(self.field_pairs(node, &[Field::Variants], palette, cx));
        }
        if !shared.is_empty() {
            sections.push(part(
                PanelKind::Shared,
                strings::styles_component(),
                None,
                shared,
            ));
        }
        sections
    }

    /// A compact visibility or lock toggle at the end of a layer row. It is
    /// not a tab stop: the same toggles are in the inspector.
    pub(super) fn layer_toggle(
        &self,
        node: &Node,
        field: Field,
        selected: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let (on, icon, label, name) = match field {
            Field::Visible => (
                node.visible,
                if node.visible {
                    Icon::Eye
                } else {
                    Icon::EyeOff
                },
                if node.visible {
                    strings::hide_layer()
                } else {
                    strings::show_layer()
                },
                "layer-visible",
            ),
            _ => (
                node.locked,
                if node.locked {
                    Icon::Lock
                } else {
                    Icon::Unlock
                },
                if node.locked {
                    strings::unlock_layer()
                } else {
                    strings::lock_layer()
                },
                "layer-locked",
            ),
        };
        // The resting state of both toggles (visible, unlocked) only shows on
        // the selected row and under the pointer.
        let resting = on == (field == Field::Visible);
        let enabled = !node.locked || field == Field::Locked;
        let hover = palette.hover;
        div()
            .id((name, id.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(metrics::SWATCH + metrics::SPACE_XS))
            .rounded(px(metrics::SPACE_XS))
            .when(resting, |this| {
                this.opacity(if selected { 0.6 } else { 0.0 })
                    .group_hover(LAYER_ROW, |style| style.opacity(0.6))
            })
            .tooltip(tooltip(label, palette))
            .when(enabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(rgb(hover)).opacity(1.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.commit_field(id, field, &(!on).to_string(), false, cx);
                    }))
            })
            .child(icon_image(icon, palette.text))
            .into_any_element()
    }

    /// The button that folds the whole tree, or unfolds it. What is found has
    /// no folds.
    pub(super) fn fold_all_button(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (nested, open) = self.current_page().map_or((false, false), |page| {
            (
                crate::layers::nested(&page.nodes) && !self.layer_search.filter.is_on(),
                crate::layers::any_open(&page.nodes, &self.folded),
            )
        });
        let (icon, label) = if open || !nested {
            (Icon::FoldAll, strings::fold_all())
        } else {
            (Icon::UnfoldAll, strings::unfold_all())
        };
        if !nested {
            return command(label, icon, label, false, palette, |_, _, _| {});
        }
        // Its own name for each use, so that the tooltip follows.
        control(label, palette, false)
            .justify_center()
            .w(px(metrics::ROW_HEIGHT))
            .px(px(0.0))
            .child(icon_image(icon, palette.text_muted))
            .tooltip(tooltip(label, palette))
            .on_click(cx.listener(|this, _, window, cx| {
                // This button gives way to the opposite one.
                window.focus(&this.focus);
                this.toggle_fold_all(cx);
            }))
            .into_any_element()
    }

    /// Raise and lower commands for the selected layer, shown in the layers
    /// header.
    pub(super) fn layer_order_controls(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let mut controls = div().flex().flex_none().pr(px(metrics::SPACE_XS));
        use crate::layers::Order;
        if self.selection.is_none() {
            return controls;
        }
        let ungroup = self.can_ungroup();
        controls = controls.child(if ungroup {
            command(
                "layer-ungroup",
                Icon::Ungroup,
                strings::ungroup(),
                true,
                palette,
                cx.listener(|this, _, window, cx| {
                    // This button goes away with the group.
                    window.focus(&this.focus);
                    this.ungroup_layers(cx);
                }),
            )
        } else {
            command(
                "layer-group",
                Icon::Group,
                strings::group(),
                self.can_group(),
                palette,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus);
                    this.group_layers(cx);
                }),
            )
        });
        for (to, icon, label) in [
            (Order::Raise, Icon::ArrowUp, strings::raise_layer()),
            (Order::Lower, Icon::ArrowDown, strings::lower_layer()),
        ] {
            controls = controls.child(command(
                label,
                icon,
                label,
                self.can_order(to),
                palette,
                cx.listener(move |this, _, _, cx| this.order_selection(to, cx)),
            ));
        }
        controls
    }
}
