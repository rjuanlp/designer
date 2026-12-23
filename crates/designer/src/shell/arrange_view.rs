//! The inspector section that lines up and spaces the selected layers.
use super::pieces::Section;
use super::*;
use crate::arrange::{self, Align, Axis};
use crate::text_field::view::FieldView;
use designer_engine::preferences::PanelKind;
use std::collections::HashSet;

/// Room between layers until the user chooses another.
pub(super) const DEFAULT_GAP: f64 = 16.0;
/// With more layers, finding out how they are arranged on each frame would
/// slow the interface down.
const MOST_MEASURED: usize = 64;
/// Largest room between layers.
const MAX_GAP: f64 = 100_000.0;

impl Shell {
    fn arranged(&self) -> HashSet<NodeId> {
        self.selected_nodes().into_iter().collect()
    }

    /// Whether the selection could be arranged now.
    fn can_arrange(&self) -> bool {
        self.selection.is_some()
            && self.screen.edits()
            && !self.showing_moment()
            && !self.editing_text()
    }

    fn arrange(
        &mut self,
        operations: impl FnOnce(&Page, &HashSet<NodeId>) -> Vec<Operation>,
        cx: &mut Context<Self>,
    ) {
        let chosen = self.arranged();
        let operations = match self.session.document().page(self.page) {
            Some(page) => operations(page, &chosen),
            None => return,
        };
        self.apply_edit(&operations, cx);
    }

    /// The room to show: the one the layers have, or the one they would get.
    fn shown_gap(&self) -> f64 {
        let chosen = self.arranged();
        let current = self
            .current_page()
            .filter(|_| chosen.len() <= MOST_MEASURED)
            .and_then(|page| arrange::current(page, &chosen));
        match current {
            Some((_, Some(gap))) => gap,
            _ => self.arrange_gap,
        }
    }

    /// Change the room between the layers, moving them if they already are
    /// in a row or a column.
    fn commit_gap(&mut self, text: &str, cx: &mut Context<Self>) -> String {
        let gap = text.trim().replace(',', ".").parse::<f64>().ok();
        match gap.filter(|gap| gap.is_finite() && gap.abs() <= MAX_GAP) {
            Some(gap) => {
                self.arrange_gap = gap;
                self.arrange(
                    |page, chosen| match arrange::current(page, chosen) {
                        Some((axis, _)) => arrange::line_up(page, chosen, axis, gap),
                        None => Vec::new(),
                    },
                    cx,
                );
            }
            None => {
                self.status = Some(strings::invalid_property().into());
                cx.notify();
            }
        }
        crate::inspector::number(self.shown_gap())
    }

    pub(super) fn sync_arrange_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_arrange() || !self.many_selected() {
            self.arrange_field = None;
            return;
        }
        let palette = self.palette();
        let value = crate::inspector::number(self.shown_gap());
        if let Some(view) = &self.arrange_field {
            view.update(cx, |view, _| view.sync(value, palette));
            return;
        }
        let shell = cx.weak_entity();
        let nudged = shell.clone();
        self.arrange_field = Some(cx.new(|cx| {
            FieldView::new(value, palette, window, cx, move |text, _, cx| {
                shell
                    .update(cx, |this, cx| this.commit_gap(&text, cx))
                    .unwrap_or(text)
            })
            .with_nudge(move |delta, shift, _, cx| {
                nudged
                    .update(cx, |this, cx| {
                        let step = if shift { 10.0 } else { 1.0 };
                        let gap = this.shown_gap() + delta * step;
                        this.commit_gap(&crate::inspector::number(gap), cx)
                    })
                    .ok()
            })
            .with_inset(metrics::SPACE_S)
        }));
    }

    /// The same as [`Self::arrange_section`] in a narrower panel, where what
    /// cannot be used now is dimmed.
    pub(super) fn arrange_panel(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let chosen = self.arranged();
        let page = self.current_page();
        let can = self.can_arrange()
            && page.is_some_and(|page| {
                chosen.len() > MOST_MEASURED || arrange::can_align(page, &chosen)
            });
        let row = |buttons: Vec<AnyElement>| {
            div()
                .flex()
                .justify_between()
                .children(buttons)
                .into_any_element()
        };
        let align = |to, icon, label, cx: &mut Context<Self>| {
            let act = cx.listener(move |this: &mut Self, _: &designer_ui::ClickEvent, _, cx| {
                this.arrange(|page, chosen| arrange::align(page, chosen, to), cx);
            });
            command((label, 1_u64), icon, label, can, palette, act)
        };
        let spread = |axis, icon, label, cx: &mut Context<Self>| {
            let act = cx.listener(move |this: &mut Self, _: &designer_ui::ClickEvent, _, cx| {
                this.arrange(|page, chosen| arrange::spread(page, chosen, axis), cx);
            });
            let can = can && chosen.len() > 2;
            command((label, 1_u64), icon, label, can, palette, act)
        };
        let line = |axis, icon, label, cx: &mut Context<Self>| {
            let act = cx.listener(move |this: &mut Self, _: &designer_ui::ClickEvent, _, cx| {
                let gap = this.arrange_gap;
                this.arrange(|page, chosen| arrange::line_up(page, chosen, axis, gap), cx);
            });
            let can = can && chosen.len() > 1;
            command((label, 1_u64), icon, label, can, palette, act)
        };
        let gap = match &self.arrange_field {
            Some(field) if can => div()
                .id("arrange-gap-panel")
                .w(px(72.0))
                .tooltip(tooltip(strings::arrange_gap_hint(), palette))
                .child(field.clone())
                .into_any_element(),
            _ => div().w(px(72.0)).into_any_element(),
        };
        vec![
            row(vec![
                align(Align::Left, Icon::LayersLeft, strings::align_left(), cx),
                align(
                    Align::CenterX,
                    Icon::LayersCenterX,
                    strings::align_center_x(),
                    cx,
                ),
                align(Align::Right, Icon::LayersRight, strings::align_right(), cx),
                spread(Axis::Row, Icon::SpreadX, strings::spread_x(), cx),
            ]),
            row(vec![
                align(Align::Top, Icon::LayersTop, strings::align_top(), cx),
                align(
                    Align::CenterY,
                    Icon::LayersCenterY,
                    strings::align_center_y(),
                    cx,
                ),
                align(
                    Align::Bottom,
                    Icon::LayersBottom,
                    strings::align_bottom(),
                    cx,
                ),
                spread(Axis::Column, Icon::SpreadY, strings::spread_y(), cx),
            ]),
            row(vec![
                line(Axis::Row, Icon::LineRow, strings::line_up_row(), cx),
                line(
                    Axis::Column,
                    Icon::LineColumn,
                    strings::line_up_column(),
                    cx,
                ),
                gap,
            ]),
        ]
    }

    /// Aligning, lining up and spacing the selected layers.
    pub(super) fn arrange_section(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Section> {
        if !self.can_arrange() {
            return None;
        }
        let page = self.current_page()?;
        let chosen = self.arranged();
        let many = chosen.len() > 1;
        if chosen.len() <= MOST_MEASURED && !arrange::can_align(page, &chosen) {
            return None;
        }
        let row = || div().flex().items_center().gap(px(2.0));
        let aligns = [
            (Align::Left, Icon::LayersLeft, strings::align_left()),
            (
                Align::CenterX,
                Icon::LayersCenterX,
                strings::align_center_x(),
            ),
            (Align::Right, Icon::LayersRight, strings::align_right()),
            (Align::Top, Icon::LayersTop, strings::align_top()),
            (
                Align::CenterY,
                Icon::LayersCenterY,
                strings::align_center_y(),
            ),
            (Align::Bottom, Icon::LayersBottom, strings::align_bottom()),
        ];
        let aligns = row()
            .justify_between()
            .children(aligns.map(|(to, icon, label)| {
                command(
                    label,
                    icon,
                    label,
                    true,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.arrange(|page, chosen| arrange::align(page, chosen, to), cx);
                    }),
                )
            }));
        let mut rows = vec![aligns.into_any_element()];
        if many {
            let lines = [
                (Axis::Row, Icon::LineRow, strings::line_up_row()),
                (Axis::Column, Icon::LineColumn, strings::line_up_column()),
            ]
            .map(|(axis, icon, label)| {
                command(
                    label,
                    icon,
                    label,
                    true,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        let gap = this.arrange_gap;
                        this.arrange(|page, chosen| arrange::line_up(page, chosen, axis, gap), cx);
                    }),
                )
            });
            let spreads = [
                (Axis::Row, Icon::SpreadX, strings::spread_x()),
                (Axis::Column, Icon::SpreadY, strings::spread_y()),
            ]
            .map(|(axis, icon, label)| {
                command(
                    label,
                    icon,
                    label,
                    chosen.len() > 2,
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        this.arrange(|page, chosen| arrange::spread(page, chosen, axis), cx);
                    }),
                )
            });
            rows.push(
                row()
                    .justify_between()
                    .children(lines)
                    .children(spreads)
                    .into_any_element(),
            );
            rows.extend(self.arrange_field.as_ref().map(|field| {
                div()
                    .id("arrange-gap")
                    .flex()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .tooltip(tooltip(strings::arrange_gap_hint(), palette))
                    .child(
                        muted(strings::arrange_gap(), palette)
                            .flex_1()
                            .text_size(px(metrics::TEXT_S)),
                    )
                    .child(div().w(px(84.0)).child(field.clone()))
                    .into_any_element()
            }));
        }
        Some(Section {
            kind: PanelKind::Align,
            title: strings::arrange().into(),
            action: None,
            rows,
        })
    }
}
