//! The components of the document, in their panel: the mains to insert,
//! instances whose main is missing and instances with overrides.
use super::pieces_body::Item;
use super::*;
use designer_core::ComponentRole;

/// One instance found while scanning the document.
struct InstanceInfo {
    page: PageId,
    id: NodeId,
    name: String,
    main: NodeId,
    overrides: usize,
}

fn count_overrides(node: &Node) -> usize {
    node.component
        .as_ref()
        .and_then(ComponentRole::overridden)
        .map_or(0, |o| o.len())
        + node
            .children
            .iter()
            .map(|child| count_overrides(child))
            .sum::<usize>()
}

fn scan(
    page: PageId,
    nodes: &[SharedNode],
    mains: &mut Vec<(PageId, SharedNode)>,
    instances: &mut Vec<InstanceInfo>,
) {
    for node in nodes {
        match &node.component {
            Some(ComponentRole::Main { .. }) => mains.push((page, node.clone())),
            Some(ComponentRole::Instance { main, .. }) => instances.push(InstanceInfo {
                page,
                id: node.id,
                name: node.name.clone(),
                main: *main,
                overrides: count_overrides(node),
            }),
            _ => {}
        }
        // Instances nested in mains and sets are listed too.
        if !matches!(node.component, Some(ComponentRole::Copy { .. })) {
            scan(page, &node.children, mains, instances);
        }
    }
}

impl Shell {
    fn apply_library_op(&mut self, op: Operation, cx: &mut Context<Self>) {
        self.apply_edit(&[op], cx);
    }

    /// Select a layer on whichever page it is.
    fn reveal(&mut self, page: PageId, id: NodeId, cx: &mut Context<Self>) {
        if self.page != page {
            self.select_page(page, cx);
        }
        self.discard_paths();
        self.selection = Some(id);
        self.redraw(cx);
    }

    /// Everything the components panel lists.
    pub(super) fn components_inside(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let document = self.session.document();
        let mut mains = Vec::new();
        let mut instances = Vec::new();
        for page in &document.pages {
            scan(page.id, &page.nodes, &mut mains, &mut instances);
        }
        let page_name = |id: PageId| {
            document
                .page(id)
                .map_or_else(String::new, |p| p.name.clone())
        };
        let heading = |label: &'static str| {
            div()
                .pt(px(metrics::SPACE_S))
                .text_size(px(metrics::TEXT_S))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .child(label)
                .into_any_element()
        };
        let line = || div().flex().items_center().gap(px(2.0));
        let mut rows = Vec::new();
        if mains.is_empty() {
            rows.push(
                muted(strings::library_no_components(), palette)
                    .text_size(px(metrics::TEXT_S))
                    .into_any_element(),
            );
        }
        let tiles = mains.iter().enumerate().map(|(index, (page, main))| {
            let (page, id) = (*page, main.id);
            let used = instances.iter().filter(|i| i.main == id).count();
            let sample = (document.page(page))
                .and_then(|page| self.component_sample(page, main, palette.well));
            let mut name = main.name.clone();
            if let Some(ComponentRole::Main { properties }) = &main.component
                && !properties.is_empty()
            {
                name = crate::inspector::variant_label(properties);
            }
            let place = strings::library_place(&page_name(page), used);
            let place = tooltip(format!("{} · {place}", strings::go_to_layer()), palette);
            div()
                .relative()
                .group("component-tile")
                .child(self.tile(
                    ("component-tile", index),
                    Item::Component(id),
                    false,
                    name,
                    sample,
                    palette,
                    cx,
                ))
                .child(
                    div()
                        .id(("component-main", index))
                        .absolute()
                        .top(px(3.0))
                        .right(px(3.0))
                        .size(px(22.0))
                        .occlude()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(metrics::SPACE_XS))
                        .bg(rgb(palette.raised))
                        .cursor_pointer()
                        .opacity(0.0)
                        .group_hover("component-tile", |style| style.opacity(1.0))
                        .tooltip(place)
                        .child(icon_image(Icon::GoToMain, palette.text))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.reveal(page, id, cx);
                        })),
                )
                .into_any_element()
        });
        let tiles: Vec<_> = tiles.collect();
        if !tiles.is_empty() {
            rows.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::SPACE_S))
                    .children(tiles)
                    .into_any_element(),
            );
        }

        let missing: Vec<&InstanceInfo> = instances
            .iter()
            .filter(|i| !mains.iter().any(|(_, m)| m.id == i.main))
            .collect();
        if !missing.is_empty() {
            rows.push(heading(strings::library_missing()));
            rows.push(
                muted(strings::library_missing_hint(), palette)
                    .text_size(px(metrics::TEXT_S))
                    .into_any_element(),
            );
            for (index, info) in missing.into_iter().enumerate() {
                let (page, id) = (info.page, info.id);
                rows.push(
                    line()
                        .child(div().flex_1().min_w_0().truncate().child(info.name.clone()))
                        .child(command(
                            ("missing-go", index as u64),
                            Icon::GoToMain,
                            strings::go_to_layer(),
                            true,
                            palette,
                            cx.listener(move |this, _, _, cx| this.reveal(page, id, cx)),
                        ))
                        .child(command(
                            ("missing-detach", index as u64),
                            Icon::Detach,
                            strings::detach_instance(),
                            true,
                            palette,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_library_op(
                                    Operation::DetachInstance { page, node: id },
                                    cx,
                                )
                            }),
                        ))
                        .into_any_element(),
                );
            }
        }

        let changed: Vec<&InstanceInfo> = instances.iter().filter(|i| i.overrides > 0).collect();
        if !changed.is_empty() {
            rows.push(heading(strings::library_overrides()));
            for (index, info) in changed.into_iter().enumerate() {
                let (page, id) = (info.page, info.id);
                rows.push(
                    line()
                        .child(div().flex_1().min_w_0().truncate().child(info.name.clone()))
                        .child(muted(strings::override_count(info.overrides), palette))
                        .child(command(
                            ("override-go", index as u64),
                            Icon::GoToMain,
                            strings::go_to_layer(),
                            true,
                            palette,
                            cx.listener(move |this, _, _, cx| this.reveal(page, id, cx)),
                        ))
                        .child(command(
                            ("override-reset", index as u64),
                            Icon::Reset,
                            strings::reset_overrides(),
                            true,
                            palette,
                            cx.listener(move |this, _, _, cx| {
                                this.apply_library_op(
                                    Operation::ResetOverrides { page, node: id },
                                    cx,
                                )
                            }),
                        ))
                        .into_any_element(),
                );
            }
        }
        rows
    }
}
