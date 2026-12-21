//! Inspector presentation and session integration.
use super::*;
use crate::inspector::{self, Field};
use crate::text_field::view::FieldView;

impl Field {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::StrokeColor => strings::STROKE_COLOR,
            Self::StrokeWidth => strings::STROKE_WIDTH,
            Self::Name => strings::NAME,
            Self::X => strings::POSITION_X,
            Self::Y => strings::POSITION_Y,
            Self::Width => strings::WIDTH,
            Self::Height => strings::HEIGHT,
            Self::Radius => strings::RADIUS,
            Self::Opacity => strings::OPACITY,
            Self::Fill => strings::FILL,
            Self::Visible => strings::VISIBLE,
            Self::Locked => strings::LOCKED,
            Self::Clips => strings::CLIPS_CONTENT,
            Self::FontFamily => strings::FONT_FAMILY,
            Self::FontSize => strings::FONT_SIZE,
            Self::FontWeight => strings::FONT_WEIGHT,
            Self::Italic => strings::ITALIC,
            Self::LineHeight => strings::LINE_HEIGHT,
            Self::LetterSpacing => strings::LETTER_SPACING,
            Self::Gap => strings::GAP,
            Self::Padding => strings::PADDING,
            Self::Variants => strings::VARIANTS,
        }
    }

    /// The label shown next to the field for this node.
    pub(crate) fn label_for(self, node: &Node) -> &'static str {
        if self == Self::Fill && matches!(node.kind, NodeKind::Text { .. }) {
            strings::TEXT_COLOR
        } else {
            self.label()
        }
    }
}

/// A press on a numeric field's label that becomes a drag adjustment once
/// the pointer travels [`inspector::SCRUB_THRESHOLD`].
#[derive(Clone, Copy)]
pub(super) struct Scrub {
    field: Field,
    target: (PageId, NodeId, Option<PrototypeStateId>),
    origin_x: f32,
    start: f64,
    percent: bool,
    active: bool,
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
        if let Some((start, percent)) = inspector::numeric_value(field, &node) {
            self.scrub = Some(Scrub {
                field,
                target: (self.page, id, self.edit_state()),
                origin_x: x,
                start,
                percent,
                active: false,
            });
        }
    }

    /// The operations the scrub stands for with the pointer at `x`.
    fn scrub_operations(
        &self,
        scrub: Scrub,
        x: f32,
        shift: bool,
        alt: bool,
    ) -> Option<Vec<Operation>> {
        let (page_id, id, state) = scrub.target;
        let delta = f64::from(x - scrub.origin_x).round();
        let value =
            inspector::adjusted_value(scrub.field, scrub.start, scrub.percent, delta, shift, alt);
        let text = inspector::numeric_text(scrub.field, value, scrub.percent);
        let page = self.session.document().page(page_id)?;
        inspector::edit_operation(page, id, state, scrub.field, &text, false).ok()
    }

    /// Follow the pointer during a scrub. Returns whether one is in progress.
    pub(super) fn scrub_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(mut scrub) = self.scrub else {
            return false;
        };
        if !event.dragging() {
            self.scrub = None;
            return false;
        }
        let x = f32::from(event.position.x);
        if !scrub.active && (x - scrub.origin_x).abs() < inspector::SCRUB_THRESHOLD {
            return true;
        }
        scrub.active = true;
        self.scrub = Some(scrub);
        let (shift, alt) = (event.modifiers.shift, event.modifiers.alt);
        // An invalid intermediate value is simply not shown.
        self.preview = self
            .scrub_operations(scrub, x, shift, alt)
            .and_then(|ops| self.session.document().transact(&ops).ok())
            .map(|(document, _)| document);
        self.redraw(cx);
        true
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
                scrub,
                f32::from(event.position.x),
                event.modifiers.shift,
                event.modifiers.alt,
            );
            if let Some(ops) = ops
                && let Err(error) = self.session.apply(&ops)
            {
                self.status = Some(strings::change_failed(&error).into());
            }
        } else if let Some((_, view)) = self.fields.iter().find(|(f, _)| *f == scrub.field) {
            window.focus(&view.read(cx).focus);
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
        let result = self
            .current_page()
            .ok_or(())
            .and_then(|page| choice.operation(page, id))
            .and_then(|op| self.session.apply(&[op]).map(|_| ()).map_err(|_| ()));
        self.status = result.err().map(|()| strings::INVALID_PROPERTY.into());
        self.redraw(cx);
    }

    /// Add or remove a frame's auto layout as one transaction.
    pub(super) fn toggle_auto_layout(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let result = self
            .current_page()
            .ok_or(())
            .and_then(|page| inspector::auto_layout_toggle(page, id))
            .and_then(|op| self.session.apply(&[op]).map(|_| ()).map_err(|_| ()));
        self.status = result.err().map(|()| strings::INVALID_PROPERTY.into());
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
        self.status = result.err().map(|()| strings::INVALID_PROPERTY.into());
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

    fn edit_state(&self) -> Option<PrototypeStateId> {
        (self.screen == Screen::Preview).then_some(self.prototype_preview.state())
    }
    fn effective_node(&self, id: NodeId) -> Option<Node> {
        inspector::effective_node(self.document().page(self.page)?, id, self.edit_state())
    }
    pub(super) fn commit_field(
        &mut self,
        id: NodeId,
        field: Field,
        value: &str,
        reset: bool,
        cx: &mut Context<Self>,
    ) {
        self.commit_target((self.page, id, self.edit_state()), field, value, reset, cx);
    }
    fn commit_target(
        &mut self,
        target: (PageId, NodeId, Option<PrototypeStateId>),
        field: Field,
        value: &str,
        reset: bool,
        cx: &mut Context<Self>,
    ) {
        let (page_id, id, state) = target;
        let result = (|| {
            let page = self.session.document().page(page_id).ok_or(())?;
            let ops = inspector::edit_operation(page, id, state, field, value, reset)?;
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
        self.status = result.err().map(|()| strings::INVALID_PROPERTY.into());
        self.redraw(cx);
    }
    pub(super) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.selection.map(|id| (self.page, id, self.edit_state()));
        if target != self.field_target {
            if let Some(previous) = self.field_target {
                let pending: Vec<_> = self
                    .fields
                    .iter()
                    .filter_map(|(field, view)| {
                        view.update(cx, |v, _| v.take_pending())
                            .map(|value| (*field, value))
                    })
                    .collect();
                for (field, value) in pending {
                    self.commit_target(previous, field, &value, false, cx);
                }
            }
            self.fields.clear();
            self.field_target = target;
        }
        let Some(id) = self.selection else {
            return;
        };
        let Some(node) = self.effective_node(id) else {
            return;
        };
        let palette = self.palette();
        for field in Field::ALL.into_iter().filter(|f| f.available(&node)) {
            if let Some((_, view)) = self.fields.iter().find(|(f, _)| *f == field) {
                view.update(cx, |v, _| v.sync(field.value(&node), palette));
            } else {
                let shell = cx.weak_entity();
                let nudge_shell = shell.clone();
                let view = cx.new(|cx| {
                    let view = FieldView::new(
                        field.value(&node),
                        palette,
                        window,
                        cx,
                        move |value, _, cx| {
                            shell
                                .update(cx, |this, cx| {
                                    if let Some(target) = target {
                                        this.commit_target(target, field, &value, false, cx);
                                    }
                                    this.effective_node(id)
                                        .map_or(value.clone(), |n| field.value(&n))
                                })
                                .unwrap_or(value)
                        },
                    );
                    if !field.is_numeric() {
                        return view;
                    }
                    view.with_nudge(move |delta, shift, _, cx| {
                        nudge_shell
                            .update(cx, |this, cx| {
                                let target = target?;
                                let node = this.effective_node(id)?;
                                let (start, percent) = inspector::numeric_value(field, &node)?;
                                let value = inspector::adjusted_value(
                                    field, start, percent, delta, shift, false,
                                );
                                let text = inspector::numeric_text(field, value, percent);
                                this.commit_target(target, field, &text, false, cx);
                                Some(field.value(&this.effective_node(id)?))
                            })
                            .ok()
                            .flatten()
                    })
                });
                self.fields.push((field, view));
            }
        }
    }
    pub(super) fn inspector(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let panel = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(palette.panel))
            .child(section_title(strings::PROPERTIES, palette));
        let Some(node) = self.selection.and_then(|id| self.effective_node(id)) else {
            return panel.child(
                muted(strings::NOTHING_SELECTED, palette)
                    .px(px(metrics::SPACE_M))
                    .py(px(metrics::SPACE_S)),
            );
        };
        let id = node.id;
        let overrides = self.edit_state().and_then(|state| {
            self.current_page()?
                .prototype
                .state(state)?
                .overrides
                .iter()
                .find(|o| o.node == id)
                .cloned()
        });
        let overridden = |field: Field| {
            overrides.as_ref().is_some_and(|o| match field {
                Field::X | Field::Y | Field::Width | Field::Height => o.bounds.is_some(),
                Field::Fill => o.fill.is_some(),
                Field::Opacity => o.opacity.is_some(),
                _ => false,
            })
        };
        let row = |label: &'static str, value: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_S))
                .px(px(metrics::SPACE_M))
                .py(px(metrics::SPACE_XS))
                .child(
                    div()
                        .flex_none()
                        .w(px(metrics::LABEL_WIDTH))
                        .text_color(rgb(palette.text_muted))
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(value))
                .into_any_element()
        };
        let mut rows = vec![row(
            strings::KIND,
            div()
                .child(strings::kind_label(&node.kind))
                .into_any_element(),
        )];
        for (field, view) in self.fields.iter().filter(|(f, _)| f.available(&node)) {
            let field = *field;
            let enabled = field.editable_on(&node);
            let value = if field.is_toggle() {
                let yes = field.value(&node) == "true";
                command(
                    ("property", field as u64),
                    if yes { Icon::ToggleOn } else { Icon::ToggleOff },
                    if yes { strings::YES } else { strings::NO },
                    enabled,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.commit_field(id, field, if yes { "false" } else { "true" }, false, cx)
                    }),
                )
            } else if !enabled {
                muted(field.value(&node), palette).into_any_element()
            } else if matches!(field, Field::Fill | Field::StrokeColor) {
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .when_some(
                        if field == Field::Fill {
                            node.fill
                        } else {
                            node.stroke.map(|s| s.color)
                        },
                        |this, color| {
                            this.child(
                                div()
                                    .flex_none()
                                    .size(px(metrics::SWATCH))
                                    .rounded(px(metrics::SPACE_XS))
                                    .border_1()
                                    .border_color(rgb(palette.border))
                                    .bg(rgb((u32::from(color.r) << 16)
                                        | (u32::from(color.g) << 8)
                                        | u32::from(color.b))),
                            )
                        },
                    )
                    .child(div().flex_1().min_w_0().child(view.clone()))
                    .child({
                        let clear = if field == Field::Fill {
                            node.fill.is_some()
                        } else {
                            node.stroke.is_some()
                        };
                        command(
                            ("paint-toggle", field as u64),
                            if clear { Icon::FillNone } else { Icon::FillAdd },
                            if clear {
                                if field == Field::Fill {
                                    strings::NO_FILL
                                } else {
                                    strings::REMOVE_STROKE
                                }
                            } else {
                                if field == Field::Fill {
                                    strings::ADD_FILL
                                } else {
                                    strings::ADD_STROKE
                                }
                            },
                            true,
                            palette,
                            cx.listener(move |this, _, _, cx| {
                                this.commit_field(
                                    id,
                                    field,
                                    if clear {
                                        ""
                                    } else if field == Field::Fill {
                                        inspector::DEFAULT_FILL
                                    } else {
                                        inspector::DEFAULT_STROKE_HEX
                                    },
                                    false,
                                    cx,
                                )
                            }),
                        )
                    })
                    .into_any_element()
            } else if field == Field::FontFamily {
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::SPACE_XS))
                    .child(div().flex_1().min_w_0().child(view.clone()))
                    .child(
                        icon_button(
                            "font-catalog",
                            Icon::FontCatalog,
                            strings::FONT_CATALOG,
                            palette,
                            self.font_picker.is_some(),
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.toggle_font_picker(window, cx)),
                        ),
                    )
                    .into_any_element()
            } else {
                view.clone().into_any_element()
            };
            let value = if field.overridable() && overridden(field) {
                let shown = field.value(&node);
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::SPACE_XS))
                    .child(div().flex_1().min_w_0().child(value))
                    .child(command(
                        ("reset-property", field as u64),
                        Icon::Reset,
                        strings::RESET_OVERRIDE,
                        enabled,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            this.commit_field(id, field, &shown, true, cx)
                        }),
                    ))
                    .into_any_element()
            } else {
                value
            };
            if field.is_numeric() && enabled {
                // Dragging the label right increases the value, left
                // decreases it.
                let label = div()
                    .id(("scrub", field as u64))
                    .flex_none()
                    .w(px(metrics::LABEL_WIDTH))
                    .text_color(rgb(palette.text_muted))
                    .cursor(gpui::CursorStyle::ResizeLeftRight)
                    .hover(|style| style.text_color(rgb(palette.text)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.scrub_start(field, f32::from(event.position.x));
                        }),
                    )
                    .child(field.label_for(&node));
                rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(metrics::SPACE_S))
                        .px(px(metrics::SPACE_M))
                        .py(px(metrics::SPACE_XS))
                        .child(label)
                        .child(div().flex_1().min_w_0().child(value))
                        .into_any_element(),
                );
            } else {
                rows.push(row(field.label_for(&node), value));
            }
            if field == Field::FontFamily
                && let NodeKind::Text { style, .. } = &node.kind
                && !self.font_installed(&style.family)
            {
                rows.push(row(
                    "",
                    muted(strings::FONT_NOT_INSTALLED, palette).into_any_element(),
                ));
            }
            if field == Field::FontFamily
                && enabled
                && let Some(panel) = self.font_picker_panel(id, palette, cx)
            {
                rows.push(panel);
            }
        }
        let parent = self
            .current_page()
            .and_then(|p| inspector::parent_of(p, id))
            .cloned();
        if matches!(node.kind, NodeKind::Frame { .. }) && !inspector::is_copy(&node) {
            let on = node.layout.auto.is_some();
            let toggle = icon_button(
                "auto-layout",
                Icon::AutoLayout,
                if on {
                    strings::REMOVE_AUTO_LAYOUT
                } else {
                    strings::ADD_AUTO_LAYOUT
                },
                palette,
                on,
            );
            rows.push(row(
                strings::AUTO_LAYOUT,
                if node.locked {
                    toggle.opacity(0.4).into_any_element()
                } else {
                    toggle
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.toggle_auto_layout(id, cx)),
                        )
                        .into_any_element()
                },
            ));
        }
        for (label, group) in [
            (strings::TEXT_ALIGN, &inspector::Choice::ALIGNS[..]),
            (strings::TEXT_BOX, &inspector::Choice::SIZINGS[..]),
            (strings::IMAGE_SCALE, &inspector::Choice::SCALES[..]),
            (
                strings::LAYOUT_DIRECTION,
                &inspector::Choice::DIRECTIONS[..],
            ),
            (strings::LAYOUT_ALIGN, &inspector::Choice::CROSS_ALIGNS[..]),
            (strings::LAYOUT_JUSTIFY, &inspector::Choice::JUSTIFIES[..]),
            (strings::LAYOUT_WIDTH, &inspector::Choice::WIDTHS[..]),
            (strings::LAYOUT_HEIGHT, &inspector::Choice::HEIGHTS[..]),
            (strings::LAYOUT_POSITION, &inspector::Choice::POSITIONS[..]),
            (strings::CONSTRAINT_H, &inspector::Choice::HORIZONTALS[..]),
            (strings::CONSTRAINT_V, &inspector::Choice::VERTICALS[..]),
        ] {
            let shown: Vec<_> = group
                .iter()
                .copied()
                .filter(|c| c.available_in(&node, parent.as_ref()))
                .collect();
            // A single option is no choice.
            if shown.len() < 2 && !matches!(group.first(), Some(inspector::Choice::Scale(_))) {
                continue;
            }
            if shown.is_empty() {
                continue;
            }
            let mut buttons = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(metrics::SPACE_XS));
            for (index, choice) in shown.iter().copied().enumerate() {
                let button = match choice.icon() {
                    Some(icon) => icon_button(
                        (label, index as u64),
                        icon,
                        strings::choice_label(choice),
                        palette,
                        choice.active(&node),
                    ),
                    None => button(
                        (label, index as u64),
                        strings::choice_label(choice),
                        palette,
                        choice.active(&node),
                    ),
                };
                buttons = buttons.child(if node.locked {
                    button.opacity(0.4).into_any_element()
                } else {
                    button
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.apply_choice(id, choice, cx)),
                        )
                        .into_any_element()
                });
            }
            if group == &inspector::Choice::SCALES[..] {
                buttons = buttons.child(command(
                    "original-size",
                    Icon::OriginalSize,
                    strings::ORIGINAL_SIZE,
                    !node.locked,
                    palette,
                    cx.listener(move |this, _, _, cx| this.restore_original_size(id, cx)),
                ));
            }
            rows.push(row(label, buttons.into_any_element()));
        }
        rows.extend(self.style_rows(&node, palette, cx));
        rows.extend(self.component_rows(&node, parent.as_ref(), palette, cx));
        if matches!(node.kind, NodeKind::Rectangle { .. } | NodeKind::Ellipse) {
            rows.push(command(
                "convert-path",
                Icon::Pen,
                strings::CONVERT_PATH,
                !node.locked && !inspector::is_copy(&node),
                palette,
                cx.listener(move |this, _, _, cx| {
                    if let Err(error) = this.session.apply(&[Operation::ConvertToPath {
                        page: this.page,
                        node: id,
                    }]) {
                        this.status = Some(strings::change_failed(&error).into());
                    }
                    this.redraw(cx);
                }),
            ));
        }
        if let NodeKind::Text { content, .. } = &node.kind {
            rows.push(row(
                strings::CONTENT,
                div().child(content.clone()).into_any_element(),
            ));
        }
        panel.child(
            div()
                .id("inspector-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows),
        )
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
                    strings::HIDE_LAYER
                } else {
                    strings::SHOW_LAYER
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
                    strings::UNLOCK_LAYER
                } else {
                    strings::LOCK_LAYER
                },
                "layer-locked",
            ),
        };
        let color = if selected {
            palette.selected_text
        } else {
            palette.text
        };
        // The resting state of both toggles (visible, unlocked) is faint.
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
            .when(resting, |this| this.opacity(0.4))
            .tooltip(tooltip(label, palette))
            .when(enabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(rgb(hover)).opacity(1.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.commit_field(id, field, &(!on).to_string(), false, cx);
                    }))
            })
            .child(icon_image(icon, color))
            .into_any_element()
    }

    /// Raise and lower commands for the selected layer, shown in the layers
    /// header.
    pub(super) fn layer_order_controls(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let selected = self
            .shown_selection()
            .and_then(|id| self.current_page()?.node(id).map(|n| (id, n.locked)));
        let mut controls = div().flex().flex_none().pr(px(metrics::SPACE_XS));
        for (raise, icon, label) in [
            (true, Icon::ArrowUp, strings::RAISE_LAYER),
            (false, Icon::ArrowDown, strings::LOWER_LAYER),
        ] {
            let target = selected.filter(|(_, locked)| !locked).and_then(|(id, _)| {
                let index = inspector::reorder(&self.current_page()?.nodes, id, raise)?;
                Some((id, index))
            });
            controls = controls.child(command(
                label,
                icon,
                label,
                target.is_some(),
                palette,
                cx.listener(move |this, _, _, cx| {
                    if let Some((node, index)) = target {
                        let _ = this.session.apply(&[Operation::ReorderNode {
                            page: this.page,
                            node,
                            index,
                        }]);
                        this.redraw(cx);
                    }
                }),
            ));
        }
        controls
    }
}
