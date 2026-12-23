//! Auto layout and resize constraints.
//!
//! A frame with [`AutoLayout`] places its children in a row or a column and
//! can hug its content. Children of a frame without auto layout follow their
//! [`HorizontalConstraint`] and [`VerticalConstraint`] when the frame is
//! resized. Layout is resolved inside every transaction, so the bounds
//! stored in the document are always the resolved ones.

use serde::{Deserialize, Serialize};

use crate::{Node, NodeKind, Rect, SharedNode};

/// Largest accepted gap or padding, in document units.
pub const MAX_SPACING: f64 = 100_000.0;

/// Main axis of an auto layout frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutDirection {
    /// Children in a row, left to right.
    #[default]
    Horizontal,
    /// Children in a column, top to bottom.
    Vertical,
}

/// Placement of children across the main axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutAlign {
    /// Top of a row, left of a column.
    #[default]
    Start,
    /// Centered.
    Center,
    /// Bottom of a row, right of a column.
    End,
}

/// Distribution of children along the main axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutJustify {
    /// Packed at the start.
    #[default]
    Start,
    /// Packed in the middle.
    Center,
    /// Packed at the end.
    End,
    /// First and last at the edges, equal space between.
    SpaceBetween,
}

/// Space inside the frame edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Padding {
    /// Top.
    pub top: f64,
    /// Right.
    pub right: f64,
    /// Bottom.
    pub bottom: f64,
    /// Left.
    pub left: f64,
}

impl Padding {
    /// The same padding on every side.
    pub const fn all(value: f64) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    fn is_valid(self) -> bool {
        [self.top, self.right, self.bottom, self.left]
            .iter()
            .all(|v| v.is_finite() && (0.0..=MAX_SPACING).contains(v))
    }
}

/// Automatic placement of a frame's children.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoLayout {
    /// Main axis.
    #[serde(default)]
    pub direction: LayoutDirection,
    /// Space between consecutive children; may be negative to overlap.
    #[serde(default)]
    pub gap: f64,
    /// Space inside the edges.
    #[serde(default)]
    pub padding: Padding,
    /// Cross-axis placement.
    #[serde(default)]
    pub align: LayoutAlign,
    /// Main-axis distribution.
    #[serde(default)]
    pub justify: LayoutJustify,
    /// The frame's width follows its content.
    #[serde(default)]
    pub hug_width: bool,
    /// The frame's height follows its content.
    #[serde(default)]
    pub hug_height: bool,
}

impl Default for AutoLayout {
    /// A row with 10 units of gap and padding that hugs its content, as a
    /// new auto layout frame starts.
    fn default() -> Self {
        Self {
            direction: LayoutDirection::Horizontal,
            gap: 10.0,
            padding: Padding::all(10.0),
            align: LayoutAlign::Start,
            justify: LayoutJustify::Start,
            hug_width: true,
            hug_height: true,
        }
    }
}

impl AutoLayout {
    fn is_valid(&self) -> bool {
        self.gap.is_finite() && self.gap.abs() <= MAX_SPACING && self.padding.is_valid()
    }
}

/// How a child moves horizontally when its frame is resized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalConstraint {
    /// Keeps its distance to the left edge.
    #[default]
    Left,
    /// Keeps its distance to the right edge.
    Right,
    /// Keeps both distances, so it stretches.
    LeftRight,
    /// Stays centered.
    Center,
    /// Scales with the frame.
    Scale,
}

/// How a child moves vertically when its frame is resized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalConstraint {
    /// Keeps its distance to the top edge.
    #[default]
    Top,
    /// Keeps its distance to the bottom edge.
    Bottom,
    /// Keeps both distances, so it stretches.
    TopBottom,
    /// Stays centered.
    Center,
    /// Scales with the frame.
    Scale,
}

/// Layout settings of one node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeLayout {
    /// Auto layout of this frame's children. Frames only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<AutoLayout>,
    /// Horizontal constraint inside a frame without auto layout.
    #[serde(default)]
    pub horizontal: HorizontalConstraint,
    /// Vertical constraint inside a frame without auto layout.
    #[serde(default)]
    pub vertical: VerticalConstraint,
    /// Inside an auto layout frame: take the remaining main-axis space, or
    /// the whole cross axis.
    #[serde(default)]
    pub fill_width: bool,
    /// See [`Self::fill_width`].
    #[serde(default)]
    pub fill_height: bool,
    /// Inside an auto layout frame: keep its own position, out of the flow.
    #[serde(default)]
    pub absolute: bool,
}

impl NodeLayout {
    /// Whether every setting is the default (nothing to serialize).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the settings are acceptable for this node kind.
    pub fn is_valid_for(&self, kind: &NodeKind) -> bool {
        match &self.auto {
            Some(auto) => matches!(kind, NodeKind::Frame { .. }) && auto.is_valid(),
            None => true,
        }
    }
}

/// Move and resize the children of a node whose size changed from `old` to
/// `new`, following their constraints. Frames with auto layout are skipped:
/// their children are placed by the layout instead.
pub(crate) fn apply_constraints(node: &mut Node, old: Rect, new: Rect) {
    if node.layout.auto.is_some()
        || !matches!(node.kind, NodeKind::Frame { .. } | NodeKind::Group)
        || (old.width == new.width && old.height == new.height)
    {
        return;
    }
    let (dw, dh) = (new.width - old.width, new.height - old.height);
    let sx = if old.width > 0.0 {
        new.width / old.width
    } else {
        1.0
    };
    let sy = if old.height > 0.0 {
        new.height / old.height
    } else {
        1.0
    };
    // A group is its content, so it stretches as a whole.
    let group = matches!(node.kind, NodeKind::Group);
    for child in &mut node.children {
        let child = &mut **child;
        let before = child.bounds;
        let b = &mut child.bounds;
        let (horizontal, vertical) = if group {
            (HorizontalConstraint::Scale, VerticalConstraint::Scale)
        } else {
            (child.layout.horizontal, child.layout.vertical)
        };
        if child.rotation != 0.0
            && horizontal == HorizontalConstraint::Scale
            && vertical == VerticalConstraint::Scale
        {
            // Its sides point somewhere else than those of the node.
            let turn = crate::Turn::about(child.rotation, (0.0, 0.0));
            let stretch = |side: (f64, f64)| {
                let (x, y) = turn.along(side);
                (x * sx).hypot(y * sy)
            };
            let (x, y) = b.center();
            let (width, height) = (
                b.width * stretch((1.0, 0.0)),
                b.height * stretch((0.0, 1.0)),
            );
            *b = Rect::new(x * sx - width / 2.0, y * sy - height / 2.0, width, height);
            let after = child.bounds;
            apply_constraints(child, before, after);
            continue;
        }
        match horizontal {
            HorizontalConstraint::Left => {}
            HorizontalConstraint::Right => b.x += dw,
            HorizontalConstraint::LeftRight => b.width = (b.width + dw).max(0.0),
            HorizontalConstraint::Center => b.x += dw / 2.0,
            HorizontalConstraint::Scale => {
                b.x *= sx;
                b.width *= sx;
            }
        }
        match vertical {
            VerticalConstraint::Top => {}
            VerticalConstraint::Bottom => b.y += dh,
            VerticalConstraint::TopBottom => b.height = (b.height + dh).max(0.0),
            VerticalConstraint::Center => b.y += dh / 2.0,
            VerticalConstraint::Scale => {
                b.y *= sy;
                b.height *= sy;
            }
        }
        let after = child.bounds;
        apply_constraints(child, before, after);
    }
}

/// Resolve every auto layout frame in a tree, innermost first. Returns
/// whether any bounds changed.
pub(crate) fn resolve(nodes: &mut [SharedNode]) -> bool {
    fn has_auto(node: &Node) -> bool {
        node.layout.auto.is_some() || node.children.iter().any(|child| has_auto(child))
    }
    let mut changed = false;
    for node in nodes.iter_mut() {
        // Only what has a layout is written, so the rest stays shared.
        if !has_auto(node) {
            continue;
        }
        changed |= resolve(&mut node.children);
        if let Some(auto) = node.layout.auto
            && matches!(node.kind, NodeKind::Frame { .. })
        {
            changed |= place(node, auto);
        }
    }
    changed
}

/// What a frame lost for its layers to stay where they were.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutLoss {
    /// Its size no longer follows its content.
    Hug,
    /// It has no auto layout.
    Auto,
}

/// Adapt the auto layouts that would move or resize a layer by more than
/// `tolerance`, so everything stays where it is. Returns the frames that lost
/// something.
///
/// For documents that come from another program, whose layout may follow
/// rules this one does not have. Two are translated: a border that takes
/// space becomes padding, and a frame with a least size gets a fixed one.
pub fn keep_placed(nodes: &mut [SharedNode], tolerance: f64) -> Vec<(crate::NodeId, LayoutLoss)> {
    let mut changed = Vec::new();
    for node in nodes {
        changed.extend(keep_placed(&mut node.children, tolerance));
        let Some(auto) = node.layout.auto else {
            continue;
        };
        let bordered = AutoLayout {
            padding: node.stroke.map_or(auto.padding, |stroke| {
                let side = |shown: bool| if shown { stroke.width } else { 0.0 };
                Padding {
                    top: auto.padding.top + side(stroke.sides.top),
                    right: auto.padding.right + side(stroke.sides.right),
                    bottom: auto.padding.bottom + side(stroke.sides.bottom),
                    left: auto.padding.left + side(stroke.sides.left),
                }
            }),
            ..auto
        };
        let fits = [(true, true), (false, true), (true, false), (false, false)]
            .iter()
            .flat_map(|(width, height)| {
                [auto, bordered].map(|auto| AutoLayout {
                    hug_width: auto.hug_width && *width,
                    hug_height: auto.hug_height && *height,
                    ..auto
                })
            })
            .find(|auto| stays(node, *auto, tolerance));
        let loss = match fits {
            None => Some(LayoutLoss::Auto),
            Some(fits) => ((fits.hug_width, fits.hug_height) != (auto.hug_width, auto.hug_height))
                .then_some(LayoutLoss::Hug),
        };
        node.layout.auto = fits;
        changed.extend(loss.map(|loss| (node.id, loss)));
    }
    changed
}

/// Whether a layout leaves a frame and its layers where they are.
fn stays(frame: &Node, auto: AutoLayout, tolerance: f64) -> bool {
    let mut placed = frame.clone();
    place(&mut placed, auto);
    let near = |a: &Rect, b: &Rect| {
        [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
            .iter()
            .all(|difference| difference.abs() <= tolerance)
    };
    near(&placed.bounds, &frame.bounds)
        && placed
            .children
            .iter()
            .zip(&frame.children)
            .all(|(a, b)| near(&a.bounds, &b.bounds))
}

/// Lay out one frame's children. Returns whether anything moved.
fn place(frame: &mut Node, auto: AutoLayout) -> bool {
    let horizontal = auto.direction == LayoutDirection::Horizontal;
    // Main and cross sizes of a rectangle, and the opposite.
    let main = |r: &Rect| if horizontal { r.width } else { r.height };
    let cross = |r: &Rect| if horizontal { r.height } else { r.width };
    let p = auto.padding;
    let (pad_main_start, pad_main_end, pad_cross_start, pad_cross_end) = if horizontal {
        (p.left, p.right, p.top, p.bottom)
    } else {
        (p.top, p.bottom, p.left, p.right)
    };
    let (hug_main, hug_cross) = if horizontal {
        (auto.hug_width, auto.hug_height)
    } else {
        (auto.hug_height, auto.hug_width)
    };
    // The room a turned layer takes is that of the rectangle around it, and it
    // cannot fill what is left, as its sides point somewhere else.
    let slot = |n: &Node| crate::Turn::about(n.rotation, n.bounds.center()).around(n.bounds);
    let fills = |n: &Node| {
        if n.rotation != 0.0 {
            return (false, false);
        }
        let (main_fill, cross_fill) = if horizontal {
            (n.layout.fill_width, n.layout.fill_height)
        } else {
            (n.layout.fill_height, n.layout.fill_width)
        };
        (main_fill, cross_fill)
    };
    let flow: Vec<usize> = frame
        .children
        .iter()
        .enumerate()
        .filter(|(_, c)| c.visible && !c.layout.absolute)
        .map(|(i, _)| i)
        .collect();
    let before: Vec<Rect> = frame.children.iter().map(|c| c.bounds).collect();
    let old_frame = frame.bounds;
    let count = flow.len();
    let gaps = auto.gap * count.saturating_sub(1) as f64;
    // A hugging axis cannot be filled: fill children keep their size there.
    let fixed_main: f64 = flow
        .iter()
        .map(|&i| &frame.children[i])
        .filter(|c| hug_main || !fills(c).0)
        .map(|c| main(&slot(c)))
        .sum();
    let fill_count = if hug_main {
        0
    } else {
        flow.iter()
            .filter(|&&i| fills(&frame.children[i]).0)
            .count()
    };
    let max_cross = flow
        .iter()
        .map(|&i| &frame.children[i])
        .filter(|c| hug_cross || !fills(c).1)
        .map(|c| cross(&slot(c)))
        .fold(0.0_f64, f64::max);
    // The frame's own size on hugging axes.
    let frame_main = if hug_main {
        pad_main_start + fixed_main + gaps.max(0.0) + pad_main_end
    } else {
        main(&frame.bounds)
    };
    let frame_cross = if hug_cross {
        pad_cross_start + max_cross + pad_cross_end
    } else {
        cross(&frame.bounds)
    };
    if horizontal {
        frame.bounds.width = frame_main.max(0.0);
        frame.bounds.height = frame_cross.max(0.0);
    } else {
        frame.bounds.height = frame_main.max(0.0);
        frame.bounds.width = frame_cross.max(0.0);
    }
    let inner_main = (frame_main - pad_main_start - pad_main_end).max(0.0);
    let inner_cross = (frame_cross - pad_cross_start - pad_cross_end).max(0.0);
    let free = inner_main - fixed_main - gaps;
    let fill_size = if fill_count > 0 {
        (free / fill_count as f64).max(0.0)
    } else {
        0.0
    };
    let (mut cursor, gap) = if fill_count > 0 {
        (0.0, auto.gap)
    } else {
        match auto.justify {
            LayoutJustify::Start => (0.0, auto.gap),
            LayoutJustify::Center => (free / 2.0, auto.gap),
            LayoutJustify::End => (free, auto.gap),
            LayoutJustify::SpaceBetween if count > 1 => {
                (0.0, (inner_main - fixed_main) / (count - 1) as f64)
            }
            LayoutJustify::SpaceBetween => (0.0, auto.gap),
        }
    };
    for &i in &flow {
        let child = &mut frame.children[i];
        let (fill_main, fill_cross) = fills(child);
        let size_main = if fill_main && !hug_main {
            fill_size
        } else {
            main(&slot(child))
        };
        let size_cross = if fill_cross && !hug_cross {
            inner_cross
        } else {
            cross(&slot(child))
        };
        let offset_cross = match auto.align {
            LayoutAlign::Start => 0.0,
            LayoutAlign::Center => (inner_cross - size_cross) / 2.0,
            LayoutAlign::End => inner_cross - size_cross,
        };
        let pos_main = pad_main_start + cursor;
        let pos_cross = pad_cross_start + offset_cross;
        let old = child.bounds;
        child.bounds = if horizontal {
            Rect::new(pos_main, pos_cross, size_main, size_cross)
        } else {
            Rect::new(pos_cross, pos_main, size_cross, size_main)
        };
        if child.rotation != 0.0 {
            let (x, y) = child.bounds.center();
            child.bounds = Rect::new(
                x - old.width / 2.0,
                y - old.height / 2.0,
                old.width,
                old.height,
            );
        }
        let new = child.bounds;
        apply_constraints(child, old, new);
        cursor += size_main + gap;
    }
    if (frame.bounds.width, frame.bounds.height) != (old_frame.width, old_frame.height) {
        // It grows from its first corner, wherever that is.
        frame.bounds = crate::turn::resized(old_frame, frame.bounds, frame.rotation);
    }
    frame.bounds != old_frame
        || frame
            .children
            .iter()
            .zip(&before)
            .any(|(c, b)| c.bounds != *b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodeId;

    fn node(id: u64, kind: NodeKind, bounds: Rect, children: Vec<SharedNode>) -> SharedNode {
        SharedNode::from(Node {
            id: NodeId(id),
            name: format!("n{id}"),
            kind,
            bounds,
            fill: None,
            stroke: None,
            gradient: None,
            effects: Vec::new(),
            opacity: 1.0,
            visible: true,
            locked: false,
            rotation: 0.0,
            mark: None,
            styles: Default::default(),
            component: None,
            layout: NodeLayout::default(),
            children,
        })
    }

    fn rect(id: u64, w: f64, h: f64) -> SharedNode {
        node(
            id,
            NodeKind::Rectangle { corner_radius: 0.0 },
            Rect::new(0.0, 0.0, w, h),
            vec![],
        )
    }

    fn frame(children: Vec<SharedNode>, auto: AutoLayout, w: f64, h: f64) -> SharedNode {
        let mut f = node(
            1,
            NodeKind::Frame {
                clips_content: false,
                corner_radius: 0.0,
            },
            Rect::new(100.0, 100.0, w, h),
            children,
        );
        f.layout.auto = Some(auto);
        f
    }

    #[test]
    fn a_hugging_row_places_children_and_sizes_itself() {
        let mut nodes = vec![frame(
            vec![rect(2, 30.0, 10.0), rect(3, 20.0, 40.0)],
            AutoLayout::default(),
            1.0,
            1.0,
        )];
        assert!(resolve(&mut nodes));
        let f = &nodes[0];
        // 10 padding + 30 + 10 gap + 20 + 10 padding; 10 + 40 + 10.
        assert_eq!(f.bounds, Rect::new(100.0, 100.0, 80.0, 60.0));
        assert_eq!(f.children[0].bounds, Rect::new(10.0, 10.0, 30.0, 10.0));
        assert_eq!(f.children[1].bounds, Rect::new(50.0, 10.0, 20.0, 40.0));
        assert!(!resolve(&mut nodes), "resolving again changes nothing");
    }

    #[test]
    fn fixed_columns_justify_align_and_fill() {
        let auto = AutoLayout {
            direction: LayoutDirection::Vertical,
            gap: 5.0,
            padding: Padding::all(0.0),
            align: LayoutAlign::Center,
            justify: LayoutJustify::End,
            hug_width: false,
            hug_height: false,
        };
        let mut nodes = vec![frame(
            vec![rect(2, 20.0, 10.0), rect(3, 40.0, 10.0)],
            auto,
            100.0,
            100.0,
        )];
        resolve(&mut nodes);
        let c = &nodes[0].children;
        // Free space 100 - 20 - 5 = 75 goes before the first child.
        assert_eq!(c[0].bounds, Rect::new(40.0, 75.0, 20.0, 10.0));
        assert_eq!(c[1].bounds, Rect::new(30.0, 90.0, 40.0, 10.0));
        // A filling child takes the remaining height and the full width.
        nodes[0].children[1].layout.fill_height = true;
        nodes[0].children[1].layout.fill_width = true;
        resolve(&mut nodes);
        let c = &nodes[0].children;
        assert_eq!(c[0].bounds.y, 0.0);
        assert_eq!(c[1].bounds, Rect::new(0.0, 15.0, 100.0, 85.0));
        // Space between, ignoring hidden and absolute children.
        nodes[0].layout.auto.as_mut().unwrap().justify = LayoutJustify::SpaceBetween;
        nodes[0].children[1].layout.fill_height = false;
        // It keeps the height filling gave it until it is set again.
        nodes[0].children[1].bounds.height = 10.0;
        nodes[0].children.push(rect(4, 10.0, 10.0));
        nodes[0].children[2].layout.absolute = true;
        nodes[0].children[2].bounds.y = 33.0;
        resolve(&mut nodes);
        let c = &nodes[0].children;
        assert_eq!(c[0].bounds.y, 0.0);
        assert_eq!(c[1].bounds.y, 90.0);
        assert_eq!(c[2].bounds.y, 33.0);
    }

    #[test]
    fn constraints_follow_a_resized_frame() {
        let mut parent = node(
            1,
            NodeKind::Frame {
                clips_content: false,
                corner_radius: 0.0,
            },
            Rect::new(0.0, 0.0, 100.0, 100.0),
            vec![
                rect(2, 10.0, 10.0),
                rect(3, 10.0, 10.0),
                rect(4, 20.0, 20.0),
            ],
        );
        parent.children[0].bounds = Rect::new(80.0, 80.0, 10.0, 10.0);
        parent.children[0].layout.horizontal = HorizontalConstraint::Right;
        parent.children[0].layout.vertical = VerticalConstraint::Bottom;
        parent.children[1].bounds = Rect::new(10.0, 10.0, 80.0, 10.0);
        parent.children[1].layout.horizontal = HorizontalConstraint::LeftRight;
        parent.children[1].layout.vertical = VerticalConstraint::Center;
        parent.children[2].bounds = Rect::new(10.0, 10.0, 20.0, 20.0);
        parent.children[2].layout.horizontal = HorizontalConstraint::Scale;
        parent.children[2].layout.vertical = VerticalConstraint::Scale;
        let old = parent.bounds;
        parent.bounds.width = 200.0;
        parent.bounds.height = 50.0;
        let new = parent.bounds;
        apply_constraints(&mut parent, old, new);
        let c = &parent.children;
        assert_eq!(c[0].bounds, Rect::new(180.0, 30.0, 10.0, 10.0));
        assert_eq!(c[1].bounds, Rect::new(10.0, -15.0, 180.0, 10.0));
        assert_eq!(c[2].bounds, Rect::new(20.0, 5.0, 40.0, 10.0));
    }

    #[test]
    fn foreign_layouts_are_adapted_to_keep_every_place() {
        let auto = AutoLayout {
            padding: Padding::all(10.0),
            ..AutoLayout::default()
        };
        // 1 of border on each side: 22 + 30 wide.
        let mut bordered = frame(vec![rect(2, 30.0, 10.0)], auto, 52.0, 32.0);
        bordered.children[0].bounds = Rect::new(11.0, 11.0, 30.0, 10.0);
        bordered.stroke = Some(crate::Stroke {
            color: crate::Color::rgb(0, 0, 0),
            width: 1.0,
            align: Default::default(),
            sides: Default::default(),
        });
        // Never narrower than 80.
        let mut wide = frame(vec![rect(4, 30.0, 10.0)], auto, 80.0, 30.0);
        wide.id = NodeId(3);
        wide.children[0].bounds = Rect::new(10.0, 10.0, 30.0, 10.0);
        let mut odd = wide.clone();
        odd.id = NodeId(5);
        odd.children[0].bounds.x = 25.0;
        let mut nodes = vec![bordered, wide, odd];
        let before = nodes.clone();
        assert_eq!(
            keep_placed(&mut nodes, 0.5),
            [(NodeId(3), LayoutLoss::Hug), (NodeId(5), LayoutLoss::Auto)]
        );
        assert_eq!(nodes[0].layout.auto.unwrap().padding, Padding::all(11.0));
        let kept = nodes[1].layout.auto.unwrap();
        assert!(!kept.hug_width && kept.hug_height);
        assert!(!resolve(&mut nodes));
        assert_eq!(nodes[1].children, before[1].children);
    }

    #[test]
    fn layout_settings_are_validated_and_serialized_compactly() {
        let frame_kind = NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        };
        let mut layout = NodeLayout {
            auto: Some(AutoLayout::default()),
            ..NodeLayout::default()
        };
        assert!(layout.is_valid_for(&frame_kind));
        assert!(!layout.is_valid_for(&NodeKind::Ellipse));
        layout.auto.as_mut().unwrap().gap = f64::NAN;
        assert!(!layout.is_valid_for(&frame_kind));
        layout.auto.as_mut().unwrap().gap = -4.0;
        layout.auto.as_mut().unwrap().padding.left = -1.0;
        assert!(!layout.is_valid_for(&frame_kind));
        assert!(NodeLayout::default().is_default());
    }
}
