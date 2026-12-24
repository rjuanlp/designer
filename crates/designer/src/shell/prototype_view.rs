//! The prototype mode: the page's states, a layer's interactions and what
//! each state changes.

use super::*;
use crate::inspector::number;
use designer_core::{Prototype, StrokeOverride};

/// Change of duration per click, in milliseconds.
const DURATION_STEP: u32 = 50;

/// What tells one interaction from another: layer, state and event.
pub(super) type InteractionKey = (NodeId, PrototypeStateId, PrototypeTrigger);

pub(super) fn key(transition: &PrototypeTransition) -> InteractionKey {
    (transition.node, transition.from, transition.trigger)
}

/// Name of a state; the initial one is named by the interface.
pub(super) fn state_name(prototype: &Prototype, id: PrototypeStateId) -> String {
    if id == INITIAL_STATE {
        return strings::preview_initial().to_owned();
    }
    prototype
        .state(id)
        .map(|state| state.name.clone())
        .unwrap_or_default()
}

/// Something a state changes of a layer, that can be undone apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StateChange {
    Place,
    Rotation,
    Opacity,
    Fill,
    Stroke,
    Radius,
    Effects,
    Visible,
}

/// What a state changes in a layer, each with what undoes it.
fn changes(node: &Node, change: &NodeOverride) -> Vec<(StateChange, String)> {
    let mut list = Vec::new();
    if let Some(bounds) = change.bounds {
        let base = node.bounds;
        let moved: Vec<String> = [
            (strings::POSITION_X, base.x, bounds.x),
            (strings::POSITION_Y, base.y, bounds.y),
            (strings::width(), base.width, bounds.width),
            (strings::height(), base.height, bounds.height),
        ]
        .into_iter()
        .filter(|(_, from, to)| from != to)
        .map(|(label, from, to)| format!("{label} {} → {}", number(from), number(to)))
        .collect();
        list.push((StateChange::Place, moved.join(", ")));
    }
    if let Some(rotation) = change.rotation {
        list.push((
            StateChange::Rotation,
            format!(
                "{} {} → {}",
                strings::rotation(),
                strings::degrees(node.rotation),
                strings::degrees(rotation)
            ),
        ));
    }
    if let Some(opacity) = change.opacity {
        list.push((
            StateChange::Opacity,
            format!(
                "{} {} → {} %",
                strings::opacity(),
                number(node.opacity * 100.0),
                number(opacity * 100.0)
            ),
        ));
    }
    if let Some(fill) = change.fill {
        let value = match fill {
            FillOverride::Set(_) if change.gradient.is_some() => change
                .gradient
                .as_ref()
                .map(|own| strings::gradient_name(own.kind))
                .unwrap_or_default()
                .to_owned(),
            FillOverride::Set(color) => format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b),
            FillOverride::Clear => strings::no_fill_value().to_owned(),
        };
        list.push((StateChange::Fill, format!("{} {value}", strings::fill())));
    }
    if let Some(stroke) = change.stroke {
        let value = match stroke {
            StrokeOverride::Set(stroke) => {
                let color = stroke.color;
                let color = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
                format!("{color}, {}", number(stroke.width))
            }
            StrokeOverride::Clear => strings::no_stroke_value().to_owned(),
        };
        list.push((
            StateChange::Stroke,
            format!("{}: {value}", strings::stroke_color()),
        ));
    }
    if let Some(radius) = change.corner_radius {
        let from = node.kind.corner_radius().unwrap_or(0.0);
        list.push((
            StateChange::Radius,
            format!(
                "{} {} → {}",
                strings::radius(),
                number(from),
                number(radius)
            ),
        ));
    }
    if let Some(effects) = &change.effects {
        let value = strings::effects_told(effects.len());
        list.push((StateChange::Effects, value));
    }
    if let Some(visible) = change.visible {
        let value = if visible {
            strings::yes()
        } else {
            strings::no()
        };
        list.push((
            StateChange::Visible,
            format!("{} {value}", strings::visible()),
        ));
    }
    list
}

impl Shell {
    /// Change the prototype as one step, staying in the state shown.
    fn edit_prototype(&mut self, change: impl FnOnce(&mut Prototype), cx: &mut Context<Self>) {
        let state = self.prototype_preview.state();
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let mut prototype = page.prototype.clone();
        change(&mut prototype);
        self.status = self
            .session
            .apply(&[Operation::SetPrototype {
                page: self.page,
                prototype,
            }])
            .err()
            .map(|error| Notice::lasting(strings::change_failed(&error)));
        self.reset_prototype_preview();
        if let Some(page) = self.session.document().page(self.page) {
            self.prototype_preview.select_state(page, state);
        }
        self.redraw(cx);
    }

    pub(super) fn edit_interaction(
        &mut self,
        which: InteractionKey,
        change: impl FnOnce(&mut PrototypeTransition),
        cx: &mut Context<Self>,
    ) {
        self.edit_prototype(
            |prototype| {
                if let Some(found) = prototype.transitions.iter_mut().find(|t| key(t) == which) {
                    change(found);
                }
            },
            cx,
        );
    }

    pub(super) fn try_interaction(&mut self, which: InteractionKey, cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        if let Some(found) = page.prototype.transitions.iter().find(|t| key(t) == which) {
            self.prototype_preview.play(page, found, Instant::now());
            self.redraw(cx);
        }
    }

    /// Add a state and remove the one shown.
    pub(super) fn state_buttons(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let current = self.prototype_preview.state();
        let states =
            (self.session.document().page(self.page)).map_or(0, |page| page.prototype.states.len());
        let can_add = self.selection.is_some() && states < MAX_PROTOTYPE_STATES;
        div()
            .flex()
            .child(command(
                "state-add",
                Icon::Plus,
                strings::create_click_state(),
                can_add,
                palette,
                cx.listener(|this, _, _, cx| {
                    this.create_prototype_state(PrototypeTrigger::Click, cx);
                }),
            ))
            .child(command(
                "state-remove",
                Icon::Trash,
                strings::remove_prototype_state(),
                current != INITIAL_STATE,
                palette,
                cx.listener(|this, _, _, cx| {
                    let state = this.prototype_preview.state();
                    this.remove_prototype_state(state, cx);
                }),
            ))
    }

    /// The states of the page over the layers, in a narrow window.
    pub(super) fn states_section(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let height = self.pages_height();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .pr(px(metrics::SPACE_XS))
                    .child(section_title(strings::prototype_states(), palette))
                    .child(self.state_buttons(palette, cx)),
            )
            .child(self.state_rows(palette, cx).h(px(height)))
    }

    /// The list of states, to be given a height.
    pub(super) fn state_rows(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let empty = Prototype::default();
        let prototype = self
            .session
            .document()
            .page(self.page)
            .map_or(&empty, |page| &page.prototype);
        let current = self.prototype_preview.state();
        let rows = prototype
            .states
            .iter()
            .map(|state| {
                let id = state.id;
                let active = current == id;
                list_row(("prototype-state", id.0), palette, active)
                    .track_focus(&self.item_handle(FocusItem::State(id), cx))
                    .mx(px(metrics::SPACE_S))
                    .gap(px(metrics::SPACE_S))
                    .when(active, |this| {
                        this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(metrics::SPACE_S))
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(if active {
                                palette.accent
                            } else {
                                palette.text_muted
                            }))
                            .when(active, |this| this.bg(rgb(palette.accent))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(state_name(prototype, id)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_prototype_state(id, cx);
                    }))
            })
            .collect::<Vec<_>>();
        let items = prototype
            .states
            .iter()
            .map(|state| FocusItem::State(state.id))
            .collect();
        self.vertical_list(items, cx).flex().flex_col().child(
            div()
                .id("state-rows")
                .flex()
                .flex_1()
                .min_h_0()
                .flex_col()
                .overflow_y_scroll()
                .children(rows),
        )
    }

    /// The selected layer's interactions and what the state shown changes.
    pub(super) fn prototype_sections(
        &self,
        node: Option<&Node>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(page) = self.session.document().page(self.page) else {
            return Vec::new();
        };
        let prototype = &page.prototype;
        let mut sections = Vec::new();
        if let Some(node) = node {
            let own: Vec<&PrototypeTransition> = prototype
                .transitions
                .iter()
                .filter(|transition| transition.node == node.id)
                .collect();
            let open = own
                .iter()
                .map(|transition| key(transition))
                .find(|which| Some(*which) == self.interaction)
                .or(own.first().map(|transition| key(transition)));
            let can_add = prototype.states.len() < MAX_PROTOTYPE_STATES;
            let add = |id, icon, label, trigger, cx: &mut Context<Self>| {
                command(
                    id,
                    icon,
                    label,
                    can_add,
                    palette,
                    cx.listener(move |this, _, _, cx| this.create_prototype_state(trigger, cx)),
                )
            };
            let actions = div()
                .flex()
                .child(add(
                    "prototype-create-hover",
                    Icon::PointerHover,
                    strings::create_hover_state(),
                    PrototypeTrigger::Hover,
                    cx,
                ))
                .child(add(
                    "prototype-create-click",
                    Icon::PointerClick,
                    strings::create_click_state(),
                    PrototypeTrigger::Click,
                    cx,
                ))
                .into_any_element();
            let mut rows: Vec<AnyElement> = own
                .iter()
                .enumerate()
                .map(|(index, transition)| {
                    let chosen = open == Some(key(transition));
                    self.interaction_row(index, transition, prototype, chosen, palette, cx)
                })
                .collect();
            if rows.is_empty() {
                rows.push(muted(strings::no_interactions(), palette).into_any_element());
            }
            if let Some(which) = open {
                rows.push(
                    control("try-interaction", palette, true)
                        .justify_center()
                        .gap(px(metrics::SPACE_S))
                        .h(px(36.0))
                        .rounded(px(7.0))
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(icon_image(Icon::Play, palette.selected_text))
                        .child(strings::try_interaction())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.try_interaction(which, cx);
                        }))
                        .into_any_element(),
                );
            }
            sections.push(inspector_view::section(
                strings::interactions(),
                Some(actions),
                rows,
                palette,
            ));
        }
        let current = self.prototype_preview.state();
        if let Some(state) = prototype
            .state(current)
            .filter(|state| state.id != INITIAL_STATE)
        {
            let mut rows = Vec::new();
            for change in &state.overrides {
                let Some(node) = page.node(change.node) else {
                    continue;
                };
                for (what, summary) in changes(node, change) {
                    rows.push(self.change_row(node, what, summary, palette, cx));
                }
            }
            if rows.is_empty() {
                rows.push(muted(strings::no_changes(), palette).into_any_element());
            }
            sections.push(inspector_view::section(
                strings::changes_in(&state_name(prototype, current)),
                None,
                rows,
                palette,
            ));
        }
        sections
    }

    fn interaction_row(
        &self,
        index: usize,
        transition: &PrototypeTransition,
        prototype: &Prototype,
        open: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let which = key(transition);
        let duration = transition.duration_ms;
        let icon = match transition.trigger {
            PrototypeTrigger::Click => Icon::PointerClick,
            PrototypeTrigger::Hover | PrototypeTrigger::HoverLeave => Icon::PointerHover,
        };
        let longest = designer_core::MAX_DURATION_MS;
        let step = |id, icon, label, wanted: u32, cx: &mut Context<Self>| {
            command(
                id,
                icon,
                label,
                wanted != duration,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.edit_interaction(which, |found| found.duration_ms = wanted, cx);
                }),
            )
        };
        let shorter = duration.saturating_sub(DURATION_STEP).max(DURATION_STEP);
        let details = open.then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_XS))
                .px(px(metrics::SPACE_S))
                .pb(px(metrics::SPACE_S))
                .child(step(
                    ("transition-shorter", index),
                    Icon::Minus,
                    strings::transition_shorter(),
                    shorter.min(duration),
                    cx,
                ))
                .child(step(
                    ("transition-longer", index),
                    Icon::Plus,
                    strings::transition_longer(),
                    (duration + DURATION_STEP).min(longest),
                    cx,
                ))
                .child(
                    control(("transition-easing", index), palette, false)
                        .flex_1()
                        .min_w_0()
                        .justify_center()
                        .bg(rgb(palette.panel))
                        .child(strings::easing_label(transition.easing))
                        .tooltip(tooltip(strings::transition_easing(), palette))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_interaction(
                                which,
                                |found| found.easing = found.easing.next(),
                                cx,
                            );
                        })),
                )
        });
        div()
            .flex()
            .flex_col()
            .rounded(px(metrics::RADIUS))
            .when(open, |this| this.bg(rgb(palette.selected_soft)))
            .child(
                control(("interaction", index), palette, false)
                    .h(px(48.0))
                    .gap(px(metrics::SPACE_S))
                    .child(icon_image(
                        icon,
                        if open {
                            palette.accent
                        } else {
                            palette.text_muted
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                    .child(strings::trigger_label(transition.trigger)),
                            )
                            .child(
                                muted(
                                    strings::from_to(
                                        &state_name(prototype, transition.from),
                                        &state_name(prototype, transition.to),
                                    ),
                                    palette,
                                )
                                .truncate()
                                .text_size(px(metrics::TEXT_S)),
                            ),
                    )
                    .child(
                        muted(strings::milliseconds(duration), palette)
                            .flex_none()
                            .text_size(px(metrics::TEXT_S)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.interaction = Some(which);
                        cx.notify();
                    })),
            )
            .children(details)
            .into_any_element()
    }

    fn change_row(
        &self,
        node: &Node,
        what: StateChange,
        summary: String,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let name = SharedString::from(format!("change-{}-{}", id.0, what as u64));
        div()
            .flex()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .child(
                control(name, palette, false)
                    .flex_1()
                    .min_w_0()
                    .gap(px(metrics::SPACE_S))
                    .child(div().flex_1().min_w_0().truncate().child(node.name.clone()))
                    .child(
                        muted(summary, palette)
                            .max_w(px(150.0))
                            .truncate()
                            .text_size(px(metrics::TEXT_S)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.select_layer(id, cx))),
            )
            .child(command(
                SharedString::from(format!("undo-change-{}-{}", id.0, what as u64)),
                Icon::Reset,
                strings::remove_change(),
                !node.locked,
                palette,
                cx.listener(move |this, _, _, cx| this.remove_change(id, what, cx)),
            ))
            .into_any_element()
    }

    /// Give a property of the state shown its base value again.
    pub(super) fn remove_change(&mut self, id: NodeId, what: StateChange, cx: &mut Context<Self>) {
        let state = self.prototype_preview.state();
        self.edit_prototype(
            |prototype| {
                let Some(state) = prototype.states.iter_mut().find(|s| s.id == state) else {
                    return;
                };
                if let Some(change) = state.overrides.iter_mut().find(|c| c.node == id) {
                    match what {
                        StateChange::Place => change.bounds = None,
                        StateChange::Rotation => change.rotation = None,
                        StateChange::Opacity => change.opacity = None,
                        StateChange::Fill => (change.fill, change.gradient) = (None, None),
                        StateChange::Stroke => change.stroke = None,
                        StateChange::Radius => change.corner_radius = None,
                        StateChange::Effects => change.effects = None,
                        StateChange::Visible => change.visible = None,
                    }
                }
                state.overrides.retain(|change| !change.is_empty());
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_change_of_a_state_is_told_with_its_values() {
        let mut node = sample_document().pages[0].nodes[0].clone();
        node.bounds = Rect::new(948.0, 0.0, 300.0, 600.0);
        node.opacity = 1.0;
        let change = NodeOverride {
            bounds: Some(Rect::new(590.0, 0.0, 300.0, 600.0)),
            fill: Some(FillOverride::Set(Color::rgb(255, 0, 16))),
            opacity: Some(0.45),
            visible: Some(false),
            stroke: Some(StrokeOverride::Clear),
            effects: Some(vec![designer_core::Effect::new(
                designer_core::EffectKind::DropShadow,
            )]),
            ..NodeOverride::new(node.id)
        };
        assert_eq!(
            changes(&node, &change),
            [
                (StateChange::Place, "X 948 → 590".to_owned()),
                (StateChange::Opacity, "Opacidad 100 → 45 %".to_owned()),
                (StateChange::Fill, "Relleno #FF0010".to_owned()),
                (StateChange::Stroke, "Trazo: sin trazo".to_owned()),
                (StateChange::Effects, "1 efecto".to_owned()),
                (StateChange::Visible, "Visible No".to_owned()),
            ]
        );
    }

    #[test]
    fn the_initial_state_keeps_its_interface_name() {
        let prototype = Prototype::default();
        assert_eq!(
            state_name(&prototype, INITIAL_STATE),
            strings::preview_initial()
        );
    }
}
