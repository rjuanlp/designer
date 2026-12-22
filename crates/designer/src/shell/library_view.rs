//! The components panel (S03), under the properties: the document's local
//! design system — components, color and text styles, instances whose main is missing and
//! instances with overrides.
use super::*;
use crate::text_field::view::FieldView;
use designer_core::{ComponentRole, StyleId};

/// What an editable style field changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StyleField {
    Name,
    Color,
}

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
        + node.children.iter().map(count_overrides).sum::<usize>()
}

fn scan(
    page: PageId,
    nodes: &[Node],
    mains: &mut Vec<(PageId, Node)>,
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
    /// Keep one name field (and, for colors, one hex field) per style.
    pub(super) fn sync_style_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.screen.edits() || !self.components_open {
            self.style_fields.clear();
            return;
        }
        let styles = self.session.document().styles.clone();
        let wanted: Vec<(StyleId, StyleField, String)> = styles
            .colors
            .iter()
            .flat_map(|(id, s)| {
                [
                    (*id, StyleField::Name, s.name.clone()),
                    (*id, StyleField::Color, s.color.hex()),
                ]
            })
            .chain(
                styles
                    .texts
                    .iter()
                    .map(|(id, s)| (*id, StyleField::Name, s.name.clone())),
            )
            .collect();
        self.style_fields
            .retain(|(id, field, _)| wanted.iter().any(|(w, f, _)| w == id && f == field));
        let palette = self.palette();
        for (id, field, value) in wanted {
            if let Some((_, _, view)) = self
                .style_fields
                .iter()
                .find(|(i, f, _)| *i == id && *f == field)
            {
                view.update(cx, |v, _| v.sync(value, palette));
                continue;
            }
            let shell = cx.weak_entity();
            let view = cx.new(|cx| {
                FieldView::new(value, palette, window, cx, move |text, _, cx| {
                    shell
                        .update(cx, |this, cx| this.commit_style_field(id, field, &text, cx))
                        .unwrap_or(text)
                })
            });
            self.style_fields.push((id, field, view));
        }
    }

    /// Commit a style name or color typed in the components panel; returns
    /// the value to show.
    fn commit_style_field(
        &mut self,
        id: StyleId,
        field: StyleField,
        text: &str,
        cx: &mut Context<Self>,
    ) -> String {
        let styles = &self.session.document().styles;
        let op = if let Some(style) = styles.colors.get(&id) {
            let mut name = style.name.clone();
            let mut color = style.color;
            match field {
                StyleField::Name => name = text.trim().to_owned(),
                StyleField::Color => match crate::inspector::parse_color(text) {
                    Some(c) => color = c,
                    None => {
                        self.status = Some(strings::invalid_property().into());
                        cx.notify();
                        return style.color.hex();
                    }
                },
            }
            Operation::UpdateColorStyle {
                style: id,
                name,
                color,
            }
        } else if let Some(style) = styles.texts.get(&id) {
            Operation::UpdateTextStyle {
                style: id,
                name: text.trim().to_owned(),
                text: style.style.clone(),
            }
        } else {
            return text.to_owned();
        };
        if let Err(error) = self.session.apply(&[op]) {
            self.status = Some(strings::change_failed(&error).into());
        }
        self.redraw(cx);
        let styles = &self.session.document().styles;
        match (field, styles.colors.get(&id), styles.texts.get(&id)) {
            (StyleField::Color, Some(s), _) => s.color.hex(),
            (StyleField::Name, Some(s), _) => s.name.clone(),
            (_, _, Some(s)) => s.name.clone(),
            _ => text.to_owned(),
        }
    }

    fn apply_library_op(&mut self, op: Operation, cx: &mut Context<Self>) {
        if let Err(error) = self.session.apply(&[op]) {
            self.status = Some(strings::change_failed(&error).into());
        }
        self.redraw(cx);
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

    pub(super) fn toggle_components(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_COMPONENTS);
        self.components_open = !self.components_open;
        if !self.components_open {
            // The focus may sit on a control that is about to vanish.
            window.focus(&self.focus);
        }
        self.save_preferences(window);
        self.redraw(cx);
    }

    /// The properties with the collapsible components panel below.
    pub(super) fn inspector_column(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.components_open;
        let height = self.panel_size(panels::Panel::Components, window);
        let label = if open {
            strings::hide_components()
        } else {
            strings::show_components()
        };
        let components = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .when(open, |this| this.h(px(height)))
            .bg(rgb(palette.panel))
            .border_t_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .min_h(px(metrics::BAR_HEIGHT))
                    .id("components-toggle")
                    .tab_index(0)
                    .relative()
                    .px(px(metrics::SPACE_M))
                    .gap(px(metrics::SPACE_S))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    .child(motion::hover(palette.hover, 0.0))
                    .child(icon_image(Icon::Component, palette.text))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(strings::components()),
                    )
                    .child(icon_image(
                        if open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronUp
                        },
                        palette.text_muted,
                    ))
                    .tooltip(tooltip(label, palette))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_components(window, cx);
                    })),
            )
            .when(open, |this| {
                this.child(
                    div()
                        .id("components")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(self.library(palette, cx)),
                )
                .child(self.grip(panels::Panel::Components, height, palette, cx))
            });
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    // What is typed on the canvas counts before anything
                    // here changes it.
                    .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                        this.settle_text(window, cx);
                    }))
                    .child(self.inspector(palette, cx)),
            )
            .child(components)
    }

    /// Everything the components panel lists.
    fn library(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let document = self.session.document();
        let mut mains = Vec::new();
        let mut instances = Vec::new();
        for page in &document.pages {
            scan(page.id, &page.nodes, &mut mains, &mut instances);
        }
        let mut usage = std::collections::BTreeMap::new();
        for page in &document.pages {
            designer_core::styles::usage(&page.nodes, &mut usage);
        }
        let page_name = |id: PageId| {
            document
                .page(id)
                .map_or_else(String::new, |p| p.name.clone())
        };
        let heading = |label: &'static str| {
            div()
                .pt(px(metrics::SPACE_S))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let line = || {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(metrics::SPACE_S))
                .py(px(metrics::SPACE_XS))
        };
        let mut frame = div()
            .flex()
            .flex_col()
            .px(px(metrics::SPACE_M))
            .pb(px(metrics::SPACE_M));
        if mains.is_empty() && document.styles.is_empty() && instances.is_empty() {
            return frame
                .child(div().child(strings::library_empty()))
                .child(muted(strings::library_empty_hint(), palette));
        }

        frame = frame.child(heading(strings::library_components()));
        if mains.is_empty() {
            frame = frame.child(muted(strings::library_no_components(), palette));
        }
        for (index, (page, main)) in mains.iter().enumerate() {
            let (page, id) = (*page, main.id);
            let used = instances.iter().filter(|i| i.main == id).count();
            let properties = match &main.component {
                Some(ComponentRole::Main { properties }) if !properties.is_empty() => {
                    crate::inspector::variant_label(properties)
                }
                _ => String::new(),
            };
            frame = frame.child(
                line()
                    .child(div().child(main.name.clone()))
                    .child(muted(properties, palette))
                    .child(muted(
                        strings::library_place(&page_name(page), used),
                        palette,
                    ))
                    .child(command(
                        ("library-go", index as u64),
                        Icon::GoToMain,
                        strings::go_to_layer(),
                        true,
                        palette,
                        cx.listener(move |this, _, _, cx| this.reveal(page, id, cx)),
                    ))
                    .child(command(
                        ("library-instance", index as u64),
                        Icon::InstanceAdd,
                        strings::insert_instance(),
                        true,
                        palette,
                        cx.listener(move |this, _, _, cx| this.insert_instance(id, cx)),
                    )),
            );
        }

        frame = frame.child(heading(strings::library_colors()));
        if document.styles.colors.is_empty() {
            frame = frame.child(muted(strings::library_no_colors(), palette));
        }
        let field = |id: StyleId, kind: StyleField| {
            self.style_fields
                .iter()
                .find(|(i, f, _)| *i == id && *f == kind)
                .map(|(_, _, view)| view.clone())
        };
        for (id, style) in &document.styles.colors {
            let id = *id;
            let c = style.color;
            frame = frame.child(
                line()
                    .child(
                        inspector_view::paint_swatch(c, None, palette)
                            .id(("style-swatch", id.0))
                            .occlude()
                            .cursor_pointer()
                            .hover(|style| style.border_color(rgb(palette.accent)))
                            .tooltip(tooltip(strings::open_palette(), palette))
                            .on_click(cx.listener(
                                move |this, event: &gpui::ClickEvent, window, cx| {
                                    let target = color_view::PickTarget::Style(id);
                                    this.open_picker(target, event.position(), window, cx);
                                },
                            )),
                    )
                    .children(
                        field(id, StyleField::Name)
                            .map(|v| div().flex_1().min_w(px(88.0)).child(v)),
                    )
                    .children(field(id, StyleField::Color).map(|v| div().w(px(84.0)).child(v)))
                    .child(muted(
                        strings::style_usage(usage.get(&id).copied().unwrap_or(0)),
                        palette,
                    ))
                    .child(command(
                        ("delete-style", id.0),
                        Icon::Trash,
                        strings::delete_style(),
                        true,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_library_op(Operation::DeleteStyle { style: id }, cx)
                        }),
                    )),
            );
        }

        frame = frame.child(heading(strings::library_texts()));
        if document.styles.texts.is_empty() {
            frame = frame.child(muted(strings::library_no_texts(), palette));
        }
        let selected_text = self
            .selection
            .and_then(|id| self.session.document().page(self.page)?.node(id))
            .and_then(|n| match &n.kind {
                NodeKind::Text { style, .. } => Some(style.clone()),
                _ => None,
            });
        for (id, style) in &document.styles.texts {
            let id = *id;
            let s = &style.style;
            let summary = format!(
                "{} · {} · {}",
                s.family,
                crate::inspector::number(s.size),
                crate::inspector::weight_label(s.weight)
            );
            let name = style.name.clone();
            let from_selection = selected_text.clone();
            frame = frame.child(
                line()
                    .children(
                        field(id, StyleField::Name)
                            .map(|v| div().flex_1().min_w(px(88.0)).child(v)),
                    )
                    .child(muted(summary, palette))
                    .child(muted(
                        strings::style_usage(usage.get(&id).copied().unwrap_or(0)),
                        palette,
                    ))
                    .child(command(
                        ("text-style-update", id.0),
                        Icon::Pencil,
                        strings::update_text_style(),
                        from_selection.is_some(),
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(text) = from_selection.clone() {
                                this.apply_library_op(
                                    Operation::UpdateTextStyle {
                                        style: id,
                                        name: name.clone(),
                                        text,
                                    },
                                    cx,
                                );
                            }
                        }),
                    ))
                    .child(command(
                        ("delete-style", id.0),
                        Icon::Trash,
                        strings::delete_style(),
                        true,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_library_op(Operation::DeleteStyle { style: id }, cx)
                        }),
                    )),
            );
        }

        let missing: Vec<&InstanceInfo> = instances
            .iter()
            .filter(|i| !mains.iter().any(|(_, m)| m.id == i.main))
            .collect();
        if !missing.is_empty() {
            frame = frame
                .child(heading(strings::library_missing()))
                .child(muted(strings::library_missing_hint(), palette));
            for (index, info) in missing.into_iter().enumerate() {
                let (page, id) = (info.page, info.id);
                frame = frame.child(
                    line()
                        .child(div().child(info.name.clone()))
                        .child(muted(page_name(page), palette))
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
                        )),
                );
            }
        }

        let changed: Vec<&InstanceInfo> = instances.iter().filter(|i| i.overrides > 0).collect();
        if !changed.is_empty() {
            frame = frame.child(heading(strings::library_overrides()));
            for (index, info) in changed.into_iter().enumerate() {
                let (page, id) = (info.page, info.id);
                frame = frame.child(
                    line()
                        .child(div().child(info.name.clone()))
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
                        )),
                );
            }
        }
        frame
    }
}
