//! Components in the inspector: create one, insert instances, add
//! variants, switch an instance's variant, go to its main, reset overrides
//! and detach.
use super::*;
use crate::inspector;
use designer_core::ComponentRole;

/// Where a main component lives: its page and node.
fn find_main(document: &Document, id: NodeId) -> Option<(PageId, &Node)> {
    document.pages.iter().find_map(|p| {
        p.node(id)
            .filter(|n| matches!(n.component, Some(ComponentRole::Main { .. })))
            .map(|n| (p.id, n))
    })
}

impl Shell {
    /// Apply one component operation, reporting a refusal in the status bar.
    fn apply_component_op(&mut self, op: Operation, cx: &mut Context<Self>) -> bool {
        self.apply_component_ops(&[op], cx)
    }

    /// Apply component operations as one transaction.
    fn apply_component_ops(&mut self, ops: &[Operation], cx: &mut Context<Self>) -> bool {
        let ok = match self.session.apply(ops) {
            Ok(_) => {
                self.status = None;
                true
            }
            Err(error) => {
                self.status = Some(Notice::lasting(strings::change_failed(&error)));
                false
            }
        };
        self.redraw(cx);
        ok
    }

    pub(super) fn create_component(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let page = self.page;
        self.apply_component_op(Operation::CreateComponent { page, node: id }, cx);
    }

    /// Insert an instance of `main` to the right of the main when it is on
    /// this page, otherwise in the middle of the view; select it.
    pub(super) fn insert_instance(&mut self, main: NodeId, cx: &mut Context<Self>) {
        let document = self.session.document();
        let Some((main_page, node)) = find_main(document, main) else {
            return;
        };
        let (x, y) = if main_page == self.page {
            document
                .page(self.page)
                .and_then(|p| designer_render::document::absolute_bounds(p, main))
                .map_or((0.0, 0.0), |b| ((b.x + b.width + 40.0).round(), b.y))
        } else {
            let view = self.canvas.borrow().visible_page_rect();
            view.map_or((0.0, 0.0), |v| {
                (
                    (v.x + (v.width - node.bounds.width) / 2.0).round(),
                    (v.y + (v.height - node.bounds.height) / 2.0).round(),
                )
            })
        };
        let new_id = NodeId(document.next_node_id);
        let page = self.page;
        if self.apply_component_op(
            Operation::AddInstance {
                page,
                parent: None,
                main,
                x,
                y,
            },
            cx,
        ) {
            self.selection = Some(new_id);
            self.redraw(cx);
        }
    }

    /// Add a variant and, in the same transaction, move right the layers the
    /// grown set would now cover.
    pub(super) fn add_variant(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let page = self.page;
        let document = self.session.document();
        let mut ops = vec![Operation::AddVariant { page, node: id }];
        if let Ok((after, _)) = document.transact(&ops) {
            ops.extend(variant_clearance(document, &after, page, id));
        }
        self.apply_component_ops(&ops, cx);
    }

    pub(super) fn detach_instance(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let page = self.page;
        self.apply_component_op(Operation::DetachInstance { page, node: id }, cx);
    }

    pub(super) fn reset_overrides(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let page = self.page;
        self.apply_component_op(Operation::ResetOverrides { page, node: id }, cx);
    }

    pub(super) fn switch_variant(&mut self, id: NodeId, main: NodeId, cx: &mut Context<Self>) {
        let page = self.page;
        self.apply_component_op(
            Operation::SetInstanceMain {
                page,
                node: id,
                main,
            },
            cx,
        );
    }

    /// Select a main component, switching page if needed.
    pub(super) fn go_to_main(&mut self, main: NodeId, cx: &mut Context<Self>) {
        let Some((page, _)) = find_main(self.session.document(), main) else {
            self.status = Some(strings::main_missing().into());
            cx.notify();
            return;
        };
        self.page = page;
        self.selection = Some(main);
        self.reset_prototype_preview();
        self.redraw(cx);
    }

    /// Inspector rows for the component role of the selected node.
    pub(super) fn component_rows(
        &self,
        node: &Node,
        parent: Option<&Node>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let id = node.id;
        let enabled = !node.locked;
        let mut rows = Vec::new();
        let actions = |items: Vec<AnyElement>| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(metrics::SPACE_XS))
                .children(items)
                .into_any_element()
        };
        match &node.component {
            None if matches!(node.kind, NodeKind::Frame { .. }) => {
                rows.push((
                    SharedString::from(strings::component()),
                    actions(vec![command(
                        "create-component",
                        Icon::Component,
                        strings::create_component(),
                        enabled,
                        palette,
                        cx.listener(move |this, _, _, cx| this.create_component(id, cx)),
                    )]),
                ));
            }
            Some(ComponentRole::Main { .. }) => {
                rows.push((
                    SharedString::from(strings::component()),
                    actions(vec![
                        div().child(strings::main_component()).into_any_element(),
                        command(
                            "insert-instance",
                            Icon::InstanceAdd,
                            strings::insert_instance(),
                            true,
                            palette,
                            cx.listener(move |this, _, _, cx| this.insert_instance(id, cx)),
                        ),
                        command(
                            "add-variant",
                            Icon::VariantAdd,
                            strings::add_variant(),
                            enabled,
                            palette,
                            cx.listener(move |this, _, _, cx| this.add_variant(id, cx)),
                        ),
                    ]),
                ));
            }
            Some(ComponentRole::Set) => {
                rows.push((
                    SharedString::from(strings::component()),
                    div().child(strings::component_set()).into_any_element(),
                ));
            }
            Some(ComponentRole::Instance { main, overridden }) => {
                let main = *main;
                let found = find_main(self.session.document(), main);
                let name = found.map_or_else(
                    || strings::main_missing().to_owned(),
                    |(_, n)| strings::instance_of(&n.name),
                );
                let overrides = !overridden.is_empty() || has_overrides(&node.children);
                rows.push((
                    SharedString::from(strings::component()),
                    actions(vec![
                        div().child(name).into_any_element(),
                        command(
                            "go-to-main",
                            Icon::GoToMain,
                            strings::go_to_main(),
                            found.is_some(),
                            palette,
                            cx.listener(move |this, _, _, cx| this.go_to_main(main, cx)),
                        ),
                        command(
                            "reset-overrides",
                            Icon::Reset,
                            strings::reset_overrides(),
                            enabled && overrides,
                            palette,
                            cx.listener(move |this, _, _, cx| this.reset_overrides(id, cx)),
                        ),
                        command(
                            "detach-instance",
                            Icon::Detach,
                            strings::detach_instance(),
                            enabled,
                            palette,
                            cx.listener(move |this, _, _, cx| this.detach_instance(id, cx)),
                        ),
                    ]),
                ));
                // Variant properties of a main that belongs to a set.
                let set = found.and_then(|(page, _)| {
                    let page = self.session.document().page(page)?;
                    inspector::parent_of(page, main)
                        .filter(|p| matches!(p.component, Some(ComponentRole::Set)))
                        .cloned()
                });
                if let Some(set) = set {
                    let current = inspector::variants(&set)
                        .into_iter()
                        .find(|(m, _)| *m == main)
                        .map(|(_, p)| p)
                        .unwrap_or_default();
                    for (axis, values) in inspector::variant_axes(&set) {
                        let mut buttons = Vec::new();
                        for (index, value) in values.into_iter().enumerate() {
                            let active = current.get(&axis) == Some(&value);
                            let target = inspector::pick_variant(&set, main, &axis, &value);
                            let element = button(
                                SharedString::from(format!("variant-{axis}-{index}")),
                                value.clone(),
                                palette,
                                active,
                            );
                            buttons.push(match target {
                                Some(target) if enabled && !active => element
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.switch_variant(id, target, cx)
                                    }))
                                    .into_any_element(),
                                _ => element.into_any_element(),
                            });
                        }
                        rows.push((SharedString::from(axis), actions(buttons)));
                    }
                }
            }
            Some(ComponentRole::Copy { overridden, .. }) => {
                let overrides = !overridden.is_empty() || has_overrides(&node.children);
                rows.push((
                    SharedString::from(strings::component()),
                    actions(vec![
                        div().child(strings::inside_instance()).into_any_element(),
                        command(
                            "reset-overrides",
                            Icon::Reset,
                            strings::reset_overrides(),
                            enabled && overrides,
                            palette,
                            cx.listener(move |this, _, _, cx| this.reset_overrides(id, cx)),
                        ),
                    ]),
                ));
            }
            _ => {}
        }
        let _ = parent;
        rows.into_iter()
            .map(|(label, value)| inspector_row(label, value, palette))
            .collect()
    }
}

/// Moves that keep a component set from covering its siblings after a
/// variant of `main` was added.
///
/// The set grows to the right. Siblings in the same row that were right of
/// the old set (or of the lone main) shift by the growth, so the row keeps
/// its spacing; nothing moves unless one of them is now covered. Siblings
/// placed by an auto layout parent are left to the layout.
fn variant_clearance(
    before: &Document,
    after: &Document,
    page: PageId,
    main: NodeId,
) -> Vec<Operation> {
    let (Some(old_page), Some(new_page)) = (before.page(page), after.page(page)) else {
        return Vec::new();
    };
    // The old extent: the set holding the main, or the main itself.
    let old = match inspector::parent_of(old_page, main) {
        Some(parent) if matches!(parent.component, Some(ComponentRole::Set)) => parent.bounds,
        _ => match old_page.node(main) {
            Some(node) => node.bounds,
            None => return Vec::new(),
        },
    };
    let Some(set) = inspector::parent_of(new_page, main) else {
        return Vec::new();
    };
    let set_bounds = set.bounds;
    let set_id = set.id;
    let parent = inspector::parent_of(new_page, set_id);
    if parent.is_some_and(|p| p.layout.auto.is_some()) {
        return Vec::new();
    }
    let siblings = parent.map_or(new_page.nodes.as_slice(), |p| p.children.as_slice());
    let old_right = old.x + old.width;
    let new_right = set_bounds.x + set_bounds.width;
    let delta = new_right - old_right;
    if delta <= 0.0 {
        return Vec::new();
    }
    let in_row: Vec<&SharedNode> = siblings
        .iter()
        .filter(|s| s.id != set_id && s.bounds.x >= old_right - 0.5)
        .filter(|s| {
            s.bounds.y < set_bounds.y + set_bounds.height
                && s.bounds.y + s.bounds.height > set_bounds.y
        })
        .collect();
    if !in_row.iter().any(|s| s.bounds.x < new_right) {
        return Vec::new();
    }
    in_row
        .into_iter()
        .map(|s| Operation::SetBounds {
            page,
            node: s.id,
            bounds: designer_core::Rect::new(
                s.bounds.x + delta,
                s.bounds.y,
                s.bounds.width,
                s.bounds.height,
            ),
        })
        .collect()
}

/// Whether any layer in a tree overrides a property.
pub(super) fn has_overrides(nodes: &[SharedNode]) -> bool {
    nodes.iter().any(|n| {
        n.component
            .as_ref()
            .and_then(ComponentRole::overridden)
            .is_some_and(|o| !o.is_empty())
            || has_overrides(&n.children)
    })
}

/// A labeled inspector row, like the property rows.
pub(super) fn inspector_row(
    label: SharedString,
    value: AnyElement,
    palette: &Palette,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(metrics::SPACE_S))
        .min_h(px(metrics::ROW_HEIGHT))
        .child(
            div()
                .flex_none()
                .w(px(metrics::LABEL_WIDTH))
                .text_size(px(metrics::TEXT_S))
                .text_color(rgb(palette.text_muted))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(value))
        .into_any_element()
}

impl Shell {
    fn style_ops(&mut self, ops: Vec<Operation>, cx: &mut Context<Self>) {
        if let Err(error) = self.session.apply(&ops) {
            self.status = Some(Notice::lasting(strings::change_failed(&error)));
        }
        self.redraw(cx);
    }

    /// Create a style from a layer's current value and link the layer to it,
    /// as one transaction.
    pub(super) fn create_style(
        &mut self,
        id: NodeId,
        slot: designer_core::StyleSlot,
        cx: &mut Context<Self>,
    ) {
        use designer_core::StyleSlot;
        let document = self.session.document();
        let Some(node) = document.page(self.page).and_then(|p| p.node(id)) else {
            return;
        };
        let style = document.styles.next_id();
        let add = match (slot, &node.kind) {
            (StyleSlot::Text, NodeKind::Text { style: text, .. }) => Operation::AddTextStyle {
                name: strings::new_style_name(
                    strings::new_text_style(),
                    document.styles.texts.len() + 1,
                ),
                style: text.clone(),
            },
            (StyleSlot::Fill, _) => match node.fill {
                Some(color) => Operation::AddColorStyle {
                    name: strings::new_style_name("Color", document.styles.colors.len() + 1),
                    color,
                    gradient: node.gradient.clone(),
                },
                None => return,
            },
            (StyleSlot::Stroke, _) => match node.stroke {
                Some(stroke) => Operation::AddColorStyle {
                    name: strings::new_style_name("Color", document.styles.colors.len() + 1),
                    color: stroke.color,
                    gradient: None,
                },
                None => return,
            },
            _ => return,
        };
        let page = self.page;
        self.style_ops(
            vec![
                add,
                Operation::LinkStyle {
                    page,
                    node: id,
                    slot,
                    style: Some(style),
                },
            ],
            cx,
        );
    }

    /// Inspector rows linking the fill, stroke and text to local styles.
    pub(super) fn style_rows(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        use designer_core::StyleSlot;
        let styles = &self.session.document().styles;
        let id = node.id;
        let enabled = !node.locked;
        let mut rows = Vec::new();
        let slots = [
            (
                StyleSlot::Fill,
                strings::fill_style(),
                node.styles.get(StyleSlot::Fill).is_some(),
            ),
            (
                StyleSlot::Stroke,
                strings::stroke_style(),
                node.styles.get(StyleSlot::Stroke).is_some(),
            ),
            (
                StyleSlot::Text,
                strings::text_style(),
                matches!(node.kind, NodeKind::Text { .. }),
            ),
        ];
        for (slot, label, shown) in slots {
            if !shown {
                continue;
            }
            let page = self.page;
            let link = move |style: Option<designer_core::StyleId>| Operation::LinkStyle {
                page,
                node: id,
                slot,
                style,
            };
            let mut items: Vec<AnyElement> = Vec::new();
            if let Some(linked) = node.styles.get(slot) {
                let name = styles
                    .colors
                    .get(&linked)
                    .map(|s| s.name.clone())
                    .or_else(|| styles.texts.get(&linked).map(|s| s.name.clone()))
                    .unwrap_or_default();
                items.push(div().child(name).into_any_element());
                items.push(command(
                    SharedString::from(format!("unlink-{slot:?}")),
                    Icon::Detach,
                    strings::unlink_style(),
                    enabled,
                    palette,
                    cx.listener(move |this, _, _, cx| this.style_ops(vec![link(None)], cx)),
                ));
            } else {
                if slot == StyleSlot::Text {
                    for (style_id, style) in &styles.texts {
                        let style_id = *style_id;
                        let element = button(
                            SharedString::from(format!("text-style-{}", style_id.0)),
                            style.name.clone(),
                            palette,
                            false,
                        );
                        items.push(if enabled {
                            element
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.style_ops(vec![link(Some(style_id))], cx)
                                }))
                                .into_any_element()
                        } else {
                            element.into_any_element()
                        });
                    }
                } else {
                    for (style_id, style) in &styles.colors {
                        let style_id = *style_id;
                        let c = style.color;
                        let swatch = div()
                            .id(SharedString::from(format!(
                                "color-style-{slot:?}-{}",
                                style_id.0
                            )))
                            .flex_none()
                            .size(px(metrics::SWATCH + metrics::SPACE_XS))
                            .rounded(px(metrics::SPACE_XS))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb((u32::from(c.r) << 16)
                                | (u32::from(c.g) << 8)
                                | u32::from(c.b)))
                            .tooltip(tooltip(style.name.clone(), palette));
                        items.push(if enabled {
                            swatch
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.style_ops(vec![link(Some(style_id))], cx)
                                }))
                                .into_any_element()
                        } else {
                            swatch.into_any_element()
                        });
                    }
                }
                items.push(command(
                    SharedString::from(format!("create-style-{slot:?}")),
                    Icon::Plus,
                    strings::create_style(),
                    enabled,
                    palette,
                    cx.listener(move |this, _, _, cx| this.create_style(id, slot, cx)),
                ));
            }
            rows.push(inspector_row(
                SharedString::from(label),
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(metrics::SPACE_XS))
                    .children(items)
                    .into_any_element(),
                palette,
            ));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Rect, sample_document};

    /// A main frame at (1000, 1000) with an instance 40 to its right.
    fn main_and_instance() -> (Document, PageId, NodeId, NodeId) {
        let mut document = sample_document();
        let page = document.pages[0].id;
        let main = NodeId(document.next_node_id);
        document = document
            .transact(&[
                Operation::AddNode {
                    page,
                    parent: None,
                    name: "Botón".into(),
                    kind: NodeKind::Frame {
                        clips_content: false,
                        corner_radius: 0.0,
                    },
                    bounds: Rect::new(1000.0, 1000.0, 100.0, 40.0),
                    fill: None,
                },
                Operation::CreateComponent { page, node: main },
            ])
            .expect("a component")
            .0;
        let instance = NodeId(document.next_node_id);
        document = document
            .transact(&[Operation::AddInstance {
                page,
                parent: None,
                main,
                x: 1140.0,
                y: 1000.0,
            }])
            .expect("an instance")
            .0;
        (document, page, main, instance)
    }

    fn bounds(document: &Document, page: PageId, id: NodeId) -> Rect {
        document
            .page(page)
            .and_then(|p| p.node(id))
            .expect("node")
            .bounds
    }

    #[test]
    fn a_new_variant_pushes_a_covered_instance_right_keeping_the_gap() {
        let (document, page, main, instance) = main_and_instance();
        let mut ops = vec![Operation::AddVariant { page, node: main }];
        let (after, _) = document.transact(&ops).expect("a variant");
        let clearance = variant_clearance(&document, &after, page, main);
        assert_eq!(clearance.len(), 1);
        ops.extend(clearance);
        let (after, _) = document.transact(&ops).expect("one transaction");
        let set = inspector::parent_of(after.page(page).expect("page"), main)
            .expect("a set")
            .bounds;
        let moved = bounds(&after, page, instance);
        assert_eq!(moved.x, set.x + set.width + 40.0);
        assert_eq!(moved.y, 1000.0);

        // A second variant grows the set again and moves it once more.
        let mut ops = vec![Operation::AddVariant { page, node: main }];
        let (grown, _) = after.transact(&ops).expect("another variant");
        ops.extend(variant_clearance(&after, &grown, page, main));
        let (grown, _) = after.transact(&ops).expect("one transaction");
        let set = inspector::parent_of(grown.page(page).expect("page"), main)
            .expect("a set")
            .bounds;
        assert_eq!(bounds(&grown, page, instance).x, set.x + set.width + 40.0);
    }

    #[test]
    fn layers_outside_the_row_or_already_clear_stay_put() {
        let (document, page, main, instance) = main_and_instance();
        // Below the row: the instance is not in the set's band.
        let (below, _) = document
            .transact(&[Operation::SetBounds {
                page,
                node: instance,
                bounds: Rect::new(1140.0, 1500.0, 100.0, 40.0),
            }])
            .expect("moved");
        let (after, _) = below
            .transact(&[Operation::AddVariant { page, node: main }])
            .expect("a variant");
        assert!(variant_clearance(&below, &after, page, main).is_empty());
        // Far right: the grown set does not reach it.
        let (far, _) = document
            .transact(&[Operation::SetBounds {
                page,
                node: instance,
                bounds: Rect::new(2000.0, 1000.0, 100.0, 40.0),
            }])
            .expect("moved");
        let (after, _) = far
            .transact(&[Operation::AddVariant { page, node: main }])
            .expect("a variant");
        assert!(variant_clearance(&far, &after, page, main).is_empty());
    }
}
