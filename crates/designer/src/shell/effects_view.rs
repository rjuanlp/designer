//! The inspector section with the shadows and blurs of the selection.
use super::inspector_view::{Target, paint_swatch};
use super::pieces::Section;
use super::prototype_view::StateChange;
use super::*;
use crate::inspector;
use crate::text_field::view::FieldView;
use crate::timeline::Channel;
use designer_core::{Effect, EffectKind, MAX_EFFECTS};
use designer_engine::preferences::PanelKind;

const KINDS: [EffectKind; 4] = [
    EffectKind::DropShadow,
    EffectKind::InnerShadow,
    EffectKind::LayerBlur,
    EffectKind::BackgroundBlur,
];

/// A number of an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Part {
    X,
    Y,
    Blur,
    Spread,
}

impl Part {
    /// The numbers that change something in a layer.
    fn of(node: &NodeKind, kind: EffectKind) -> &'static [Self] {
        let spreads = matches!(
            node,
            NodeKind::Frame { .. } | NodeKind::Rectangle { .. } | NodeKind::Ellipse
        );
        if kind.is_shadow() && spreads {
            &[Self::X, Self::Y, Self::Blur, Self::Spread]
        } else if kind.is_shadow() {
            &[Self::X, Self::Y, Self::Blur]
        } else {
            &[Self::Blur]
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Blur => strings::effect_blur(),
            Self::Spread => strings::effect_spread(),
        }
    }

    /// Room for the label inside the field.
    fn inset(self) -> f32 {
        2.0 * metrics::SPACE_S + self.label().chars().count() as f32 * 6.6
    }

    fn get(self, effect: &Effect) -> f64 {
        match self {
            Self::X => effect.x,
            Self::Y => effect.y,
            Self::Blur => effect.blur,
            Self::Spread => effect.spread,
        }
    }

    fn set(self, effect: &mut Effect, value: f64) {
        match self {
            Self::X => effect.x = value,
            Self::Y => effect.y = value,
            Self::Blur => effect.blur = value.max(0.0),
            Self::Spread => effect.spread = value,
        }
    }
}

/// The number fields of the effects of a layer.
#[derive(Default)]
pub(super) struct EffectFields {
    node: Option<NodeId>,
    fields: HashMap<(usize, Part), designer_ui::Entity<FieldView>>,
}

impl EffectFields {
    pub(super) fn views(&self) -> impl Iterator<Item = &designer_ui::Entity<FieldView>> {
        self.fields.values()
    }
}

/// Whether a layer can have an effect that would be seen.
fn fits(node: &Node, kind: EffectKind) -> bool {
    kind != EffectKind::BackgroundBlur
        || !matches!(node.kind, NodeKind::Group | NodeKind::Text { .. })
}

/// The operations that change the effects of several layers, each its own.
pub(super) fn operations(
    page: &Page,
    nodes: &[NodeId],
    change: impl Fn(&Node, &mut Vec<Effect>),
) -> Vec<Operation> {
    nodes
        .iter()
        .filter_map(|id| page.node(*id))
        .filter(|node| !node.locked)
        .filter_map(|node| {
            let mut effects = node.effects.clone();
            change(node, &mut effects);
            (effects != node.effects).then_some(Operation::SetEffects {
                page: page.id,
                node: node.id,
                effects,
            })
        })
        .collect()
}

/// The operations that move a number of an effect away from where it was in
/// each layer, within what the document accepts.
pub(super) fn scrubbed(
    page: &Page,
    starts: &[(NodeId, f64, bool)],
    (index, part): (usize, Part),
    delta: f64,
) -> Vec<Operation> {
    use designer_core::effects::{MAX_BLUR, MAX_SHADOW_REACH};
    let most = match part {
        Part::Blur => MAX_BLUR,
        _ => MAX_SHADOW_REACH,
    };
    let start_of = |id| starts.iter().find(|(node, ..)| *node == id);
    let nodes: Vec<NodeId> = starts.iter().map(|(id, ..)| *id).collect();
    operations(page, &nodes, |node, effects| {
        if let (Some((_, start, _)), Some(effect)) = (start_of(node.id), effects.get_mut(index)) {
            let value = ((start + delta) * 100.0).round() / 100.0;
            part.set(effect, value.clamp(-most, most));
        }
    })
}

/// Change one effect in every list that has one of its kind there.
pub(super) fn at(
    index: usize,
    kind: EffectKind,
    change: impl Fn(&mut Effect),
) -> impl Fn(&Node, &mut Vec<Effect>) {
    move |_, effects| {
        if let Some(effect) = effects.get_mut(index).filter(|effect| effect.kind == kind) {
            change(effect);
        }
    }
}

impl Shell {
    fn effect(&self, id: NodeId, index: usize) -> Option<Effect> {
        self.effective_node(id)?.effects.get(index).copied()
    }

    /// The number of an effect in every layer that has one of its kind there.
    pub(super) fn effect_values(
        &self,
        id: NodeId,
        nodes: &[NodeId],
        index: usize,
        part: Part,
    ) -> Vec<(NodeId, f64, bool)> {
        let Some(kind) = self.effect(id, index).map(|effect| effect.kind) else {
            return Vec::new();
        };
        nodes
            .iter()
            .filter_map(|node| {
                let effect = self.effect(*node, index)?;
                (effect.kind == kind).then(|| (*node, part.get(&effect), false))
            })
            .collect()
    }

    pub(super) fn effect_view(
        &self,
        index: usize,
        part: Part,
    ) -> Option<designer_ui::Entity<FieldView>> {
        self.effect_fields.fields.get(&(index, part)).cloned()
    }

    fn change_effects(
        &mut self,
        id: NodeId,
        change: impl Fn(&Node, &mut Vec<Effect>),
        cx: &mut Context<Self>,
    ) {
        let nodes = self.edited_with(id);
        let Some(page) = self.staged() else {
            return;
        };
        let operations = self.kept(operations(&page, &nodes, change));
        self.apply_edit(&operations, cx);
    }

    fn commit_effect(
        &mut self,
        id: NodeId,
        index: usize,
        part: Part,
        value: Option<f64>,
        cx: &mut Context<Self>,
    ) -> String {
        if let Some(effect) = self.effect(id, index) {
            match value.filter(|value| value.is_finite()) {
                Some(value) => {
                    let change = at(index, effect.kind, |effect| part.set(effect, value));
                    self.change_effects(id, change, cx);
                }
                None => {
                    self.status = Some(strings::invalid_property().into());
                    cx.notify();
                }
            }
        }
        self.effect(id, index)
            .map(|effect| inspector::number(part.get(&effect)))
            .unwrap_or_default()
    }

    /// Keep a field for every number shown.
    pub(super) fn sync_effect_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let node = self
            .selection
            .and_then(|id| self.effective_node(id))
            .filter(|node| !node.locked);
        let node = node.as_ref();
        let id = node.map(|node| node.id);
        let shape = node.map(|node| node.kind.clone());
        let effects = node.map(|node| node.effects.clone()).unwrap_or_default();
        if self.effect_fields.node != id {
            self.effect_fields = EffectFields {
                node: id,
                ..Default::default()
            };
        }
        let (Some(id), Some(shape)) = (id, shape) else {
            return;
        };
        self.effect_fields.fields.retain(|(index, part), _| {
            effects
                .get(*index)
                .is_some_and(|effect| Part::of(&shape, effect.kind).contains(part))
        });
        let palette = self.palette();
        for (index, effect) in effects.iter().enumerate() {
            for part in Part::of(&shape, effect.kind).iter().copied() {
                let value = inspector::number(part.get(effect));
                if let Some(view) = self.effect_fields.fields.get(&(index, part)) {
                    view.update(cx, |view, _| view.sync(value, palette));
                    continue;
                }
                let shell = cx.weak_entity();
                let nudged = shell.clone();
                let view = cx.new(|cx| {
                    FieldView::new(value, palette, window, cx, move |text, _, cx| {
                        let value = text.trim().replace(',', ".").parse().ok();
                        shell
                            .update(cx, |this, cx| {
                                this.commit_effect(id, index, part, value, cx)
                            })
                            .unwrap_or(text)
                    })
                    .with_nudge(move |delta, shift, _, cx| {
                        nudged
                            .update(cx, |this, cx| {
                                let step = if shift { 10.0 } else { 1.0 };
                                let value = part.get(&this.effect(id, index)?) + delta * step;
                                Some(this.commit_effect(id, index, part, Some(value), cx))
                            })
                            .ok()
                            .flatten()
                    })
                    .with_inset(part.inset())
                });
                self.effect_fields.fields.insert((index, part), view);
            }
        }
    }

    /// The shadows and blurs of the selected layers.
    pub(super) fn effects_section(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Section> {
        let id = node.id;
        let add = command(
            "add-effect",
            Icon::Plus,
            strings::add_effect(),
            !node.locked && node.effects.len() < MAX_EFFECTS,
            palette,
            cx.listener(move |this, _, _, cx| {
                this.change_effects(
                    id,
                    |_, effects| {
                        if effects.len() < MAX_EFFECTS {
                            effects.push(Effect::new(EffectKind::DropShadow));
                        }
                    },
                    cx,
                );
            }),
        );
        let rows = node
            .effects
            .iter()
            .enumerate()
            .map(|(index, effect)| self.effect_row(node, index, *effect, palette, cx))
            .collect();
        Some(Section {
            kind: PanelKind::Effects,
            title: strings::effects().into(),
            action: Some(self.effects_action(node, add, palette, cx)),
            rows,
        })
    }

    /// What goes beside the title: the key of the effects at this moment, or
    /// what a state changes undone, and the button that adds one.
    fn effects_action(
        &self,
        node: &Node,
        add: AnyElement,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let channel = Channel::Paint(designer_core::PaintPart::Effects);
        let button = |id: &'static str, icon: Icon, color: u32, label: &'static str| {
            div()
                .id(id)
                .flex_none()
                .size(px(metrics::ROW_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics::RADIUS_FIELD))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
                .tooltip(tooltip(label, palette))
                .child(icon_image(icon, color).size(px(metrics::ICON_SMALL)))
        };
        let more = if self.showing_moment() && !node.locked {
            let (animated, here) = self.key_state(id, channel);
            let icon = if here { Icon::KeyFull } else { Icon::KeyEmpty };
            let color = if animated {
                palette.accent
            } else {
                palette.text_muted
            };
            let key = button("effects-key", icon, color, strings::toggle_key());
            Some(key.on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_key(id, channel, cx);
            })))
        } else if self
            .state_change(id)
            .is_some_and(|own| own.effects.is_some())
        {
            let label = strings::reset_override();
            let undo = button("effects-reset", Icon::Reset, palette.accent, label);
            Some(undo.on_click(cx.listener(move |this, _, _, cx| {
                this.remove_change(id, StateChange::Effects, cx);
            })))
        } else {
            None
        };
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .children(more)
            .child(add)
            .into_any_element()
    }

    fn effect_row(
        &self,
        node: &Node,
        index: usize,
        effect: Effect,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, kind, enabled) = (node.id, effect.kind, !node.locked);
        let swatch = kind.is_shadow().then(|| {
            paint_swatch(effect.color, None, palette)
                .id(("effect-color", index))
                .when(enabled, |this| {
                    this.cursor_pointer()
                        .hover(|style| style.border_color(rgb(palette.accent)))
                        .tooltip(tooltip(strings::open_palette(), palette))
                        .on_click(cx.listener(
                            move |this, event: &designer_ui::ClickEvent, window, cx| {
                                let target =
                                    color_view::PickTarget::Effect(this.target_with(id), index);
                                this.open_picker(target, event.position(), window, cx);
                            },
                        ))
                })
        });
        let kinds = KINDS
            .into_iter()
            .filter(|kind| fits(node, *kind) || *kind == effect.kind)
            .map(|to| {
                let (icon, name) = strings::effect_kind(to);
                command_choice(
                    ("effect-kind", (index * KINDS.len() + to as usize) as u64),
                    icon,
                    name,
                    to == kind,
                    enabled,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        let change = at(index, kind, |effect| {
                            // Between shadows, or between blurs, it keeps
                            // its values.
                            *effect = if to.is_shadow() == kind.is_shadow() {
                                Effect {
                                    kind: to,
                                    ..*effect
                                }
                            } else {
                                Effect {
                                    visible: effect.visible,
                                    ..Effect::new(to)
                                }
                            };
                        });
                        this.change_effects(id, change, cx);
                    }),
                )
            });
        let visible = command(
            ("effect-visible", index),
            if effect.visible {
                Icon::Eye
            } else {
                Icon::EyeOff
            },
            if effect.visible {
                strings::hide_effect()
            } else {
                strings::show_effect()
            },
            enabled,
            palette,
            cx.listener(move |this, _, _, cx| {
                let shown = !effect.visible;
                let change = at(index, kind, |effect| effect.visible = shown);
                this.change_effects(id, change, cx);
            }),
        );
        let remove = command(
            ("effect-remove", index),
            Icon::Trash,
            strings::remove_effect(),
            enabled,
            palette,
            cx.listener(move |this, _, _, cx| {
                this.change_effects(
                    id,
                    |_, effects| {
                        if effects.get(index).is_some_and(|effect| effect.kind == kind) {
                            effects.remove(index);
                        }
                    },
                    cx,
                );
            }),
        );
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().flex().items_center().gap(px(2.0)).children(kinds))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .children(swatch)
                    .child(visible)
                    .child(remove),
            );
        let cell = |part: Part| {
            let value = match self.effect_fields.fields.get(&(index, part)) {
                Some(view) => {
                    let own = view.clone();
                    div()
                        .child(view.clone())
                        .capture_any_mouse_down(cx.listener(
                            move |this, event: &MouseDownEvent, window, cx| {
                                this.scrub_value(&own, event, window, cx, |this, x| {
                                    this.scrub_effect(id, index, part, x);
                                });
                            },
                        ))
                        .into_any_element()
                }
                None => muted(inspector::number(part.get(&effect)), palette)
                    .flex()
                    .items_center()
                    .h(px(metrics::ROW_HEIGHT))
                    .pl(px(part.inset()))
                    .rounded(px(metrics::RADIUS_FIELD))
                    .bg(rgb(palette.well))
                    .into_any_element(),
            };
            div().relative().flex_1().min_w_0().child(value).child(
                muted(part.label(), palette)
                    .id(("scrub-effect", index * 4 + part as usize))
                    .absolute()
                    .left(px(metrics::SPACE_S))
                    // Shares its baseline with the larger text of the value.
                    .top(px(1.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .text_size(px(metrics::TEXT_S))
                    .when(enabled, |this| {
                        this.occlude()
                            .cursor(designer_ui::CursorStyle::ResizeLeftRight)
                            .hover(|style| style.text_color(rgb(palette.text)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    this.scrub_effect(id, index, part, event.position.x.into());
                                }),
                            )
                    }),
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_XS))
            .pb(px(metrics::SPACE_XS))
            .child(head)
            .children(Part::of(&node.kind, kind).chunks(2).map(|parts| {
                div()
                    .flex()
                    .gap(px(metrics::SPACE_S))
                    .children(parts.iter().map(|part| cell(*part)))
            }))
            .into_any_element()
    }

    /// The color of an effect of the first of some layers.
    pub(super) fn effect_color(&self, target: &Target, index: usize) -> Option<Color> {
        if target.page != self.page {
            return None;
        }
        let effect = self.effect(*target.nodes.first()?, index)?;
        effect.kind.is_shadow().then_some(effect.color)
    }
}

/// An icon that is one of several choices.
fn command_choice(
    id: impl Into<designer_ui::ElementId>,
    icon: Icon,
    label: &'static str,
    active: bool,
    enabled: bool,
    palette: &Palette,
    choose: impl Fn(&designer_ui::ClickEvent, &mut Window, &mut designer_ui::App) + 'static,
) -> AnyElement {
    segment(id, palette, active)
        .w(px(metrics::ROW_HEIGHT))
        .px(px(0.0))
        .child(icon_image(icon, palette.text))
        .tooltip(tooltip(label, palette))
        .map(|this| {
            if enabled {
                this.on_click(choose)
            } else {
                this.opacity(0.4)
            }
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_only_reaches_effects_of_its_kind() {
        let document = designer_core::sample_document();
        let page = &document.pages[0];
        let node = &page.nodes[0];
        let added = operations(page, &[node.id], |_, effects| {
            effects.push(Effect::new(EffectKind::LayerBlur));
        });
        assert_eq!(added.len(), 1);
        let mut effects = vec![Effect::new(EffectKind::LayerBlur)];
        at(0, EffectKind::DropShadow, |effect| effect.blur = 1.0)(node, &mut effects);
        assert_eq!(effects[0].blur, 8.0);
        at(0, EffectKind::LayerBlur, |effect| {
            Part::Blur.set(effect, -3.0)
        })(node, &mut effects);
        assert_eq!(effects[0].blur, 0.0);
        let (document, _) = document.transact(&added).expect("valid");
        let page = &document.pages[0];
        let moved = |delta| scrubbed(page, &[(node.id, 8.0, false)], (0, Part::Blur), delta);
        for (delta, blur) in [(5.0, 13.0), (-20.0, 0.0), (1e6, 1000.0)] {
            let (after, _) = document.transact(&moved(delta)).expect("valid");
            assert_eq!(after.pages[0].nodes[0].effects[0].blur, blur);
        }
        assert!(moved(0.0).is_empty());
        at(4, EffectKind::LayerBlur, |effect| effect.blur = 9.0)(node, &mut effects);
        assert_eq!(effects.len(), 1);
    }
}
