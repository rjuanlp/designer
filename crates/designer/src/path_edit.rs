//! Document-space path editing, independent of the GUI.
use designer_core::{
    NodeId, NodeKind, Operation, Page, PathContour, PathData, PathPoint, PathSegment, Placement,
    Rect,
};
use designer_render::document::ViewTransform;

/// How far from a point it can be taken, in pixels of the screen.
const POINT_REACH: f64 = 10.0;
/// And from the line of a handle: as from a line of the design.
const LINE_REACH: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Anchor {
    pub point: PathPoint,
    pub in_handle: Option<PathPoint>,
    pub out_handle: Option<PathPoint>,
}
impl Anchor {
    pub fn corner(point: PathPoint) -> Self {
        Self {
            point,
            in_handle: None,
            out_handle: None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Target {
    Anchor(usize),
    In(usize),
    Out(usize),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    pub anchors: Vec<Anchor>,
    pub closed: bool,
    implicit_close: bool,
    pub pointer: Option<PathPoint>,
    pub pressed: bool,
    /// Outlines after the first one, which are kept as they are.
    others: Vec<PathContour>,
    even_odd: bool,
}
/// The same outline with every point changed.
fn map_contour(contour: &PathContour, map: impl Fn(PathPoint) -> PathPoint) -> PathContour {
    PathContour {
        start: map(contour.start),
        segments: contour
            .segments
            .iter()
            .map(|segment| match *segment {
                PathSegment::LineTo { end } => PathSegment::LineTo { end: map(end) },
                PathSegment::CubicTo {
                    control1,
                    control2,
                    end,
                } => PathSegment::CubicTo {
                    control1: map(control1),
                    control2: map(control2),
                    end: map(end),
                },
            })
            .collect(),
        closed: contour.closed,
    }
}
fn distance(a: PathPoint, b: PathPoint) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
pub(crate) fn morph_key(
    page: &Page,
    node: NodeId,
    time: u32,
) -> Option<(
    Option<designer_core::SequenceId>,
    &designer_core::MorphKeyframe,
)> {
    fn nested(
        sequences: &[designer_core::Sequence],
        node: NodeId,
        time: u32,
        offset: u32,
    ) -> Option<(
        Option<designer_core::SequenceId>,
        &designer_core::MorphKeyframe,
    )> {
        sequences.iter().rev().find_map(|s| {
            let start = offset.saturating_add(s.offset_ms);
            nested(&s.children, node, time, start).or_else(|| {
                let local = time.checked_sub(start)?;
                s.morph_tracks
                    .iter()
                    .find(|t| t.node == node)?
                    .keys
                    .iter()
                    .find(|k| k.time_ms == local)
                    .map(|k| (Some(s.id), k))
            })
        })
    }
    nested(&page.animation.sequences, node, time, 0).or_else(|| {
        page.animation
            .morph_tracks
            .iter()
            .find(|t| t.node == node)?
            .keys
            .iter()
            .find(|k| k.time_ms == time)
            .map(|k| (None, k))
    })
}
pub(crate) fn has_morph(page: &Page, node: NodeId) -> bool {
    fn nested(sequences: &[designer_core::Sequence], node: NodeId) -> bool {
        sequences
            .iter()
            .any(|s| s.morph_tracks.iter().any(|t| t.node == node) || nested(&s.children, node))
    }
    page.animation.morph_tracks.iter().any(|t| t.node == node)
        || nested(&page.animation.sequences, node)
}
impl Draft {
    pub fn clamp(&mut self, bounds: Rect) {
        for a in &mut self.anchors {
            for p in [
                Some(&mut a.point),
                a.in_handle.as_mut(),
                a.out_handle.as_mut(),
            ]
            .into_iter()
            .flatten()
            {
                p.x = p.x.clamp(bounds.x, bounds.x + bounds.width);
                p.y = p.y.clamp(bounds.y, bounds.y + bounds.height);
            }
        }
    }
    pub fn down(&mut self, point: PathPoint, zoom: f64) -> bool {
        if self.anchors.len() >= 3 && distance(self.anchors[0].point, point) * zoom <= 8.0 {
            self.closed = true;
            self.pressed = true;
            self.pointer = None;
            return true;
        }
        self.anchors.push(Anchor::corner(point));
        self.pressed = true;
        self.pointer = None;
        false
    }
    pub fn motion(&mut self, point: PathPoint, zoom: f64) {
        if self.pressed && self.closed {
            // Only the line that closes it is curved: the first one was drawn
            // already.
            let a = &mut self.anchors[0];
            let smooth = distance(a.point, point) * zoom > 3.0;
            a.in_handle = smooth.then_some(PathPoint {
                x: 2.0 * a.point.x - point.x,
                y: 2.0 * a.point.y - point.y,
            });
        } else if self.pressed {
            if let Some(a) = self.anchors.last_mut() {
                let smooth = distance(a.point, point) * zoom > 3.0;
                a.out_handle = smooth.then_some(point);
                a.in_handle = smooth.then_some(PathPoint {
                    x: 2.0 * a.point.x - point.x,
                    y: 2.0 * a.point.y - point.y,
                });
            }
        } else {
            self.pointer = Some(point);
        }
    }
    pub fn backspace(&mut self) {
        self.anchors.pop();
        self.pressed = false;
        self.closed = false;
    }
    pub fn bounds(&self) -> Option<Rect> {
        let points: Vec<_> = self
            .anchors
            .iter()
            .flat_map(|a| {
                [Some(a.point), a.in_handle, a.out_handle]
                    .into_iter()
                    .flatten()
            })
            .chain(self.others.iter().flat_map(|contour| {
                std::iter::once(contour.start).chain(contour.segments.iter().flat_map(|segment| {
                    match *segment {
                        PathSegment::LineTo { end } => vec![end],
                        PathSegment::CubicTo {
                            control1,
                            control2,
                            end,
                        } => vec![control1, control2, end],
                    }
                }))
            }))
            .collect();
        let first = points.first()?;
        let (mut x, mut y, mut right, mut bottom) = (first.x, first.y, first.x, first.y);
        for p in points {
            x = x.min(p.x);
            y = y.min(p.y);
            right = right.max(p.x);
            bottom = bottom.max(p.y);
        }
        if x == right {
            x -= 0.5;
            right += 0.5;
        }
        if y == bottom {
            y -= 0.5;
            bottom += 0.5;
        }
        Some(Rect::new(x, y, right - x, bottom - y))
    }
    pub fn path(&self, bounds: Rect) -> Option<PathData> {
        if self.anchors.len() < 2 {
            return None;
        }
        let norm = |p: PathPoint| PathPoint {
            x: if bounds.width == 0.0 {
                0.5
            } else {
                ((p.x - bounds.x) / bounds.width).clamp(0.0, 1.0)
            },
            y: if bounds.height == 0.0 {
                0.5
            } else {
                ((p.y - bounds.y) / bounds.height).clamp(0.0, 1.0)
            },
        };
        let mut segments = Vec::new();
        let count = self.anchors.len();
        for i in 0..(count - 1 + usize::from(self.closed && !self.implicit_close)) {
            let a = self.anchors[i];
            let b = self.anchors[(i + 1) % count];
            segments.push(if a.out_handle.is_none() && b.in_handle.is_none() {
                PathSegment::LineTo { end: norm(b.point) }
            } else {
                PathSegment::CubicTo {
                    control1: norm(a.out_handle.unwrap_or(a.point)),
                    control2: norm(b.in_handle.unwrap_or(b.point)),
                    end: norm(b.point),
                }
            });
        }
        Some(PathData {
            start: norm(self.anchors[0].point),
            segments,
            closed: self.closed,
            more: self.others.iter().map(|c| map_contour(c, norm)).collect(),
            even_odd: self.even_odd,
        })
    }
    pub fn from_path(path: &PathData, bounds: Rect) -> Self {
        let point = |p: PathPoint| PathPoint {
            x: bounds.x + p.x * bounds.width,
            y: bounds.y + p.y * bounds.height,
        };
        let mut anchors = vec![Anchor::corner(point(path.start))];
        for segment in &path.segments {
            let (end, incoming) = match *segment {
                PathSegment::LineTo { end } => (end, None),
                PathSegment::CubicTo {
                    end,
                    control1,
                    control2,
                } => {
                    anchors.last_mut().unwrap().out_handle = Some(point(control1));
                    (end, Some(point(control2)))
                }
            };
            anchors.push(Anchor {
                point: point(end),
                in_handle: incoming,
                out_handle: None,
            });
        }
        let explicit = path.closed && anchors.last().unwrap().point == anchors[0].point;
        if explicit {
            anchors[0].in_handle = anchors.pop().unwrap().in_handle;
        }
        Self {
            anchors,
            closed: path.closed,
            implicit_close: path.closed && !explicit,
            others: path.more.iter().map(|c| map_contour(c, point)).collect(),
            even_odd: path.even_odd,
            ..Self::default()
        }
    }
    /// What is under the pointer: the closest point, or else the line of a
    /// handle, that moves the handle.
    pub fn hit(&self, screen: (f64, f64), view: ViewTransform) -> Option<Target> {
        let place = |p: PathPoint| view.to_screen(p.x, p.y);
        let away = |p: (f64, f64)| (p.0 - screen.0).hypot(p.1 - screen.1);
        let handles = || {
            self.anchors.iter().enumerate().flat_map(|(i, a)| {
                let own = [(Target::In(i), a.in_handle), (Target::Out(i), a.out_handle)];
                own.into_iter()
                    .filter_map(move |(target, handle)| Some((target, a.point, handle?)))
            })
        };
        let anchors = (self.anchors.iter().enumerate()).map(|(i, a)| (Target::Anchor(i), a.point));
        // Of two at the same place, the first one: the anchor.
        let points = anchors.chain(handles().map(|(target, _, handle)| (target, handle)));
        let closest = |found: Vec<(Target, f64)>, reach: f64| {
            (found.into_iter().filter(|(_, away)| *away <= reach))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(target, _)| target)
        };
        closest(
            points.map(|(target, p)| (target, away(place(p)))).collect(),
            POINT_REACH,
        )
        .or_else(|| {
            let line = |(target, from, to)| {
                let (from, to) = (place(from), place(to));
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let long = dx * dx + dy * dy;
                let along = (screen.0 - from.0) * dx + (screen.1 - from.1) * dy;
                let part = if long > 0.0 {
                    (along / long).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (target, away((from.0 + dx * part, from.1 + dy * part)))
            };
            closest(handles().map(line).collect(), LINE_REACH)
        })
    }
    /// Where a point is.
    pub fn target_point(&self, target: Target) -> PathPoint {
        let (Target::Anchor(i) | Target::In(i) | Target::Out(i)) = target;
        let a = &self.anchors[i];
        match target {
            Target::Anchor(_) => Some(a.point),
            Target::In(_) => a.in_handle,
            Target::Out(_) => a.out_handle,
        }
        .unwrap_or(a.point)
    }
    pub fn move_target(&mut self, target: Target, point: PathPoint) {
        match target {
            Target::Anchor(i) => {
                let a = &mut self.anchors[i];
                let (dx, dy) = (point.x - a.point.x, point.y - a.point.y);
                a.point = point;
                for h in [&mut a.in_handle, &mut a.out_handle].into_iter().flatten() {
                    h.x += dx;
                    h.y += dy;
                }
            }
            Target::In(i) => self.anchors[i].in_handle = Some(point),
            Target::Out(i) => self.anchors[i].out_handle = Some(point),
        }
    }
    pub fn edit_operations(
        &self,
        page: &Page,
        node: NodeId,
        time_ms: u32,
        place: Placement,
    ) -> Option<Vec<Operation>> {
        let n = page.node(node)?;
        let bounds = if has_morph(page, node) {
            place.area
        } else {
            self.bounds()?
        };
        let path = self.path(bounds)?;
        if let Some((sequence, key)) = morph_key(page, node, time_ms) {
            if let Some(sequence) = sequence {
                return Some(vec![Operation::SetSequenceMorphKeyframe {
                    page: page.id,
                    sequence,
                    node,
                    time_ms: key.time_ms,
                    path,
                    easing: key.easing,
                }]);
            }
            return Some(vec![Operation::SetMorphKeyframe {
                page: page.id,
                node,
                time_ms,
                path,
                easing: key.easing,
            }]);
        }
        let mut ops = Vec::new();
        if !has_morph(page, node) {
            // What was not moved stays where it is seen.
            let seen = Placement {
                area: place.turn().carried(bounds),
                angle: place.angle,
            };
            ops.push(Operation::SetBounds {
                page: page.id,
                node,
                bounds: place.parent_of(n).relative(seen).0,
            });
        }
        ops.push(Operation::SetPath {
            page: page.id,
            node,
            path,
        });
        Some(ops)
    }
    pub fn create_operations(
        &self,
        page: &Page,
        selection: Option<NodeId>,
        next: u64,
    ) -> Option<Vec<Operation>> {
        let mut bounds = self.bounds()?;
        let path = self.path(bounds)?;
        let parent = selection
            .filter(|id| {
                page.node(*id)
                    .is_some_and(|n| matches!(n.kind, NodeKind::Frame { .. }) && !n.locked)
            })
            .filter(|id| {
                let p = self.anchors[0].point;
                page.placement(*id)
                    .is_some_and(|place| place.contains((p.x, p.y)))
            });
        let mut rotation = 0.0;
        if let Some(place) = parent.and_then(|id| page.placement(id)) {
            // It stays as it was drawn, however turned the frame is.
            let drawn = Placement {
                area: bounds,
                angle: 0.0,
            };
            (bounds, rotation) = place.relative(drawn);
        }
        let kind = NodeKind::Path { path };
        let mut operations = vec![
            Operation::AddNode {
                page: page.id,
                parent,
                name: format!("{} {next}", crate::strings::kind_label(&kind)),
                kind,
                bounds,
                fill: None,
            },
            Operation::SetStroke {
                page: page.id,
                node: NodeId(next),
                stroke: Some(crate::inspector::DEFAULT_STROKE),
            },
        ];
        if rotation != 0.0 {
            operations.push(Operation::SetRotation {
                page: page.id,
                node: NodeId(next),
                rotation,
            });
        }
        Some(operations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Easing, MorphKeyframe, MorphTrack, sample_document};
    fn p(x: f64, y: f64) -> PathPoint {
        PathPoint { x, y }
    }
    fn draft() -> Draft {
        let mut d = Draft::default();
        d.down(p(10.0, 20.0), 2.0);
        d.pressed = false;
        d.down(p(30.0, 40.0), 2.0);
        d.pressed = false;
        d
    }
    #[test]
    fn click_drag_threshold_and_normalized_bounds() {
        let mut d = draft();
        assert_eq!(d.bounds(), Some(Rect::new(10.0, 20.0, 20.0, 20.0)));
        assert_eq!(
            d.path(d.bounds().unwrap()).unwrap().segments,
            vec![PathSegment::LineTo { end: p(1.0, 1.0) }]
        );
        d.pressed = true;
        d.motion(p(31.5, 40.0), 2.0);
        assert_eq!(d.anchors[1].out_handle, None);
        d.motion(p(40.0, 50.0), 2.0);
        assert_eq!(d.anchors[1].in_handle, Some(p(20.0, 30.0)));
        assert_eq!(d.bounds(), Some(Rect::new(10.0, 20.0, 30.0, 30.0)));
        assert!(matches!(
            d.path(d.bounds().unwrap()).unwrap().segments[0],
            PathSegment::CubicTo { .. }
        ));
    }
    #[test]
    fn closing_backspace_and_degenerate_axis() {
        let mut d = draft();
        d.down(p(60.0, 20.0), 1.0);
        d.pressed = false;
        assert!(d.down(p(12.0, 20.0), 2.0));
        let path = d.path(d.bounds().unwrap()).unwrap();
        assert!(path.closed);
        assert_eq!(path.segments.len(), 3);
        assert_eq!(
            Draft::from_path(&path, d.bounds().unwrap()).anchors,
            d.anchors
        );
        d.backspace();
        assert_eq!(d.anchors.len(), 2);
        d.anchors[1].point = d.anchors[0].point;
        assert_eq!(d.bounds(), Some(Rect::new(9.5, 19.5, 1.0, 1.0)));
    }
    #[test]
    fn dragging_after_closing_curves_only_the_last_line() {
        let mut d = draft();
        d.down(p(60.0, 20.0), 1.0);
        d.pressed = false;
        assert!(d.down(p(10.0, 20.0), 1.0));
        d.motion(p(0.0, 10.0), 1.0);
        assert_eq!(d.anchors.len(), 3);
        assert_eq!(d.anchors[0].in_handle, Some(p(20.0, 30.0)));
        let path = d.path(d.bounds().unwrap()).unwrap();
        assert!(matches!(path.segments[0], PathSegment::LineTo { .. }));
        assert!(matches!(path.segments[2], PathSegment::CubicTo { .. }));
        // Back at the point it is straight again.
        d.motion(p(10.0, 21.0), 1.0);
        assert_eq!(d.anchors[0].in_handle, None);
    }
    #[test]
    fn anchor_translates_handles_and_handle_drag_is_independent() {
        let mut d = draft();
        d.pressed = true;
        d.motion(p(40.0, 50.0), 1.0);
        d.move_target(Target::Anchor(1), p(50.0, 60.0));
        assert_eq!(d.anchors[1].in_handle, Some(p(40.0, 50.0)));
        assert_eq!(d.anchors[1].out_handle, Some(p(60.0, 70.0)));
        d.move_target(Target::Out(1), p(80.0, 90.0));
        assert_eq!(d.anchors[1].point, p(50.0, 60.0));
        assert_eq!(d.bounds(), Some(Rect::new(10.0, 20.0, 70.0, 70.0)));
        assert!(d.path(d.bounds().unwrap()).unwrap().is_valid());
    }
    #[test]
    fn screen_space_hit_testing_includes_pan_and_zoom() {
        let mut d = draft();
        d.pressed = true;
        d.motion(p(40.0, 50.0), 1.0);
        let view = ViewTransform {
            scale: 2.0,
            offset_x: 100.0,
            offset_y: -20.0,
        };
        assert_eq!(d.hit((125.9, 20.0), view), Some(Target::Anchor(0)));
        assert_eq!(d.hit((129.9, 20.0), view), Some(Target::Anchor(0)));
        assert_eq!(d.hit((130.1, 20.0), view), None);
        assert_eq!(d.hit((180.0, 80.0), view), Some(Target::Out(1)));
        assert_eq!(d.hit((140.0, 40.0), view), Some(Target::In(1)));
    }
    #[test]
    fn the_line_of_a_handle_takes_it_and_the_closest_point_wins() {
        let mut d = draft();
        d.anchors[0].out_handle = Some(p(110.0, 20.0));
        let view = ViewTransform::IDENTITY;
        assert_eq!(d.anchors[0].point, p(10.0, 20.0));
        assert_eq!(d.hit((60.0, 15.0), view), Some(Target::Out(0)));
        assert_eq!(d.hit((60.0, 13.0), view), None);
        assert_eq!(d.target_point(Target::Out(0)), p(110.0, 20.0));
        // Short, so that both are within reach.
        d.anchors[0].out_handle = Some(p(18.0, 20.0));
        assert_eq!(d.hit((13.0, 20.0), view), Some(Target::Anchor(0)));
        assert_eq!(d.hit((15.0, 20.0), view), Some(Target::Out(0)));
    }
    #[test]
    fn commit_and_edit_are_single_undo_steps_and_morphs_keep_bounds() {
        let doc = sample_document();
        let page = &doc.pages[0];
        let id = NodeId(doc.next_node_id);
        let d = draft();
        let ops = d.create_operations(page, None, id.0).unwrap();
        let (mut doc, _) = doc.transact(&ops).unwrap();
        let page = &mut doc.pages[0];
        let bounds = page.node(id).unwrap().bounds;
        let mut moved = d.clone();
        moved.move_target(Target::Anchor(0), p(-20.0, 10.0));
        let ops = moved
            .edit_operations(page, id, 500, page.placement(id).unwrap())
            .unwrap();
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[0], Operation::SetBounds { .. }));
        let path = d.path(bounds).unwrap();
        page.animation.morph_tracks.push(MorphTrack {
            node: id,
            keys: vec![MorphKeyframe {
                time_ms: 500,
                path,
                easing: Easing::EaseOut,
            }],
        });
        let ops = moved
            .edit_operations(page, id, 500, page.placement(id).unwrap())
            .unwrap();
        assert!(
            matches!(&ops[..],[Operation::SetMorphKeyframe { time_ms:500,path,easing:Easing::EaseOut,.. }] if path.start==p(0.0,0.0))
        );
        assert!(matches!(
            &moved
                .edit_operations(page, id, 501, page.placement(id).unwrap())
                .unwrap()[..],
            [Operation::SetPath { .. }]
        ));
        let mut session = designer_engine::Session::new(doc.clone());
        session.apply(&ops).unwrap();
        assert_eq!(session.document().pages[0].node(id).unwrap().bounds, bounds);
        assert!(session.undo());
        assert_eq!(session.document(), &doc);
        assert!(!session.undo());
    }
    #[test]
    fn parent_coordinates_clamp_and_nested_key_selection() {
        let mut doc = sample_document();
        let page = &mut doc.pages[0];
        page.nodes[0].kind = NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        };
        page.nodes[0].locked = false;
        page.nodes[0].bounds = Rect::new(5.0, 10.0, 100.0, 100.0);
        let parent = page.nodes[0].id;
        let d = draft();
        let id = NodeId(doc.next_node_id);
        let ops = d.create_operations(page, Some(parent), id.0).unwrap();
        assert!(
            matches!(&ops[0],Operation::AddNode { parent:Some(p),bounds,.. } if *p==parent && *bounds==Rect::new(5.0,10.0,20.0,20.0))
        );
        let mut session = designer_engine::Session::new(doc.clone());
        session.apply(&ops).unwrap();
        assert!(session.undo());
        assert_eq!(session.document(), &doc);
        session.apply(&ops).unwrap();
        doc = session.document().clone();
        let page = &mut doc.pages[0];
        let path = d.path(d.bounds().unwrap()).unwrap();
        page.animation.sequences.push(designer_core::Sequence {
            id: designer_core::SequenceId(999),
            name: "Nested".into(),
            offset_ms: 100,
            duration_ms: 1000,
            tracks: vec![],
            morph_tracks: vec![MorphTrack {
                node: id,
                keys: vec![MorphKeyframe {
                    time_ms: 200,
                    path,
                    easing: Easing::Linear,
                }],
            }],
            paint_tracks: vec![],
            routes: vec![],
            children: vec![],
        });
        assert!(has_morph(page, id));
        assert!(matches!(
            &d.edit_operations(page, id, 300, page.placement(id).unwrap())
                .unwrap()[..],
            [Operation::SetSequenceMorphKeyframe { time_ms: 200, .. }]
        ));
        let mut clamped = d.clone();
        clamped.move_target(Target::Anchor(0), p(-100.0, 1000.0));
        clamped.clamp(d.bounds().unwrap());
        assert_eq!(clamped.anchors[0].point, p(10.0, 40.0));
    }
    #[test]
    fn editing_a_compound_path_keeps_its_holes() {
        let triangle = |from: f64, to: f64| {
            (
                p(from, from),
                vec![
                    PathSegment::LineTo { end: p(to, from) },
                    PathSegment::LineTo { end: p(to, to) },
                ],
            )
        };
        let (start, segments) = triangle(0.0, 1.0);
        let (hole, hole_segments) = triangle(0.25, 0.5);
        let path = PathData {
            start,
            segments,
            closed: true,
            more: vec![PathContour {
                start: hole,
                segments: hole_segments,
                closed: true,
            }],
            even_odd: true,
        };
        let bounds = Rect::new(10.0, 20.0, 100.0, 200.0);
        let draft = Draft::from_path(&path, bounds);
        assert_eq!(draft.bounds(), Some(bounds));
        assert_eq!(draft.path(bounds), Some(path));
    }

    #[test]
    fn implicit_closing_segment_preserves_morph_topology() {
        let path = PathData {
            start: p(0.0, 0.0),
            segments: vec![
                PathSegment::LineTo { end: p(1.0, 0.0) },
                PathSegment::LineTo { end: p(1.0, 1.0) },
            ],
            closed: true,
            more: Vec::new(),
            even_odd: false,
        };
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert_eq!(Draft::from_path(&path, bounds).path(bounds), Some(path));
    }
}
