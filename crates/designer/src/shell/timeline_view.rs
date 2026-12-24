//! Timeline controls share the same transactions and history as canvas edits.

use designer_core::{Animation, Easing, MAX_DURATION_MS, Property, Sequence, SequenceId};

use super::*;
use crate::easing_editor as curve;
use crate::timeline::Channel;

pub(super) type EasingTarget = (PageId, Option<NodeId>, Channel, Option<SequenceId>, u32);

const DURATION_STEP_MS: u32 = 500;

pub(super) fn morph_operation(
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
/// What a key belongs to: its page, its sequence and its layer.
type KeyPlace = (PageId, Option<SequenceId>, NodeId);

/// The operation that takes away a key of a property.
pub(super) fn removed_key(
    (page, sequence, node): KeyPlace,
    property: Property,
    time_ms: u32,
) -> Operation {
    match sequence {
        Some(sequence) => Operation::RemoveSequenceKeyframe {
            page,
            sequence,
            node,
            property,
            time_ms,
        },
        None => Operation::RemoveKeyframe {
            page,
            node,
            property,
            time_ms,
        },
    }
}

/// The operation that takes away a key of a shape.
pub(super) fn removed_shape((page, sequence, node): KeyPlace, time_ms: u32) -> Operation {
    match sequence {
        Some(sequence) => Operation::RemoveSequenceMorphKeyframe {
            page,
            sequence,
            node,
            time_ms,
        },
        None => Operation::RemoveMorphKeyframe {
            page,
            node,
            time_ms,
        },
    }
}

/// The operation that puts a key of a property.
pub(super) fn placed_key(
    (page, sequence, node): KeyPlace,
    property: Property,
    key: designer_core::Keyframe,
) -> Operation {
    let (time_ms, value, easing) = (key.time_ms, key.value, key.easing);
    match sequence {
        Some(sequence) => Operation::SetSequenceKeyframe {
            page,
            sequence,
            node,
            property,
            time_ms,
            value,
            easing,
        },
        None => Operation::SetKeyframe {
            page,
            node,
            property,
            time_ms,
            value,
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

/// Width of the column with the names of the rows.
const NAMES_WIDE: f32 = 268.0;
const NAMES_NARROW: f32 = 120.0;
/// Width of the curve at the right.
pub(super) const CURVE_WIDTH: f32 = 272.0;
/// Height of a row.
const TRACK_HEIGHT: f32 = 30.0;
/// Side of the area that takes the clicks of a key.
const KEY: f32 = 20.0;

/// A row of the timeline: the heading of a layer, or one of its channels.
struct TrackLine {
    node: NodeId,
    name: String,
    channel: Option<Channel>,
    /// Times of its keys.
    keys: Vec<u32>,
}

/// The rows to show: every animated layer with its channels, topmost first,
/// and the selected one with the channel a new key would go to.
fn track_lines(
    page: &Page,
    sequence: Option<&Sequence>,
    selected: Option<NodeId>,
    active: Channel,
) -> Vec<TrackLine> {
    let (tracks, morphs) = match sequence {
        Some(sequence) => (&sequence.tracks, &sequence.morph_tracks),
        None => (&page.animation.tracks, &page.animation.morph_tracks),
    };
    let mut nodes = Vec::new();
    flatten(&page.nodes, 0, &mut nodes);
    let mut lines = Vec::new();
    for (_, node) in nodes {
        let chosen = selected == Some(node.id);
        let mut own = Vec::new();
        for channel in Property::ALL
            .into_iter()
            .map(Channel::Property)
            .chain([Channel::Shape])
        {
            let keys: Option<Vec<u32>> = match channel {
                Channel::Property(property) => tracks
                    .iter()
                    .find(|track| track.node == node.id && track.property == property)
                    .map(|track| track.keys.iter().map(|key| key.time_ms).collect()),
                Channel::Shape => morphs
                    .iter()
                    .find(|track| track.node == node.id)
                    .map(|track| track.keys.iter().map(|key| key.time_ms).collect()),
            };
            // A path can always be given a shape key from its own row.
            let offered = chosen
                && (channel == active
                    || channel == Channel::Shape && matches!(node.kind, NodeKind::Path { .. }));
            if keys.is_some() || offered {
                own.push(TrackLine {
                    node: node.id,
                    name: String::new(),
                    channel: Some(channel),
                    keys: keys.unwrap_or_default(),
                });
            }
        }
        if !own.is_empty() {
            lines.push(TrackLine {
                node: node.id,
                name: node.name.clone(),
                channel: None,
                keys: Vec::new(),
            });
            lines.append(&mut own);
        }
    }
    lines
}

/// Round times to mark on a ruler of this length, eight steps at most.
fn ticks(duration: u32) -> Vec<u32> {
    let step = [
        1, 2, 5, 10, 25, 50, 100, 250, 500, 1000, 2500, 5000, 10_000, 30_000, 60_000, 300_000,
        600_000,
    ]
    .into_iter()
    .find(|step| duration <= step * 8)
    .unwrap_or(duration.div_ceil(8).max(1));
    (0..=duration / step).map(|index| index * step).collect()
}

/// The time under a position of the ruler.
fn ruler_time(x: f32, left: f32, width: f32, duration: u32) -> u32 {
    (((x - left) / width.max(1.0)).clamp(0.0, 1.0) * duration as f32).round() as u32
}

/// The part of a row where time runs, with room for the keys at both ends.
fn track_area() -> Div {
    div()
        .absolute()
        .left(px(metrics::SPACE_L))
        .right(px(metrics::SPACE_L))
        .top_0()
        .bottom_0()
}

/// Draw a curve with its handles. The colors are those of the curve, of the
/// lines to the handles and of the inside of the handles.
fn paint_curve(
    easing: Easing,
    origin: Point<Pixels>,
    [accent, line, back]: [u32; 3],
    window: &mut Window,
) {
    let at = |x: f64, y: f64| {
        let (x, y) = curve::plot(x, y);
        origin + designer_ui::point(px(x as f32), px(y as f32))
    };
    let mut stroke = |from: Point<Pixels>, rest: &[Point<Pixels>], width: f32, color: u32| {
        let mut path = designer_ui::PathBuilder::stroke(px(width));
        path.move_to(from);
        for point in rest {
            path.line_to(*point);
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
    };
    let handles = curve::values(easing).map(|v| {
        [
            (at(0.0, 0.0), at(v[0], v[1])),
            (at(1.0, 1.0), at(v[2], v[3])),
        ]
    });
    for (end, handle) in handles.into_iter().flatten() {
        stroke(end, &[handle], 1.0, line);
    }
    let mut points: Vec<_> = (1..=80)
        .map(|index| {
            let t = f64::from(index) / 80.0;
            at(t, easing.progress(t))
        })
        .collect();
    if easing == Easing::Constant {
        points.insert(points.len() - 1, at(1.0, 0.0));
    }
    stroke(at(0.0, easing.progress(0.0)), &points, 2.0, accent);
    for (_, handle) in handles.into_iter().flatten() {
        let side = designer_ui::size(px(10.0), px(10.0));
        let corner = handle - designer_ui::point(px(5.0), px(5.0));
        window.paint_quad(designer_ui::quad(
            Bounds::new(corner, side),
            px(5.0),
            rgb(back),
            px(2.0),
            rgb(accent),
            designer_ui::BorderStyle::Solid,
        ));
    }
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
                    self.status = Some(strings::invalid_property().into());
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
            6010 => self.write_key(cx),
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
        let place = (self.page, sequence, node);
        let operation = match self.animation.channel {
            Channel::Shape => removed_shape(place, time_ms),
            Channel::Property(property) => removed_key(place, property, time_ms),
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

    pub(super) fn commit_easing(&mut self, easing: Easing, cx: &mut Context<Self>) {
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
                                        this.status = Some(strings::invalid_property().into());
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
        let (accent, line, back) = (palette.accent, palette.text_muted, palette.panel);
        // The canvas records the plot's window origin for pointer hit testing.
        let origin = std::rc::Rc::new(std::cell::Cell::new(designer_ui::point(px(0.0), px(0.0))));
        let paint_origin = origin.clone();
        let plot = div()
            .id("easing-plot")
            .relative()
            .flex_none()
            .w(px(curve::OUTER.0 as f32))
            .h(px(curve::OUTER.1 as f32))
            .rounded(px(metrics::RADIUS))
            .bg(rgb(palette.well))
            .child(
                canvas(
                    move |bounds, _, _| {
                        paint_origin.set(bounds.origin);
                    },
                    move |bounds, _, window, _| {
                        paint_curve(easing, bounds.origin, [accent, line, back], window);
                    },
                )
                .absolute()
                .size_full(),
            )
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
        let values = div().flex().gap(px(metrics::SPACE_S)).children(
            self.easing_fields.iter().enumerate().map(|(i, field)| {
                div()
                    .id(("easing-field", i))
                    .flex_1()
                    .min_w_0()
                    .tooltip(tooltip(strings::EASING_FIELDS[i], palette))
                    .child(field.clone())
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_S))
            .child(plot)
            .map(|this| match easing {
                Easing::Constant => this.child(muted(strings::constant_hint(), palette)),
                _ => this.when(editable, |this| this.child(values)),
            })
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
        self.animation_commands(&[operation], cx)
    }

    /// Change the animation in one step. Returns whether it could.
    pub(super) fn animation_commands(
        &mut self,
        operations: &[Operation],
        cx: &mut Context<Self>,
    ) -> bool {
        self.animation.pause();
        let result = self.session.apply(operations);
        let succeeded = result.is_ok();
        self.status = result
            .err()
            .map(|error| Notice::lasting(strings::change_failed(&error)));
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
            name: strings::sequence_name(sequence.0),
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

    /// The active sequence and the playhead's time within it.
    pub(super) fn playhead(&self, page: &Page) -> (Option<SequenceId>, u32) {
        self.time_in(page, self.animation.active_sequence)
    }

    /// A sequence that is still there and the playhead's time within it.
    pub(super) fn time_in(
        &self,
        page: &Page,
        sequence: Option<SequenceId>,
    ) -> (Option<SequenceId>, u32) {
        let timing = sequence.and_then(|id| Some((id, page.animation.sequence_timing(id)?)));
        match timing {
            Some((id, (offset, duration, _))) => (
                Some(id),
                self.animation.time_ms.saturating_sub(offset).min(duration),
            ),
            None => (None, self.animation.time_ms.min(page.animation.duration_ms)),
        }
    }

    /// Whether a property has keys, and whether one is at the playhead.
    pub(super) fn key_state(&self, id: NodeId, property: Property) -> (bool, bool) {
        let Some(page) = self.session.document().page(self.page) else {
            return (false, false);
        };
        let (sequence, time) = self.playhead(page);
        let track = match sequence.and_then(|id| page.animation.sequence(id)) {
            Some(sequence) => sequence.track(id, property),
            None => page.animation.track(id, property),
        };
        track.map_or((false, false), |track| {
            (
                !track.keys.is_empty(),
                track.keys.iter().any(|key| key.time_ms == time),
            )
        })
    }

    /// The operation that keys a value at the playhead, keeping the curve of
    /// the key it replaces.
    pub(super) fn key_operation(
        &self,
        id: NodeId,
        property: Property,
        value: f64,
    ) -> Option<Operation> {
        let page = self.session.document().page(self.page)?;
        self.key_at(self.playhead(page), id, property, value)
    }

    /// The same, at a time of a sequence.
    pub(super) fn key_at(
        &self,
        (sequence, time_ms): (Option<SequenceId>, u32),
        id: NodeId,
        property: Property,
        value: f64,
    ) -> Option<Operation> {
        let page = self.session.document().page(self.page)?;
        let track = match sequence.and_then(|id| page.animation.sequence(id)) {
            Some(sequence) => sequence.track(id, property),
            None => page.animation.track(id, property),
        };
        let easing = track
            .and_then(|track| track.keys.iter().find(|key| key.time_ms == time_ms))
            .map_or(self.animation.easing, |key| key.easing);
        Some(match sequence {
            Some(sequence) => Operation::SetSequenceKeyframe {
                page: self.page,
                sequence,
                node: id,
                property,
                time_ms,
                value,
                easing,
            },
            None => Operation::SetKeyframe {
                page: self.page,
                node: id,
                property,
                time_ms,
                value,
                easing,
            },
        })
    }

    /// Put a key for a property of the selected layer at the playhead, or
    /// take away the one there.
    pub(super) fn toggle_key(&mut self, id: NodeId, property: Property, cx: &mut Context<Self>) {
        self.animation.channel = Channel::Property(property);
        if self.key_state(id, property).1 {
            self.remove_channel_key(cx);
        } else {
            self.write_key(cx);
        }
    }

    /// Key the active channel's current value at the playhead.
    fn write_key(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let Some(id) = self.selection else {
            return;
        };
        let evaluated = page.at_time(self.animation.time_ms);
        let Some(node) = evaluated.node(id).filter(|node| !node.locked) else {
            return;
        };
        let operation = match self.animation.channel {
            Channel::Property(property) => {
                self.key_operation(id, property, crate::timeline::value(node, property))
            }
            Channel::Shape => {
                let NodeKind::Path { path } = &node.kind else {
                    return;
                };
                let (sequence, time_ms) = self.playhead(page);
                Some(morph_operation(
                    self.page,
                    id,
                    sequence,
                    time_ms,
                    path.clone(),
                    self.current_easing(),
                ))
            }
        };
        if let Some(operation) = operation {
            self.animation_command(operation, cx);
        }
    }

    /// Follow a drag of the playhead along the ruler.
    pub(super) fn playhead_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((left, width)) = self.playhead_drag else {
            return;
        };
        if !event.dragging() {
            self.playhead_drag = None;
            return;
        }
        self.seek_ruler(f32::from(event.position.x), left, width, cx);
    }

    /// Show the moment under a position of the ruler.
    fn seek_ruler(&mut self, x: f32, left: f32, width: f32, cx: &mut Context<Self>) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let (offset, duration) = self
            .animation
            .active_sequence
            .and_then(|id| page.animation.sequence_timing(id))
            .map_or((0, page.animation.duration_ms), |(o, d, _)| (o, d));
        let time = offset + ruler_time(x, left, width, duration);
        if time != self.animation.time_ms || self.animation.is_playing() {
            self.seek_animation(time, cx);
        }
    }

    /// The timeline: transport and ruler, a row per animated property, the
    /// sequences below and the curve of the selected key at the right.
    pub(super) fn timeline(
        &self,
        mode: LayoutMode,
        height: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let place = self.pieces.timeline.clone();
        let place = canvas(
            move |bounds, _, _| place.set(Some(bounds)),
            |_, (), _, _| (),
        );
        let panel = div()
            .relative()
            .child(place.absolute().size_full())
            .flex()
            .flex_none()
            .h(px(height))
            .bg(rgb(palette.panel))
            .border_t_1()
            .border_color(rgb(palette.border));
        let Some(page) = self.session.document().page(self.page) else {
            return panel;
        };
        let wide = mode == LayoutMode::Wide;
        let names = if wide { NAMES_WIDE } else { NAMES_NARROW };
        let (active, time) = self.playhead(page);
        let sequence = active.and_then(|id| page.animation.sequence(id));
        let timing = active.and_then(|id| page.animation.sequence_timing(id));
        let offset = timing.map_or(0, |(offset, _, _)| offset);
        let duration = timing.map_or(page.animation.duration_ms, |(_, duration, _)| duration);
        let lines = track_lines(page, sequence, self.selection, self.animation.channel);
        // Where a key would go, whether that moment is seen or not.
        let shown = time as f32 / duration.max(1) as f32;
        let ticks = ticks(duration);

        let transport = self.transport(page, time, duration, wide, palette, cx);
        let area = std::rc::Rc::new(std::cell::Cell::new((0.0_f32, 1.0_f32)));
        let painted = area.clone();
        let ruler = div()
            .id("timeline-ruler")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    let (left, width) = area.get();
                    this.playhead_drag = Some((left, width));
                    this.seek_ruler(f32::from(event.position.x), left, width, cx);
                }),
            )
            .child(
                track_area()
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                painted.set((
                                    f32::from(bounds.origin.x),
                                    f32::from(bounds.size.width).max(1.0),
                                ));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .children(ticks.iter().map(|at| {
                        div()
                            .absolute()
                            .left(designer_ui::relative(*at as f32 / duration.max(1) as f32))
                            .ml(px(-20.0))
                            .w(px(40.0))
                            .top(px(14.0))
                            .text_center()
                            .text_size(px(11.0))
                            .text_color(rgb(palette.text_muted))
                            .child(at.to_string())
                    }))
                    .child(
                        div()
                            .absolute()
                            .left(designer_ui::relative(shown))
                            .ml(px(-22.0))
                            .top(px(metrics::SPACE_S))
                            .w(px(44.0))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(metrics::RADIUS_FIELD))
                            .bg(rgb(palette.selected))
                            .text_color(rgb(palette.selected_text))
                            .text_size(px(metrics::TEXT_S))
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .child(time.to_string()),
                    ),
            );
        let guides = div()
            .absolute()
            .left(px(names))
            .right_0()
            .top(px(metrics::BAR_HEIGHT))
            .bottom_0()
            .child(track_area().children(ticks.iter().map(|at| {
                div()
                    .absolute()
                    .left(designer_ui::relative(*at as f32 / duration.max(1) as f32))
                    .top_0()
                    .h_full()
                    .w(px(1.0))
                    .bg(rgb(palette.border))
                    .opacity(0.6)
            })));
        let playhead = div()
            .absolute()
            .left(px(names))
            .right_0()
            .top(px(metrics::SPACE_XL))
            .bottom_0()
            .child(
                track_area().child(
                    div()
                        .absolute()
                        .left(designer_ui::relative(shown))
                        .ml(px(-1.0))
                        .top_0()
                        .h_full()
                        .w(px(2.0))
                        .bg(rgb(palette.selected)),
                ),
            );
        let keys = lines
            .iter()
            .find(|line| {
                Some(line.node) == self.selection && line.channel == Some(self.animation.channel)
            })
            .map(|line| {
                line.keys
                    .iter()
                    .map(|at| FocusItem::Keyframe(offset.saturating_add(*at)))
                    .collect()
            })
            .unwrap_or_default();
        let empty = if self.selection.is_none() && !has_tracks(&page.animation) {
            Some(strings::animation_select())
        } else if lines.is_empty() {
            Some(strings::no_animations())
        } else {
            None
        };
        let rows =
            self.vertical_list(keys, cx)
                .relative()
                .children(empty.map(|text| {
                    muted(text, palette)
                        .px(px(metrics::SPACE_M))
                        .py(px(metrics::SPACE_S))
                }))
                .children(lines.into_iter().map(|line| {
                    self.track_row(line, names, (offset, duration, time), palette, cx)
                }));
        let tracks = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .flex_col()
                    .min_h_0()
                    .overflow_hidden()
                    .child(guides)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .h(px(metrics::BAR_HEIGHT))
                            .border_b_1()
                            .border_color(rgb(palette.border))
                            .child(
                                transport
                                    .flex_none()
                                    .w(px(names))
                                    .border_r_1()
                                    .border_color(rgb(palette.border)),
                            )
                            .child(ruler),
                    )
                    .child(
                        div()
                            .id("timeline-rows")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(rows)
                            .when(!wide && self.curves_beside(), |this| {
                                this.child(
                                    div()
                                        .flex()
                                        .justify_center()
                                        .bg(rgb(palette.panel))
                                        .child(self.curve_column(page, palette, cx)),
                                )
                            }),
                    )
                    .child(playhead),
            )
            .child(self.sequence_bar(page, offset, duration, palette, cx));
        panel
            .child(tracks)
            // It has its own panel, that may be open.
            .when(wide && self.curves_beside(), |this| {
                this.child(
                    self.curve_column(page, palette, cx)
                        .h_full()
                        .border_l_1()
                        .border_color(rgb(palette.border)),
                )
            })
    }

    fn transport(
        &self,
        page: &Page,
        time: u32,
        duration: u32,
        wide: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let playing = self.animation.is_playing();
        let global = self.animation.time_ms;
        let (icon, label) = if playing {
            (Icon::Pause, strings::pause())
        } else {
            (Icon::Play, strings::play())
        };
        let play = if has_tracks(&page.animation) {
            icon_button("animation-play", icon, label, palette, true)
                .size(px(metrics::TOOL))
                .on_click(cx.listener(|this, _, _, cx| this.play_animation(cx)))
                .into_any_element()
        } else {
            command("animation-play", icon, label, false, palette, |_, _, _| {})
        };
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .px(px(metrics::SPACE_XS))
            .child(play)
            .when(wide, |this| {
                this.child(
                    icon_button(
                        "time-back",
                        Icon::ChevronLeft,
                        strings::time_back(),
                        palette,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.seek_animation(global.saturating_sub(100), cx);
                    })),
                )
                .child(
                    icon_button(
                        "time-forward",
                        Icon::ChevronRight,
                        strings::time_forward(),
                        palette,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.seek_animation(global.saturating_add(100), cx);
                    })),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .gap(px(metrics::SPACE_XS))
                        .pl(px(metrics::SPACE_XS))
                        .child(
                            div()
                                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                .child(time.to_string()),
                        )
                        .child(muted(strings::of_duration(duration), palette)),
                )
            })
    }

    /// A layer's heading, or one of its properties with its keys.
    fn track_row(
        &self,
        line: TrackLine,
        names: f32,
        (offset, duration, time): (u32, u32, u32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let node = line.node;
        let selected = self.selection == Some(node);
        let Some(channel) = line.channel else {
            return div()
                .id(("track-layer", node.0))
                .flex()
                .items_center()
                .h(px(TRACK_HEIGHT))
                .px(px(metrics::SPACE_M))
                .bg(rgb(palette.row))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .cursor_pointer()
                .child(div().min_w_0().truncate().child(line.name))
                .on_click(cx.listener(move |this, _, _, cx| this.select_layer(node, cx)))
                .into_any_element();
        };
        let active = selected && self.animation.channel == channel;
        let label = match channel {
            Channel::Property(property) => strings::property_label(property),
            Channel::Shape => strings::shape_channel(),
        };
        let at = |time: u32| time as f32 / duration.max(1) as f32;
        let span = line.keys.first().zip(line.keys.last());
        let name = SharedString::from(format!("track-{}-{label}", node.0));
        let keys = line
            .keys
            .iter()
            .map(|key| {
                let moment = offset.saturating_add(*key);
                let current = *key == time;
                div()
                    .id((name.clone(), *key as usize))
                    .absolute()
                    .left(designer_ui::relative(at(*key)))
                    .ml(px(-KEY / 2.0))
                    .top(px((TRACK_HEIGHT - KEY) / 2.0))
                    .size(px(KEY))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(metrics::SPACE_XS))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    // Only the active row's keys take part in the keyboard list.
                    .when(active, |this| {
                        this.track_focus(&self.item_handle(FocusItem::Keyframe(moment), cx))
                            .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    })
                    // A solid key under the outline hides the bar behind it.
                    .child(
                        icon_image(
                            Icon::KeyFull,
                            if current {
                                palette.accent
                            } else {
                                palette.panel
                            },
                        )
                        .absolute()
                        .size(px(KEY - 6.0)),
                    )
                    .child(
                        icon_image(Icon::KeyEmpty, palette.accent)
                            .absolute()
                            .size(px(KEY - 6.0)),
                    )
                    .tooltip(tooltip(strings::milliseconds(*key), palette))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection = Some(node);
                        this.animation.channel = channel;
                        this.seek_animation(moment, cx);
                    }))
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .h(px(TRACK_HEIGHT))
            .child(
                div()
                    .id(name.clone())
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .w(px(names))
                    .pl(px(metrics::SPACE_L))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(rgb(palette.selected_soft))
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    })
                    .when(!active, |this| {
                        this.child(motion::hover(palette.hover, 0.0))
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.animation.channel = channel;
                        this.animation.pause();
                        this.select_layer(node, cx);
                    })),
            )
            .child(
                div().relative().flex_1().min_w_0().h_full().child(
                    track_area()
                        .children(span.map(|(first, last)| {
                            div()
                                .absolute()
                                .left(designer_ui::relative(at(*first)))
                                .w(designer_ui::relative(at(*last) - at(*first)))
                                .top(px(TRACK_HEIGHT / 2.0 - 2.0))
                                .h(px(4.0))
                                .bg(rgb(palette.accent))
                                .opacity(0.45)
                        }))
                        .children(keys),
                ),
            )
            .into_any_element()
    }

    /// Sequences, their duration and the keys of the active property.
    fn sequence_bar(
        &self,
        page: &Page,
        offset: u32,
        duration: u32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self
            .animation
            .active_sequence
            .filter(|id| page.animation.sequence(*id).is_some());
        let mut rows = vec![];
        append_sequence_rows(&page.animation.sequences, 0, &mut rows);
        let choices: Vec<(Option<SequenceId>, String)> =
            std::iter::once((None, strings::main_sequence().to_owned()))
                .chain(
                    rows.into_iter().map(|(id, name, depth)| {
                        (Some(id), format!("{}{name}", "· ".repeat(depth)))
                    }),
                )
                .collect();
        let items = choices
            .iter()
            .map(|(id, _)| FocusItem::Sequence(*id))
            .collect();
        let local = self.animation.time_ms.saturating_sub(offset).min(duration);
        let can_add = duration > local && page.animation.next_sequence_id().is_some();
        let sequences = self
            .tab_list(items, cx)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .children(choices.into_iter().map(|(id, name)| {
                let chosen = active == id;
                control(("sequence", id.map_or(0, |id| id.0)), palette, false)
                    .text_size(px(metrics::TEXT_S))
                    .when(chosen, |this| {
                        this.bg(rgb(palette.selected_soft))
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    })
                    .child(name)
                    .track_focus(&self.item_handle(FocusItem::Sequence(id), cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_sequence(id, cx)))
            }))
            .child(command(
                "sequence-add",
                Icon::SequenceAdd,
                strings::add_sequence(),
                can_add,
                palette,
                cx.listener(|this, _, _, cx| this.add_sequence(cx)),
            ))
            .child(command(
                "sequence-remove",
                Icon::SequenceRemove,
                strings::remove_sequence(),
                active.is_some(),
                palette,
                cx.listener(|this, _, _, cx| this.remove_sequence(cx)),
            ));

        let own_offset = active
            .and_then(|id| page.animation.sequence(id))
            .map_or(0, |sequence| sequence.offset_ms);
        let longest = active
            .and_then(|id| page.animation.sequence_timing(id))
            .map_or(MAX_DURATION_MS, |(_, _, parent)| {
                parent.saturating_sub(own_offset)
            });
        let resize = |id, icon, label, wanted: u32, cx: &mut Context<Self>| {
            command(
                id,
                icon,
                label,
                wanted != duration,
                palette,
                cx.listener(move |this, _, _, cx| {
                    let operation = match active {
                        Some(sequence) => Operation::SetSequenceTiming {
                            page: this.page,
                            sequence,
                            offset_ms: own_offset,
                            duration_ms: wanted,
                        },
                        None => Operation::SetDuration {
                            page: this.page,
                            duration_ms: wanted,
                        },
                    };
                    this.animation_command(operation, cx);
                }),
            )
        };
        let length = div()
            .flex()
            .flex_none()
            .items_center()
            .text_size(px(metrics::TEXT_S))
            .child(muted(strings::duration(), palette).pr(px(metrics::SPACE_XS)))
            .child(resize(
                "duration-less",
                Icon::Minus,
                strings::duration_less(),
                smaller_duration(duration),
                cx,
            ))
            .child(strings::milliseconds(duration))
            .child(resize(
                "duration-more",
                Icon::Plus,
                strings::duration_more(),
                larger_duration(duration, longest),
                cx,
            ));

        let editable = self
            .selection
            .and_then(|id| page.node(id))
            .is_some_and(|node| !node.locked);
        let has_key = self.key_at_playhead();
        let shape = self.animation.channel == Channel::Shape;
        let keys = div()
            .flex()
            .flex_none()
            .child(command(
                "key-write",
                Icon::Key,
                if shape {
                    strings::set_shape()
                } else if has_key {
                    strings::replace_key()
                } else {
                    strings::add_key()
                },
                editable,
                palette,
                cx.listener(|this, _, _, cx| this.write_key(cx)),
            ))
            .child(command(
                "key-remove",
                Icon::KeyOff,
                strings::remove_key(),
                editable && has_key,
                palette,
                cx.listener(|this, _, _, cx| this.remove_channel_key(cx)),
            ));
        div()
            .id("sequence-bar")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_M))
            .h(px(36.0))
            .px(px(metrics::SPACE_S))
            .overflow_x_scroll()
            .bg(rgb(palette.panel))
            .border_t_1()
            .border_color(rgb(palette.border))
            .child(sequences)
            .child(keys)
            .child(length)
    }

    /// Whether the active channel has a key at the playhead.
    fn key_at_playhead(&self) -> bool {
        let (Some(page), Some(id)) = (self.session.document().page(self.page), self.selection)
        else {
            return false;
        };
        match self.animation.channel {
            Channel::Property(property) => self.key_state(id, property).1,
            Channel::Shape => {
                let (sequence, time) = self.playhead(page);
                let tracks = sequence
                    .and_then(|id| page.animation.sequence(id))
                    .map_or(&page.animation.morph_tracks, |s| &s.morph_tracks);
                tracks
                    .iter()
                    .any(|t| t.node == id && t.keys.iter().any(|key| key.time_ms == time))
            }
        }
    }

    /// The curve at the right of the tracks.
    fn curve_column(&self, page: &Page, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let tab = self.tab(PanelKind::Curves, true, palette, cx);
        self.curve_parts(Some(tab), page, palette, cx)
            .w(px(CURVE_WIDTH))
            .px(px(metrics::SPACE_M + metrics::SPACE_XS))
            .py(px(metrics::SPACE_S))
            .bg(rgb(palette.panel))
    }

    /// The curve of the key, to see it and change it, under a tab that takes
    /// it out when it has no panel.
    pub(super) fn curve_parts(
        &self,
        tab: Option<AnyElement>,
        page: &Page,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let easing = self
            .easing_draft
            .map_or_else(|| self.current_easing(), |(_, easing, _)| easing);
        let editable = self
            .selection
            .and_then(|id| page.node(id))
            .is_some_and(|node| !node.locked);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(metrics::SPACE_S))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .child(tab.unwrap_or_else(|| {
                        muted(strings::curve(), palette)
                            .text_size(px(metrics::TEXT_S))
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .into_any_element()
                    }))
                    .child(if editable {
                        control("key-easing", palette, false)
                            .bg(rgb(palette.well))
                            .child(strings::easing_label(easing))
                            .tooltip(tooltip(strings::change_easing(), palette))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.commit_easing(this.current_easing().next(), cx);
                            }))
                            .into_any_element()
                    } else {
                        muted(strings::easing_label(easing), palette).into_any_element()
                    }),
            )
            .child(self.curve_editor(easing, editable, palette, cx))
            .when(
                self.animation.channel == Channel::Shape && self.key_at_playhead(),
                |this| {
                    this.child(muted(strings::shape_hint(), palette).text_size(px(metrics::TEXT_S)))
                },
            )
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
                    more: Vec::new(),
                    even_odd: false,
                },
                easing: Easing::Linear,
            }],
        }
    }

    #[test]
    fn rows_list_animated_layers_and_the_selected_property() {
        let mut document = sample_document();
        document.pages[0].animation = Animation::default();
        let page = &mut document.pages[0];
        let (first, last) = (page.nodes[0].id, page.nodes.last().expect("nodes").id);
        assert!(track_lines(page, None, None, Channel::Shape).is_empty());
        page.animation.tracks.push(designer_core::Track {
            node: first,
            property: Property::X,
            keys: Vec::new(),
        });
        let channel = Channel::Property(Property::Opacity);
        let lines = track_lines(page, None, Some(last), channel);
        let shown: Vec<_> = lines.iter().map(|l| (l.node, l.channel)).collect();
        if first != last {
            // Topmost first, as in the layer list.
            assert_eq!(
                shown,
                [
                    (last, None),
                    (last, Some(channel)),
                    (first, None),
                    (first, Some(Channel::Property(Property::X))),
                ]
            );
        }
    }

    #[test]
    fn the_ruler_marks_round_times_and_maps_positions_back() {
        assert_eq!(
            ticks(2000),
            [0, 250, 500, 750, 1000, 1250, 1500, 1750, 2000]
        );
        assert_eq!(ticks(300), [0, 50, 100, 150, 200, 250, 300]);
        assert!(ticks(MAX_DURATION_MS).len() <= 9);
        assert!(!ticks(1).is_empty());
        assert_eq!(ruler_time(100.0, 100.0, 400.0, 2000), 0);
        assert_eq!(ruler_time(300.0, 100.0, 400.0, 2000), 1000);
        assert_eq!(ruler_time(-50.0, 100.0, 400.0, 2000), 0);
        assert_eq!(ruler_time(9000.0, 100.0, 400.0, 2000), 2000);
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
