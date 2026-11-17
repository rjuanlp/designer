//! Timeline controls share the same transactions and history as canvas edits.

use designer_core::{Animation, Easing, MAX_DURATION_MS, Property, Sequence, SequenceId};

use super::*;
use crate::easing_editor as curve;
use crate::timeline::Channel;

pub(super) type EasingTarget = (PageId, Option<NodeId>, Channel, Option<SequenceId>, u32);

const DURATION_STEP_MS: u32 = 500;

fn row() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(metrics::SPACE_XS))
}

fn morph_operation(
    page: PageId,
    node: NodeId,
    sequence: Option<SequenceId>,
    time_ms: u32,
    path: designer_core::PathData,
    easing: Easing,
) -> Operation {
    match sequence {
        Some(sequence) => Operation::SetSequenceMorphKeyframe {
            page,
            sequence,
            node,
            time_ms,
            path,
            easing,
        },
        None => Operation::SetMorphKeyframe {
            page,
            node,
            time_ms,
            path,
            easing,
        },
    }
}
fn append_sequence_rows(
    sequences: &[Sequence],
    depth: usize,
    rows: &mut Vec<(SequenceId, String, usize)>,
) {
    for sequence in sequences {
        rows.push((sequence.id, sequence.name.clone(), depth));
        append_sequence_rows(&sequence.children, depth + 1, rows);
    }
}

fn sequence_has_tracks(sequences: &[Sequence]) -> bool {
    sequences.iter().any(|sequence| {
        !sequence.tracks.is_empty()
            || !sequence.morph_tracks.is_empty()
            || sequence_has_tracks(&sequence.children)
    })
}

pub(super) fn has_tracks(animation: &Animation) -> bool {
    !animation.tracks.is_empty()
        || !animation.morph_tracks.is_empty()
        || sequence_has_tracks(&animation.sequences)
}

fn smaller_duration(duration: u32) -> u32 {
    duration.saturating_sub(DURATION_STEP_MS).max(1)
}

fn larger_duration(duration: u32, maximum: u32) -> u32 {
    duration.saturating_add(DURATION_STEP_MS).min(maximum)
}

impl Shell {
    pub(super) fn timeline_accessibility(
        &mut self,
        request: &ActionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let id = request.target_node.0;
        if (6020..6024).contains(&id) {
            let index = (id - 6020) as usize;
            if request.action == A11yAction::Focus {
                if let Some(field) = self.easing_fields.get(index) {
                    window.focus(&field.read(cx).focus);
                }
            } else if let Some(accesskit::ActionData::Value(value)) = &request.data {
                if let Some(easing) = curve::parse(self.current_easing(), index, value) {
                    self.commit_easing(easing, cx);
                } else {
                    self.status = Some(strings::INVALID_PROPERTY.into());
                    cx.notify();
                }
            }
            return true;
        }
        if request.action != A11yAction::Click {
            return false;
        }
        match id {
            6000..=6004 => {
                self.animation.channel = Channel::Property(Property::ALL[(id - 6000) as usize]);
                self.redraw(cx);
            }
            6005 => {
                self.animation.channel = Channel::Shape;
                self.redraw(cx);
            }
            6010 => self.write_key(0.0, false, cx),
            6011 => self.remove_channel_key(cx),
            6012 => self.commit_easing(self.current_easing().next(), cx),
            _ => return false,
        }
        true
    }

    fn remove_channel_key(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.current_page() else {
            return;
        };
        let Some(node) = self.selection else {
            return;
        };
        if page.node(node).is_none_or(|n| n.locked) {
            return;
        }
        let sequence = self.animation.active_sequence;
        let (offset, duration) = sequence
            .and_then(|id| page.animation.sequence_timing(id))
            .map_or((0, page.animation.duration_ms), |(o, d, _)| (o, d));
        let time_ms = self.animation.time_ms.saturating_sub(offset).min(duration);
        let operation = match (self.animation.channel, sequence) {
            (Channel::Shape, Some(sequence)) => Operation::RemoveSequenceMorphKeyframe {
                page: self.page,
                sequence,
                node,
                time_ms,
            },
            (Channel::Shape, None) => Operation::RemoveMorphKeyframe {
                page: self.page,
                node,
                time_ms,
            },
            (Channel::Property(property), Some(sequence)) => Operation::RemoveSequenceKeyframe {
                page: self.page,
                sequence,
                node,
                property,
                time_ms,
            },
            (Channel::Property(property), None) => Operation::RemoveKeyframe {
                page: self.page,
                node,
                property,
                time_ms,
            },
        };
        self.animation_command(operation, cx);
    }
    pub(super) fn current_easing(&self) -> Easing {
        let Some(page) = self.current_page() else {
            return self.animation.easing;
        };
        let Some(id) = self.selection else {
            return self.animation.easing;
        };
        let seq = self
            .animation
            .active_sequence
            .and_then(|id| page.animation.sequence(id));
        let (offset, duration) = self
            .animation
            .active_sequence
            .and_then(|id| page.animation.sequence_timing(id))
            .map_or((0, page.animation.duration_ms), |(o, d, _)| (o, d));
        let time = self.animation.time_ms.saturating_sub(offset).min(duration);
        if self.animation.channel == Channel::Shape {
            let track = seq.map_or_else(
                || page.animation.morph_tracks.iter().find(|t| t.node == id),
                |s| s.morph_tracks.iter().find(|t| t.node == id),
            );
            track
                .and_then(|t| t.keys.iter().find(|k| k.time_ms == time))
                .map_or(self.animation.easing, |k| k.easing)
        } else {
            let property = self.animation.channel.property();
            let track = seq.map_or_else(
                || page.animation.track(id, property),
                |s| s.track(id, property),
            );
            track
                .and_then(|t| t.keys.iter().find(|k| k.time_ms == time))
                .map_or(self.animation.easing, |k| k.easing)
        }
    }

    fn commit_easing(&mut self, easing: Easing, cx: &mut Context<Self>) {
        let Some(page) = self.current_page() else {
            return;
        };
        let Some(id) = self.selection else {
            return;
        };
        if page.node(id).is_none_or(|n| n.locked) {
            return;
        }
        let sequence = self.animation.active_sequence;
        let seq = sequence.and_then(|id| page.animation.sequence(id));
        let (offset, duration) = sequence
            .and_then(|id| page.animation.sequence_timing(id))
            .map_or((0, page.animation.duration_ms), |(o, d, _)| (o, d));
        let time_ms = self.animation.time_ms.saturating_sub(offset).min(duration);
        let operation = if self.animation.channel == Channel::Shape {
            seq.map_or_else(
                || page.animation.morph_tracks.iter().find(|t| t.node == id),
                |s| s.morph_tracks.iter().find(|t| t.node == id),
            )
            .and_then(|t| t.keys.iter().find(|k| k.time_ms == time_ms))
            .map(|k| morph_operation(self.page, id, sequence, time_ms, k.path.clone(), easing))
        } else {
            let property = self.animation.channel.property();
            seq.map_or_else(
                || page.animation.track(id, property),
                |s| s.track(id, property),
            )
            .and_then(|t| t.keys.iter().find(|k| k.time_ms == time_ms))
            .map(|k| match sequence {
                Some(sequence) => Operation::SetSequenceKeyframe {
                    page: self.page,
                    sequence,
                    node: id,
                    property,
                    time_ms,
                    value: k.value,
                    easing,
                },
                None => Operation::SetKeyframe {
                    page: self.page,
                    node: id,
                    property,
                    time_ms,
                    value: k.value,
                    easing,
                },
            })
        };
        self.animation.easing = easing;
        if let Some(op) = operation {
            self.animation_command(op, cx);
        } else {
            self.redraw(cx);
        }
    }

    pub(super) fn sync_easing_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = (
            self.page,
            self.selection,
            self.animation.channel,
            self.animation.active_sequence,
            self.animation.time_ms,
        );
        if self.easing_target != Some(target) {
            self.easing_fields.clear();
            self.easing_target = Some(target);
        }
        let easing = self.current_easing();
        let Some(values) = curve::values(easing) else {
            self.easing_fields.clear();
            return;
        };
        let palette = self.palette();
        for (index, value) in values.into_iter().enumerate() {
            if let Some(field) = self.easing_fields.get(index) {
                field.update(cx, |v, _| v.sync(value.to_string(), palette));
            } else {
                let shell = cx.weak_entity();
                let target = (
                    self.page,
                    self.selection,
                    self.animation.channel,
                    self.animation.active_sequence,
                    self.animation.time_ms,
                );
                self.easing_fields.push(cx.new(|cx| {
                    crate::text_field::view::FieldView::new(
                        value.to_string(),
                        palette,
                        window,
                        cx,
                        move |value, _, cx| {
                            shell
                                .update(cx, |this, cx| {
                                    if target
                                        != (
                                            this.page,
                                            this.selection,
                                            this.animation.channel,
                                            this.animation.active_sequence,
                                            this.animation.time_ms,
                                        )
                                    {
                                        return value.clone();
                                    }
                                    let easing = this.current_easing();
                                    if let Some(next) = curve::parse(easing, index, &value) {
                                        this.commit_easing(next, cx);
                                    } else {
                                        this.status = Some(strings::INVALID_PROPERTY.into());
                                        cx.notify();
                                    }
                                    curve::values(this.current_easing())
                                        .map_or(String::new(), |v| v[index].to_string())
                                })
                                .unwrap_or(value)
                        },
                    )
                }));
            }
        }
    }

    fn curve_editor(
        &self,
        easing: Easing,
        editable: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut dots = Vec::new();
        let mut dot = |x: f64, y: f64, size: f32, color: u32| {
            dots.push(
                div()
                    .absolute()
                    .left(px(x as f32 - size / 2.0))
                    .top(px(y as f32 - size / 2.0))
                    .size(px(size))
                    .rounded(px(size / 2.0))
                    .bg(rgb(color)),
            );
        };
        for i in 0..=120 {
            let t = f64::from(i) / 120.0;
            let (x, y) = curve::plot(t, easing.progress(t));
            dot(x, y, 2.0, palette.selected);
        }
        if let Some(v) = curve::values(easing) {
            for (i, start) in [(0, (0.0, 0.0)), (2, (1.0, 1.0))] {
                let a = curve::plot(start.0, start.1);
                let b = curve::plot(v[i], v[i + 1]);
                for n in 0..=40 {
                    let t = f64::from(n) / 40.0;
                    dot(
                        a.0 + (b.0 - a.0) * t,
                        a.1 + (b.1 - a.1) * t,
                        1.0,
                        palette.border,
                    );
                }
                dot(b.0, b.1, 9.0, palette.selected);
            }
        } else {
            for n in 0..=60 {
                let (x, y) = curve::plot(1.0, f64::from(n) / 60.0);
                dot(x, y, 2.0, palette.selected);
            }
        }
        // The canvas records the plot's window origin for pointer hit testing.
        let origin = std::rc::Rc::new(std::cell::Cell::new(gpui::point(px(0.0), px(0.0))));
        let paint_origin = origin.clone();
        let plot = div()
            .id("easing-plot")
            .relative()
            .flex_none()
            .size(px(curve::OUTER as f32))
            .bg(rgb(palette.app))
            .child(
                canvas(
                    move |bounds, _, _| {
                        paint_origin.set(bounds.origin);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(dots)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if !editable {
                        return;
                    }
                    let p = event.position - origin.get();
                    if let Some(handle) =
                        curve::hit(easing, f64::from(f32::from(p.x)), f64::from(f32::from(p.y)))
                    {
                        this.animation.pause();
                        this.easing_draft = Some((handle, easing, origin.get()));
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((handle, easing, origin)) = this.easing_draft {
                    let p = event.position - origin;
                    if let Some(easing) = curve::drag(
                        easing,
                        handle,
                        f64::from(f32::from(p.x)),
                        f64::from(f32::from(p.y)),
                    ) {
                        this.easing_draft = Some((handle, easing, origin));
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some((_, easing, _)) = this.easing_draft.take() {
                        this.commit_easing(easing, cx);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some((_, easing, _)) = this.easing_draft.take() {
                        this.commit_easing(easing, cx);
                    }
                }),
            );
        div().flex().gap(px(8.0)).child(plot).child(
            div()
                .flex()
                .flex_col()
                .when(easing == Easing::Constant, |d| {
                    d.child(muted(strings::CONSTANT_HINT, palette))
                })
                .when(editable && easing != Easing::Constant, |d| {
                    d.children(self.easing_fields.iter().enumerate().map(|(i, field)| {
                        row()
                            .child(muted(strings::EASING_FIELDS[i], palette))
                            .child(div().w(px(64.0)).child(field.clone()))
                    }))
                }),
        )
    }
    pub(super) fn seek_animation(&mut self, time: u32, cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        self.animation.seek(time, page.animation.duration_ms);
        self.refresh_path_edit();
        self.drag = None;
        self.preview = None;
        self.redraw(cx);
    }

    fn animation_command(&mut self, operation: Operation, cx: &mut Context<Self>) -> bool {
        self.animation.pause();
        let result = self.session.apply(&[operation]);
        let succeeded = result.is_ok();
        self.status = result
            .err()
            .map(|error| strings::change_failed(&error).into());
        self.settle(cx);
        succeeded
    }

    fn add_sequence(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let parent = self.animation.active_sequence;
        let (parent_offset, parent_duration) = parent
            .and_then(|id| {
                page.animation
                    .sequence_timing(id)
                    .map(|(offset, duration, _)| (offset, duration))
            })
            .unwrap_or((0, page.animation.duration_ms));
        let offset_ms = self
            .animation
            .time_ms
            .saturating_sub(parent_offset)
            .min(parent_duration);
        let duration_ms = parent_duration.saturating_sub(offset_ms).min(1000);
        let Some(sequence) = page.animation.next_sequence_id() else {
            return;
        };
        if duration_ms == 0 {
            return;
        }
        let operation = Operation::AddSequence {
            page: self.page,
            parent,
            sequence,
            name: format!("Secuencia {}", sequence.0),
            offset_ms,
            duration_ms,
        };
        if self.animation_command(operation, cx) {
            self.animation.active_sequence = Some(sequence);
            self.redraw(cx);
        }
    }

    fn remove_sequence(&mut self, cx: &mut Context<Self>) {
        let Some(sequence) = self.animation.active_sequence else {
            return;
        };
        if self.animation_command(
            Operation::RemoveSequence {
                page: self.page,
                sequence,
            },
            cx,
        ) {
            self.animation.active_sequence = None;
            self.redraw(cx);
        }
    }

    fn write_key(&mut self, delta: f64, change_easing: bool, cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let Some(id) = self.selection else {
            return;
        };
        let evaluated = page.at_time(self.animation.time_ms);
        let Some(node) = evaluated.node(id) else {
            return;
        };
        if node.locked {
            return;
        }
        let property = self.animation.channel.property();
        let time_ms = match self.animation.active_sequence {
            Some(sequence) => {
                let Some((offset, duration, _)) = page.animation.sequence_timing(sequence) else {
                    return;
                };
                self.animation.time_ms.saturating_sub(offset).min(duration)
            }
            None => self.animation.time_ms.min(page.animation.duration_ms),
        };
        if self.animation.channel == Channel::Shape {
            let track = match self.animation.active_sequence {
                Some(sequence) => page
                    .animation
                    .sequence(sequence)
                    .and_then(|s| s.morph_tracks.iter().find(|t| t.node == id)),
                None => page.animation.morph_tracks.iter().find(|t| t.node == id),
            };
            let existing = track.and_then(|t| t.keys.iter().find(|k| k.time_ms == time_ms));
            let easing = existing.map_or(self.animation.easing, |k| k.easing);
            let easing = if change_easing { easing.next() } else { easing };
            self.animation.easing = easing;
            if change_easing && existing.is_none() {
                self.redraw(cx);
                return;
            }
            let NodeKind::Path { path } = &node.kind else {
                return;
            };
            let path = if change_easing {
                existing.map_or(path, |k| &k.path)
            } else {
                path
            }
            .clone();
            let operation = morph_operation(
                self.page,
                id,
                self.animation.active_sequence,
                time_ms,
                path,
                easing,
            );
            self.animation.preview = true;
            self.animation_command(operation, cx);
            return;
        }
        let track = match self.animation.active_sequence {
            Some(sequence) => page
                .animation
                .sequence(sequence)
                .and_then(|sequence| sequence.track(id, property)),
            None => page.animation.track(id, property),
        };
        let existing = track.and_then(|track| track.keys.iter().find(|key| key.time_ms == time_ms));
        let mut easing = existing.map_or(self.animation.easing, |key| key.easing);
        if change_easing {
            easing = easing.next();
        }
        self.animation.easing = easing;
        if change_easing && existing.is_none() {
            self.redraw(cx);
            return;
        }
        let value = existing
            .filter(|_| change_easing)
            .map_or_else(|| crate::timeline::value(node, property), |k| k.value)
            + delta;
        let value = match property {
            Property::Opacity => value.clamp(0.0, 1.0),
            Property::Width | Property::Height => value.max(0.0),
            _ => value,
        };
        self.animation.preview = true;
        let operation = if let Some(sequence) = self.animation.active_sequence {
            Operation::SetSequenceKeyframe {
                page: self.page,
                sequence,
                node: id,
                property,
                time_ms,
                value,
                easing,
            }
        } else {
            Operation::SetKeyframe {
                page: self.page,
                node: id,
                property,
                time_ms,
                value,
                easing,
            }
        };
        self.animation_command(operation, cx);
    }

    pub(super) fn timeline_editor(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(page) = self.session.document().page(self.page) else {
            return div().id("timeline-editor");
        };
        let global_time = self.animation.time_ms.min(page.animation.duration_ms);
        let active_sequence = self
            .animation
            .active_sequence
            .filter(|id| page.animation.sequence(*id).is_some());
        let sequence = active_sequence.and_then(|id| page.animation.sequence(id));
        let timing = active_sequence.and_then(|id| page.animation.sequence_timing(id));
        let sequence_offset = timing.map_or(0, |(offset, _, _)| offset);
        let duration = timing.map_or(page.animation.duration_ms, |(_, duration, _)| duration);
        let parent_duration =
            timing.map_or(page.animation.duration_ms, |(_, _, duration)| duration);
        let time = global_time.saturating_sub(sequence_offset).min(duration);
        let evaluated = page.at_time(global_time);
        let node = self.selection.and_then(|id| evaluated.node(id));
        let editable = node.is_some_and(|node| !node.locked);
        let track = self.selection.and_then(|id| match sequence {
            Some(sequence) => sequence.track(id, self.animation.channel.property()),
            None => page.animation.track(id, self.animation.channel.property()),
        });
        let key = track.and_then(|track| track.keys.iter().find(|key| key.time_ms == time));
        let shape = self.animation.channel == Channel::Shape;
        let morph_track = self.selection.and_then(|id| match sequence {
            Some(s) => s.morph_tracks.iter().find(|t| t.node == id),
            None => page.animation.morph_tracks.iter().find(|t| t.node == id),
        });
        let morph_key = morph_track.and_then(|t| t.keys.iter().find(|k| k.time_ms == time));
        let has_key = if shape {
            morph_key.is_some()
        } else {
            key.is_some()
        };
        let easing = self.easing_draft.map(|(_, e, _)| e).unwrap_or_else(|| {
            if shape {
                morph_key.map_or(self.animation.easing, |k| k.easing)
            } else {
                key.map_or(self.animation.easing, |k| k.easing)
            }
        });
        let step = if self.animation.channel.property() == Property::Opacity {
            0.1
        } else {
            10.0
        };
        let (parent_offset, parent_duration_for_add) = timing
            .map(|(offset, duration, _)| (offset, duration))
            .unwrap_or((0, page.animation.duration_ms));
        let local_parent_time = global_time
            .saturating_sub(parent_offset)
            .min(parent_duration_for_add);
        let can_add_sequence = parent_duration_for_add > local_parent_time
            && page.animation.next_sequence_id().is_some();
        let mut sequence_rows = Vec::new();
        append_sequence_rows(&page.animation.sequences, 0, &mut sequence_rows);
        let sequence_items = std::iter::once(FocusItem::Sequence(None))
            .chain(
                sequence_rows
                    .iter()
                    .map(|(id, _, _)| FocusItem::Sequence(Some(*id))),
            )
            .collect();
        let sequence_controls = self
            .vertical_list(sequence_items, cx)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .child(
                button(
                    ("sequence-select", 0_u64),
                    strings::MAIN_SEQUENCE,
                    palette,
                    active_sequence.is_none(),
                )
                .track_focus(&self.item_handle(FocusItem::Sequence(None), cx))
                .on_click(cx.listener(|this, _, _, cx| this.select_sequence(None, cx))),
            )
            .children(sequence_rows.into_iter().map(|(id, name, depth)| {
                let label = format!("{}{}", "· ".repeat(depth + 1), name);
                button(
                    ("sequence-select", id.0),
                    label,
                    palette,
                    active_sequence == Some(id),
                )
                .track_focus(&self.item_handle(FocusItem::Sequence(Some(id)), cx))
                .on_click(cx.listener(move |this, _, _, cx| this.select_sequence(Some(id), cx)))
            }))
            .child(command(
                "sequence-add",
                Icon::SequenceAdd,
                strings::ADD_SEQUENCE,
                can_add_sequence,
                palette,
                cx.listener(|this, _, _, cx| this.add_sequence(cx)),
            ))
            .child(command(
                "sequence-remove",
                Icon::SequenceRemove,
                strings::REMOVE_SEQUENCE,
                active_sequence.is_some(),
                palette,
                cx.listener(|this, _, _, cx| this.remove_sequence(cx)),
            ));
        let transport = row()
            .child(command(
                "animation-play",
                if self.animation.is_playing() {
                    Icon::Pause
                } else {
                    Icon::Play
                },
                if self.animation.is_playing() {
                    strings::PAUSE
                } else {
                    strings::PLAY
                },
                has_tracks(&page.animation),
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.play_animation(cx);
                }),
            ))
            .child(
                icon_button(
                    "animation-base",
                    Icon::Pencil,
                    strings::BASE_VALUES,
                    palette,
                    !self.animation.preview,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.animation.pause();
                    this.animation.preview = false;
                    this.redraw(cx);
                })),
            )
            .child(
                icon_button(
                    "time-back",
                    Icon::ChevronLeft,
                    strings::TIME_BACK,
                    palette,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.seek_animation(global_time.saturating_sub(100), cx)
                })),
            )
            .child(
                icon_button(
                    "time-forward",
                    Icon::ChevronRight,
                    strings::TIME_FORWARD,
                    palette,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.seek_animation(global_time.saturating_add(100), cx)
                })),
            )
            .child(muted(strings::animation_time(time, duration), palette));
        let ruler = row().children((0..=4_u32).map(|index| {
            let local_at = duration * index / 4;
            let at = sequence_offset.saturating_add(local_at);
            button(
                ("time-mark", index),
                strings::milliseconds(local_at),
                palette,
                self.animation.preview && time == local_at,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.seek_animation(at, cx)))
        }));
        let current_sequence_offset = sequence.map_or(0, |sequence| sequence.offset_ms);
        let duration_less = smaller_duration(duration);
        let duration_maximum = if active_sequence.is_some() {
            parent_duration.saturating_sub(current_sequence_offset)
        } else {
            MAX_DURATION_MS
        };
        let duration_more = larger_duration(duration, duration_maximum);
        let duration_row = row()
            .child(muted(strings::DURATION, palette))
            .child(command(
                "duration-less",
                Icon::Minus,
                strings::DURATION_LESS,
                duration_less < duration,
                palette,
                cx.listener(move |this, _, _, cx| {
                    let operation = match this.animation.active_sequence {
                        Some(sequence) => Operation::SetSequenceTiming {
                            page: this.page,
                            sequence,
                            offset_ms: current_sequence_offset,
                            duration_ms: duration_less,
                        },
                        None => Operation::SetDuration {
                            page: this.page,
                            duration_ms: duration_less,
                        },
                    };
                    this.animation_command(operation, cx);
                }),
            ))
            .child(command(
                "duration-more",
                Icon::Plus,
                strings::DURATION_MORE,
                duration_more > duration,
                palette,
                cx.listener(move |this, _, _, cx| {
                    let operation = match this.animation.active_sequence {
                        Some(sequence) => Operation::SetSequenceTiming {
                            page: this.page,
                            sequence,
                            offset_ms: current_sequence_offset,
                            duration_ms: duration_more,
                        },
                        None => Operation::SetDuration {
                            page: this.page,
                            duration_ms: duration_more,
                        },
                    };
                    this.animation_command(operation, cx);
                }),
            ));
        let properties = row().children(Property::ALL.into_iter().enumerate().map(
            |(index, property)| {
                button(
                    ("animation-property", index),
                    strings::property_label(property),
                    palette,
                    self.animation.channel == Channel::Property(property),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.animation.channel = Channel::Property(property);
                    this.animation.pause();
                    this.redraw(cx);
                }))
            },
        ));
        let properties = properties.when(
            node.is_some_and(|n| matches!(n.kind, NodeKind::Path { .. })),
            |row| {
                row.child(
                    button("animation-shape", strings::SHAPE_CHANNEL, palette, shape).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.animation.channel = Channel::Shape;
                            this.animation.pause();
                            this.redraw(cx);
                        }),
                    ),
                )
            },
        );
        let value_label = node.map_or_else(
            || strings::ANIMATION_SELECT.to_owned(),
            |node| {
                strings::animation_value(
                    &node.name,
                    crate::timeline::value(node, self.animation.channel.property()),
                )
            },
        );
        let editor = row()
            .child(command(
                "key-write",
                Icon::Key,
                if shape {
                    strings::SET_SHAPE
                } else if has_key {
                    strings::REPLACE_KEY
                } else {
                    strings::ADD_KEY
                },
                editable,
                palette,
                cx.listener(|this, _, _, cx| this.write_key(0.0, false, cx)),
            ))
            .child(command(
                "key-less",
                Icon::Minus,
                strings::VALUE_LESS,
                editable && !shape,
                palette,
                cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.write_key(
                        -step / if event.modifiers().shift { 10.0 } else { 1.0 },
                        false,
                        cx,
                    )
                }),
            ))
            .child(command(
                "key-more",
                Icon::Plus,
                strings::VALUE_MORE,
                editable && !shape,
                palette,
                cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.write_key(
                        step / if event.modifiers().shift { 10.0 } else { 1.0 },
                        false,
                        cx,
                    )
                }),
            ))
            .child(text_command(
                "key-easing",
                strings::easing_label(easing),
                editable,
                palette,
                cx.listener(|this, _, _, cx| this.write_key(0.0, true, cx)),
            ))
            .child(self.curve_editor(easing, editable, palette, cx))
            .child(command(
                "key-remove",
                Icon::KeyOff,
                strings::REMOVE_KEY,
                editable && has_key,
                palette,
                cx.listener(|this, _, _, cx| this.remove_channel_key(cx)),
            ));
        // Key buttons show their time (and value for numeric channels) as text.
        let key_items: Vec<(u32, String)> = if shape {
            morph_track
                .into_iter()
                .flat_map(|t| {
                    t.keys
                        .iter()
                        .map(|k| (k.time_ms, strings::milliseconds(k.time_ms)))
                })
                .collect()
        } else {
            track
                .into_iter()
                .flat_map(|t| {
                    t.keys
                        .iter()
                        .map(|k| (k.time_ms, strings::key_label(k.time_ms, k.value)))
                })
                .collect()
        };
        let keys = self
            .vertical_list(
                key_items
                    .iter()
                    .map(|(t, _)| FocusItem::Keyframe(sequence_offset.saturating_add(*t)))
                    .collect(),
                cx,
            )
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .children(key_items.into_iter().map(|(local_at, label)| {
                let at = sequence_offset.saturating_add(local_at);
                button(("key-at", local_at), label, palette, time == local_at)
                    .track_focus(&self.item_handle(FocusItem::Keyframe(at), cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.seek_animation(at, cx)))
            }));
        div()
            .id("timeline-editor")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(metrics::SPACE_S))
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_XS))
            .child(sequence_controls)
            .child(transport)
            .child(ruler)
            .child(duration_row)
            .child(properties)
            .child(muted(value_label, palette).truncate())
            .child(editor)
            .child(keys)
            .child(muted(
                if shape {
                    strings::SHAPE_HINT
                } else if !has_tracks(&page.animation) {
                    strings::NO_ANIMATIONS
                } else {
                    strings::ANIMATION_HINT
                },
                palette,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use designer_core::{MorphKeyframe, MorphTrack, NodeId, PathData, PathPoint, PathSegment};

    fn morph_track() -> MorphTrack {
        MorphTrack {
            node: NodeId(1),
            keys: vec![MorphKeyframe {
                time_ms: 0,
                path: PathData {
                    start: PathPoint { x: 0.0, y: 0.0 },
                    segments: vec![PathSegment::LineTo {
                        end: PathPoint { x: 1.0, y: 1.0 },
                    }],
                    closed: true,
                },
                easing: Easing::Linear,
            }],
        }
    }

    #[test]
    fn morph_only_animations_enable_playback_and_are_not_reported_empty() {
        let mut animation = Animation::default();
        assert!(!has_tracks(&animation));

        animation.morph_tracks.push(morph_track());
        assert!(has_tracks(&animation));

        animation.morph_tracks.clear();
        animation.sequences.push(Sequence {
            id: SequenceId(1),
            name: "Morph".into(),
            offset_ms: 0,
            duration_ms: 1000,
            tracks: Vec::new(),
            morph_tracks: vec![morph_track()],
            children: Vec::new(),
        });
        assert!(has_tracks(&animation));
    }

    #[test]
    fn duration_controls_clamp_and_disable_at_their_bounds() {
        assert_eq!(smaller_duration(1000), 500);
        assert_eq!(smaller_duration(100), 1);
        assert_eq!(larger_duration(1000, 1200), 1200);
        assert_eq!(
            larger_duration(MAX_DURATION_MS, MAX_DURATION_MS),
            MAX_DURATION_MS
        );
    }
}
